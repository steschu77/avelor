//! Files the user picks, each imported at once as a document of its own
//! (import.md#files).

use std::path::{Path, PathBuf};

use av_utils::datetime::DateTime;
use av_utils::id::Id;
use av_utils::sha256::sha256_hex;
use av_vault::document::{Document, FileFormat};
use av_vault::envelope::{Document as DocumentRole, Roles, Scan, Source};
use av_vault::schema::layout;
use av_vault::shared::OneOrMany;
use serde::Deserialize;
use serde_json::json;

use crate::app::App;
use crate::email::{EmailFile, Keep, folder_paths, write_email};
use crate::feature_settings::AttachmentSettings;
use crate::jobs::{Answer, JobKind, Wrote};
use crate::protocol::Req;
use crate::reader::Kind;
use crate::texts::{self, Text};
use crate::watches::FolderFile;
use crate::{attachments, sys};

/// The files the dialog offers: what the reader takes as scans and PDFs, and
/// emails.
const PATTERNS: &str = "*.pdf;*.jpg;*.jpeg;*.png;*.webp;*.gif;*.eml";

// ----------------------------------------------------------------------------
/// The import of picked files; stopped, it ends after the file under way.
pub static IMPORT: JobKind = JobKind {
    name: "File import",
    vault_bound: true,
    stop: Some(|_, _| {}),
    resume: None,
};

// ----------------------------------------------------------------------------
/// `import_files`' args.
#[derive(Deserialize)]
pub(crate) struct FilesRequest {
    /// The topics the documents and emails go into.
    #[serde(default)]
    topics: Vec<Id>,
    /// Import what `pick_files` kept, without a dialog.
    #[serde(default)]
    picked: bool,
}

// ----------------------------------------------------------------------------
/// An import under way: the files left, and what became of the others.
struct FileImport {
    req: Req,
    topics: Vec<Id>,
    /// Which of the emails' attachments are saved.
    keep: Keep,
    left: std::vec::IntoIter<PathBuf>,
    total: usize,
    /// The new documents and emails, in the files' order.
    imported: Vec<Id>,
    /// Those of `imported` that are emails.
    emails: Vec<Id>,
    /// The new documents of the emails' attachments.
    attachments: Vec<Id>,
    /// How many attachments couldn't be written.
    attachments_failed: usize,
    /// The entities of the files that were in the vault already.
    known: Vec<Id>,
    /// The files not imported, each with why.
    problems: Vec<Text>,
}

// ----------------------------------------------------------------------------
/// A picked file as it was read.
enum Picked {
    Scan(ScanFile),
    Email(EmailFile),
}

// ----------------------------------------------------------------------------
/// A PDF or an image: its name, when it was made, and its bytes with their
/// SHA-256.
struct ScanFile {
    name: String,
    taken: DateTime,
    bytes: Vec<u8>,
    hash: String,
}

// ----------------------------------------------------------------------------
/// The dialog for the files to import; empty if it was cancelled.
fn ask_files(owner: &sys::Owner) -> Vec<PathBuf> {
    let title = texts::text("files.pick");
    sys::pick_files(owner, title, texts::text("files.kinds"), PATTERNS)
}

// ----------------------------------------------------------------------------
/// `pick_files {}`: let the user pick files, which the next `import_files
/// {picked: true}` imports. Answers `{n}`, how many, 0 if the dialog was
/// cancelled; the page doesn't get their paths.
pub fn pick_files(app: &mut App, req: Req) {
    app.on_ui(ask_files, move |app, paths| keep_picked(app, req, paths));
}

// ----------------------------------------------------------------------------
pub(super) fn keep_picked(app: &mut App, req: Req, paths: Vec<PathBuf>) {
    req.ok(json!({ "n": paths.len() }));
    app.scans.picked = paths;
}

// ----------------------------------------------------------------------------
/// `import_files {topics?, picked?}`: let the user pick files, or take those
/// picked before (`pick_files`), once, and import each (`import_paths`).
/// Answers `{imported: []}` if there are none.
pub fn import_files(app: &mut App, req: Req, request: FilesRequest) {
    let FilesRequest { topics, picked } = request;
    if picked {
        let paths = std::mem::take(&mut app.scans.picked);
        return import_paths(app, req, paths, topics, Keep::All);
    }
    app.on_ui(ask_files, move |app, paths| {
        import_paths(app, req, paths, topics, Keep::All);
    });
}

// ----------------------------------------------------------------------------
/// `email_folder_import`'s args.
#[derive(Deserialize)]
pub(crate) struct FolderImport {
    folder: Id,
    files: Vec<String>,
    /// Which attachments are saved; absent: none.
    #[serde(default)]
    attachments: Option<AttachmentSettings>,
    #[serde(default)]
    topics: Vec<Id>,
}

// ----------------------------------------------------------------------------
/// `email_folder_import {folder, files, attachments?, topics?}`: import the
/// emails `files` of a picked folder (`folder_paths`) into `topics`, with the
/// attachments wanted, as `import_files` does.
pub fn email_folder_import(app: &mut App, req: Req, request: FolderImport) {
    let paths = match folder_paths(app, request.folder, &request.files) {
        Ok(paths) => paths,
        Err(e) => return req.err(e),
    };
    let wanted = request.attachments.filter(|a| a.enabled);
    let keep = wanted.map_or(Keep::Nothing, Keep::Matching);
    import_paths(app, req, paths, request.topics, keep);
}

// ----------------------------------------------------------------------------
/// Import each of `paths` into `topics`, as a job, "Importing files": an email
/// with the attachments `keep` wants, any other as a document with the file
/// beside it. One in the vault already, by its content or its Message-ID, is
/// left out. Answers `{imported}`, the ids of the new documents and emails, once
/// all are written; then they are read and analysed as the vault is set
/// (`attachments::read_files`).
pub(super) fn import_paths(
    app: &mut App,
    req: Req,
    paths: Vec<PathBuf>,
    topics: Vec<Id>,
    keep: Keep,
) {
    if paths.is_empty() {
        return req.ok(json!({ "imported": [] }));
    }
    let total = paths.len();
    let job = app.start_job(&IMPORT, Text::new("files.importing"), total);
    let import = FileImport {
        req,
        topics,
        keep,
        left: paths.into_iter(),
        total,
        imported: Vec::new(),
        emails: Vec::new(),
        attachments: Vec::new(),
        attachments_failed: 0,
        known: Vec::new(),
        problems: Vec::new(),
    };
    next(app, job, import);
}

// ----------------------------------------------------------------------------
/// Import the next file of `import`, read on a worker, or end the job `job`
/// if none is left or it was stopped.
fn next(app: &mut App, job: Id, mut import: FileImport) {
    let path = if app.job_stopping(job) {
        None
    } else {
        import.left.next()
    };
    let Some(path) = path else {
        return finish(app, job, import);
    };
    app.update_job(job, import.total - import.left.len() - 1, import.total);
    let keep = import.keep.clone();
    app.run_job(
        job,
        move |_| {
            let name = path.file_name().unwrap_or_default();
            let name = name.to_string_lossy().into_owned();
            (read_file(&path, &name, &keep), name)
        },
        move |app, (read, name)| {
            if !app.job_stopping(job) {
                if let Err(why) = read.and_then(|file| write(app, &mut import, file)) {
                    log::info!("File import {job}: {name} not imported: {why}");
                    let text = Text::new("files.problem").arg("file", name);
                    import.problems.push(text.arg("problem", why));
                }
            }
            next(app, job, import);
        },
    );
}

// ----------------------------------------------------------------------------
/// The file at `path`, called `name`, an email with the attachments `keep`
/// wants; or why it can't be imported.
fn read_file(path: &Path, name: &str, keep: &Keep) -> Result<Picked, Text> {
    let kind = Kind::of(name);
    if !matches!(kind, Some(Kind::Pdf | Kind::Image | Kind::Email)) {
        return Err(Text::new("files.other_type"));
    }
    let folder = path.parent().unwrap_or(Path::new(""));
    let read = FolderFile::read(folder, name)
        .and_then(|file| Ok((file.taken, std::fs::read(path)?)))
        .map_err(|e| {
            log::warn!("File import: could not read {}: {e}", path.display());
            Text::new("reader.unread")
        });
    let (taken, bytes) = read?;
    if kind == Some(Kind::Email) {
        let email = EmailFile::parse(&bytes, taken, keep);
        return email
            .map(Picked::Email)
            .ok_or_else(|| Text::new("files.no_email"));
    }
    Ok(Picked::Scan(ScanFile {
        name: name.to_string(),
        taken,
        hash: sha256_hex(&bytes),
        bytes,
    }))
}

// ----------------------------------------------------------------------------
/// Write `file` into the vault, unless it has it, and note in `import` what
/// became of it.
fn write(app: &mut App, import: &mut FileImport, file: Picked) -> Result<(), Text> {
    let (id, new) = match file {
        Picked::Scan(file) => write_scan(app, &import.topics, file)?,
        Picked::Email(file) => {
            let (id, saved) = write_email(app, &import.topics, file).map_err(|e| {
                log::warn!("File import: could not write the email: {e}");
                Text::new("files.email_failed")
            })?;
            let new = saved.is_some();
            if let Some(saved) = saved {
                import.emails.push(id);
                import.attachments.extend(saved.created);
                import.attachments_failed += saved.failed;
            }
            (id, new)
        }
    };
    if new {
        import.imported.push(id);
    } else {
        import.known.push(id);
    }
    Ok(())
}

// ----------------------------------------------------------------------------
/// Write the document of `file` in `topics`, without text yet, and whether
/// it is new: the one that has the file already, if the vault does.
fn write_scan(app: &mut App, topics: &[Id], file: ScanFile) -> Result<(Id, bool), Text> {
    let index = app.vault.index();
    if let Some(id) = index.scan_hashes().get(file.hash.as_str()) {
        return Ok((*id, false));
    }
    let roles = Roles {
        document: Some(DocumentRole::default()),
        ..Default::default()
    };
    let source = Source::Scan(Scan {
        origin: OneOrMany::One(file.name.clone()),
        hash: OneOrMany::One(file.hash),
        ..Scan::default()
    });
    let title = String::new();
    let topics = topics.to_vec();
    let document = Document::create(
        roles,
        source,
        title,
        topics,
        FileFormat::Markdown,
        file.taken,
    );
    let folder = Path::new(layout::SCANS);
    let written = app.edit(|index, changes| {
        index.create_with_original(document, folder, &file.name, &file.bytes, changes)
    });
    written.map(|id| (id, true)).map_err(|e| {
        log::warn!("File import: could not write the document: {e}");
        Text::new("scans.write_failed")
    })
}

// ----------------------------------------------------------------------------
/// End the job `job` with what became of its files, told in the status bar,
/// and have what came in read and analysed, unless it was stopped.
fn finish(app: &mut App, job: Id, import: FileImport) {
    let FileImport {
        req,
        imported,
        emails,
        attachments,
        attachments_failed,
        known,
        problems,
        ..
    } = import;
    let mut documents = imported.clone();
    documents.retain(|id| !emails.contains(id));
    let mut summary: Vec<Text> = [
        (emails.len(), Text::new("count.emails")),
        (documents.len(), Text::new("count.documents")),
        (attachments.len(), Text::new("email.count.attachments")),
        (
            attachments_failed,
            Text::new("email.count.attachments_failed"),
        ),
        (known.len(), Text::new("files.known")),
    ]
    .into_iter()
    .filter(|(n, _)| *n > 0)
    .map(|(n, text)| text.arg("n", n))
    .collect();
    let done = if imported.is_empty() {
        Text::new("files.none_imported")
    } else {
        Text::new("files.imported")
    };
    let wrote = match (&imported[..], &known[..]) {
        ([id], _) => Wrote::One(*id),
        ([_, _, ..], _) => Wrote::Of("files".to_string()),
        ([], [id]) if problems.is_empty() => Wrote::One(*id),
        ([], _) if !problems.is_empty() => Wrote::Failed,
        ([], _) => Wrote::Nothing,
    };
    summary.extend(problems);
    let stopped = app.job_stopping(job);
    app.end_job_with(job, summary, Some(Answer { done, wrote }));
    req.ok(json!({ "imported": imported }));
    if !stopped {
        documents.extend(attachments);
        attachments::read_files(app, documents, emails);
    }
}
