//! Import scans (import.md#import-scans): the files of a folder watch, images
//! or PDFs, read through `reader` (an image and a PDF's scanned pages by an AI
//! account's model, a PDF's text layer without one) and imported as documents
//! into `Scans/`.
//!
//! The page lists the files, has the ticked ones read (a job reading one file
//! after the other, which `cancel_job` stops), arranges the pages into
//! documents and imports them; the commands of the typed protocol
//! (api.md#scans). What a file read to is kept in memory while the app runs.
//! What an import writes and keeps, and its analysis: import.md#import-scans;
//! the listing and the previews: import.md#design. Files picked one by one
//! (`files`) come in at once, without the page: import.md#files.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use av_utils::datetime::DateTime;
use av_utils::error::Error;
use av_utils::fs::FileStamp;
use av_utils::id::Id;
use av_utils::is_false;
use serde::{Deserialize, Serialize};

use self::read::ScanRead;
use crate::app::{App, Task};
use crate::open::may_open;
use crate::protocol::Req;
use crate::sys;
use crate::texts::Text;
use crate::watches::{self, FolderFile};

mod files;
mod folder;
mod import;
mod previews;
mod read;

pub(crate) use self::files::{email_folder_import, import_files, pick_files};
pub(crate) use self::folder::scan_folder;
pub(crate) use self::import::scan_import;
pub(crate) use self::previews::scan_previews;
#[cfg(test)]
pub(crate) use self::read::READ;
pub(crate) use self::read::scan_read;

// ----------------------------------------------------------------------------
/// What the app keeps for Import scans.
#[derive(Default)]
pub struct ScanState {
    /// What each file read to, by its path.
    cache: HashMap<PathBuf, Ocr>,
    /// The read in progress; one at a time.
    read: Option<ScanRead>,
    /// Each file's preview, by its path: a JPEG `data:` URL, or empty if
    /// the file couldn't be decoded.
    previews: HashMap<PathBuf, (FileStamp, String)>,
    /// The SHA-256 of the files of picked folders, by their path.
    hashes: HashMap<PathBuf, (FileStamp, String)>,
    /// The previews being made; a newer request aborts them.
    preview_batch: Option<(Id, Task)>,
    /// The files picked ahead of their import (`pick_files`).
    picked: Vec<PathBuf>,
}

impl ScanState {
    // ------------------------------------------------------------------------
    /// What `file` read to, if it was read as it is now.
    fn cached(&self, file: &FolderFile) -> Option<&Ocr> {
        self.cache
            .get(&file.path)
            .filter(|ocr| ocr.stamp == file.stamp())
    }

    // ------------------------------------------------------------------------
    /// The preview of `file`, if it was made of the file as it is now.
    fn preview(&self, file: &FolderFile) -> Option<&str> {
        let (stamp, url) = self.previews.get(&file.path)?;
        (*stamp == file.stamp()).then_some(url.as_str())
    }

    // ------------------------------------------------------------------------
    /// The SHA-256 of `file`, if it was taken of the file as it is now.
    fn hash(&self, file: &FolderFile) -> Option<&str> {
        let (stamp, hash) = self.hashes.get(&file.path)?;
        (*stamp == file.stamp()).then_some(hash.as_str())
    }

    // ------------------------------------------------------------------------
    /// The job reading the files of `watch`, if one is running.
    fn job_of(&self, watch: Id) -> Option<Id> {
        self.read
            .as_ref()
            .filter(|r| r.watch == watch)
            .map(|r| r.job)
    }

    // ------------------------------------------------------------------------
    /// Where the file `name` stands in the read of `watch`, while it has it.
    fn status(&self, watch: Id, name: &str) -> Option<FileStatus> {
        let read = self.read.as_ref().filter(|r| r.watch == watch)?;
        if read.queue.current().is_some_and(|current| current == name) {
            Some(FileStatus::Reading)
        } else if read.queue.waiting().any(|queued| queued == name) {
            Some(FileStatus::Queued)
        } else {
            None
        }
    }
}

// ----------------------------------------------------------------------------
/// Where a file stands in a read.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum FileStatus {
    Queued,
    Reading,
}

// ----------------------------------------------------------------------------
/// A file's text, as it was read.
struct Ocr {
    /// The file as it was read.
    stamp: FileStamp,
    text: String,
    words: usize,
    title: String,
    /// An encrypted PDF: no text, imported with the file beside it.
    encrypted: bool,
    /// The SHA-256 of the file as it was read.
    hash: String,
}

// ----------------------------------------------------------------------------
/// One file of `scan_list`'s answer.
#[derive(Serialize)]
struct FileInfo<'a> {
    file: &'a str,
    size: u64,
    taken: DateTime,
    /// Tells a changed file (and its preview) from the one before.
    modified: DateTime,
    /// The document the file was imported into.
    in_vault: Option<Id>,
    /// What it read to, if it was read as it is now.
    read: Option<PageRead<'a>>,
    /// `queued` or `reading` while a read has it.
    status: Option<FileStatus>,
}

// ----------------------------------------------------------------------------
#[derive(Serialize)]
struct PageRead<'a> {
    words: usize,
    title: &'a str,
    #[serde(skip_serializing_if = "is_false")]
    encrypted: bool,
}

// ----------------------------------------------------------------------------
/// `scan_list`'s answer.
#[derive(Serialize)]
struct Listing<'a> {
    listed: DateTime,
    files: Vec<FileInfo<'a>>,
    /// The job reading this watch's files, if one is running.
    job: Option<Id>,
}

// ----------------------------------------------------------------------------
/// `scan_open`'s args.
#[derive(Deserialize)]
pub(crate) struct OpenRequest {
    watch: Id,
    file: String,
}

// ----------------------------------------------------------------------------
/// Refuse a request that does nothing, with `message` for the page.
fn refuse(req: Req, error: Error, text: Text) {
    log::info!("Scan request refused: {text}");
    req.fail(error, text);
}

// ----------------------------------------------------------------------------
/// Refuse to read or import a statements watch's files as scans: they go
/// into their account (`bank::statements_import`).
fn refuse_statements(req: Req) {
    let what = "reading statements as scans".to_string();
    let text = Text::new("scans.statements_watch");
    refuse(req, Error::Unsupported { what }, text);
}

// ----------------------------------------------------------------------------
/// `scan_list {watch}`: list the watch's files on a worker. Answers
/// `{listed, files, job}`, each file with what is known of it, and the job
/// reading this watch's files, if one is running. A picked folder's files are
/// read in full once, to know them by their content. Refused while the vault
/// is indexed.
pub fn scan_list(app: &mut App, req: Req, id: Id) {
    let settings = match app.watches.get(id) {
        Ok(watch) => watch.settings().clone(),
        Err(e) => return req.err(e),
    };
    let picked = app.watches.is_picked(id);
    let hashed = if picked {
        app.scans.hashes.clone()
    } else {
        HashMap::new()
    };
    app.run(
        move |cancel| {
            let files = watches::list_files(&settings)?;
            let hashes = if picked {
                folder::hash_files(&files, hashed, cancel)
            } else {
                HashMap::new()
            };
            Ok((files, hashes))
        },
        move |app, result| match result {
            // Removed meanwhile, or another vault opened.
            Ok(_) if app.watches.get(id).is_err() => req.err(Error::NotFound),
            Ok((files, hashes)) => {
                app.scans.hashes.extend(hashes);
                req.ok(listing(app, id, &files));
            }
            Err(Error::FileNotFound { path }) => {
                let text = Text::new("watch.no_folder").arg("path", path.display().to_string());
                refuse(req, Error::FileNotFound { path }, text);
            }
            Err(e) => {
                log::warn!("Could not list the folder of the watch {id}: {e}");
                refuse(req, e, Text::new("watch.list_failed"));
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// `scan_list`'s answer for the files of `watch`.
fn listing<'a>(app: &'a App, watch: Id, files: &'a [FolderFile]) -> Listing<'a> {
    let in_vault = folder::in_vault(app, watch, files);
    let scans = &app.scans;
    let files = files
        .iter()
        .map(|file| FileInfo {
            file: &file.name,
            size: file.size,
            taken: file.taken,
            modified: DateTime::from_system_time(file.modified),
            in_vault: in_vault.get(file.name.as_str()).copied(),
            read: scans.cached(file).map(|ocr| PageRead {
                words: ocr.words,
                title: &ocr.title,
                encrypted: ocr.encrypted,
            }),
            status: scans.status(watch, &file.name),
        })
        .collect();
    Listing {
        listed: DateTime::now(),
        files,
        job: scans.job_of(watch),
    }
}

// ----------------------------------------------------------------------------
/// `scan_open {watch, file}`: open the file in its default app (an image in
/// the Photos app), once the handler has returned (`ShellExecuteW` may run
/// a modal loop, as for `open_url`); only a file inside the watch's folder,
/// and only a PDF or an image (`open::may_open`): the folder may be
/// Downloads.
pub fn scan_open(app: &mut App, req: Req, request: OpenRequest) {
    let root = match app.watches.get(request.watch) {
        Ok(watch) => watch.settings().root(),
        Err(e) => return req.err(e),
    };
    let name = request.file;
    let path = root.join(&name);
    if !inside(&root, &path) {
        let text = Text::new("scans.outside").arg("name", name.as_str());
        return refuse(req, Error::InvalidPath { path }, text);
    }
    if !may_open(&path) {
        let arg = format!("a type the app doesn't open: {name}");
        let text = Text::new("open.other_type").arg("name", name.as_str());
        return refuse(req, Error::InvalidArgument { arg }, text);
    }
    app.on_ui(
        move |_| sys::open_path(&path),
        move |_, opened| match opened {
            Ok(()) => req.ok(()),
            Err(e) => {
                log::warn!("Could not open {name}: {e}");
                refuse(
                    req,
                    e,
                    Text::new("open.file_failed").arg("name", name.as_str()),
                );
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// Whether `path` is a file in `root` or in a folder below it, once both
/// are resolved (no `..` out of it, no link to elsewhere).
fn inside(root: &Path, path: &Path) -> bool {
    match (root.canonicalize(), path.canonicalize()) {
        (Ok(root), Ok(path)) => path.starts_with(root) && path.is_file(),
        _ => false,
    }
}

#[cfg(test)]
mod tests;
