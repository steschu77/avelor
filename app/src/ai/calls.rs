//! The calls to a model (`architecture.md#model-calls`): each starts here.
//! The models on this PC share its memory and its processor, so their calls
//! take turns, with one model loaded at a time; a cloud model's start at
//! once.

use av_utils::cancel::Cancel;
use av_utils::error::Error;
use av_utils::id::Id;

use super::accounts::Resolved;
use super::policy;
use crate::app::App;
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// What a call is for.
#[derive(Clone, Copy, Debug)]
pub enum Caller {
    /// The reply being written in this conversation, with what its call needs
    /// of it.
    Reply(Id, &'static ReplyCalls),
    Job(Id),
}

// ----------------------------------------------------------------------------
/// What a call does with the reply it is for, each given its conversation.
#[derive(Debug)]
pub struct ReplyCalls {
    /// The `Cancel` its call runs under.
    pub cancel: fn(&App, Id) -> Cancel,
    /// What it waits for before its model is asked; `None`: it is asked now.
    pub set_waiting: fn(&mut App, Id, Option<Text>),
    /// Its model couldn't be asked.
    pub failed: fn(&mut App, Id, &Error),
}

impl PartialEq for Caller {
    // ------------------------------------------------------------------------
    fn eq(&self, other: &Self) -> bool {
        self.id() == other.id()
    }
}

impl Caller {
    // ------------------------------------------------------------------------
    fn id(self) -> Id {
        match self {
            Caller::Reply(id, _) | Caller::Job(id) => id,
        }
    }

    // ------------------------------------------------------------------------
    /// Its place in the order: a reply before every job, as the user waits for
    /// it, and the jobs as they started (ids sort by time), not as they ask:
    /// two jobs taking turns would load their models anew for every item.
    fn place(self) -> Option<Id> {
        match self {
            Caller::Reply(..) => None,
            Caller::Job(id) => Some(id),
        }
    }
}

type Done = Box<dyn FnOnce(&mut App) + Send>;

// ----------------------------------------------------------------------------
struct Waiting {
    caller: Caller,
    ai: Resolved,
    cancel: Cancel,
    work: Box<dyn FnOnce(&Cancel) -> Done + Send>,
}

// ----------------------------------------------------------------------------
/// The calls to the models on this PC (`App::calls`).
#[derive(Default)]
pub struct ModelCalls {
    /// Whose call is under way, until its worker has returned: Ollama works
    /// on a stopped one until then.
    running: Option<Caller>,
    waiting: Vec<Waiting>,
    /// The model used last, still in memory.
    loaded: Option<Resolved>,
}

impl ModelCalls {
    // ------------------------------------------------------------------------
    /// Take out the call whose turn it is, none `held` back. Stopped ones are
    /// dropped.
    fn next(&mut self, held: impl Fn(Caller) -> bool) -> Option<Waiting> {
        self.waiting.retain(|call| !call.cancel.is_cancelled());
        let calls = self.waiting.iter().map(|call| call.caller).enumerate();
        let (i, _) = calls
            .filter(|(_, caller)| !held(*caller))
            .min_by_key(|(_, caller)| caller.place())?;
        Some(self.waiting.remove(i))
    }

    // ------------------------------------------------------------------------
    /// Whether a call of `caller` waits for its turn.
    fn waits(&self, caller: Caller) -> bool {
        self.waiting.iter().any(|call| call.caller == caller)
    }

    // ------------------------------------------------------------------------
    /// `ai`'s model is used from now on: the one to unload for it.
    fn load(&mut self, ai: &Resolved) -> Option<Resolved> {
        let before = self.loaded.replace(ai.clone())?;
        let same = (&before.address, &before.model) == (&ai.address, &ai.model);
        (!same).then_some(before)
    }
}

impl App {
    // ------------------------------------------------------------------------
    /// Run `work`, which asks `ai`'s model, on a worker for `caller`, under
    /// its `Cancel`, then `apply` its output on the UI thread -- also after a
    /// stop, so `apply` checks it is still wanted. A model on this PC takes
    /// one call at a time: until it is its turn, the job or the reply tells
    /// what it waits for.
    pub fn call_model<T: Send + 'static>(
        &mut self,
        caller: Caller,
        ai: &Resolved,
        work: impl FnOnce(&Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        let cancel = match caller {
            Caller::Reply(id, reply) => (reply.cancel)(self, id),
            Caller::Job(id) => self.job_cancel(id),
        };
        if !policy::is_local(ai.provider, &ai.address, &ai.model) {
            if let Err(e) = self.spawn(cancel, true, work, apply) {
                self.not_started(caller, e.into());
            }
            return;
        }
        self.calls.waiting.push(Waiting {
            caller,
            ai: ai.clone(),
            cancel,
            work: Box::new(move |cancel| {
                let out = work(cancel);
                Box::new(move |app| apply(app, out))
            }),
        });
        self.next_call();
    }

    // ------------------------------------------------------------------------
    /// Whether a call of the job `id` waits for its turn.
    pub fn job_call_waits(&self, id: Id) -> bool {
        self.calls.waits(Caller::Job(id))
    }

    // ------------------------------------------------------------------------
    /// Start the next call, unless one is under way, and tell the others
    /// what they wait for. A paused job's is held back.
    pub fn next_call(&mut self) {
        let jobs = &self.jobs;
        let held = |caller| matches!(caller, Caller::Job(id) if jobs.is_paused(id));
        if self.calls.running.is_none()
            && let Some(call) = self.calls.next(held)
        {
            let Waiting {
                caller,
                ai,
                cancel,
                work,
            } = call;
            self.calls.running = Some(caller);
            let before = self.calls.load(&ai);
            self.tell_waiting(caller, None);
            let started = self.spawn(
                cancel,
                true,
                move |cancel| {
                    if let Some(before) = before {
                        unload(&before, &ai.model);
                    }
                    work(cancel)
                },
                // The job asks for its next call first, so it keeps its turn.
                |app, done| {
                    done(app);
                    app.calls.running = None;
                    app.next_call();
                },
            );
            if let Err(e) = started {
                self.calls.running = None;
                self.not_started(caller, e.into());
            }
        }
        self.tell_waiting_calls();
    }

    // ------------------------------------------------------------------------
    /// The worker of `caller`'s call couldn't start: its job or its reply
    /// ends, and the next call is made. From the UI's queue, as the caller
    /// may still be at work on what asked.
    fn not_started(&self, caller: Caller, error: Error) {
        self.ui().send_to_ui(move |app| {
            match caller {
                Caller::Reply(id, reply) => (reply.failed)(app, id, &error),
                Caller::Job(id) => app.fail_job(id, &error.to_string()),
            }
            app.next_call();
        });
    }

    // ------------------------------------------------------------------------
    /// Tell every waiting caller whose call is under way. One whose own it is
    /// follows at once.
    fn tell_waiting_calls(&mut self) {
        let Some(running) = self.calls.running else {
            return;
        };
        let text = match running {
            Caller::Reply(..) => Text::new("ai.waits_for_chat"),
            Caller::Job(id) => match self.job_label(id) {
                Some(label) => Text::new("ai.waits_for").arg("job", label.clone()),
                None => return, // ended, its call about to return
            },
        };
        let waiting = self.calls.waiting.iter();
        let callers: Vec<Caller> = waiting
            .filter(|call| !call.cancel.is_cancelled() && call.caller != running)
            .map(|call| call.caller)
            .filter(|caller| !matches!(caller, Caller::Job(id) if self.jobs.is_paused(*id)))
            .collect();
        for caller in callers {
            self.tell_waiting(caller, Some(text.clone()));
        }
    }

    // ------------------------------------------------------------------------
    fn tell_waiting(&mut self, caller: Caller, text: Option<Text>) {
        match caller {
            Caller::Reply(id, reply) => (reply.set_waiting)(self, id, text),
            Caller::Job(id) => self.set_job_waiting(id, text),
        }
    }
}

// ----------------------------------------------------------------------------
/// Take the model of `before` out of memory for `next`: both may not fit. Not
/// stopped with the call: it would stay then.
fn unload(before: &Resolved, next: &str) {
    log::info!("Unloading {} for {next}", before.model);
    if let Err(e) = before.client.unload(&Cancel::new(), &before.model) {
        log::warn!("Could not unload {}: {e}", before.model);
    }
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Sender, channel};
    use std::sync::{Arc, Mutex};

    use av_llm::{Client, Provider};
    use serde_json::Value;

    use super::*;
    use crate::jobs;
    use crate::testing::{FakeOllama, Harness, parse, shown};

    // ------------------------------------------------------------------------
    /// `model` of the Ollama at `address`.
    fn local(address: &str, model: &str) -> Resolved {
        Resolved {
            account: Id::generate(),
            model: model.to_string(),
            client: Client::new(Provider::Ollama, None).with_base_url(address),
            provider: Provider::Ollama,
            address: address.to_string(),
        }
    }

    // ------------------------------------------------------------------------
    /// A job labelled `label`, whose id sorts after those before.
    fn job(h: &mut Harness, label: &str) -> Id {
        std::thread::sleep(std::time::Duration::from_millis(2));
        let label = Text::new("job.notice").arg("job", label).arg("text", "x");
        h.app.start_job(&crate::analysis::ANALYSIS, label, 1)
    }

    // ------------------------------------------------------------------------
    /// Ask `ai` for `job`: the call returns once told to, and notes `name` in
    /// `log` when it begins and once it is applied.
    fn ask(h: &mut Harness, log: &Log, job: Id, ai: &Resolved, name: &'static str) -> Sender<()> {
        let (go, wait) = channel();
        let (began, applied) = (Arc::clone(log), Arc::clone(log));
        h.app.call_model(
            Caller::Job(job),
            ai,
            move |_| {
                began.lock().unwrap().push(format!("{name} asked"));
                let _ = wait.recv();
            },
            move |_, ()| applied.lock().unwrap().push(format!("{name} applied")),
        );
        go
    }

    type Log = Arc<Mutex<Vec<String>>>;

    // ------------------------------------------------------------------------
    /// `log` once it has `n` entries, and what the page got until then.
    fn logged(h: &mut Harness, log: &Log, n: usize) -> (Vec<String>, Vec<Value>) {
        let sent = h.wait_for(|_| log.lock().unwrap().len() >= n);
        (log.lock().unwrap().clone(), parse(&sent))
    }

    // ------------------------------------------------------------------------
    /// What `job` waits for, as its last event among `sent` says.
    fn waits(sent: &[Value], job: Id) -> String {
        let mut events = sent.iter().filter(|m| m["data"]["id"] == job.to_string());
        shown(&events.next_back().expect("an event")["data"]["waiting"])
    }

    // ------------------------------------------------------------------------
    #[test]
    fn calls_on_this_pc_take_turns_in_the_order_of_their_jobs() {
        let mut h = Harness::new("calls-turns");
        let address = FakeOllama::new(&["m"]).start();
        let ai = local(&address, "m");
        let log = Log::default();
        let [a, b, c] = ["a", "b", "c"].map(|label| job(&mut h, label));
        let b1 = ask(&mut h, &log, b, &ai, "b");
        logged(&mut h, &log, 1);
        h.take();
        let c1 = ask(&mut h, &log, c, &ai, "c");
        let a1 = ask(&mut h, &log, a, &ai, "a");
        let sent = parse(&h.take());
        assert_eq!(waits(&sent, a), "waiting for \u{201c}b: x\u{201d}");
        assert_eq!(waits(&sent, c), "waiting for \u{201c}b: x\u{201d}");

        b1.send(()).unwrap();
        let (said, sent) = logged(&mut h, &log, 3);
        assert_eq!(said[1..], ["b applied", "a asked"]);
        assert_eq!(waits(&sent, a), "", "asked now");
        assert_eq!(waits(&sent, c), "waiting for \u{201c}a: x\u{201d}");
        a1.send(()).unwrap();
        c1.send(()).unwrap();
        assert_eq!(logged(&mut h, &log, 6).0[5], "c applied");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_stopped_call_gives_its_turn_away() {
        let mut h = Harness::new("calls-stopped");
        let address = FakeOllama::new(&["m"]).start();
        let ai = local(&address, "m");
        let log = Log::default();
        let [a, b, c] = ["a", "b", "c"].map(|label| job(&mut h, label));
        let a1 = ask(&mut h, &log, a, &ai, "a");
        logged(&mut h, &log, 1);
        let _b1 = ask(&mut h, &log, b, &ai, "b");
        let c1 = ask(&mut h, &log, c, &ai, "c");
        jobs::stop(&mut h.app, b);
        a1.send(()).unwrap();
        c1.send(()).unwrap();
        let (said, _) = logged(&mut h, &log, 4);
        assert_eq!(said, ["a asked", "a applied", "c asked", "c applied"]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_call_whose_worker_can_t_start_ends_its_job_and_the_next_is_made() {
        let mut h = Harness::new("calls-not-started");
        let address = FakeOllama::new(&["m"]).start();
        let ai = local(&address, "m");
        let log = Log::default();
        let [a, b] = ["a", "b"].map(|label| job(&mut h, label));
        h.app.calls.running = Some(Caller::Job(a));
        let b1 = ask(&mut h, &log, b, &ai, "b");
        h.take();

        h.app.calls.running = None;
        let error = std::io::Error::other("no more threads");
        h.app.not_started(Caller::Job(a), error.into());
        let (said, sent) = logged(&mut h, &log, 1);
        assert_eq!(said, ["b asked"]);
        assert!(h.app.job_label(a).is_none(), "ended");
        let notice = sent.iter().find(|m| m["ev"] == "notice").unwrap();
        let told = shown(&notice["data"]["text"]);
        assert!(told.contains("no more threads"), "{told}");
        b1.send(()).unwrap();
        logged(&mut h, &log, 2);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_paused_job_s_call_waits_until_it_is_resumed() {
        let mut h = Harness::new("calls-paused");
        let address = FakeOllama::new(&["m"]).start();
        let ai = local(&address, "m");
        let log = Log::default();
        let [a, b, c] = ["a", "b", "c"].map(|label| job(&mut h, label));
        let a1 = ask(&mut h, &log, a, &ai, "a");
        let b1 = ask(&mut h, &log, b, &ai, "b");
        let c1 = ask(&mut h, &log, c, &ai, "c");
        logged(&mut h, &log, 1);
        let sent = h.call("pause_job", serde_json::json!({ "id": b }));
        assert_eq!(sent[0]["data"]["state"], "paused", "at once");
        assert_eq!(waits(&sent, b), "");
        a1.send(()).unwrap();
        c1.send(()).unwrap();
        let (said, _) = logged(&mut h, &log, 4);
        assert_eq!(said[2..], ["c asked", "c applied"]);

        h.call("resume_job", serde_json::json!({ "id": b }));
        b1.send(()).unwrap();
        assert_eq!(logged(&mut h, &log, 6).0[4..], ["b asked", "b applied"]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_model_is_unloaded_before_another_and_a_cloud_one_waits_for_nobody() {
        let mut h = Harness::new("calls-unload");
        let requests = Arc::new(Mutex::new(Vec::new()));
        let address = FakeOllama::new(&["m", "n"]).recording(&requests).start();
        let log = Log::default();
        let [a, b] = ["a", "b"].map(|label| job(&mut h, label));
        for (job, model, name) in [(a, "m", "1"), (a, "m", "2"), (b, "n", "3")] {
            let go = ask(&mut h, &log, job, &local(&address, model), name);
            go.send(()).unwrap();
        }
        logged(&mut h, &log, 6);
        let unload = serde_json::json!({ "model": "m", "keep_alive": 0 });
        assert_eq!(*requests.lock().unwrap(), [unload]);

        let held = ask(&mut h, &log, a, &local(&address, "n"), "4");
        let cloud = local(&address, "gpt-oss:120b-cloud");
        let go = ask(&mut h, &log, b, &cloud, "5");
        go.send(()).unwrap();
        let (said, _) = logged(&mut h, &log, 9);
        assert!(said.contains(&"5 applied".to_string()), "{said:?}");
        assert!(!said.contains(&"4 applied".to_string()), "{said:?}");
        held.send(()).unwrap();
        assert_eq!(requests.lock().unwrap().len(), 1, "n stays");
    }
}
