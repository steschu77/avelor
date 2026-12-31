//! Reading the attachments a fetch saved into their documents' bodies, as a
//! job through `reader`, then the analysis it was handed:
//! email.md#attachments, email.md#design.

use std::collections::HashMap;
use std::path::PathBuf;

use av_utils::datetime::DateTime;
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::vault::Index;
use serde::{Deserialize, Serialize};

use crate::ai;
use crate::ai::queue::AiQueue;
use crate::analysis::{self, Batch};
use crate::app::App;
use crate::jobs::{JobKind, count_summary};
use crate::journal::{Begun, Done, GoingOn, Work};
use crate::reader::{self, Engine, Kind, ReadError};
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// What the reading is called where its pick is refused
/// (`AiAccounts::choose`).
fn reading() -> Text {
    Text::new("feature.reading")
}

// ----------------------------------------------------------------------------
/// The reading of attachments.
pub static READ: JobKind = JobKind {
    name: "Attachment read",
    vault_bound: true,
    stop: Some(stop),
    resume: Some(pump),
};

// ----------------------------------------------------------------------------
/// The reads running (`App::attachments`), by job.
#[derive(Default)]
pub struct AttachmentState {
    reads: HashMap<Id, Read>,
}

// ----------------------------------------------------------------------------
/// A read as its journal keeps it (`journal.rs`): the documents to read, the
/// address of the account they came to, and the analysis it hands on to.
#[derive(Serialize, Deserialize)]
pub struct ReadWork {
    email: String,
    ids: Vec<Id>,
    then: Batch,
}

// ----------------------------------------------------------------------------
/// One read: the documents left and the one being read, and the analysis to
/// start when it ends.
struct Read {
    /// Whose attachments they are: the account's address.
    email: String,
    /// The model's pick was refused as it started: what needs one stays
    /// unread.
    refused: bool,
    /// On the model the last file was read with.
    queue: AiQueue<Id>,
    counts: Counts,
    /// The documents whose text it wrote.
    written: Vec<Id>,
    /// The emails to analyse afterwards.
    then: Batch,
}

// ----------------------------------------------------------------------------
#[derive(Default)]
struct Counts {
    /// Documents whose text was written.
    read: usize,
    /// Files of a type nothing reads, or gone.
    unread: usize,
    /// Encrypted PDFs: marked, not read.
    encrypted: usize,
    /// Documents that got text meanwhile, or were removed: left as they are.
    kept: usize,
    /// Kept from the model by their classification.
    barred: usize,
}

impl Counts {
    // ------------------------------------------------------------------------
    /// "3 read · 1 failed · 1 unread · 1 encrypted · 2 unchanged", with the
    /// failures and what a stop left of `queue`.
    fn summary(&self, queue: &AiQueue<Id>) -> Vec<Text> {
        let counts = vec![
            (self.read, Text::new("count.read")),
            (queue.failed(), Text::new("count.failed")),
            (self.unread, Text::new("count.unread")),
            (self.encrypted, Text::new("count.encrypted")),
            (self.kept, Text::new("count.unchanged")),
            (queue.left(), Text::new("count.left")),
        ];
        count_summary(counts, Text::new("job.nothing_to_read"))
    }
}

// ----------------------------------------------------------------------------
/// What reading a document takes, as `step_for` sees it.
#[derive(Debug, PartialEq)]
enum Step {
    /// It has text already, or is gone: left as it is.
    Keep,
    /// No file, or one nothing reads here.
    Unread,
    /// A PDF marked encrypted.
    Encrypted,
    /// The file `path`, which came as `name`, of the kind `kind`.
    Read {
        kind: Kind,
        path: PathBuf,
        name: String,
    },
}

// ----------------------------------------------------------------------------
/// What reading `doc`, whose original is at `path` (if it has one), takes:
/// only an empty body is read, a file of a kind the reader knows -- by the
/// name it came with.
fn step_for(doc: Option<&Document>, path: Option<PathBuf>) -> Step {
    let Some(doc) = doc.filter(|doc| doc.content().trim().is_empty()) else {
        return Step::Keep;
    };
    let (Some(original), Some(path)) = (doc.original(), path) else {
        return Step::Unread;
    };
    if original.encrypted {
        return Step::Encrypted;
    }
    let name = original.name.clone().or_else(|| {
        let file = path.file_name()?;
        Some(file.to_string_lossy().into_owned())
    });
    let Some(name) = name else {
        return Step::Unread;
    };
    match Kind::of(&name) {
        Some(kind) => Step::Read { kind, path, name },
        None => Step::Unread,
    }
}

// ----------------------------------------------------------------------------
/// What reading the document `id` of `index` takes (`step_for`).
fn step_of(index: &Index, id: &Id) -> Step {
    step_for(
        index.entry(id).map(|e| e.doc()),
        index.original_path(id).filter(|p| p.is_file()),
    )
}

// ----------------------------------------------------------------------------
/// Read the attachment documents `ids` that came to the account `email` as a
/// job ("Reading attachments · <email>"), then analyse the emails `then`, and
/// the attachments read. Those that take a model are read by the vault's, if
/// it reads by itself (`Reading::auto`), looked up before each (`pump`); a
/// refused pick is a notice, and leaves them unread. With nothing to read the
/// analysis starts at once. Its journal keeps what is left (`journal.rs`).
pub fn read(app: &mut App, email: String, ids: Vec<Id>, then: Batch) {
    let ids = present(app, ids);
    let index = app.vault.index();
    let kinds: Vec<Kind> = (ids.iter())
        .filter_map(|id| match step_of(index, id) {
            Step::Read { kind, .. } => Some(kind),
            Step::Keep | Step::Unread | Step::Encrypted => None,
        })
        .collect();
    let settings = app.settings.reading();
    let mut refused = false;
    if settings.auto && kinds.iter().any(|kind| kind.by_model()) {
        let pick = settings.model.as_ref();
        if let Err(refusal) = app.ai.choose(pick, reading(), DateTime::now()) {
            let notice = Text::new("job.notice").arg("job", label(&email));
            app.notice(notice.arg("text", refusal.text));
            refused = true;
        }
    }
    let by_model = app.settings.reading().auto && !refused;
    if !kinds.iter().any(|kind| by_model || *kind != Kind::Image) {
        return analysis::analyse(app, then);
    }
    let work = ReadWork { email, ids, then };
    start(app, work, refused, Vec::new(), None);
}

// ----------------------------------------------------------------------------
/// Go on with the read `work`, of which `going_on` says what is left
/// (`indexing::go_on`), with the texts it wrote before. The job starts even
/// with nothing left, which hands its work on as it ends; what refuses its
/// pick now pauses it, as it would a running one.
pub fn go_on(app: &mut App, mut work: ReadWork, going_on: GoingOn) {
    let written = going_on.done.iter().filter(|done| done.written);
    let written: Vec<Id> = written
        .filter_map(|done| Id::parse(&done.item).ok())
        .collect();
    work.ids.retain(|id| !going_on.handled(&id.to_string()));
    work.ids = present(app, work.ids);
    start(app, work, false, written, Some(going_on));
}

// ----------------------------------------------------------------------------
/// Those of `ids` in the vault.
fn present(app: &App, mut ids: Vec<Id>) -> Vec<Id> {
    ids.retain(|id| app.vault.index().entry(id).is_some());
    ids
}

// ----------------------------------------------------------------------------
/// The job's label: "Reading attachments · <email>".
fn label(email: &str) -> Text {
    Text::new("attachments.reading").arg("email", email)
}

// ----------------------------------------------------------------------------
/// The job of `read`, or of `go_on` with `going_on` and its journal, after
/// the documents `written`; `refused` as `Read` has it.
fn start(
    app: &mut App,
    work: ReadWork,
    refused: bool,
    written: Vec<Id>,
    going_on: Option<GoingOn>,
) {
    let total = work.ids.len();
    let job = app.start_job(&READ, label(&work.email), total);
    log::info!("Attachment read {job}: {total} files of {}", work.email);
    let mut queue = AiQueue::new(None, work.ids.iter().copied().collect());
    match going_on {
        Some(going_on) => {
            analysis::left_out(app.vault.index(), &going_on.out, &mut queue);
            app.keep_journal(job, going_on);
        }
        None => app.journal_job(job, Work::Read, &work),
    }
    let read = Read {
        email: work.email,
        refused,
        queue,
        counts: Counts::default(),
        written,
        then: work.then,
    };
    app.attachments.reads.insert(job, read);
    pump(app, job);
}

// ----------------------------------------------------------------------------
/// What reads a file while no model may.
fn without_model() -> Engine {
    let why = Text::new("reader.no_text");
    Engine::None { why }
}

// ----------------------------------------------------------------------------
/// Read the next document of the read `job`, or finish it if none is left: one
/// that may take a model with the model set now, unless the vault doesn't read
/// by itself; then, and where its classification keeps it from the model, what
/// can be read without one. A refused pick, the spend limit among it, pauses
/// the job. Documents that need nothing are counted on the way.
fn pump(app: &mut App, job: Id) {
    loop {
        let Some(read) = app.attachments.reads.get(&job) else {
            return;
        };
        if read.queue.is_busy() {
            return;
        }
        let Some(&id) = read.queue.front() else {
            return finish(app, job);
        };
        if app.job_rests(job) {
            return;
        }
        let step = step_of(app.vault.index(), &id);
        let Some(read) = app.attachments.reads.get_mut(&job) else {
            return;
        };
        let (kind, path, name) = match step {
            Step::Keep => {
                read.queue.skip();
                read.counts.kept += 1;
                continue;
            }
            Step::Unread => {
                read.queue.skip();
                read.counts.unread += 1;
                log::info!("Attachment read {job}: {id} left unread");
                continue;
            }
            Step::Encrypted => {
                read.queue.skip();
                read.counts.encrypted += 1;
                continue;
            }
            Step::Read { kind, path, name } => (kind, path, name),
        };
        let settings = app.settings.reading();
        let (mut engine, mut barred) = (without_model(), false);
        if kind.by_model() && settings.auto && !read.refused {
            let pick = settings.model.as_ref();
            let ai = match app.ai.choose(pick, reading(), DateTime::now()) {
                Ok(ai) => ai,
                Err(refusal) => return app.hold_job(job, refusal.text),
            };
            let local = ai::policy::is_local(ai.provider, &ai.address, &ai.model);
            let default = app.settings.classification();
            let entry = app.vault.index().entry(&id);
            if entry.is_some_and(|e| ai::policy::reads_whole(e.doc(), &default, local)) {
                read.queue.pick(Some(ai.choice()));
                engine = Engine::Ai(ai);
            } else {
                barred = true;
            }
        }
        read.queue.start();
        let (reader, used) = (engine.clone(), engine.clone());
        app.job_begun(job, Begun::of(id));
        return app.read_for_job(
            job,
            &engine,
            kind,
            move |cancel| {
                let data = std::fs::read(&path).map_err(|e| ReadError::File(e.into()))?;
                reader::read(&reader, cancel, &name, kind, data, |_| {})
            },
            move |app, result| on_read(app, job, id, (used, barred), result),
        );
    }
}

// ----------------------------------------------------------------------------
/// The document `id` was read with `engine`: write its text, or count the
/// failure; then the next. What takes a model where there was none is unread,
/// or `barred` from it by its classification. A failure that would meet every
/// document pauses the read, this one left for then (`ReadError::meets_all`).
/// Ignored if the read is gone (stopped).
fn on_read(
    app: &mut App,
    job: Id,
    id: Id,
    (engine, barred): (Engine, bool),
    result: Result<String, ReadError>,
) {
    let Some(read) = app.attachments.reads.get_mut(&job) else {
        return;
    };
    read.queue.end();
    if let Err(e) = &result
        && e.meets_all()
    {
        let why = e.words(&engine);
        read.queue.again(id);
        return app.hold_job(job, why);
    }
    if let Err(ReadError::File(e)) = &result {
        log::warn!("Attachment read {job}: could not read the file of {id}: {e}");
    }
    if matches!(engine, Engine::None { .. })
        && let Err(ReadError::Unreadable(_)) = &result
    {
        let counts = &mut read.counts;
        counts.barred += usize::from(barred);
        counts.unread += usize::from(!barred);
        app.job_done(job, Done::of(id));
        return pump(app, job);
    }
    let encrypted = matches!(result, Err(ReadError::Encrypted));
    let text = result.map_err(|e| e.words(&engine));
    let written = if encrypted {
        mark_encrypted(app, id).map(|()| false)
    } else {
        text.and_then(|text| write(app, id, text))
    };

    let mut done = Done::of(id);
    done.written = written == Ok(true);
    done.failed = written.is_err();
    app.job_done(job, done);
    let Some(read) = app.attachments.reads.get_mut(&job) else {
        return;
    };
    if written == Ok(true) {
        read.written.push(id);
    }
    let counts = &mut read.counts;
    match written {
        Ok(true) => counts.read += 1,
        Ok(false) if encrypted => {
            log::info!("Attachment read {job}: {id} is an encrypted PDF");
            counts.encrypted += 1;
        }
        Ok(false) => counts.kept += 1,
        Err(error) => {
            log::info!("Attachment read {job}: {id} failed: {error}");
            let title = app
                .vault
                .index()
                .entry(&id)
                .map(|e| e.doc().title().to_string());
            read.queue.fail(&title.unwrap_or_default(), error);
        }
    }
    let queue = &read.queue;
    let (account, done, total) = (queue.account(), queue.done(), queue.total());
    if let Some(account) = account.filter(|_| matches!(engine, Engine::Ai(_))) {
        // Saved per file, so a long read keeps what it spent.
        ai::account_used(app, account);
    }
    app.update_job(job, done, total);
    pump(app, job);
}

// ----------------------------------------------------------------------------
/// Write `text` as the body of `id`, while it is still empty: text typed
/// meanwhile stays. Whether it was written; a failed write in words.
fn write(app: &mut App, id: Id, text: String) -> Result<bool, Text> {
    let empty = app
        .vault
        .index()
        .get(&id)
        .map(|doc| doc.content().trim().is_empty());
    if empty != Some(true) {
        return Ok(false);
    }
    let outcome =
        app.edit_written(|index, changes| index.set_content(&id, format!("{text}\n"), changes));
    match outcome {
        Ok(_) => Ok(true),
        Err(e) => {
            log::warn!("Attachment read: {id} could not be written: {e}");
            Err(Text::new("item.write_failed"))
        }
    }
}

// ----------------------------------------------------------------------------
/// Mark the original of `id` as an encrypted PDF (`Original::encrypted`):
/// no model is sent it, and its body stays empty. A failed write in words.
fn mark_encrypted(app: &mut App, id: Id) -> Result<(), Text> {
    let outcome = app.edit_written(|index, changes| {
        index.edit(&id, changes, |doc| {
            if let Some(mut original) = doc.original().cloned() {
                original.encrypted = true;
                doc.set_original(original);
            }
        })
    });
    match outcome {
        Ok(_) => Ok(()),
        Err(e) => {
            log::warn!("Attachment read: {id} could not be marked encrypted: {e}");
            Err(Text::new("item.write_failed"))
        }
    }
}

// ----------------------------------------------------------------------------
/// Stop the read `job` (`jobs::stop` has cancelled its request): the file
/// being read and those waiting are left, and the job ends.
fn stop(app: &mut App, job: Id) {
    let Some(read) = app.attachments.reads.get_mut(&job) else {
        return;
    };
    read.queue.stop();
    log::info!("Attachment read {job}: stopped");
    finish(app, job);
}

// ----------------------------------------------------------------------------
/// The read `job` is done, stopped or off now: unless it was stopped, the
/// analysis it was handed starts; then the job ends with its summary, records
/// what it spent, and tells the failures in one notice.
fn finish(app: &mut App, job: Id) {
    let Some(read) = app.attachments.reads.remove(&job) else {
        return;
    };
    // Handed on first, so that the analysis's journal is written before
    // this one goes (`journal.rs`).
    if !app.job_stopping(job) {
        let then = read.then.with_read(read.written);
        app.hand_over(job, |app| analysis::analyse(app, then));
    }
    app.end_job_with(job, read.counts.summary(&read.queue), None);
    if let Some(account) = read.queue.account() {
        ai::account_used(app, account);
    }
    let label = label(&read.email);
    if read.counts.barred > 0 {
        let notice = Text::new("job.notice").arg("job", label.clone());
        app.notice(notice.arg("text", ai::policy::kept_from(read.counts.barred)));
    }
    if let Some(notice) = read.queue.failures(label, Text::new("ai.failed.files")) {
        app.notice(notice);
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;
    use std::fs;
    use std::sync::{Arc, Mutex};

    use serde_json::{Value, json};

    use super::*;
    use crate::feature_settings::{Analysis, ModelChoice, Reading};
    use crate::testing::{FakeOllama, Harness, TestPage, encrypted, parse, pdf_of, shown, words};

    const OLLAMA_ID: &str = "01a0e1cc-a24c-7490-82fe-e75669985b70";
    const SCAN: &str = "01a0e1cc-a24c-7490-82fe-e75669985b71";
    const NOTES: &str = "01a0e1cc-a24c-7490-82fe-e75669985b72";
    const BILL: &str = "01a0e1cc-a24c-7490-82fe-e75669985b73";
    const ZIP: &str = "01a0e1cc-a24c-7490-82fe-e75669985b74";
    const TYPED: &str = "01a0e1cc-a24c-7490-82fe-e75669985b75";
    const EMAIL: &str = "01a0e1cc-a24c-7490-82fe-e75669985b76";

    // ------------------------------------------------------------------------
    /// An attachment document `id` in `Attachments/` with the original
    /// `file`, which came as `name`, and the body `body`.
    fn attachment(id: &str, file: &str, name: &str, body: &str) -> (String, String) {
        let text = format!(
            "---\nid: {id}\ntitle: {name}\ndocument:\n  original:\n    file: {file}\n    name: {name}\n    size: 4\n---\n{body}"
        );
        (format!("Attachments/{file}.md"), text)
    }

    // ------------------------------------------------------------------------
    /// A vault with an Ollama account at `address` offering `m`, an email,
    /// and the attachments: a scan (an image), notes (text), a bill (a PDF
    /// with a text layer), an archive, and a document with text typed into
    /// it.
    fn with_attachments(name: &str, address: &str) -> Harness {
        let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
        let email = format!(
            "---\nid: {EMAIL}\ntitle: Abschlag\nemail:\n  from: a@x\n---\nYour bill is attached.\n"
        );
        let mut files = vec![
            (".avelor/accounts/ollama.yaml".to_string(), account),
            ("Email/a.md".to_string(), email),
        ];
        let originals = [
            (SCAN, "scan.jpg", "Scan.JPG", ""),
            (NOTES, "notes.txt", "Notes.txt", ""),
            (BILL, "bill.pdf", "Bill.pdf", ""),
            (ZIP, "photos.zip", "Photos.zip", ""),
            (TYPED, "typed.jpg", "Typed.jpg", "Typed by hand.\n"),
        ];
        for (id, file, name, body) in originals {
            files.push(attachment(id, file, name, body));
            files.push((format!("Attachments/{file}"), "Gr\u{fc}\u{df}e".to_string()));
        }
        let h = Harness::with_vault(name, &files);
        let lines = ["Stadtwerke Rechnung Nr. 4711", "Betrag: 42,00 EUR"];
        let bill = pdf_of(&[TestPage::Text(&lines)]);
        fs::write(h.vault().join("Attachments/bill.pdf"), bill).unwrap();
        h
    }

    // ------------------------------------------------------------------------
    fn pick() -> ModelChoice {
        ModelChoice {
            account: Id::parse(OLLAMA_ID).unwrap(),
            model: "m".into(),
        }
    }

    // ------------------------------------------------------------------------
    fn ids(list: &[&str]) -> Vec<Id> {
        list.iter().map(|id| Id::parse(id).unwrap()).collect()
    }

    // ------------------------------------------------------------------------
    fn of<'a>(sent: &'a [Value], ev: &str) -> Vec<&'a Value> {
        sent.iter()
            .filter(|m| m["ev"] == ev)
            .map(|m| &m["data"])
            .collect()
    }

    // ------------------------------------------------------------------------
    fn jan() -> String {
        "jan@example.com".to_string()
    }

    // ------------------------------------------------------------------------
    /// `super::read` in a vault that reads by itself with `pick`, and
    /// analyses as `then` says, not without it.
    fn read(
        app: &mut App,
        ids: Vec<Id>,
        pick: Option<&ModelChoice>,
        then: Option<(Batch, Analysis)>,
    ) {
        let (batch, analysis) = then.unzip();
        set_reading(app, pick);
        app.settings.set_analysis(analysis.unwrap_or_default());
        let none = || Batch::email(jan(), Vec::new(), Vec::new());
        super::read(app, jan(), ids, batch.unwrap_or_else(none));
    }

    // ------------------------------------------------------------------------
    /// The vault reads by itself, with `pick`.
    fn set_reading(app: &mut App, pick: Option<&ModelChoice>) {
        app.settings.set_reading(Reading {
            auto: true,
            model: pick.cloned(),
        });
    }

    // ------------------------------------------------------------------------
    /// What the page got until `jobs` jobs ended, parsed.
    fn until_done(h: &mut Harness, jobs: usize) -> Vec<Value> {
        let ended = |sent: &[String]| {
            let done = sent.iter().filter(|m| m.contains(r#""state":"done""#));
            done.count() >= jobs
        };
        parse(&h.wait_for(ended))
    }

    // ------------------------------------------------------------------------
    fn body(h: &Harness, file: &str) -> String {
        let text = fs::read_to_string(h.vault().join("Attachments").join(file)).unwrap();
        text.split_once("\n---\n").unwrap().1.to_string()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_a_document_takes_goes_by_its_body_and_its_file() {
        let mut doc = Document::create(
            Default::default(),
            av_vault::envelope::Source::Created(Default::default()),
            "Bill".into(),
            Vec::new(),
            av_vault::document::FileFormat::Markdown,
        );
        let path = PathBuf::from("bill.pdf");
        assert_eq!(step_for(None, None), Step::Keep);
        assert_eq!(
            step_for(Some(&doc), Some(path.clone())),
            Step::Unread,
            "no original"
        );
        let original = |name: &str| av_vault::envelope::Original {
            file: Some("bill.pdf".into()),
            name: Some(name.into()),
            size: Some(4),
            ..Default::default()
        };
        doc.set_original(original("Rechnung.pdf"));
        assert_eq!(step_for(Some(&doc), None), Step::Unread, "no file");
        let read = Step::Read {
            kind: Kind::Pdf,
            path: path.clone(),
            name: "Rechnung.pdf".into(),
        };
        assert_eq!(step_for(Some(&doc), Some(path.clone())), read);
        let mut marked = original("Rechnung.pdf");
        marked.encrypted = true;
        doc.set_original(marked);
        assert_eq!(step_for(Some(&doc), Some(path.clone())), Step::Encrypted);
        doc.set_original(original("Rechnung.zip"));
        assert_eq!(step_for(Some(&doc), Some(path.clone())), Step::Unread);
        doc.set_original(original("Rechnung.txt"));
        let Step::Read { kind, .. } = step_for(Some(&doc), Some(path.clone())) else {
            panic!("a text file is read");
        };
        assert_eq!(kind, Kind::Plain);
        doc.set_content("Typed.\n".into());
        assert_eq!(step_for(Some(&doc), Some(path)), Step::Keep);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_read_writes_the_text_into_empty_bodies_then_analyses_the_mails_and_them() {
        let analysis = r#"{"type": "notification", "title": "Abschlag Oktober"}"#;
        let document = r#"{"title": "Stadtwerke Rechnung", "date": "2020-03-01", "type": "Bill"}"#;
        let address = FakeOllama::new(&["m"])
            .answering_in_turn(&["# Rechnung\n\n42,00 EUR", analysis, document])
            .start();
        let mut h = with_attachments("attachments-read", &address);
        let then = Analysis {
            auto: true,
            model: Some(pick()),
            ..Analysis::default()
        };
        let all = ids(&[SCAN, NOTES, BILL, ZIP, TYPED]);
        read(
            &mut h.app,
            all,
            Some(&pick()),
            Some((Batch::email(jan(), ids(&[EMAIL]), Vec::new()), then)),
        );
        let sent = until_done(&mut h, 2);

        let jobs = of(&sent, "job");
        assert_eq!(
            shown(&jobs[0]["label"]),
            "Reading attachments · jan@example.com"
        );
        let notes: Vec<String> = jobs.iter().map(|j| shown(&j["summary"])).collect();
        assert!(
            notes.contains(&"3 read · 1 unread · 1 unchanged".to_string()),
            "{notes:?}"
        );
        assert!(
            notes.contains(&"4 analysed".to_string()),
            "the email, then the three attachments read: {notes:?}"
        );
        assert!(of(&sent, "notice").is_empty(), "{sent:?}");

        assert_eq!(body(&h, "scan.jpg.md"), "# Rechnung\n\n42,00 EUR\n");
        let scan = fs::read_to_string(h.vault().join("Attachments/scan.jpg.md")).unwrap();
        assert!(scan.contains("title: Stadtwerke Rechnung"), "{scan}");
        assert!(scan.contains("date: 2020-03-01T12:00:00Z"), "{scan}");
        assert!(scan.contains("type: bill"), "{scan}");
        let typed = fs::read_to_string(h.vault().join("Attachments/typed.jpg.md")).unwrap();
        assert!(
            typed.contains("title: Typed.jpg"),
            "not read, not analysed: {typed}"
        );
        assert_eq!(body(&h, "notes.txt.md"), "Gr\u{fc}\u{df}e\n");
        let bill = body(&h, "bill.pdf.md");
        assert!(
            bill.starts_with("Stadtwerke Rechnung Nr. 4711")
                && bill.contains("\nBetrag: 42,00 EUR"),
            "from its text layer, without a request: {bill}"
        );
        assert_eq!(body(&h, "photos.zip.md"), "");
        assert_eq!(body(&h, "typed.jpg.md"), "Typed by hand.\n");
        let email = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
        assert!(email.contains("title: Abschlag Oktober"), "{email}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_read_paused_by_its_server_goes_on_to_the_analysis() {
        let mut h = with_attachments("attachments-paused", "http://127.0.0.1:9");
        let then = Analysis {
            auto: true,
            model: Some(pick()),
            ..Analysis::default()
        };
        let emails = Batch::email(jan(), ids(&[EMAIL]), Vec::new());
        read(
            &mut h.app,
            ids(&[NOTES, SCAN]),
            Some(&pick()),
            Some((emails, then)),
        );
        let paused = |sent: &[String]| sent.iter().any(|m| m.contains(r#""state":"paused""#));
        let sent = parse(&h.wait_for(paused));
        let job = (*of(&sent, "job").last().unwrap()).clone();
        assert_eq!((&job["done"], &job["total"]), (&json!(1), &json!(2)));
        assert_eq!(body(&h, "scan.jpg.md"), "");

        let analysis = r#"{"type": "notification", "title": "Abschlag Oktober"}"#;
        let address = FakeOllama::new(&["m"])
            .answering_in_turn(&["# Rechnung", analysis])
            .start();
        let set = h
            .app
            .ai
            .update(pick().account, |s| s.address = Some(address));
        set.unwrap();
        h.call("resume_job", json!({ "id": job["id"] }));
        until_done(&mut h, 2);
        assert_eq!(body(&h, "scan.jpg.md"), "# Rechnung\n");
        let email = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
        assert!(email.contains("title: Abschlag Oktober"), "{email}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_read_left_at_a_vault_switch_goes_on_with_the_texts_it_wrote() {
        let mut h = with_attachments("attachments-journal", "http://127.0.0.1:9");
        let then = Analysis {
            auto: true,
            model: Some(pick()),
            ..Analysis::default()
        };
        let emails = Batch::email(jan(), ids(&[EMAIL]), Vec::new());
        let files = ids(&[NOTES, SCAN]);
        read(&mut h.app, files, Some(&pick()), Some((emails, then)));
        let paused = |sent: &[String]| sent.iter().any(|m| m.contains(r#""state":"paused""#));
        h.wait_for(paused);
        assert_eq!(body(&h, "notes.txt.md"), "Gr\u{fc}\u{df}e\n");

        let analysis = r#"{"type": "notification", "title": "Abschlag Oktober"}"#;
        let requests = Arc::new(Mutex::new(Vec::new()));
        let address = FakeOllama::new(&["m"])
            .answering_in_turn(&["# Rechnung", analysis])
            .recording(&requests)
            .start();
        let set = h
            .app
            .ai
            .update(pick().account, |s| s.address = Some(address));
        set.unwrap();
        h.reopen_until(Harness::analysed);
        assert_eq!(body(&h, "scan.jpg.md"), "# Rechnung\n");
        let email = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
        assert!(email.contains("title: Abschlag Oktober"), "{email}");
        let requests = requests.lock().unwrap().to_vec();
        let asked = |text: &str| requests.iter().any(|r| r.to_string().contains(text));
        assert!(asked("Gr\u{fc}\u{df}e"), "the notes read before the switch");
        assert!(h.journals().is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_pdfs_scans_are_read_page_by_page_and_its_text_pages_as_they_are() {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let address = FakeOllama::new(&["m"])
            .answering_in_turn(&["Seite eins", "Seite zwei"])
            .recording(&requests)
            .start();
        let h = with_attachments("attachments-pdf-pages", &address);
        let lines = ["Zwischenblatt: die Anlagen zum Mietvertrag folgen."];
        let pages = [
            TestPage::Scan(b"\xff\xd8 page one"),
            TestPage::Text(&lines),
            TestPage::Scan(b"\xff\xd8 page two"),
        ];
        fs::write(h.vault().join("Attachments/bill.pdf"), pdf_of(&pages)).unwrap();
        let mut h = h;
        read(&mut h.app, ids(&[BILL]), Some(&pick()), None);
        let sent = until_done(&mut h, 1);

        assert!(of(&sent, "notice").is_empty(), "{sent:?}");
        assert_eq!(
            body(&h, "bill.pdf.md"),
            "Seite eins\n\nZwischenblatt: die Anlagen zum Mietvertrag folgen.\n\nSeite zwei\n"
        );
        let requests = requests.lock().unwrap();
        assert_eq!(requests.len(), 2);
        for request in requests.iter() {
            let asked = &request["messages"][1];
            assert_eq!(asked["content"], "Transcribe this page.");
            assert_eq!(asked["images"].as_array().map(Vec::len), Some(1));
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_encrypted_pdf_is_marked_and_sent_to_no_model() {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let address = FakeOllama::new(&["m"]).recording(&requests).start();
        let h = with_attachments("attachments-pdf-encrypted", &address);
        let lines = ["Kontoauszug Nr. 10 vom 30.10.2026 mit allen Buchungen"];
        let pdf = encrypted(pdf_of(&[TestPage::Text(&lines)]));
        fs::write(h.vault().join("Attachments/bill.pdf"), pdf).unwrap();
        let mut h = h;
        read(&mut h.app, ids(&[BILL]), Some(&pick()), None);
        let sent = until_done(&mut h, 1);

        let notes: Vec<String> = of(&sent, "job")
            .into_iter()
            .map(|j| shown(&j["summary"]))
            .collect();
        assert!(notes.contains(&"1 encrypted".to_string()), "{notes:?}");
        assert!(of(&sent, "notice").is_empty(), "{sent:?}");
        assert!(requests.lock().unwrap().is_empty());
        let bill = fs::read_to_string(h.vault().join("Attachments/bill.pdf.md")).unwrap();
        assert!(bill.contains("    encrypted: true\n"), "{bill}");
        assert_eq!(body(&h, "bill.pdf.md"), "");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_refused_pick_reads_nothing_and_still_analyses() {
        let address = FakeOllama::new(&["m"])
            .replying(&[r#"{"type": "notification", "title": "Abschlag Oktober"}"#])
            .start();
        let mut h = with_attachments("attachments-refused", &address);
        let then = Analysis {
            auto: true,
            model: Some(pick()),
            ..Analysis::default()
        };
        read(
            &mut h.app,
            ids(&[SCAN]),
            None,
            Some((Batch::email(jan(), ids(&[EMAIL]), Vec::new()), then)),
        );
        let sent = until_done(&mut h, 1);

        let jobs = of(&sent, "job");
        assert_eq!(
            shown(&jobs[0]["label"]),
            "Analysing email · jan@example.com"
        );
        let notices = of(&sent, "notice");
        assert_eq!(
            shown(&notices[0]["text"]),
            "Reading attachments · jan@example.com: For reading scans and attachments, pick a model."
        );
        assert_eq!(body(&h, "scan.jpg.md"), "");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn counts_read_well() {
        let counts = Counts {
            read: 3,
            unread: 1,
            encrypted: 1,
            kept: 2,
            barred: 0,
        };
        let mut queue = AiQueue::new(None, VecDeque::new());
        assert_eq!(words(&Counts::default().summary(&queue)), "nothing to read");
        queue.fail("scan.jpg", Text::new("reader.no_text"));
        assert_eq!(
            words(&counts.summary(&queue)),
            "3 read · 1 failed · 1 unread · 1 encrypted · 2 unchanged"
        );
    }

    // ------------------------------------------------------------------------
    /// A read of two files whose second, a scan, waits for a server out of
    /// reach, one email to analyse after it: its vault and job. The server is
    /// at `address` from now on, and offers `m` and `n`.
    fn paused_then_at(name: &str, address: String) -> (Harness, Value) {
        let mut h = with_attachments(name, "http://127.0.0.1:9");
        let then = Analysis {
            auto: true,
            model: Some(pick()),
            ..Analysis::default()
        };
        let emails = Batch::email(jan(), ids(&[EMAIL]), Vec::new());
        read(
            &mut h.app,
            ids(&[NOTES, SCAN]),
            Some(&pick()),
            Some((emails, then)),
        );
        let paused = |sent: &[String]| sent.iter().any(|m| m.contains(r#""state":"paused""#));
        let sent = parse(&h.wait_for(paused));
        let job = of(&sent, "job").last().unwrap()["id"].clone();
        let set = h.app.ai.update(pick().account, |s| {
            s.address = Some(address);
            s.offered = vec!["m".to_string(), "n".to_string()];
        });
        set.unwrap();
        (h, job)
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_model_switched_while_paused_reads_the_rest() {
        for restart in [false, true] {
            let analysis = r#"{"type": "notification", "title": "Abschlag Oktober"}"#;
            let requests = Arc::new(Mutex::new(Vec::new()));
            let address = FakeOllama::new(&["m", "n"])
                .answering_in_turn(&["# Rechnung", analysis])
                .recording(&requests)
                .start();
            let name = format!("attachments-switched-{restart}");
            let (mut h, job) = paused_then_at(&name, address);
            let mut other = pick();
            other.model = "n".to_string();
            set_reading(&mut h.app, Some(&other));
            if restart {
                h.reopen_until(Harness::analysed);
            } else {
                h.call("resume_job", json!({ "id": job }));
                until_done(&mut h, 2);
            }
            assert_eq!(body(&h, "scan.jpg.md"), "# Rechnung\n");
            let requests = requests.lock().unwrap();
            // The last one, as `n` is unloaded before it.
            assert_eq!(requests[0]["model"], "n", "the scan: {restart}");
            let last = requests.last().unwrap();
            assert_eq!(last["model"], "m", "the analysis: {restart}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_read_switched_off_while_paused_still_hands_its_emails_on() {
        let analysis = r#"{"type": "notification", "title": "Abschlag Oktober"}"#;
        let address = FakeOllama::new(&["m"]).replying(&[analysis]).start();
        let (mut h, job) = paused_then_at("attachments-off", address);
        h.app.settings.set_reading(Reading::default());
        let sent = parse(&h.call_until("resume_job", json!({ "id": job }), Harness::analysed));
        let summaries: Vec<String> = of(&sent, "job")
            .iter()
            .map(|job| shown(&job["summary"]))
            .collect();
        assert!(
            summaries.contains(&"1 read \u{b7} 1 unread".to_string()),
            "{summaries:?}"
        );
        assert_eq!(body(&h, "scan.jpg.md"), "", "not read");
        let email = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
        assert!(email.contains("title: Abschlag Oktober"), "{email}");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_needs_no_model_is_read_without_one() {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let address = FakeOllama::new(&["m"]).recording(&requests).start();
        for refused in [false, true] {
            let name = format!("attachments-no-model-{refused}");
            let mut h = with_attachments(&name, &address);
            // Off with a pick that works, or on without one.
            h.app.settings.set_reading(Reading {
                auto: refused,
                model: (!refused).then(pick),
            });
            let none = Batch::email(jan(), Vec::new(), Vec::new());
            super::read(&mut h.app, jan(), ids(&[SCAN, NOTES, BILL]), none);
            let sent = until_done(&mut h, 1);
            let job = shown(&of(&sent, "job").last().unwrap()["summary"]);
            assert_eq!(job, "2 read \u{b7} 1 unread", "refused: {refused}");
            assert_eq!(of(&sent, "notice").len(), usize::from(refused), "{sent:?}");
            assert_eq!(body(&h, "scan.jpg.md"), "");
            assert_eq!(body(&h, "notes.txt.md"), "Gr\u{fc}\u{df}e\n");
            assert!(body(&h, "bill.pdf.md").contains("Betrag: 42,00 EUR"));
        }
        assert!(requests.lock().unwrap().is_empty());
    }
}
