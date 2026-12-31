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
use crate::jobs::{Answer, JobKind, Wrote};
use crate::protocol::Req;
use crate::reader::Kind;
use crate::texts::{self, Text};
use crate::watches::FolderFile;
use crate::{attachments, sys};

/// The files the dialog offers: what the reader takes as scans and PDFs.
const PATTERNS: &str = "*.pdf;*.jpg;*.jpeg;*.png;*.webp;*.gif";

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
    /// The projects the documents go into.
    #[serde(default)]
    projects: Vec<Id>,
}

// ----------------------------------------------------------------------------
/// An import under way: the files left, and what became of the others.
struct FileImport {
    req: Req,
    projects: Vec<Id>,
    left: std::vec::IntoIter<PathBuf>,
    total: usize,
    imported: Vec<Id>,
    /// The documents of the files that were in the vault already.
    known: Vec<Id>,
    /// The files not imported, each with why.
    problems: Vec<Text>,
}

// ----------------------------------------------------------------------------
/// A file as it was picked: its name, when it was made, and its bytes with
/// their SHA-256.
struct PickedFile {
    name: String,
    taken: DateTime,
    bytes: Vec<u8>,
    hash: String,
}

// ----------------------------------------------------------------------------
/// `import_files {projects?}`: let the user pick files, and import each
/// (`import`). Answers `{imported: []}` if the dialog was cancelled.
pub fn import_files(app: &mut App, req: Req, request: FilesRequest) {
    app.on_ui(
        |owner| {
            let title = texts::text("files.pick");
            sys::pick_files(owner, title, texts::text("files.kinds"), PATTERNS)
        },
        move |app, picked| import(app, req, picked, request.projects),
    );
}

// ----------------------------------------------------------------------------
/// Import each of `paths` as a document in `projects` with the file beside it,
/// as a job, "Importing files"; one in the vault already, by its content, is
/// left out. Answers `{imported}`, the new documents' ids, once all are
/// written; then they are read and analysed as the vault is set
/// (`attachments::read_files`).
pub(super) fn import(app: &mut App, req: Req, paths: Vec<PathBuf>, projects: Vec<Id>) {
    if paths.is_empty() {
        return req.ok(json!({ "imported": [] }));
    }
    let total = paths.len();
    let job = app.start_job(&IMPORT, Text::new("files.importing"), total);
    let import = FileImport {
        req,
        projects,
        left: paths.into_iter(),
        total,
        imported: Vec::new(),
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
    app.run_job(
        job,
        move |_| {
            let name = path.file_name().unwrap_or_default();
            let name = name.to_string_lossy().into_owned();
            (read_file(&path, &name), name)
        },
        move |app, (read, name)| {
            if !app.job_stopping(job) {
                let written = read.and_then(|file| write(app, &import.projects, file));
                match written {
                    Ok((id, true)) => import.imported.push(id),
                    Ok((id, false)) => import.known.push(id),
                    Err(why) => {
                        log::info!("File import {job}: {name} not imported: {why}");
                        let text = Text::new("files.problem").arg("file", name);
                        import.problems.push(text.arg("problem", why));
                    }
                }
            }
            next(app, job, import);
        },
    );
}

// ----------------------------------------------------------------------------
/// The file at `path`, called `name`; or why it can't be imported.
fn read_file(path: &Path, name: &str) -> Result<PickedFile, Text> {
    if !matches!(Kind::of(name), Some(Kind::Pdf | Kind::Image)) {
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
    Ok(PickedFile {
        name: name.to_string(),
        taken,
        hash: sha256_hex(&bytes),
        bytes,
    })
}

// ----------------------------------------------------------------------------
/// Write the document of `file` in `projects`, without text yet, and whether
/// it is new: the one that has the file already, if the vault does.
fn write(app: &mut App, projects: &[Id], file: PickedFile) -> Result<(Id, bool), Text> {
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
    let projects = projects.to_vec();
    let mut document = Document::create(roles, source, title, projects, FileFormat::Markdown);
    document.set_date(file.taken);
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
/// and have the new documents read, unless it was stopped.
fn finish(app: &mut App, job: Id, import: FileImport) {
    let FileImport {
        req,
        imported,
        known,
        problems,
        ..
    } = import;
    let mut summary = Vec::new();
    if !imported.is_empty() {
        summary.push(Text::new("count.documents").arg("n", imported.len()));
    }
    if !known.is_empty() {
        summary.push(Text::new("files.known").arg("n", known.len()));
    }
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
        attachments::read_files(app, imported);
    }
}
