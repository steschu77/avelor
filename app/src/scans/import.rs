//! Scans imported: their pages gathered into a document, written or replacing
//! one.

use std::path::Path;

use av_utils::datetime::DateTime;
use av_utils::id::Id;
use av_utils::sha256::sha256_hex;
use av_vault::document::{Document, FileFormat};
use av_vault::envelope::{Document as DocumentRole, Original, Roles, Scan, Source};
use av_vault::schema::layout;
use av_vault::shared::OneOrMany;
use serde::{Deserialize, Serialize};

use super::folder::in_vault;
use super::refuse_statements;
use crate::analysis::{self, Batch};
use crate::app::App;
use crate::attachments;
use crate::feature_settings::WatchKind;
use crate::protocol::Req;
use crate::texts::Text;
use crate::watches::FolderFile;

// ----------------------------------------------------------------------------
/// `scan_import`'s args: the documents, each its pages in order.
#[derive(Deserialize)]
pub(crate) struct ImportRequest {
    pub(super) watch: Id,
    pub(super) docs: Vec<NewDocument>,
    /// The projects the documents go into.
    #[serde(default)]
    projects: Vec<Id>,
}

// ----------------------------------------------------------------------------
#[derive(Deserialize)]
pub(crate) struct NewDocument {
    /// The title typed, empty without one.
    #[serde(default)]
    pub(super) title: String,
    pub(super) files: Vec<String>,
    /// The document in the vault whose pages these are, read again: its
    /// text is replaced.
    #[serde(default)]
    replace: Option<Id>,
    /// Pages not read are taken as they are: the document has no text, and
    /// its file is kept.
    #[serde(default)]
    unread: bool,
}

// ----------------------------------------------------------------------------
/// `scan_import`'s answer.
#[derive(Default, Serialize)]
struct ImportReply<'a> {
    pub(super) imported: Vec<Imported<'a>>,
    pub(super) failed: Vec<NotImported<'a>>,
}

// ----------------------------------------------------------------------------
#[derive(Serialize)]
pub(super) struct Imported<'a> {
    pub(super) files: &'a [String],
    pub(super) id: Id,
    /// Whether it came in without its text.
    #[serde(skip)]
    unread: bool,
}

// ----------------------------------------------------------------------------
#[derive(Serialize)]
pub(super) struct NotImported<'a> {
    pub(super) files: &'a [String],
    pub(super) error: Text,
}

// ----------------------------------------------------------------------------
/// `scan_import {watch, docs, projects?}`: import each document into `Scans/`
/// from its pages' text (`scan_document`), its file kept beside it as
/// import.md#import-scans says (`write_document`). Answers `{imported,
/// failed}` after an `entity` event per document written; then, with the
/// vault's analysis on, the documents written are analysed as a job
/// (`analysis::analyse`), those written without their text read first, as the
/// vault is set (`attachments::read_files`). Refused while the vault
/// is indexed: what the index doesn't hold yet would be imported again.
pub fn scan_import(app: &mut App, req: Req, request: ImportRequest) {
    let (watch, root, name, kind, keep) = match app.watches.get(request.watch) {
        Ok(watch) => {
            let settings = watch.settings();
            if settings.kind == WatchKind::Statements {
                return refuse_statements(req);
            }
            let keep = settings.keep_original;
            (
                watch.id(),
                settings.root(),
                settings.display_name(),
                settings.kind,
                keep,
            )
        }
        Err(e) => return req.err(e),
    };
    let mut reply = ImportReply::default();
    for doc in &request.docs {
        let written = match doc.replace {
            Some(id) => replace_document(app, watch, &root, doc, id).map(|id| (id, false)),
            None => write_document(app, watch, &root, doc, &request.projects, keep),
        };
        match written {
            Ok((id, unread)) => reply.imported.push(Imported {
                files: &doc.files,
                id,
                unread,
            }),
            Err(error) => {
                log::info!("Scan import: {:?} not imported: {error}", doc.files);
                reply.failed.push(NotImported {
                    files: &doc.files,
                    error,
                });
            }
        }
    }
    let (imported, not) = (reply.imported.len(), reply.failed.len());
    log::info!("Scan import of {watch}: {imported} imported, {not} failed");
    let (unread, read): (Vec<_>, Vec<_>) = reply.imported.iter().partition(|doc| doc.unread);
    let ids = |docs: Vec<&Imported>| docs.iter().map(|doc| doc.id).collect::<Vec<Id>>();
    let (unread, read) = (ids(unread), ids(read));
    req.ok(reply);
    analysis::analyse(app, Batch::scans(kind, name, read));
    attachments::read_files(app, unread);
}

// ----------------------------------------------------------------------------
/// Write the document of `doc`'s pages in `projects`, with its file beside it
/// if `keep` (`Index::create_with_original`): one page's file, or a PDF of its
/// pages' images; an encrypted PDF always keeps its file, marked so, and a
/// document with a page not read. Its id, and whether it has no text for such
/// a page; or why it isn't written.
fn write_document(
    app: &mut App,
    watch: Id,
    root: &Path,
    doc: &NewDocument,
    projects: &[Id],
    keep: bool,
) -> Result<(Id, bool), Text> {
    let origin = (!app.watches.is_picked(watch)).then_some(watch);
    let (document, original, unread) = {
        let pages = gather_pages(app, watch, root, doc)?;
        let unread = pages.iter().any(|page| page.text.is_none());
        let keep = keep || unread;
        let original = match &pages[..] {
            [page] if keep || page.encrypted => Some(original_of(root, page.file)?),
            [_, _, ..] if keep => pdf_of(root, &pages)?,
            _ => None,
        };
        if unread && original.is_none() {
            return Err(Text::new("scans.unread_unkept"));
        }
        let mut document = scan_document(origin, &doc.title, projects, &pages);
        if pages.iter().any(|page| page.encrypted) {
            document.set_original(Original {
                encrypted: true,
                ..Original::default()
            });
        }
        (document, original, unread)
    };
    let folder = Path::new(layout::SCANS);
    app.edit(|index, changes| match &original {
        Some((name, bytes)) => index.create_with_original(document, folder, name, bytes, changes),
        None => index.create(document, folder, changes),
    })
    .map(|id| (id, unread))
    .map_err(|e| {
        log::warn!("Scan import: could not write the document: {e}");
        Text::new("scans.write_failed")
    })
}

// ----------------------------------------------------------------------------
/// Replace the text of the document `id` with `doc`'s pages read again: its
/// pages must be the document's own (`scan.origin`, `scan.hash` for a picked
/// folder's). Its frontmatter stays,
/// a title the user gave replaces its title, and its kept file's encrypted
/// mark follows the new read.
fn replace_document(
    app: &mut App,
    watch: Id,
    root: &Path,
    doc: &NewDocument,
    id: Id,
) -> Result<Id, Text> {
    let index = app.vault.index();
    let Some(document) = index.get(&id) else {
        return Err(Text::new("scans.replaced_gone"));
    };
    let pages = gather_pages(app, watch, root, doc)?;
    let picked = app.watches.is_picked(watch);
    let mut own: Vec<&str> = match document.source() {
        Some(Source::Scan(scan)) if picked => scan.hash.as_slice(),
        Some(Source::Scan(scan)) => scan.origin.as_slice(),
        _ => &[],
    }
    .iter()
    .map(String::as_str)
    .collect();
    let of = |page: &ScanPage| {
        if picked {
            page.hash.clone()
        } else {
            page.file.to_string()
        }
    };
    let mut given: Vec<String> = pages.iter().map(of).collect();
    own.sort_unstable();
    given.sort_unstable();
    if own != given {
        let title = document.shown_title().into_owned();
        return Err(Text::new("scans.other_pages").arg("title", title));
    }
    let text = pages_text(&pages);
    let encrypted = pages.iter().any(|page| page.encrypted);
    let title = doc.title.trim().to_string();
    let outcome = app.edit_written(|index, changes| {
        index.edit(&id, changes, |d| {
            d.set_content(text);
            if !title.is_empty() {
                d.set_title(title);
            }
            if let Some(mut original) = d.original().cloned() {
                original.encrypted = encrypted;
                d.set_original(original);
            }
        })
    });
    match outcome {
        Ok(_) => Ok(id),
        Err(e) => {
            log::warn!("Scan import: could not replace the text of {id}: {e}");
            Err(Text::new("scans.write_failed"))
        }
    }
}

// ----------------------------------------------------------------------------
/// The file `file` of the watch's folder `root` to keep beside its
/// document: its name, without the subfolders, and its bytes.
fn original_of(root: &Path, file: &str) -> Result<(String, Vec<u8>), Text> {
    let path = root.join(file);
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned());
    let bytes = std::fs::read(&path).map_err(|e| {
        log::warn!("Scan import: could not read {file} to keep it: {e}");
        Text::new("scans.keep_unread").arg("file", file)
    })?;
    Ok((name.unwrap_or_else(|| file.to_string()), bytes))
}

// ----------------------------------------------------------------------------
/// The images (JPEG, PNG) of `pages` of the watch's folder `root` as one
/// PDF to keep beside their document, named after the first; none if a
/// page is another image (`av_pdf::image_pages`).
fn pdf_of(root: &Path, pages: &[ScanPage]) -> Result<Option<(String, Vec<u8>)>, Text> {
    let mut files = Vec::new();
    for page in pages {
        files.push(original_of(root, page.file)?.1);
    }
    let images: Vec<&[u8]> = files.iter().map(Vec::as_slice).collect();
    match av_pdf::image_pages(&images) {
        Ok(pdf) => {
            let stem = Path::new(pages[0].file).file_stem().unwrap_or_default();
            Ok(Some((format!("{}.pdf", stem.to_string_lossy()), pdf)))
        }
        Err(e) => {
            log::info!("Scan import: {} pages kept as none: {e}", pages.len());
            Ok(None)
        }
    }
}

// ----------------------------------------------------------------------------
/// A page of a document to import: its file, read.
pub(super) struct ScanPage<'a> {
    /// The file, relative to the watch's folder.
    pub(super) file: &'a str,
    /// When the file was made (`FolderFile::taken`).
    pub(super) taken: DateTime,
    /// None for a page not read.
    pub(super) text: Option<&'a str>,
    /// An encrypted PDF, without text.
    pub(super) encrypted: bool,
    /// The file's SHA-256.
    pub(super) hash: String,
}

// ----------------------------------------------------------------------------
/// The pages of `doc`: each not in the vault yet (or in the document it
/// replaces), still in the folder, and read as it is now, or not read if `doc`
/// takes that; or why the document can't be imported.
fn gather_pages<'a>(
    app: &'a App,
    watch: Id,
    root: &Path,
    doc: &'a NewDocument,
) -> Result<Vec<ScanPage<'a>>, Text> {
    if doc.files.is_empty() {
        return Err(Text::new("scans.no_page"));
    }
    let page = |name: &'a String| {
        let gone = |_| Text::new("scans.gone").arg("name", name.as_str());
        let file = FolderFile::read(root, name);
        let known = match &file {
            Ok(file) => in_vault(app, watch, std::slice::from_ref(file))
                .get(name.as_str())
                .copied(),
            Err(_) => None,
        };
        if known.is_some_and(|id| doc.replace != Some(id)) {
            return Err(Text::new("scans.in_vault").arg("name", name.as_str()));
        }
        let file = file.map_err(gone)?;
        let (text, encrypted, hash) = match app.scans.cached(&file) {
            Some(ocr) => (Some(ocr.text.as_str()), ocr.encrypted, ocr.hash.clone()),
            None if doc.unread && doc.replace.is_none() => {
                (None, false, sha256_hex(&original_of(root, name)?.1))
            }
            None => return Err(Text::new("scans.not_read").arg("name", name.as_str())),
        };
        Ok(ScanPage {
            file: name,
            taken: file.taken,
            text,
            encrypted,
            hash,
        })
    };
    doc.files.iter().map(page).collect()
}

// ----------------------------------------------------------------------------
/// The document of `pages`, in order, in `projects`, imported from the watch
/// `watch`, or from a picked folder for `None`:
/// titled `title` if one was typed; dated by its first page; its text the pages' text, a blank line
/// between them; its source `scan: {watch, origin: [files], hash: [...]}`.
pub(super) fn scan_document(
    watch: Option<Id>,
    title: &str,
    projects: &[Id],
    pages: &[ScanPage],
) -> Document {
    let first = pages.first();
    let title = title.trim().to_string();

    let roles = Roles {
        document: Some(DocumentRole::default()),
        ..Default::default()
    };
    let files = pages.iter().map(|page| page.file.to_string()).collect();
    let hashes = pages.iter().map(|page| page.hash.clone()).collect();
    let source = Source::Scan(Scan {
        watch,
        origin: OneOrMany::from_vec(files),
        hash: OneOrMany::from_vec(hashes),
        ..Scan::default()
    });
    let projects = projects.to_vec();
    let mut document = Document::create(roles, source, title, projects, FileFormat::Markdown);
    if let Some(first) = first {
        document.set_date(first.taken);
    }
    document.set_content(pages_text(pages));
    document
}

// ----------------------------------------------------------------------------
/// The pages' text, in order, a blank line between them; empty with a page not
/// read, so that Read text on the card reads them all.
fn pages_text(pages: &[ScanPage]) -> String {
    let texts: Option<Vec<&str>> = pages.iter().map(|page| page.text).collect();
    texts.map_or_else(String::new, |texts| format!("{}\n", texts.join("\n\n")))
}
