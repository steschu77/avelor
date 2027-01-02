//! The analysis as a job: its queue of entities, the answers and their writes.

use std::collections::VecDeque;

use av_llm::{ChatRequest, ChatResponse, StopReason};
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::markdown::plain_title;
use av_vault::vault::{Index, SaveOutcome};
use serde::{Deserialize, Serialize};

use super::answer::{Lite, Medium, parse, parse_document};
use super::apply::{apply_document, apply_lite, medium_messages};
use super::context::{Context, DocText, EmailText, attachment_texts, context};
use super::request::{
    DOCUMENT_MEDIUM_SHAPE, DOCUMENT_SHAPE, again, document_request, request_for, shape,
};
use super::what;
use crate::ai::accounts::Resolved;
use crate::ai::calls::Caller;
use crate::ai::queue::AiQueue;
use crate::app::App;
use crate::edits::titled;
use crate::feature_settings::{Analysis, AnalysisLevel, ModelChoice, WatchKind};
use crate::jobs::{JobKind, count_summary};
use crate::journal::{Begun, Done, GoingOn, Work};
use crate::texts::{self, Text};
use crate::{ai, chat};

/// A longer title of Medium's conversation is cut.
const CHAT_TITLE_CHARS: usize = 60;
/// How often an email or a document is asked about at most while the
/// answer isn't the JSON object asked for.
const LITE_ATTEMPTS: u32 = 3;

// ----------------------------------------------------------------------------
/// The analysis of emails and documents, or of a watch's scans.
pub static ANALYSIS: JobKind = JobKind {
    name: "Analysis",
    vault_bound: true,
    stop: Some(stop),
    resume: Some(pump),
};

// ----------------------------------------------------------------------------
/// One analysis: what it takes, the vault's context, what is left to ask about
/// and the one being asked about.
pub(super) struct Run {
    /// What it takes, and its names.
    pub(super) batch: Batch,
    context: Context,
    /// On the model the last item was asked about with.
    queue: AiQueue<Ask>,
    counts: Counts,
    /// How many of how many failed, of what it analyses, for the failures'
    /// notice (`AiQueue::failures`).
    failed: Text,
}

// ----------------------------------------------------------------------------
/// An email or a document to ask about, by its id: its text is read from the
/// vault at its turn, for the model it goes to.
struct Ask {
    id: Id,
    of: AskOf,
    /// Its title and date when the analysis was planned: one the user changed
    /// since stays (`write`).
    title: String,
    date: Option<DateTime>,
    /// Which attempt this is, and the answer of the one before, which wasn't
    /// the JSON object.
    attempt: u32,
    unread: Option<Unread>,
    /// The id Medium's conversation about it gets.
    chat: Option<Id>,
}

// ----------------------------------------------------------------------------
#[derive(Clone, Copy)]
enum AskOf {
    /// `EmailText::fill`.
    Email {
        fill: bool,
    },
    Document,
}

// ----------------------------------------------------------------------------
/// An answer that wasn't the JSON object, and who gave it: another level or
/// model is asked anew.
struct Unread {
    answer: String,
    level: AnalysisLevel,
    model: ModelChoice,
}

// ----------------------------------------------------------------------------
/// An item as it was asked about.
struct Asked {
    item: Item,
    level: AnalysisLevel,
    ai: Resolved,
}

// ----------------------------------------------------------------------------
/// What an analysis asks about.
enum Item {
    Email(EmailText),
    /// At Medium when the analysis is, but for an attachment that came with
    /// its email (`DocText::medium`).
    Document(DocText),
}

// ----------------------------------------------------------------------------
/// What asking about an entity takes, for one model.
enum Step {
    /// It is gone, or a document without text.
    Nothing,
    /// Its classification keeps it from the model (`ai::policy`).
    Kept,
    Ask(Item),
}

impl Ask {
    // ------------------------------------------------------------------------
    /// The entity `id` of `index`, asked about as `of`; none if it isn't
    /// there, or a document without text.
    fn new(index: &Index, id: Id, of: AskOf) -> Option<Self> {
        let doc = index.entry(&id)?.doc();
        let empty = doc.content().trim().is_empty();
        if empty && matches!(of, AskOf::Document) {
            return None;
        }
        Some(Self {
            id,
            of,
            title: doc.shown_title().into_owned(),
            date: doc.date(),
            attempt: 1,
            unread: None,
            chat: None,
        })
    }

    // ------------------------------------------------------------------------
    /// What asking about it takes now, by a model that may read what `reads`
    /// says.
    fn step(&self, index: &Index, reads: impl Fn(&Document) -> bool) -> Step {
        let Some(entry) = index.entry(&self.id) else {
            return Step::Nothing;
        };
        if !reads(entry.doc()) {
            return Step::Kept;
        }
        Step::Ask(match self.of {
            AskOf::Email { fill } => {
                let mut email = EmailText::of(entry.doc());
                email.title.clone_from(&self.title);
                email.attachments = attachment_texts(index, self.id, reads);
                email.fill = fill;
                Item::Email(email)
            }
            AskOf::Document if entry.doc().content().trim().is_empty() => {
                return Step::Nothing;
            }
            AskOf::Document => {
                let mut doc = DocText::of(index, entry.doc());
                doc.title.clone_from(&self.title);
                doc.date = self.date;
                Item::Document(doc)
            }
        })
    }
}

impl Item {
    // ------------------------------------------------------------------------
    fn id(&self) -> Id {
        match self {
            Item::Email(email) => email.id,
            Item::Document(doc) => doc.id,
        }
    }

    // ------------------------------------------------------------------------
    /// Its title when the analysis was planned.
    fn title(&self) -> &str {
        match self {
            Item::Email(email) => &email.title,
            Item::Document(doc) => &doc.title,
        }
    }

    // ------------------------------------------------------------------------
    /// Whether it is asked for Medium's conversation at `level`.
    fn medium(&self, level: AnalysisLevel) -> bool {
        match self {
            Item::Email(email) => email.level(level) == AnalysisLevel::Medium,
            Item::Document(doc) => doc.medium(level),
        }
    }

    // ------------------------------------------------------------------------
    /// The JSON object asked for at `level`.
    fn shape(&self, level: AnalysisLevel) -> &'static str {
        match self {
            Item::Email(email) => shape(email.level(level)),
            Item::Document(doc) if doc.medium(level) => DOCUMENT_MEDIUM_SHAPE,
            Item::Document(_) => DOCUMENT_SHAPE,
        }
    }

    // ------------------------------------------------------------------------
    fn request(&self, level: AnalysisLevel, model: &str, ctx: &Context) -> ChatRequest {
        match self {
            Item::Email(email) => request_for(email.level(level), model, ctx, email),
            Item::Document(doc) => document_request(level, model, ctx, doc),
        }
    }

    // ------------------------------------------------------------------------
    pub(super) fn parse(
        &self,
        answer: &str,
        level: AnalysisLevel,
        ctx: &Context,
        now: DateTime,
    ) -> std::result::Result<(Lite, Option<Medium>), Text> {
        match self {
            Item::Email(email) => parse(answer, email.level(level), ctx, &email.title, email.date),
            Item::Document(doc) => parse_document(answer, level, ctx, doc, now),
        }
    }
}

// ----------------------------------------------------------------------------
#[derive(Default)]
struct Counts {
    /// Emails written with what was found.
    analysed: usize,
    /// Medium's conversations written.
    pub(super) conversations: usize,
    /// The tasks they propose.
    tasks: usize,
    /// Emails the answer had nothing new for, or gone meanwhile.
    unchanged: usize,
    /// Kept from the model by their classification.
    kept: usize,
}

impl Counts {
    // ------------------------------------------------------------------------
    /// "18 analysed · 4 conversations · 3 tasks proposed · 1 unchanged · 1
    /// failed", with the failures and what a stop left of `queue`.
    fn summary(&self, queue: &AiQueue<Ask>) -> Vec<Text> {
        let counts = vec![
            (self.analysed, Text::new("count.analysed")),
            (self.conversations, Text::new("count.conversations")),
            (self.tasks, Text::new("count.tasks_proposed")),
            (self.unchanged, Text::new("count.unchanged")),
            (queue.failed(), Text::new("count.failed")),
            (queue.left(), Text::new("count.left")),
        ];
        count_summary(counts, Text::new("job.nothing_to_analyse"))
    }
}

// ----------------------------------------------------------------------------
/// What an analysis takes, and whose it is, which names its job and notices.
/// Its journal keeps it (`journal.rs`).
#[derive(Clone, Serialize, Deserialize)]
pub struct Batch {
    of: BatchOf,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    emails: Vec<Id>,
    /// Emails a fetch replaced, asked for the type they lack.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    replaced: Vec<Id>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub(super) documents: Vec<Id>,
}

// ----------------------------------------------------------------------------
/// Whose a batch is: an account's new email, a watch's scans, or what the user
/// asked for.
#[derive(Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum BatchOf {
    /// The account's address.
    Email(String),
    /// The watch's type and name.
    Scans { kind: WatchKind, name: String },
    /// Files the user picked (`scans::import_files`).
    Files,
    /// The one entity the user asked for, by the title it was shown with.
    Asked(String),
}

impl Batch {
    // ------------------------------------------------------------------------
    /// The new emails `emails` of the account `email`, then the attachments
    /// read `documents`.
    pub fn email(email: String, emails: Vec<Id>, documents: Vec<Id>) -> Self {
        Self {
            of: BatchOf::Email(email),
            emails,
            replaced: Vec::new(),
            documents,
        }
    }

    // ------------------------------------------------------------------------
    /// The `emails` among files the user picked, and the documents once they
    /// are read (`with_read`).
    pub fn files(emails: Vec<Id>) -> Self {
        Self {
            of: BatchOf::Files,
            emails,
            replaced: Vec::new(),
            documents: Vec::new(),
        }
    }

    // ------------------------------------------------------------------------
    /// The email or document `doc`, asked for by the user; a document without
    /// text once it is read (`with_read`).
    pub fn asked(doc: &Document) -> Self {
        let email = doc.roles().email.is_some();
        let (emails, documents) = match doc.id() {
            id if email => (vec![id], Vec::new()),
            _ if doc.content().trim().is_empty() => (Vec::new(), Vec::new()),
            id => (Vec::new(), vec![id]),
        };
        Self {
            of: BatchOf::Asked(doc.shown_title().into_owned()),
            emails,
            replaced: Vec::new(),
            documents,
        }
    }

    // ------------------------------------------------------------------------
    /// The job's label: "Analysing email · <email>".
    pub(super) fn label(&self) -> Text {
        match &self.of {
            BatchOf::Email(email) => Text::new("analysis.label.email").arg("email", email.as_str()),
            BatchOf::Files => Text::new("analysis.label.files"),
            BatchOf::Asked(title) => Text::new("analysis.label.asked").arg("title", titled(title)),
            BatchOf::Scans { kind, name, .. } => match kind {
                WatchKind::Pdf => Text::new("analysis.label.pdfs"),
                // A statements watch imports no documents to analyse.
                WatchKind::Images | WatchKind::Statements => Text::new("analysis.label.scans"),
            }
            .arg("watch", name.as_str()),
        }
    }

    // ------------------------------------------------------------------------
    /// What its notices start with: "Email analysis · <email>".
    pub(super) fn notices(&self) -> Text {
        match &self.of {
            BatchOf::Email(email) => {
                Text::new("analysis.notices.email").arg("email", email.as_str())
            }
            BatchOf::Files => Text::new("analysis.notices.files"),
            BatchOf::Asked(title) => {
                Text::new("analysis.notices.asked").arg("title", titled(title))
            }
            BatchOf::Scans { kind, name, .. } => match kind {
                WatchKind::Pdf => Text::new("analysis.notices.pdfs"),
                WatchKind::Images | WatchKind::Statements => Text::new("analysis.notices.scans"),
            }
            .arg("watch", name.as_str()),
        }
    }

    // ------------------------------------------------------------------------
    /// The vault's analysis as it is set now; none while nothing is analysed
    /// by itself, unless the user asked for it.
    fn analysis(&self, app: &App) -> Option<Analysis> {
        let analysis = app.settings.analysis().clone();
        (analysis.auto || self.is_asked()).then_some(analysis)
    }

    // ------------------------------------------------------------------------
    /// Whether the user asked for it (`Batch::asked`).
    fn is_asked(&self) -> bool {
        matches!(self.of, BatchOf::Asked(_))
    }

    // ------------------------------------------------------------------------
    /// Leave out what `done` says is done or left out.
    fn without(mut self, done: impl Fn(&Id) -> bool) -> Self {
        for ids in [&mut self.emails, &mut self.replaced, &mut self.documents] {
            ids.retain(|id| !done(id));
        }
        self
    }

    // ------------------------------------------------------------------------
    /// The emails `replaced` too, after the new ones: each that still lacks
    /// a type, for that alone (`EmailText::fill`).
    pub fn replaced(mut self, replaced: Vec<Id>) -> Self {
        self.replaced = replaced;
        self
    }

    // ------------------------------------------------------------------------
    /// The attachments read `read` too, after the emails.
    pub fn with_read(mut self, read: Vec<Id>) -> Self {
        self.documents.extend(read);
        self
    }

    // ------------------------------------------------------------------------
    /// The documents `documents` imported from the watch `name` of the type
    /// `kind`.
    pub fn scans(kind: WatchKind, name: String, documents: Vec<Id>) -> Self {
        Self {
            of: BatchOf::Scans { kind, name },
            emails: Vec::new(),
            replaced: Vec::new(),
            documents,
        }
    }
}

// ----------------------------------------------------------------------------
/// Analyse `batch` as the vault is set, as a job: its emails, each
/// with its attachments' text, then the replaced ones that lack a type, for
/// that alone, then its documents (an attachment as Lite unless the user asked
/// for it, a scan at the analysis' level). The settings are looked up before each (`pump`). Nothing
/// to analyse, or the analysis off, starts nothing; a refused pick is a notice;
/// what is no longer in the vault, and a document without text, is left out.
/// Its journal keeps what is left (`journal.rs`).
pub fn analyse(app: &mut App, batch: Batch) {
    let asks = asks_of(app.vault.index(), &batch);
    if asks.is_empty() {
        return;
    }
    let Some(analysis) = batch.analysis(app) else {
        return;
    };
    let pick = analysis.model.as_ref();
    if let Err(refusal) = app.ai.choose(pick, what(), DateTime::now()) {
        let notice = Text::new("job.notice").arg("job", batch.notices());
        return app.notice(notice.arg("text", refusal.text));
    }
    start(app, batch, asks, None);
}

// ----------------------------------------------------------------------------
/// Go on with the analysis of `batch`, of which `going_on` says what is left
/// (`indexing::go_on`). An email whose Medium conversation is in the vault
/// was done, though its line didn't make it. The job starts even with nothing
/// left, so that its end says what was left out; what refuses its pick now
/// pauses it, as it would a running one.
pub fn go_on(app: &mut App, batch: Batch, mut going_on: GoingOn) {
    let index = app.vault.index();
    let written = going_on.begun.iter();
    let written =
        written.filter(|begun| begun.chat.is_some_and(|chat| index.entry(&chat).is_some()));
    let written: Vec<Done> = written.map(|begun| Done::of(&begun.item)).collect();
    for done in written {
        going_on.mark_done(done);
    }
    let batch = batch.without(|id| going_on.handled(&id.to_string()));
    let asks = asks_of(app.vault.index(), &batch);
    start(app, batch, asks, Some(going_on));
}

// ----------------------------------------------------------------------------
/// What `batch` asks about in `index`, in order.
fn asks_of(index: &Index, batch: &Batch) -> VecDeque<Ask> {
    let emails = batch.emails.iter().map(|id| (*id, false));
    let refill = (batch.replaced.iter())
        .filter(|id| !batch.emails.contains(id))
        .filter(|id| index.entry(id).is_some_and(|entry| lacks_type(entry.doc())))
        .map(|id| (*id, true));
    let emails = (emails.chain(refill)).map(|(id, fill)| (id, AskOf::Email { fill }));
    let documents = batch.documents.iter().map(|id| (*id, AskOf::Document));
    (emails.chain(documents))
        .filter_map(|(id, of)| Ask::new(index, id, of))
        .collect()
}

// ----------------------------------------------------------------------------
/// The job of `analyse`, or of `go_on` with `going_on` and its journal.
fn start(app: &mut App, batch: Batch, asks: VecDeque<Ask>, going_on: Option<GoingOn>) {
    let total = asks.len();
    let documents = asks
        .iter()
        .filter(|ask| matches!(ask.of, AskOf::Document))
        .count();
    let failed = match (total - documents, documents) {
        (_, 0) => Text::new("ai.failed.emails"),
        (0, _) => Text::new("ai.failed.documents"),
        _ => Text::new("ai.failed.emails_documents"),
    };
    let job = app.start_job(&ANALYSIS, batch.label(), total);
    log::info!(
        "Analysis {job}: {} emails and {documents} documents",
        total - documents
    );
    let mut queue = AiQueue::new(None, asks);
    match going_on {
        Some(going_on) => {
            left_out(app.vault.index(), &going_on.out, &mut queue);
            app.keep_journal(job, going_on);
        }
        None => app.journal_job(job, Work::Analysis, &batch),
    }
    let run = Run {
        context: context(app.vault.index()),
        batch,
        queue,
        counts: Counts::default(),
        failed,
    };
    app.analysis.runs.insert(job, run);
    pump(app, job);
}

// ----------------------------------------------------------------------------
/// The items in `out`, left out of a job that goes on (`indexing::go_on`),
/// counted as failed in `queue`, by their titles.
pub(crate) fn left_out<T>(index: &Index, out: &[String], queue: &mut AiQueue<T>) {
    for item in out {
        let entry = Id::parse(item).ok().and_then(|id| index.entry(&id));
        let title = entry.map_or(item.clone(), |entry| entry.doc().shown_title().into_owned());
        queue.fail(&title, Text::new("job.left_out"));
    }
}

// ----------------------------------------------------------------------------
/// Send the next email or document of the analysis `job`, at the level and to
/// the model set now, or finish it if none is left, or the analysis is off
/// now. A refused pick, the spend limit among it, pauses the job. What the
/// classification keeps from the model is left out, and counted.
fn pump(app: &mut App, job: Id) {
    loop {
        let Some(run) = app.analysis.runs.get(&job) else {
            return;
        };
        if run.queue.is_busy() {
            return;
        }
        if run.queue.is_empty() {
            return finish(app, job);
        }
        if app.job_rests(job) {
            return;
        }
        let Some(run) = app.analysis.runs.get(&job) else {
            return;
        };
        let Some(analysis) = run.batch.analysis(app) else {
            log::info!("Analysis {job}: off now");
            if let Some(run) = app.analysis.runs.get_mut(&job) {
                run.queue.stop();
            }
            return finish(app, job);
        };
        let level = analysis.level;
        let choice = analysis.model.as_ref();
        let ai = match app.ai.choose(choice, what(), DateTime::now()) {
            Ok(ai) => ai,
            Err(refusal) => return app.hold_job(job, refusal.text),
        };
        let local = ai::policy::is_local(ai.provider, &ai.address, &ai.model);
        let default = app.settings.classification();
        let reads = |doc: &Document| ai::policy::reads_whole(doc, &default, local);
        let index = app.vault.index();
        let step = run.queue.front().map(|ask| ask.step(index, reads));
        let Some(run) = app.analysis.runs.get_mut(&job) else {
            return;
        };
        let item = match step {
            Some(Step::Ask(mut item)) => {
                if let Item::Document(doc) = &mut item {
                    doc.asked = run.batch.is_asked();
                }
                item
            }
            step => {
                let kept = matches!(step, Some(Step::Kept));
                run.counts.kept += usize::from(kept);
                run.counts.unchanged += usize::from(!kept);
                if let Some(ask) = run.queue.skip() {
                    app.job_done(job, Done::of(ask.id));
                }
                continue;
            }
        };
        return ask(app, job, Asked { item, level, ai });
    }
}

// ----------------------------------------------------------------------------
/// Ask about the next item of the analysis `job`, as `asked` says.
fn ask(app: &mut App, job: Id, asked: Asked) {
    let Some(run) = app.analysis.runs.get_mut(&job) else {
        return;
    };
    let Asked { item, level, ai } = &asked;
    let model = ai.choice();
    let mut request = item.request(*level, &ai.model, &run.context);
    run.queue.pick(Some(model.clone()));
    let Some(next) = run.queue.start() else {
        return;
    };
    match &next.unread {
        Some(unread) if unread.level == *level && unread.model == model => {
            request = again(request, &unread.answer, item.shape(*level));
        }
        Some(_) => {
            next.attempt = 1;
            next.unread = None;
        }
        None => {}
    }
    if item.medium(*level) {
        next.chat.get_or_insert_with(Id::generate);
    }
    let begun = Begun {
        item: next.id.to_string(),
        chat: next.chat.filter(|_| item.medium(*level)),
    };
    let ai = ai.clone();
    let client = ai.client.clone();
    app.job_begun(job, begun);
    app.call_model(
        Caller::Job(job),
        &ai,
        // Streamed like every other call (the deltas aren't needed): one
        // code path per provider.
        move |cancel| client.chat_stream(cancel, &request, |_| {}),
        move |app, result| on_answer(app, job, asked, result),
    );
}

// ----------------------------------------------------------------------------
/// The model answered for the email or document being analysed: write
/// what it found, or count the failure; then the next. An answer that isn't
/// the JSON object is asked again, up to `LITE_ATTEMPTS` times in all,
/// unless it was cut off. A failure that would meet every one pauses the
/// analysis, this one left for then (`ai::meets_all`). Every answer is
/// logged whole with the model's reasoning, at debug level
/// (`development.md#diagnosis`). Ignored if the run is gone (stopped).
fn on_answer(app: &mut App, job: Id, asked: Asked, result: Result<ChatResponse>) {
    let now = app.now();
    let Some(run) = app.analysis.runs.get_mut(&job) else {
        return;
    };
    let Some(ask) = run.queue.end() else {
        return;
    };
    let Asked { item, level, ai } = asked;
    let (id, attempt, account) = (ask.id, ask.attempt, ai.account);
    let found = match result {
        Ok(response) => {
            let found = item.parse(&response.text, level, &run.context, now);
            let (text, thinking) = (&response.text, &response.thinking);
            log::debug!(
                "Analysis {job}: {id} by {}, {level:?}, attempt {attempt}, found: {found:?}, text: {text:?}, reasoning: {thinking:?}",
                ai.model
            );
            let cut = response.stop == StopReason::MaxTokens;
            if found.is_err() && !cut && attempt < LITE_ATTEMPTS {
                run.queue.again(Ask {
                    attempt: attempt + 1,
                    unread: Some(Unread {
                        answer: response.text,
                        level,
                        model: ai.choice(),
                    }),
                    ..ask
                });
                ai::account_used(app, account);
                return pump(app, job);
            }
            found.map_err(|e| match attempt {
                _ if cut => Text::new("analysis.cut_off"),
                1 => e,
                n => Text::new("analysis.asked").arg("error", e).arg("n", n),
            })
        }
        Err(e) => {
            let why = ai::chat_error(ai.provider, &ai.address, &e);
            if ai::meets_all(&e) {
                run.queue.again(ask);
                return app.hold_job(job, why);
            }
            Err(why)
        }
    };
    let by = Author {
        model: ai.model,
        account,
    };
    let written = found.and_then(|(lite, medium)| write(app, &item, lite, medium, by, ask.chat));
    let mut done = Done::of(id);
    done.failed = written.is_err();
    app.job_done(job, done);

    let Some(run) = app.analysis.runs.get_mut(&job) else {
        return;
    };
    let counts = &mut run.counts;
    match written {
        Ok(Written {
            email: false,
            chat: None,
        }) => counts.unchanged += 1,
        Ok(Written { chat, .. }) => {
            counts.analysed += 1;
            counts.conversations += usize::from(chat.is_some());
            counts.tasks += chat.unwrap_or_default();
        }
        Err(error) => {
            log::info!("Analysis {job}: {id} failed: {error}");
            run.queue.fail(item.title(), error);
        }
    }
    let (done, total) = (run.queue.done(), run.queue.total());
    // Saved per answer, so a long analysis keeps what it spent.
    ai::account_used(app, account);
    app.update_job(job, done, total);
    pump(app, job);
}

// ----------------------------------------------------------------------------
/// What writing an answer changed: the email or document (`email`), and
/// Medium's conversation, if it was written, by how many tasks it proposes.
struct Written {
    pub(super) email: bool,
    pub(super) chat: Option<usize>,
}

// ----------------------------------------------------------------------------
/// Whether the email `doc` lacks a type, which a replaced one is
/// analysed for.
fn lacks_type(doc: &Document) -> bool {
    let roles = doc.roles();
    let doc_type = (roles.document.as_ref()).and_then(|document| document.doc_type.as_ref());
    roles.email.is_some() && doc_type.is_none()
}

// ----------------------------------------------------------------------------
/// The model that wrote an answer, and the account it was asked through.
struct Author {
    model: String,
    account: Id,
}

// ----------------------------------------------------------------------------
/// Write `lite` into the email or document `item` (`write_lite`), then `medium`
/// as a conversation linked to it (`write_medium`); what is gone meanwhile gets
/// nothing. A failed write is logged.
fn write(
    app: &mut App,
    item: &Item,
    lite: Lite,
    medium: Option<Medium>,
    by: Author,
    chat: Option<Id>,
) -> std::result::Result<Written, Text> {
    let Some(email) = write_lite(app, item, lite)? else {
        return Ok(Written {
            email: false,
            chat: None,
        });
    };
    let chat = match medium {
        Some(medium) => write_medium(app, item, &medium, by, chat)?,
        None => None,
    };
    Ok(Written { email, chat })
}

// ----------------------------------------------------------------------------
/// Write `lite` into `item`; whether that changed it, `None` if it is gone. A
/// title and a type it has stay (`apply_lite`, `apply_document`), and a
/// document's date the user changed since the plan; an email filled in
/// (`EmailText::fill`) gets only a type.
fn write_lite(
    app: &mut App,
    item: &Item,
    mut lite: Lite,
) -> std::result::Result<Option<bool>, Text> {
    let id = item.id();
    let Some(entry) = app.vault.index().entry(&id) else {
        return Ok(None);
    };
    if let Item::Email(email) = item
        && email.fill
    {
        lite = Lite {
            doc_type: lite.doc_type,
            ..Lite::default()
        };
    }
    if let Item::Document(doc) = item
        && entry.doc().date() != doc.date
    {
        lite.date = None;
    }
    let failed = |e: Error| {
        log::warn!("Analysis: {id} could not be written: {e}");
        Text::new("item.write_failed")
    };
    let outcome = app.edit(|index, changes| {
        index.edit(&id, changes, |doc| match item {
            Item::Email(_) => apply_lite(doc, &lite),
            Item::Document(_) => apply_document(doc, &lite),
        })
    });
    match outcome {
        Ok(SaveOutcome::Saved) => Ok(Some(true)),
        Ok(SaveOutcome::Unchanged) => Ok(Some(false)),
        Err(Error::NotFound) => Ok(None),
        Ok(outcome) => match app.vault.require_written(outcome) {
            Ok(()) => Ok(Some(true)),
            Err(e) => Err(failed(e)),
        },
        Err(e) => Err(failed(e)),
    }
}

// ----------------------------------------------------------------------------
/// Write `medium` as a conversation linked to `item`, titled "Email analysis ·
/// <the email's title>" or "Document analysis · <its title>", with the id
/// `chat` given it when it was begun (`journal.rs`); how many tasks it
/// proposes, `None` if `item` is gone.
fn write_medium(
    app: &mut App,
    item: &Item,
    medium: &Medium,
    by: Author,
    chat: Option<Id>,
) -> std::result::Result<Option<usize>, Text> {
    let id = item.id();
    let Some(entry) = app.vault.index().entry(&id) else {
        return Ok(None);
    };
    let shown = entry.doc().shown_title();
    let args = [("title", shown.as_ref())];
    let title = match item {
        Item::Email(_) => texts::filled("analysis.chat_title.email", &args),
        Item::Document(_) => texts::filled("analysis.chat_title.document", &args),
    };
    let title = plain_title(&title, CHAT_TITLE_CHARS);
    let messages = medium_messages(medium, &by.model, by.account, app.now());
    match chat::create(app, title, messages, Some(id), chat) {
        Ok(_) => Ok(Some(medium.tasks.len())),
        Err(e) => {
            log::warn!("Analysis: the conversation of {id} could not be written: {e}");
            Err(Text::new("analysis.chat_write_failed"))
        }
    }
}

// ----------------------------------------------------------------------------
/// Stop the analysis `job` (`jobs::stop` has cancelled its request): the
/// email or document being analysed and those waiting are left, and the
/// job ends.
fn stop(app: &mut App, job: Id) {
    let Some(run) = app.analysis.runs.get_mut(&job) else {
        return;
    };
    run.queue.stop();
    log::info!("Analysis {job}: stopped");
    finish(app, job);
}

// ----------------------------------------------------------------------------
/// The analysis `job` is done, stopped or off now: end the job with its
/// summary, record what it spent, and tell what was kept from the model, and
/// the failures in one notice.
fn finish(app: &mut App, job: Id) {
    let Some(run) = app.analysis.runs.remove(&job) else {
        return;
    };
    app.end_job_with(job, run.counts.summary(&run.queue), None);
    if let Some(account) = run.queue.account() {
        ai::account_used(app, account);
    }
    if run.counts.kept > 0 {
        let notice = Text::new("job.notice").arg("job", run.batch.notices());
        app.notice(notice.arg("text", ai::policy::kept_from(run.counts.kept)));
    }
    if let Some(notice) = run.queue.failures(run.batch.notices(), run.failed) {
        app.notice(notice);
    }
}
