//! A fetch: its plan, the downloads in flight and its end, with its notice.

use std::collections::{HashSet, VecDeque};
use std::sync::Arc;
use std::time::Duration;

use av_google::client::Client;
use av_google::gmail;
use av_utils::cancel::Cancel;
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::envelope::DocumentType;
use serde::{Deserialize, Serialize};
use serde_json::json;

use super::Origin;
use super::apply::{Saved, Stored, apply_email};
use super::auto_sync::answer_saved;
use super::entities::Downloaded;
use crate::analysis::{self, Batch};
use crate::app::App;
use crate::attachments;
use crate::feature_settings::{Analysis, AttachmentSettings, FetchFilter, READ_STEP};
use crate::google;
use crate::jobs::JobKind;
use crate::jobs::count_summary;
use crate::jobs::{Answer, Wrote};
use crate::journal::{Begun, Done, GoingOn, Work};
use crate::protocol::Req;
use crate::texts::Text;
use av_vault::schema::remote::GMAIL_ID;

/// Message downloads in flight per fetch.
const FETCH_PARALLEL: usize = 4;

/// How long a fetch waits when Gmail refuses a download for its limit per
/// minute: 6,000 units for a user, of which a whole email takes 60
/// (<https://developers.google.com/workspace/gmail/api/reference/quota>).
/// After less than the minute, only a few more come.
const LIMIT_WAIT: Duration = Duration::from_secs(60);

/// The waits in a row without an email after which a fetch gives up.
pub(super) const LIMIT_WAITS: usize = 5;

// ----------------------------------------------------------------------------
/// An email fetch, one at a time.
pub static FETCH: JobKind = JobKind {
    name: "Email fetch",
    vault_bound: true,
    stop: Some(|app, _| stop(app)),
    resume: None,
};

// ----------------------------------------------------------------------------
/// An email fetch in progress: the ids still to download, and what the
/// finished ones came to. Stepped by `pump` / `on_downloaded`.
pub(super) struct EmailFetch {
    pub(super) job_id: Id,
    pub(super) account: Id,
    pub(super) client: Arc<Client>,
    pub(super) queue: VecDeque<String>,
    /// Ids whose body may replace the one already in the vault (the user
    /// confirmed it); any other email found in the vault is skipped.
    pub(super) replace: HashSet<String>,
    pub(super) in_flight: usize,
    /// It waits for Gmail's limit (`on_limit`): no download starts.
    pub(super) waiting: bool,
    /// Its waits for the limit since the last email.
    pub(super) waits: usize,
    total: usize,
    done: usize,
    pub(super) counts: FetchCounts,
    pub(super) origin: Origin,
    /// When the fetch (an auto-sync: its search) started: what it fetched
    /// covers the email up to then.
    pub(super) started: DateTime,
    /// The analysis of the emails it creates, as the fetch's filter has it.
    pub(super) analysis: Option<Analysis>,
    /// The attachments it saves, as the fetch's filter has them; none: off.
    pub(super) attachments: Option<AttachmentSettings>,
}

// ----------------------------------------------------------------------------
/// A fetch to start: what `start_fetch` makes a `EmailFetch` and a job of.
pub(super) struct FetchPlan {
    pub(super) account: Id,
    pub(super) client: Arc<Client>,
    pub(super) queue: VecDeque<String>,
    pub(super) skipped: usize,
    pub(super) replace: HashSet<String>,
    pub(super) origin: Origin,
    pub(super) started: DateTime,
    pub(super) analysis: Option<Analysis>,
    pub(super) attachments: Option<AttachmentSettings>,
}

// ----------------------------------------------------------------------------
/// A fetch as its journal keeps it (`journal.rs`): the account, the Gmail ids
/// to download and how many it skipped, and what its plan says.
#[derive(Serialize, Deserialize)]
pub struct FetchWork {
    account: Id,
    ids: Vec<String>,
    #[serde(default)]
    skipped: usize,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    replace: Vec<String>,
    origin: Origin,
    started: DateTime,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    analysis: Option<Analysis>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    attachments: Option<AttachmentSettings>,
}

// ----------------------------------------------------------------------------
/// What a fetch did, for the job's summary.
#[derive(Default)]
pub(super) struct FetchCounts {
    /// The emails written, new.
    pub(super) created: Vec<Id>,
    /// The emails whose body was replaced.
    pub(super) replaced: Vec<Id>,
    pub(super) skipped: usize,
    pub(super) failed: usize,
    pub(super) attachments: Saved,
}

impl FetchCounts {
    // ------------------------------------------------------------------------
    /// "22 new · 3 replaced · 1 failed · 5 attachments": the counts that
    /// aren't zero.
    fn summary(&self) -> Vec<Text> {
        let counts = vec![
            (self.created.len(), Text::new("count.new")),
            (self.replaced.len(), Text::new("count.replaced")),
            (self.skipped, Text::new("count.skipped")),
            (self.failed, Text::new("count.failed")),
            (
                self.attachments.created.len(),
                Text::new("email.count.attachments"),
            ),
            (
                self.attachments.failed,
                Text::new("email.count.attachments_failed"),
            ),
        ];
        count_summary(counts, Text::new("job.nothing_to_fetch"))
    }
}

// ----------------------------------------------------------------------------
/// `email_fetch`'s args.
#[derive(Deserialize)]
pub(crate) struct FetchRequest {
    pub(super) account: Id,
    pub(super) ids: Vec<String>,
    #[serde(default)]
    pub(super) replace: Vec<String>,
    /// Remembered in the account for the next time the page opens.
    #[serde(default)]
    pub(super) filter: FetchFilter,
    #[serde(default)]
    auto_update: bool,
}

// ----------------------------------------------------------------------------
/// `set_fetch_email`'s args: the settings that change.
#[derive(Deserialize)]
pub(crate) struct FetchChange {
    account: Id,
    #[serde(default)]
    analysis: Option<Analysis>,
    #[serde(default)]
    attachments: Option<AttachmentSettings>,
}

// ----------------------------------------------------------------------------
/// `set_fetch_email {account, analysis?, attachments?}`: change what Fetch
/// email does with the account's new emails; the picks are checked when it
/// fetches. Answered after the `account` event.
pub fn set_fetch_email(app: &mut App, req: Req, change: FetchChange) {
    let updated = app.google.update(change.account, |account| {
        let email = account.fetch_email_mut();
        if let Some(analysis) = change.analysis {
            email.analysis = Some(analysis);
        }
        if let Some(attachments) = change.attachments {
            email.attachments = Some(attachments);
        }
        true
    });
    answer_saved(app, req, change.account, updated);
}

// ----------------------------------------------------------------------------
/// `email_fetch {account, ids, replace?, filter?, auto_update?}`: fetch the
/// emails into the vault as a job, answering
/// `{job}` once it started. The job's events follow, an `entity` event per
/// email and attachment written (with `content` for a replaced body), a
/// `notice` per email that failed, and finally the account (`account`: its
/// last fetch and sync). The filter and mode are remembered in the account
/// first. With its analysis on, or its attachments read
/// (`set_fetch_email`), their picks are checked first (`AiAccounts::choose`):
/// refused, nothing is fetched; else the attachments are read and the new
/// emails analysed after the fetch. Refused while the vault is indexed.
pub fn email_fetch(app: &mut App, req: Req, request: FetchRequest) {
    let Some(req) = app.once_indexed(req) else {
        return;
    };
    if app.email.fetch.is_some() {
        let what = "a second email fetch".to_string();
        return req.fail(
            Error::Unsupported { what },
            Text::new("email.fetch_running"),
        );
    }
    let account = request.account;
    let client = match app.google.connected(account) {
        Ok(client) => client,
        Err(e) => return google::refuse_account(req, e),
    };
    let settings = app.google.get(account).ok().and_then(|a| a.fetch_email());
    let analysis = settings.and_then(|s| s.analysis.clone());
    let analysis = analysis.filter(Analysis::is_on);
    let attachments = settings.and_then(|s| s.attachments.clone());
    let attachments = attachments.filter(|a| a.enabled);
    if let Some(analysis) = &analysis
        && let Err(refusal) = analysis.check(&app.ai, analysis::email_analysis())
    {
        return req.fail(refusal.error, refusal.text);
    }
    if let Some(reading) = attachments.as_ref().filter(|a| a.read) {
        let picked = reading.model(READ_STEP);
        if let Err(refusal) = app
            .ai
            .choose(picked, attachments::reading(), DateTime::now())
        {
            return req.fail(refusal.error, refusal.text);
        }
    }
    let remembered = Remembered {
        filter: request.filter,
        auto_update: request.auto_update,
    };
    remember_settings(app, account, remembered);

    let replace: HashSet<String> = request.replace.into_iter().collect();
    let known = app
        .vault
        .index()
        .remote_values(DocumentType::Email, Some(&account), GMAIL_ID);
    let (queue, skipped) = plan_fetch(request.ids, &replace, &known);
    let empty = queue.is_empty();
    let email = find_account_email(app, account);
    let plan = FetchPlan {
        account,
        client,
        queue,
        skipped,
        replace,
        origin: Origin::Manual,
        started: DateTime::now(),
        analysis,
        attachments,
    };
    let label = Text::new("email.fetching").arg("email", email.as_str());
    let job_id = start_fetch(app, label, plan);
    req.ok(json!({ "job": job_id }));
    if empty {
        // After the answer, so the page knows the job when it ends.
        app.ui().send_to_ui(finish);
    } else {
        pump(app);
    }
}

// ----------------------------------------------------------------------------
/// Start the fetch of `plan` as a job shown as `label`, with a journal
/// (`journal.rs`); its id. The caller starts the downloads (`pump`), or
/// finishes an empty fetch.
pub(super) fn start_fetch(app: &mut App, label: Text, plan: FetchPlan) -> Id {
    let work = FetchWork {
        account: plan.account,
        ids: plan.queue.iter().cloned().collect(),
        skipped: plan.skipped,
        replace: plan.replace.iter().cloned().collect(),
        origin: plan.origin,
        started: plan.started,
        analysis: plan.analysis.clone(),
        attachments: plan.attachments.clone(),
    };
    let job = start_job(app, label, plan, FetchCounts::default());
    app.journal_job(job, Work::Fetch, &work);
    job
}

// ----------------------------------------------------------------------------
/// Go on with the fetch `work`, of which `going_on` says what is left
/// (`indexing::go_on`), with what it wrote before. An account no longer
/// connected fetches nothing more, which counts as failed: the emails it
/// wrote are handed on, and the next sync covers the rest.
pub fn go_on(app: &mut App, work: FetchWork, going_on: GoingOn) {
    let FetchWork {
        account,
        ids,
        skipped,
        replace,
        origin,
        started,
        analysis,
        attachments,
    } = work;
    let replace: HashSet<String> = replace.into_iter().collect();
    let mut counts = FetchCounts {
        skipped,
        failed: going_on.out.len(),
        ..FetchCounts::default()
    };
    for done in &going_on.done {
        match done.email {
            _ if done.failed => counts.failed += 1,
            Some(id) if replace.contains(&done.item) => counts.replaced.push(id),
            Some(id) => counts.created.push(id),
            None => counts.skipped += 1,
        }
        counts.attachments.created.extend(&done.read);
    }
    let queue: VecDeque<String> = ids.into_iter().filter(|id| !going_on.handled(id)).collect();
    let email = find_account_email(app, account);
    let client = match app.google.connected(account) {
        Ok(client) => client,
        Err(e) => {
            log::warn!("Email fetch {}: can't go on: {e}", going_on.journal.id());
            let why = match e {
                Error::Unsupported { .. } => Text::new("google.no_client"),
                _ => Text::new("google.not_connected"),
            };
            let label = Text::new("email.fetching").arg("email", email.as_str());
            app.notice(Text::new("job.notice").arg("job", label).arg("text", why));
            counts.failed += queue.len();
            let after = Some(going_on.journal.id());
            app.hand_over_from(after, |app| {
                hand_on(app, &email, counts, analysis, attachments);
            });
            return going_on.journal.remove();
        }
    };
    let plan = FetchPlan {
        account,
        client,
        skipped: 0,
        queue,
        replace,
        origin,
        started,
        analysis,
        attachments,
    };
    let label = Text::new("email.fetching").arg("email", email.as_str());
    let empty = plan.queue.is_empty();
    let job = start_job(app, label, plan, counts);
    app.keep_journal(job, going_on);
    if empty {
        finish(app);
    } else {
        pump(app);
    }
}

// ----------------------------------------------------------------------------
/// The job of `start_fetch` and `go_on`, with what was `done` before.
fn start_job(app: &mut App, label: Text, plan: FetchPlan, done: FetchCounts) -> Id {
    let before = done.created.len() + done.replaced.len() + done.skipped + done.failed;
    let (skipped, account) = (plan.skipped, plan.account);
    let total = plan.queue.len() + skipped + before;
    let job_id = app.start_job(&FETCH, label, total);
    log::info!(
        "Email fetch {job_id} ({:?}): {total} emails from {account}, {skipped} in the vault already",
        plan.origin
    );
    app.email.fetch = Some(EmailFetch {
        job_id,
        account,
        client: plan.client,
        queue: plan.queue,
        replace: plan.replace,
        in_flight: 0,
        waiting: false,
        waits: 0,
        total,
        done: skipped + before,
        counts: FetchCounts {
            skipped: done.skipped + skipped,
            ..done
        },
        origin: plan.origin,
        started: plan.started,
        analysis: plan.analysis,
        attachments: plan.attachments,
    });
    if skipped + before > 0 {
        app.update_job(job_id, skipped + before, total);
    }
    job_id
}

// ----------------------------------------------------------------------------
/// The plan of a fetch: the ids to download, in order, and how many need
/// no download -- in the vault already by this account's Gmail id
/// (`known`), and not to be replaced, they are skipped.
pub(super) fn plan_fetch(
    ids: Vec<String>,
    replace: &HashSet<String>,
    known: &HashSet<String>,
) -> (VecDeque<String>, usize) {
    let mut queue = VecDeque::new();
    let mut skipped = 0;
    for id in ids {
        if known.contains(&id) && !replace.contains(&id) {
            skipped += 1;
        } else {
            queue.push_back(id);
        }
    }
    (queue, skipped)
}

// ----------------------------------------------------------------------------
pub(super) fn find_account_email(app: &App, account: Id) -> String {
    app.google
        .get(account)
        .ok()
        .and_then(|a| a.email())
        .unwrap_or("Google account")
        .to_string()
}

// ----------------------------------------------------------------------------
/// What Fetch email remembers in the account.
struct Remembered {
    pub(super) filter: FetchFilter,
    auto_update: bool,
}

// ----------------------------------------------------------------------------
/// Store the page's filter and mode in the account file (best effort: a failed save only costs the pre-filled form next
/// time).
fn remember_settings(app: &mut App, account: Id, remembered: Remembered) {
    let remembered = app.google.update(account, |account| {
        let email = account.fetch_email_mut();
        email.filter = remembered.filter;
        email.auto_update = remembered.auto_update;
        true
    });
    if let Err(e) = remembered {
        log::warn!("Remembering the email filter of {account} failed: {e}");
    }
}

// ----------------------------------------------------------------------------
/// Start downloads until `FETCH_PARALLEL` are in flight; none while the fetch
/// waits for Gmail's limit.
pub(super) fn pump(app: &mut App) {
    let Some(fetch) = app.email.fetch.as_mut().filter(|f| !f.waiting) else {
        return;
    };
    let mut starting = Vec::new();
    while fetch.in_flight < FETCH_PARALLEL {
        let Some(id) = fetch.queue.pop_front() else {
            break;
        };
        fetch.in_flight += 1;
        starting.push(id);
    }
    let (job, client) = (fetch.job_id, Arc::clone(&fetch.client));
    let attachments = fetch.attachments.clone();
    for id in starting {
        app.job_begun(job, Begun::of(&id));
        let client = Arc::clone(&client);
        let gmail_id = id.clone();
        let attachments = attachments.clone();
        app.run_job(
            job,
            move |cancel| download(&client, cancel, &gmail_id, attachments.as_ref()),
            move |app, result| on_downloaded(app, job, id, result),
        );
    }
}

// ----------------------------------------------------------------------------
/// The run step: download the email `id` and parse it, dated when Gmail got
/// it (now, if Gmail doesn't say), with the attachments `keep` wants.
fn download(
    client: &Client,
    cancel: &Cancel,
    id: &str,
    keep: Option<&AttachmentSettings>,
) -> Result<Downloaded> {
    let raw = gmail::get_raw_message(client, cancel, id)?;
    let date = match raw.epoch_ms {
        0 => DateTime::now(),
        ms => DateTime::from_unix_millis(ms),
    };
    Ok(Downloaded::parse(&raw.bytes, date, keep))
}

// ----------------------------------------------------------------------------
/// One download finished: apply it, count it, report progress, and start
/// the next -- or finish the job. One refused for Gmail's limit is tried
/// again (`on_limit`). A failure is shown unless it is `is_quiet`. Ignored if
/// the job is gone (stopped).
pub(super) fn on_downloaded(app: &mut App, job: Id, gmail_id: String, result: Result<Downloaded>) {
    let Some(fetch) = app.email.fetch.as_mut().filter(|f| f.job_id == job) else {
        return;
    };
    fetch.in_flight -= 1;
    match &result {
        Ok(_) => fetch.waits = 0,
        Err(e) if gmail::is_over_limit(e) => return on_limit(app, job, gmail_id),
        Err(_) => {}
    }
    fetch.done += 1;
    let (account, replace) = (fetch.account, fetch.replace.contains(&gmail_id));
    let quiet = is_quiet(app);

    let stored = result.and_then(|email| apply_email(app, account, &gmail_id, email, replace));
    if let Err(e) = &stored {
        log::warn!("Could not fetch email {gmail_id}: {e}");
        if !quiet {
            app.notice(Text::new("email.fetch_failed").arg("id", gmail_id.as_str()));
        }
    }

    let mut done = Done::of(&gmail_id);
    match &stored {
        Ok((Stored::Created(id) | Stored::Replaced(id), saved)) => {
            done.email = Some(*id);
            done.read = saved.created.iter().chain(&saved.unread).copied().collect();
        }
        Ok((Stored::Skipped, _)) => {}
        Err(_) => done.failed = true,
    }
    app.job_done(job, done);

    let Some(fetch) = app.email.fetch.as_mut() else {
        return;
    };
    let counts = &mut fetch.counts;
    match stored {
        Ok((stored, attachments)) => {
            match stored {
                Stored::Created(id) => counts.created.push(id),
                Stored::Replaced(id) => counts.replaced.push(id),
                Stored::Skipped => counts.skipped += 1,
            }
            counts.attachments.created.extend(attachments.created);
            counts.attachments.unread.extend(attachments.unread);
            counts.attachments.failed += attachments.failed;
        }
        Err(_) => counts.failed += 1,
    }
    let (done, total) = (fetch.done, fetch.total);
    let finished = fetch.queue.is_empty() && fetch.in_flight == 0;
    app.update_job(job, done, total);
    if finished {
        finish(app);
    } else {
        pump(app);
    }
}

// ----------------------------------------------------------------------------
/// Whether the fetch's failures aren't shown: an auto-sync's whose account is
/// failing already (`AutoSyncs::is_failing`).
fn is_quiet(app: &App) -> bool {
    let fetch = app.email.fetch.as_ref();
    fetch.is_some_and(|f| f.origin == Origin::AutoSync && app.email.auto.is_failing(&f.account))
}

// ----------------------------------------------------------------------------
/// Gmail refused the download of `gmail_id` for its limit: the email goes back
/// into the queue, and the fetch waits. After `LIMIT_WAITS` in vain, what is
/// left counts as failed, once the downloads in flight have failed too.
fn on_limit(app: &mut App, job: Id, gmail_id: String) {
    let Some(fetch) = &mut app.email.fetch else {
        return;
    };
    fetch.queue.push_front(gmail_id);
    if fetch.waiting {
        return;
    }
    if fetch.waits < LIMIT_WAITS {
        fetch.waiting = true;
        fetch.waits += 1;
        let (wait, left) = (fetch.waits, fetch.queue.len());
        log::info!("Email fetch {job}: over Gmail's limit, {left} left, wait {wait}");
        app.set_job_waiting(job, Some(Text::new("email.limit_wait")));
        return app.run_job(
            job,
            |cancel| cancel.wait(LIMIT_WAIT),
            move |app, _| on_limit_waited(app, job),
        );
    }
    if fetch.in_flight > 0 {
        return;
    }
    let left = std::mem::take(&mut fetch.queue).len();
    fetch.counts.failed += left;
    fetch.done += left;
    let (done, total) = (fetch.done, fetch.total);
    log::warn!("Email fetch {job}: over Gmail's limit still, {left} emails not fetched");
    if !is_quiet(app) {
        app.notice(Text::new("email.limit_reached").arg("n", left));
    }
    app.update_job(job, done, total);
    finish(app);
}

// ----------------------------------------------------------------------------
/// The wait for Gmail's limit is over: the downloads go on. Ignored if the
/// job is gone (stopped).
pub(super) fn on_limit_waited(app: &mut App, job: Id) {
    let Some(fetch) = app.email.fetch.as_mut().filter(|f| f.job_id == job) else {
        return;
    };
    fetch.waiting = false;
    app.set_job_waiting(job, None);
    pump(app);
}

// ----------------------------------------------------------------------------
/// Stop the fetch (`jobs::stop` has cancelled its downloads): nothing more
/// is written, and the job ends now. Downloads that finish anyway find no
/// fetch.
fn stop(app: &mut App) {
    if let Some(fetch) = &mut app.email.fetch {
        fetch.queue.clear();
        finish(app);
    }
}

// ----------------------------------------------------------------------------
/// The fetch is done or stopped: finish the account's sync -- remembering
/// when it started (the page's "Since last time", or where the next
/// auto-sync starts) only if it fetched all and nothing failed, so the next
/// one still covers what it didn't write -- and end the job with its
/// summary, which a fetch the user started tells in the status bar
/// (`wrote`), and an auto-sync's new email its notice. An auto-sync with
/// a failed email is failing, one that fetched all has worked. Unless it was
/// stopped, what it wrote is handed on first (`hand_on`).
pub(super) fn finish(app: &mut App) {
    let Some(fetch) = app.email.fetch.take() else {
        return;
    };
    let stopped = app.job_stopping(fetch.job_id);
    let complete = fetch.counts.failed == 0 && !stopped;
    let (started, origin) = (fetch.started, fetch.origin);
    if origin == Origin::AutoSync {
        if fetch.counts.failed > 0 {
            app.email.auto.failed(fetch.account);
        } else if complete {
            app.email.auto.worked(&fetch.account);
        }
    }
    google::finish_sync(app, fetch.account, |account| {
        if !complete || account.fetch_email().is_none() {
            return;
        }
        let email = account.fetch_email_mut();
        match (origin, &mut email.auto_sync) {
            (Origin::Manual, _) => email.last_fetch = Some(started),
            (Origin::AutoSync, Some(sync)) => sync.since = started,
            (Origin::AutoSync, None) => {}
        }
    });

    let counts = &fetch.counts;
    let email = find_account_email(app, fetch.account);
    let manual = origin == Origin::Manual;
    let answer = manual.then(|| Answer {
        done: Text::new("email.fetched").arg("email", email.as_str()),
        wrote: wrote(counts, fetch.account),
    });
    let summary = counts.summary();
    let title_of = |id: Id| {
        app.vault
            .index()
            .entry(&id)
            .map(|e| e.doc().title().to_string())
    };
    let notice = (origin == Origin::AutoSync)
        .then(|| new_email_notice(&counts.created, title_of, &email))
        .flatten();
    // Handed on first, so that the next job's journal is written before
    // this one goes (`journal.rs`).
    if !stopped {
        let job = fetch.job_id;
        let EmailFetch {
            counts,
            analysis,
            attachments,
            ..
        } = fetch;
        app.hand_over(job, |app| {
            hand_on(app, &email, counts, analysis, attachments)
        });
        app.end_job_with(job, summary, answer);
    } else {
        app.end_job_with(fetch.job_id, summary, answer);
    }
    if let Some((text, entity)) = notice {
        app.inform(text, entity);
    }
}

// ----------------------------------------------------------------------------
/// What a fetch wrote (`counts`) handed on: the attachments it saved, and
/// those of a replaced email without text, are read if its `attachments`
/// say so, then the `analysis` starts on the emails it created, and on
/// those it replaced for the type they lack (`Batch::replaced`).
fn hand_on(
    app: &mut App,
    email: &str,
    counts: FetchCounts,
    analysis: Option<Analysis>,
    attachments: Option<AttachmentSettings>,
) {
    let FetchCounts {
        created,
        replaced,
        attachments: saved,
        ..
    } = counts;
    let analysis = analysis.filter(Analysis::is_on);
    let batch = Batch::email(email, created, Vec::new()).replaced(replaced);
    let then = analysis.map(|analysis| (batch, analysis));
    let reading = attachments.filter(|a| a.read);
    let to_read: Vec<Id> = saved.created.into_iter().chain(saved.unread).collect();
    match reading {
        Some(reading) if !to_read.is_empty() => {
            attachments::read(app, email, to_read, reading.model(READ_STEP), then);
        }
        _ => {
            if let Some((batch, analysis)) = then {
                analysis::analyse(app, batch, &analysis);
            }
        }
    }
}

// ----------------------------------------------------------------------------
/// What a fetch the user started wrote, for its answer: one new email, or
/// the account's email; nothing, or a failure if every email failed.
fn wrote(counts: &FetchCounts, account: Id) -> Wrote {
    match (counts.created.as_slice(), counts.replaced.len()) {
        ([], 0) if counts.failed > 0 => Wrote::Failed,
        ([], 0) => Wrote::Nothing,
        ([id], 0) => Wrote::One(*id),
        _ => Wrote::email(account),
    }
}

// ----------------------------------------------------------------------------
/// What the status bar says about the emails an auto-sync wrote (`created`):
/// nothing for none; the title of one, which its Show shows; the count of
/// more, and whose they are.
pub(super) fn new_email_notice(
    created: &[Id],
    title_of: impl Fn(Id) -> Option<String>,
    email: &str,
) -> Option<(Text, Option<Id>)> {
    match created {
        [] => None,
        [id] => {
            let text = match title_of(*id) {
                Some(title) => Text::new("email.new_one").arg("title", title),
                None => Text::new("email.new_one").arg("title", Text::new("email.no_subject")),
            };
            Some((text, Some(*id)))
        }
        many => {
            let text = Text::new("email.new_many").arg("n", many.len());
            Some((text.arg("email", email), None))
        }
    }
}
