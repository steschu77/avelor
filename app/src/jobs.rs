//! Long operations as jobs (`architecture.md#jobs`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use av_utils::cancel::Cancel;
use av_utils::error::Error;
use av_utils::id::Id;
use serde::Serialize;
use serde_json::{Value, json};

use crate::ai::calls::Caller;
use crate::analysis;
use crate::app::App;
use crate::attachments;
use crate::email;
use crate::journal::{Begun, Done, GoingOn, Head, Journal, Work};
use crate::protocol::Req;
use crate::scans;
use crate::texts::Text;
use crate::{api, chat};

// ----------------------------------------------------------------------------
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JobKind {
    Indexing,
    EmailFetch,
    CalendarSync,
    ScanRead,
    EmailAnalysis,
    AttachmentRead,
    StatementImport,
}

impl JobKind {
    // ------------------------------------------------------------------------
    /// Whether `cancel_job` can stop it: all but the indexing, as a
    /// half-indexed vault helps nobody, and a statements import, which reads
    /// a few small files and is done.
    fn stoppable(self) -> bool {
        !matches!(self, JobKind::Indexing | JobKind::StatementImport)
    }

    // ------------------------------------------------------------------------
    /// Whether it belongs to the open vault, so a vault switch stops it
    /// first: it writes into the vault (email fetch, calendar sync, email
    /// analysis, attachment read, statements import), or reads for one of
    /// its watches with one of its AI accounts (scan read).
    fn vault_bound(self) -> bool {
        matches!(
            self,
            JobKind::EmailFetch
                | JobKind::CalendarSync
                | JobKind::ScanRead
                | JobKind::EmailAnalysis
                | JobKind::AttachmentRead
                | JobKind::StatementImport
        )
    }

    // ------------------------------------------------------------------------
    /// Whether `pause_job` can pause it: those that have a model take their
    /// items one after the other (`AiQueue`).
    fn pausable(self) -> bool {
        matches!(
            self,
            JobKind::ScanRead | JobKind::EmailAnalysis | JobKind::AttachmentRead
        )
    }

    // ------------------------------------------------------------------------
    /// What the log calls it.
    fn name(self) -> &'static str {
        match self {
            JobKind::Indexing => "Indexing",
            JobKind::EmailFetch => "Email fetch",
            JobKind::CalendarSync => "Calendar sync",
            JobKind::ScanRead => "Scan read",
            JobKind::EmailAnalysis => "Analysis",
            JobKind::AttachmentRead => "Attachment read",
            JobKind::StatementImport => "Statement import",
        }
    }
}

// ----------------------------------------------------------------------------
struct Job {
    kind: JobKind,
    label: Text,
    done: usize,
    total: usize,
    /// Every request of the job runs under it (`App::run_job`).
    cancel: Cancel,
    /// Stopped (`cancel_job`, a vault switch), not ended yet.
    stopping: bool,
    /// What it waits for: its next call to a model (`ai::calls`), or a fetch
    /// for Gmail's limit.
    waiting: Option<Text>,
    paused: Option<Pause>,
    /// What it has to do, and what of it is done (`journal.rs`).
    journal: Option<Journal>,
}

// ----------------------------------------------------------------------------
/// A job paused: it starts no item until it is resumed.
struct Pause {
    /// Why, if not the user paused it (`App::hold_job`).
    why: Option<Text>,
    /// The item under way when it was paused has ended.
    resting: bool,
}

// ----------------------------------------------------------------------------
/// The jobs running (`App::jobs`).
#[derive(Default)]
pub struct Jobs {
    running: HashMap<Id, Job>,
    /// The vault to open once the stopped jobs bound to the open vault have
    /// ended (`App::switch_vault_when_stopped`), and whether its catalog
    /// starts over.
    pending_vault: Option<(PathBuf, bool)>,
    /// The journal of the job that hands its work on now, which a journal
    /// made meanwhile names (`App::hand_over`).
    after: Option<Id>,
    /// The window closes: no journal is made any more.
    closing: bool,
}

impl Jobs {
    // ------------------------------------------------------------------------
    pub fn is_paused(&self, id: Id) -> bool {
        self.running
            .get(&id)
            .is_some_and(|job| job.paused.is_some())
    }
}

// ----------------------------------------------------------------------------
/// `job`: a job started, made progress, is paused or stopping, or ended.
#[derive(Serialize)]
struct JobEvent<'a> {
    id: Id,
    label: &'a Text,
    state: &'static str,
    done: usize,
    total: usize,
    /// The summary of an ended job, its parts: what it did, or why it
    /// failed.
    summary: &'a [Text],
    #[serde(skip_serializing_if = "Option::is_none")]
    waiting: Option<&'a Text>,
    /// Why it is paused, if not the user paused it.
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<&'a Text>,
    stoppable: bool,
    pausable: bool,
    /// The ended job told its result in the status bar (`Answer`).
    answered: bool,
}

// ----------------------------------------------------------------------------
/// What a job the user started tells in the status bar once it ended
/// (`App::end_job_answering`, `ui.md#status-bar`): what it did, "Imported
/// into Checking account", before its summary, and what it wrote. An
/// auto-sync's job tells nothing there.
pub struct Answer {
    pub done: Text,
    pub wrote: Wrote,
}

// ----------------------------------------------------------------------------
/// What a job wrote into the vault: whether its answer stays, and what its
/// Show shows.
#[derive(Clone, Debug, PartialEq)]
pub enum Wrote {
    /// Nothing: the answer goes on its own.
    Nothing,
    /// It failed: the answer is an error, which stays.
    Failed,
    /// One entity, which Show shows where it lives.
    One(Id),
    /// Entries of the source keyed so, as the vault panel keys its pills
    /// (the page's `sourceKeyOf`): Show filters to it.
    Of(String),
}

impl Wrote {
    // ------------------------------------------------------------------------
    /// Entries of the email of the Google account `account`.
    pub fn email(account: Id) -> Self {
        Wrote::Of(format!("{account}\nemail"))
    }

    // ------------------------------------------------------------------------
    /// Entries of the Google calendar `calendar` of the account `account`.
    pub fn calendar(account: Id, calendar: &str) -> Self {
        Wrote::Of(format!("{account}\ncalendar\n{calendar}"))
    }

    // ------------------------------------------------------------------------
    /// Entries of the watch `watch`.
    pub fn watch(watch: Id) -> Self {
        Wrote::Of(format!("watch:{watch}"))
    }

    // ------------------------------------------------------------------------
    /// `self` if `any` was written, else nothing.
    pub fn if_any(self, any: bool) -> Self {
        if any { self } else { Wrote::Nothing }
    }
}

// ----------------------------------------------------------------------------
/// The `job` event's data for `job` as it is now.
fn event(id: Id, job: &Job, summary: &[Text], ended: bool, answered: bool) -> serde_json::Value {
    let state = match &job.paused {
        _ if ended => "done",
        _ if job.stopping => "stopping",
        Some(pause) if pause.resting => "paused",
        Some(_) => "pausing",
        None => "running",
    };
    let stoppable = !ended && !job.stopping && job.kind.stoppable();
    let event = JobEvent {
        id,
        label: &job.label,
        state,
        done: job.done,
        total: job.total,
        summary,
        waiting: job.waiting.as_ref().filter(|_| state == "running"),
        why: job.paused.as_ref().and_then(|pause| pause.why.as_ref()),
        stoppable,
        pausable: stoppable && job.kind.pausable(),
        answered,
    };
    serde_json::to_value(event).unwrap_or_default()
}

impl App {
    // ------------------------------------------------------------------------
    /// Start a job of `kind`, shown as `label` with `total` steps.
    pub fn start_job(&mut self, kind: JobKind, label: Text, total: usize) -> Id {
        let id = Id::generate();
        let job = Job {
            kind,
            label,
            done: 0,
            total,
            cancel: Cancel::new(),
            stopping: false,
            waiting: None,
            paused: None,
            journal: None,
        };
        self.post_event("job", event(id, &job, &[], false, false));
        self.jobs.running.insert(id, job);
        id
    }

    // ------------------------------------------------------------------------
    /// Keep a journal of the job `id`, which does `work`, of the kind `of`
    /// (`journal.rs`); it names the job that handed it on, if one does
    /// (`hand_over`). Without one, as when its folder can't be written, the
    /// job runs as it would.
    pub fn journal_job(&mut self, id: Id, of: fn(Value) -> Work, work: &impl Serialize) {
        let Some(root) = self.vault.root() else {
            return;
        };
        if self.jobs.closing || !self.jobs.running.contains_key(&id) {
            return;
        }
        let after = self.jobs.after;
        let head = serde_json::to_value(work).map(|work| Head {
            work: of(work),
            after,
        });
        let created = head
            .map_err(Error::from)
            .and_then(|head| Journal::create(&self.folders.journal, root, id, &head));
        match created {
            Ok(journal) => {
                if let Some(job) = self.jobs.running.get_mut(&id) {
                    job.journal = Some(journal);
                }
            }
            Err(e) => log::warn!("Job {id}: no journal: {e}"),
        }
    }

    // ------------------------------------------------------------------------
    /// The job `id` goes on with what `going_on` says is left; paused, if
    /// the user had paused it.
    pub fn keep_journal(&mut self, id: Id, going_on: GoingOn) {
        let Some(job) = self.jobs.running.get_mut(&id) else {
            return going_on.journal.remove();
        };
        job.journal = Some(going_on.journal);
        if going_on.paused {
            job.paused = Some(Pause {
                why: None,
                resting: true,
            });
            let data = event(id, job, &[], false, false);
            self.post_event("job", data);
        }
    }

    // ------------------------------------------------------------------------
    /// The job `id` has begun an item (`journal.rs`).
    pub fn job_begun(&mut self, id: Id, begun: Begun) {
        if let Some(journal) = self.journal_of(id) {
            journal.begun(&begun);
        }
    }

    // ------------------------------------------------------------------------
    /// The job `id` is done with an item.
    pub fn job_done(&mut self, id: Id, done: Done) {
        if let Some(journal) = self.journal_of(id) {
            journal.done(&done);
        }
    }

    // ------------------------------------------------------------------------
    fn journal_of(&mut self, id: Id) -> Option<&mut Journal> {
        self.jobs.running.get_mut(&id)?.journal.as_mut()
    }

    // ------------------------------------------------------------------------
    /// The job `from`, done, hands its work on through `start`: the journals
    /// made in it name `from`'s, which then goes with the job's end. After a
    /// crash in between, the one named is left out (`journal::left`).
    pub fn hand_over(&mut self, from: Id, start: impl FnOnce(&mut App)) {
        let after = self.journal_of(from).map(|journal| journal.id());
        self.hand_over_from(after, start);
    }

    // ------------------------------------------------------------------------
    /// As `hand_over`, from the journal `after`.
    pub fn hand_over_from(&mut self, after: Option<Id>, start: impl FnOnce(&mut App)) {
        let before = std::mem::replace(&mut self.jobs.after, after);
        start(self);
        self.jobs.after = before;
    }

    // ------------------------------------------------------------------------
    /// The window closes: each journal is closed and kept, and none is made
    /// any more, so that the jobs go on when their vault is open again.
    pub fn close_journals(&mut self) {
        self.jobs.closing = true;
        let ids: Vec<Id> = self.jobs.running.keys().copied().collect();
        for id in ids {
            self.close_journal(id);
        }
    }

    // ------------------------------------------------------------------------
    fn close_journal(&mut self, id: Id) {
        let journal = self
            .jobs
            .running
            .get_mut(&id)
            .and_then(|job| job.journal.take());
        if let Some(journal) = journal {
            journal.close();
        }
    }

    // ------------------------------------------------------------------------
    /// The job `id` has done `done` of `total` steps.
    pub fn update_job(&mut self, id: Id, done: usize, total: usize) {
        let Some(job) = self.jobs.running.get_mut(&id) else {
            return;
        };
        (job.done, job.total) = (done, total);
        let data = event(id, job, &[], false, false);
        self.post_event("job", data);
    }

    // ------------------------------------------------------------------------
    /// What the job `id` waits for (`Job::waiting`); `None`: it goes on.
    pub fn set_job_waiting(&mut self, id: Id, waiting: Option<Text>) {
        let Some(job) = self.jobs.running.get_mut(&id) else {
            return;
        };
        if job.waiting == waiting {
            return;
        }
        job.waiting = waiting;
        let data = event(id, job, &[], false, false);
        self.post_event("job", data);
    }

    // ------------------------------------------------------------------------
    /// Whether the job `id` is paused, which its feature asks before it
    /// starts an item: then none is under way any more, and the page is told
    /// so.
    pub fn job_rests(&mut self, id: Id) -> bool {
        let Some(job) = self.jobs.running.get_mut(&id) else {
            return false;
        };
        let Some(pause) = &mut job.paused else {
            return false;
        };
        if !pause.resting {
            pause.resting = true;
            let data = event(id, job, &[], false, false);
            self.post_event("job", data);
        }
        true
    }

    // ------------------------------------------------------------------------
    /// Pause the job `id`, none of whose items is under way, for `why`: what
    /// keeps every item of it from being done, not one (its account's spend
    /// limit, a server out of reach). Told in the status bar too.
    pub fn hold_job(&mut self, id: Id, why: Text) {
        let Some(job) = self.jobs.running.get_mut(&id) else {
            return;
        };
        log::info!("Job {id}: paused: {why}");
        let notice = Text::new("job.held").arg("job", job.label.clone());
        let notice = notice.arg("why", why.clone());
        job.paused = Some(Pause {
            why: Some(why),
            resting: true,
        });
        let data = event(id, job, &[], false, false);
        self.post_event("job", data);
        self.notice(notice);
    }

    // ------------------------------------------------------------------------
    /// The label of the job `id`, while it runs.
    pub fn job_label(&self, id: Id) -> Option<&Text> {
        self.jobs.running.get(&id).map(|job| &job.label)
    }

    // ------------------------------------------------------------------------
    /// The job `id` ended, with its `summary`'s parts, which the log keeps
    /// too: `end_job_answering` without an answer.
    pub fn end_job(&mut self, id: Id, summary: Vec<Text>) {
        self.end_job_answering(id, summary, None);
    }

    // ------------------------------------------------------------------------
    /// The job `id` ended, with its `summary`'s parts, which the log keeps
    /// too; one the user started tells it in the status bar as `answer`
    /// says. One that wasn't stopped did all its steps. Then a pending vault
    /// switch may go on.
    pub fn end_job_answering(&mut self, id: Id, summary: Vec<Text>, answer: Option<Answer>) {
        let Some(mut job) = self.jobs.running.remove(&id) else {
            return;
        };
        let said = serde_json::to_string(&summary).unwrap_or_default();
        log::info!("{} {id}: {said}", job.kind.name());
        if let Some(journal) = job.journal.take() {
            journal.remove();
        }
        if !job.stopping {
            job.done = job.total;
        }
        let answered = answer.is_some();
        self.post_event("job", event(id, &job, &summary, true, answered));
        if let Some(answer) = answer {
            self.answer(answer, job.label, summary);
        }
        if self.jobs.pending_vault.is_some() {
            // Not from inside the job's own continuation, which may still
            // be using the vault.
            self.ui().send_to_ui(|app| app.open_pending_vault());
        }
    }

    // ------------------------------------------------------------------------
    /// End the job `id` with a summary of its `counts`, which says
    /// whether it was stopped, and with `answer` if the user started it.
    pub fn end_job_with(&mut self, id: Id, mut counts: Vec<Text>, answer: Option<Answer>) {
        if self.job_stopping(id) {
            counts.insert(0, Text::new("job.stopped"));
        }
        self.end_job_answering(id, counts, answer);
    }

    // ------------------------------------------------------------------------
    /// Tell in the status bar (the event `notice`) what the job labelled
    /// `label` did, as `answer` says, its `summary` after it: what it wrote
    /// stays until dismissed, with Show (`stays`, `entity` or `source`);
    /// nothing written goes on its own; a failure is an error, under the
    /// job's own label.
    fn answer(&self, answer: Answer, label: Text, summary: Vec<Text>) {
        let head = if answer.wrote == Wrote::Failed {
            label
        } else {
            answer.done
        };
        log::info!("Notice: {}", head.key);
        let text: Vec<Text> = std::iter::once(head).chain(summary).collect();
        let notice = match answer.wrote {
            Wrote::Nothing => json!({ "level": "info", "text": text }),
            Wrote::Failed => json!({ "level": "error", "text": text }),
            Wrote::One(id) => json!({ "level": "info", "text": text, "stays": true, "entity": id }),
            Wrote::Of(source) => {
                json!({ "level": "info", "text": text, "stays": true, "source": source })
            }
        };
        self.post_event("notice", notice);
    }

    // ------------------------------------------------------------------------
    /// Whether the job `id` was stopped (and hasn't ended yet).
    pub fn job_stopping(&self, id: Id) -> bool {
        self.jobs.running.get(&id).is_some_and(|job| job.stopping)
    }

    // ------------------------------------------------------------------------
    /// Run `work` on a worker under the job `id`'s `Cancel`, then `apply` its
    /// output on the UI thread -- also after the job was stopped, so it can
    /// keep what the work did before (a sync's pushes) and end itself. Each
    /// continuation checks that its job is still running. A thread that
    /// can't start ends the job, "failed: …".
    pub fn run_job<T: Send + 'static>(
        &self,
        id: Id,
        work: impl FnOnce(&Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        if let Err(e) = self.spawn(self.job_cancel(id), true, work, apply) {
            self.ui()
                .send_to_ui(move |app| app.fail_job(id, &e.to_string()));
        }
    }

    // ------------------------------------------------------------------------
    /// End the job `id`, whose worker couldn't start for `error`, and tell
    /// so: stopped, so that its kind drops what it keeps for the job.
    pub(crate) fn fail_job(&mut self, id: Id, error: &str) {
        let Some(label) = self.job_label(id).cloned() else {
            return;
        };
        let failed = Text::new("job.failed").arg("error", error);
        let notice = Text::new("job.notice").arg("job", label);
        self.notice(notice.arg("text", failed.clone()));
        stop(self, id);
        // Of a kind whose stop leaves the end to its worker.
        self.end_job(id, vec![failed]);
    }

    // ------------------------------------------------------------------------
    /// The `Cancel` of the job `id`; a cancelled one if the job has ended,
    /// so late work stops at once.
    pub(crate) fn job_cancel(&self, id: Id) -> Cancel {
        if let Some(job) = self.jobs.running.get(&id) {
            return job.cancel.clone();
        }
        let cancel = Cancel::new();
        cancel.cancel();
        cancel
    }

    // ------------------------------------------------------------------------
    /// Mark the job `id` stopping and cancel its requests: what is blocked in
    /// a request fails at once, and so does every later one.
    fn stop_job(&mut self, id: Id) {
        let Some(job) = self.jobs.running.get_mut(&id) else {
            return;
        };
        if job.stopping {
            return;
        }
        job.stopping = true;
        job.cancel.cancel();
        let data = event(id, job, &[], false, false);
        self.post_event("job", data);
    }

    // ------------------------------------------------------------------------
    /// Open `root` once the work bound to the open vault has stopped: the
    /// assistant's replies being written keep what they have so far (as Stop
    /// does), email fetch, calendar sync, the reading of scans and the email
    /// analyses are stopped, and a sync first records what it already did. A
    /// newer switch replaces this one. `rebuild` empties the vault's catalog
    /// first (`vault.md#catalog`).
    pub fn switch_vault_when_stopped(&mut self, root: PathBuf, rebuild: bool) {
        chat::stop_all(self);
        let bound: Vec<Id> = self
            .jobs
            .running
            .iter()
            .filter(|(_, job)| job.kind.vault_bound())
            .map(|(id, _)| *id)
            .collect();
        for id in bound {
            // A switch leaves the work for when the vault is open again.
            self.close_journal(id);
            stop(self, id);
        }
        self.jobs.pending_vault = Some((root, rebuild));
        self.open_pending_vault();
    }

    // ------------------------------------------------------------------------
    /// Rebuild index: open the vault again with its catalog emptied, as
    /// a switch to it does. With a switch waiting, its vault is the one
    /// rebuilt. False when no vault is open or waiting.
    pub fn rebuild_when_stopped(&mut self) -> bool {
        let waiting = self
            .jobs
            .pending_vault
            .as_ref()
            .map(|(root, _)| root.clone());
        let Some(root) = waiting.or_else(|| self.vault.root().map(Path::to_path_buf)) else {
            return false;
        };
        self.switch_vault_when_stopped(root, true);
        true
    }

    // ------------------------------------------------------------------------
    /// Open the vault of a pending switch, unless a job bound to the open
    /// vault is still running; a reply begun while it waited is stopped
    /// first.
    fn open_pending_vault(&mut self) {
        if self.jobs.running.values().any(|job| job.kind.vault_bound()) {
            return;
        }
        if let Some((root, rebuild)) = self.jobs.pending_vault.take() {
            chat::stop_all(self);
            api::open_vault(self, &root, rebuild);
        }
    }
}

// ----------------------------------------------------------------------------
/// `cancel_job {id}`: stop the job `id`. Answered once the stop is under way;
/// the job then ends through its events.
pub fn cancel_job(app: &mut App, req: Req, id: Id) {
    let Some(job) = app.jobs.running.get(&id) else {
        return req.err(Error::NotFound);
    };
    if !job.kind.stoppable() {
        let what = format!("stopping {}", job.label.key);
        return req.err(Error::Unsupported { what });
    }
    stop(app, id);
    req.ok(());
}

// ----------------------------------------------------------------------------
/// `pause_job {id}`: start no more items of the job `id` until it is resumed;
/// the one under way is finished, and one whose call to the model waits its
/// turn waits on.
pub fn pause_job(app: &mut App, req: Req, id: Id) {
    let waits = app.calls.waits(Caller::Job(id));
    let Some(job) = app.jobs.running.get_mut(&id) else {
        return req.err(Error::NotFound);
    };
    if !job.kind.pausable() {
        let what = format!("pausing {}", job.label.key);
        return req.err(Error::Unsupported { what });
    }
    if job.paused.is_none() && !job.stopping {
        log::info!("Job {id}: paused");
        if let Some(journal) = &mut job.journal {
            journal.paused(true);
        }
        job.waiting = None;
        job.paused = Some(Pause {
            why: None,
            resting: waits,
        });
        let data = event(id, job, &[], false, false);
        app.post_event("job", data);
    }
    req.ok(());
}

// ----------------------------------------------------------------------------
/// `resume_job {id}`: go on with the paused job `id`.
pub fn resume_job(app: &mut App, req: Req, id: Id) {
    let Some(job) = app.jobs.running.get_mut(&id) else {
        return req.err(Error::NotFound);
    };
    if job.paused.take().is_some() && !job.stopping {
        log::info!("Job {id}: resumed");
        if let Some(journal) = &mut job.journal {
            journal.paused(false);
        }
        let kind = job.kind;
        let data = event(id, job, &[], false, false);
        app.post_event("job", data);
        match kind {
            JobKind::ScanRead => scans::resume(app),
            JobKind::EmailAnalysis => analysis::resume(app, id),
            JobKind::AttachmentRead => attachments::resume(app, id),
            JobKind::Indexing
            | JobKind::EmailFetch
            | JobKind::CalendarSync
            | JobKind::StatementImport => {}
        }
        app.next_call();
    }
    req.ok(());
}

// ----------------------------------------------------------------------------
/// Stop the job `id`: its requests are cancelled, and the job ends -- at once
/// (email fetch, scan read, email analysis, attachment read), or once it has
/// kept what it did (calendar sync, whose continuation runs with what the
/// sync returned).
pub fn stop(app: &mut App, id: Id) {
    let Some(kind) = app.jobs.running.get(&id).map(|job| job.kind) else {
        return;
    };
    log::info!("Job {id}: stopping");
    app.stop_job(id);
    match kind {
        JobKind::EmailFetch => email::stop(app),
        JobKind::ScanRead => scans::stop_read(app),
        JobKind::EmailAnalysis => analysis::stop(app, id),
        JobKind::AttachmentRead => attachments::stop(app, id),
        JobKind::CalendarSync | JobKind::Indexing | JobKind::StatementImport => {}
    }
}

// ----------------------------------------------------------------------------
/// A job's counts as the parts of its summary, "3 new · 1 conflict · 2
/// failed": each count that isn't zero, its text given it as `n`; `none` if
/// all are zero.
pub(crate) fn count_summary(counts: Vec<(usize, Text)>, none: Text) -> Vec<Text> {
    let parts: Vec<Text> = counts
        .into_iter()
        .filter(|(n, _)| *n > 0)
        .map(|(n, text)| text.arg("n", n))
        .collect();
    if parts.is_empty() { vec![none] } else { parts }
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{Harness, shown};
    use serde_json::{Value, json};
    use std::path::Path;

    // ------------------------------------------------------------------------
    /// The data of every `ev` event among `sent`.
    fn events(sent: &[String], ev: &str) -> Vec<Value> {
        sent.iter()
            .filter_map(|text| serde_json::from_str::<Value>(text).ok())
            .filter(|message| message["ev"] == ev)
            .map(|message| message["data"].clone())
            .collect()
    }

    // ------------------------------------------------------------------------
    /// A job event as (state, done, total, stoppable).
    fn state(job: &Value) -> (&str, u64, u64, bool) {
        (
            job["state"].as_str().unwrap(),
            job["done"].as_u64().unwrap(),
            job["total"].as_u64().unwrap(),
            job["stoppable"].as_bool().unwrap(),
        )
    }

    // ------------------------------------------------------------------------
    /// The reply to the typed request `id` among `sent`.
    fn reply(sent: &[String], id: u64) -> Value {
        let replies = sent
            .iter()
            .filter_map(|text| serde_json::from_str::<Value>(text).ok());
        replies
            .into_iter()
            .find(|r| r["re"] == id)
            .expect("a reply")
    }

    // ------------------------------------------------------------------------
    fn note_file(i: usize) -> (String, String) {
        let text = format!(
            "---\nid: {}\ntitle: Note {i}\ndocument: {{}}\n---\nBody\n",
            Id::generate()
        );
        (format!("n{i}.md"), text)
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_job_reports_its_start_progress_stop_and_end() {
        let mut h = Harness::new("job-events");
        let id = h
            .app
            .start_job(JobKind::EmailFetch, Text::new("email.fetching"), 4);
        h.app.update_job(id, 1, 4);
        stop(&mut h.app, id);
        assert!(h.app.job_stopping(id));
        h.app.end_job(id, vec![Text::new("job.stopped")]);
        let jobs = events(&h.take(), "job");
        let states: Vec<_> = jobs.iter().map(state).collect();
        assert_eq!(
            states,
            [
                ("running", 0, 4, true),
                ("running", 1, 4, true),
                ("stopping", 1, 4, false),
                ("done", 1, 4, false),
            ]
        );
        assert_eq!(jobs[0]["label"]["key"], "email.fetching");
        assert_eq!(jobs[0]["id"], id.to_string());
        assert_eq!(shown(&jobs[3]["summary"]), "stopped");
        assert!(!h.app.job_stopping(id), "ended");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_job_that_ends_without_a_stop_did_all_its_steps() {
        let mut h = Harness::new("job-complete");
        let id = h
            .app
            .start_job(JobKind::CalendarSync, Text::new("email.fetching"), 1);
        h.app.end_job(id, vec![Text::new("count.new").arg("n", 3)]);
        let sent = h.take();
        let jobs = events(&sent, "job");
        assert_eq!(state(&jobs[1]), ("done", 1, 1, false));
        assert_eq!(jobs[1]["answered"], false);
        assert!(
            events(&sent, "notice").is_empty(),
            "an auto-sync's says nothing"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_job_the_user_started_tells_what_it_wrote_until_dismissed() {
        let mut h = Harness::new("job-answer");
        let watch = Id::generate();
        let id = h
            .app
            .start_job(JobKind::StatementImport, Text::new("bank.importing"), 1);
        let answer = Answer {
            done: Text::new("bank.imported").arg("account", "Checking"),
            wrote: Wrote::watch(watch),
        };
        let summary = vec![Text::new("bank.count.statements").arg("n", 1)];
        h.app.end_job_answering(id, summary, Some(answer));
        let sent = h.take();
        assert_eq!(events(&sent, "job")[1]["answered"], true);
        let notice = &events(&sent, "notice")[0];
        assert_eq!(notice["stays"], true);
        assert_eq!(notice["source"], format!("watch:{watch}"));
        assert_eq!(
            shown(&notice["text"]),
            "Imported into Checking · 1 statement"
        );

        let id = h
            .app
            .start_job(JobKind::StatementImport, Text::new("bank.importing"), 1);
        let answer = Answer {
            done: Text::new("bank.imported"),
            wrote: Wrote::Nothing,
        };
        h.app
            .end_job_answering(id, vec![Text::new("bank.no_new_statements")], Some(answer));
        let notice = &events(&h.take(), "notice")[0];
        assert_eq!(notice["level"], "info");
        assert!(
            notice.get("stays").is_none(),
            "nothing written goes on its own"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn cancel_job_refuses_unknown_jobs_and_the_indexing() {
        let mut h = Harness::new("cancel-job");
        let unknown = json!({ "id": 1, "cmd": "cancel_job", "args": { "id": Id::generate() } });
        let sent = h.send(&unknown.to_string());
        assert_eq!(reply(&sent, 1)["err"]["code"], "not_found");

        let indexing = h
            .app
            .start_job(JobKind::Indexing, Text::new("email.fetching"), 9);
        let request = json!({ "id": 2, "cmd": "cancel_job", "args": { "id": indexing } });
        let sent = h.send(&request.to_string());
        assert_eq!(reply(&sent, 2)["err"]["code"], "unsupported");
        assert!(!h.app.job_stopping(indexing));

        let read = h
            .app
            .start_job(JobKind::ScanRead, Text::new("email.fetching"), 2);
        let request = json!({ "id": 3, "cmd": "cancel_job", "args": { "id": read } });
        let sent = h.send(&request.to_string());
        assert_eq!(reply(&sent, 3), json!({ "re": 3, "ok": null }));
        let last = events(&sent, "job").pop().unwrap();
        assert_eq!(last["state"], "stopping");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn only_a_job_that_asks_a_model_can_be_paused() {
        let mut h = Harness::new("pause-job");
        let pause = |h: &mut Harness, id| {
            let request = json!({ "id": 1, "cmd": "pause_job", "args": { "id": id } });
            reply(&h.send(&request.to_string()), 1)
        };
        assert_eq!(pause(&mut h, Id::generate())["err"]["code"], "not_found");
        for kind in [JobKind::EmailFetch, JobKind::CalendarSync] {
            let id = h.app.start_job(kind, Text::new("email.fetching"), 1);
            assert_eq!(pause(&mut h, id)["err"]["code"], "unsupported");
            assert!(!h.app.jobs.is_paused(id));
        }
        let read = JobKind::AttachmentRead;
        let id = h.app.start_job(read, Text::new("email.fetching"), 1);
        assert_eq!(pause(&mut h, id)["ok"], json!(null));
        assert!(h.app.job_rests(id) && !h.app.job_stopping(id));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_stopped_jobs_work_is_cancelled_and_still_applied() {
        let mut h = Harness::new("run-job");
        let id = h
            .app
            .start_job(JobKind::CalendarSync, Text::new("email.fetching"), 1);
        h.app.stop_job(id);
        h.app.run_job(
            id,
            |cancel| cancel.is_cancelled(),
            |app, cancelled| app.post_text(&format!("applied, cancelled: {cancelled}")),
        );
        let sent = h.wait_for(|sent| sent.iter().any(|t| t.starts_with("applied")));
        assert!(
            sent.contains(&"applied, cancelled: true".to_string()),
            "{sent:?}"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_vault_switch_waits_for_the_jobs_bound_to_the_vault() {
        let mut h = Harness::with_vault("switch-wait", &[note_file(0)]);
        let other = h.vault().parent().unwrap().join("other");
        let (name, text) = note_file(1);
        fs_write(&other.join(name), &text);

        let sync = h
            .app
            .start_job(JobKind::CalendarSync, Text::new("email.fetching"), 1);
        h.take();
        api::switch_to(&mut h.app, other.clone());
        h.run_queue();
        let sent = h.take();
        assert_eq!(
            events(&sent, "job")[0]["state"],
            "stopping",
            "the sync was stopped"
        );
        assert!(events(&sent, "vault").is_empty(), "{sent:?}");
        assert_eq!(h.app.vault.root(), Some(h.vault().as_path()));

        h.app.end_job(sync, vec![Text::new("job.stopped")]);
        h.wait_indexed();
        let sent = h.take();
        assert!(!events(&sent, "vault").is_empty(), "{sent:?}");
        assert_eq!(h.app.vault.root(), Some(other.as_path()));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_rebuild_while_a_switch_waits_rebuilds_the_vault_switched_to() {
        let mut h = Harness::with_vault("switch-rebuild", &[note_file(0)]);
        let other = h.vault().parent().unwrap().join("other");
        let (name, text) = note_file(1);
        fs_write(&other.join(name), &text);

        let sync = h
            .app
            .start_job(JobKind::CalendarSync, Text::new("email.fetching"), 1);
        api::switch_to(&mut h.app, other.clone());
        assert!(h.app.rebuild_when_stopped());
        h.run_queue();
        assert_eq!(h.app.vault.root(), Some(h.vault().as_path()), "still waits");

        h.app.end_job(sync, vec![Text::new("job.stopped")]);
        h.wait_indexed();
        assert_eq!(h.app.vault.root(), Some(other.as_path()));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_vault_switch_stops_the_reading_of_scans_too() {
        let mut h = Harness::with_vault("switch-read", &[note_file(0)]);
        let other = h.vault().parent().unwrap().join("other");
        let (name, text) = note_file(1);
        fs_write(&other.join(name), &text);

        // Its watch and its AI account belong to the vault.
        let read = h
            .app
            .start_job(JobKind::ScanRead, Text::new("email.fetching"), 2);
        h.take();
        api::switch_to(&mut h.app, other.clone());
        h.run_queue();
        assert_eq!(events(&h.take(), "job")[0]["state"], "stopping");
        assert_eq!(h.app.vault.root(), Some(h.vault().as_path()));

        h.app.end_job(read, vec![Text::new("job.stopped")]);
        h.wait_indexed();
        assert_eq!(h.app.vault.root(), Some(other.as_path()));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn indexing_is_a_job_that_cannot_be_stopped() {
        let mut h = Harness::new("indexing");
        let root = h.vault();
        for i in 0..2 {
            let (name, text) = note_file(i);
            fs_write(&root.join(name), &text);
        }
        api::switch_to(&mut h.app, root.clone());
        h.wait_indexed();
        let jobs = events(&h.take(), "job");
        let states: Vec<_> = jobs.iter().map(state).collect();
        assert_eq!(
            states,
            [
                ("running", 0, 2, false),
                ("running", 1, 2, false),
                ("running", 2, 2, false),
                ("done", 2, 2, false),
            ]
        );
        assert!(shown(&jobs[0]["label"]).starts_with("Indexing"));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_notice_reaches_the_page_as_an_event() {
        let h = Harness::new("notice");
        h.app
            .notice(Text::new("email.fetch_failed").arg("id", "17"));
        let sent: Vec<Value> = h
            .take()
            .iter()
            .map(|t| serde_json::from_str(t).unwrap())
            .collect();
        assert_eq!(
            sent,
            [
                json!({ "ev": "notice", "data": { "level": "error", "text": { "key": "email.fetch_failed", "args": { "id": "17" } } } })
            ]
        );
    }

    // ------------------------------------------------------------------------
    fn fs_write(path: &Path, text: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
}
