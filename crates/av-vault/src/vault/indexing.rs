//! Indexing: a vault read into the index on a worker, the events it sends and
//! how it is stopped.

use std::fs::{self, DirEntry};
use std::path::{Path, PathBuf};

use av_utils::fs::FileStamp;
use av_utils::id::Id;

use super::{Entry, FileText, Index, parse_file, read_file};
use crate::document::FileFormat;

// ----------------------------------------------------------------------------
/// One step of an indexing in progress, reported as entries are loaded. Carries
/// only owned data (no borrows into an `Index`) so it can be produced on a
/// worker thread and handed across to whoever owns the `Index`.
#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
pub enum IndexEvent {
    Start {
        name: String,
        path: String,
        total: usize,
    },
    Entry {
        index: usize,
        total: usize,
        entry: Entry,
        /// The file's text as read; `None` when it came from the texts the
        /// indexing was given.
        read: Option<FileText>,
    },
    /// A file, or a folder, that couldn't be read: it stays out of the
    /// index.
    Failed {
        path: PathBuf,
        error: String,
    },
    Done,
}

// ----------------------------------------------------------------------------
pub enum IndexControl {
    Continue,
    Stop,
}

// ----------------------------------------------------------------------------
impl Index {
    // ------------------------------------------------------------------------
    /// Convenience wrapper around [`index_vault`] for callers that don't need
    /// progress: indexes `root` and builds a complete `Index` synchronously.
    pub fn build(root: &Path) -> Index {
        let mut index = Index::default();
        index.begin(root);
        self::index_vault(
            root,
            |_| None,
            |_| None,
            |event| {
                index.apply(event);
                IndexControl::Continue
            },
        );
        index
    }

    // ------------------------------------------------------------------------
    /// Reset the index and set its root, ready to receive indexing events via
    /// [`Index::apply`]. Call this before starting a new indexing.
    pub fn begin(&mut self, root: &Path) {
        self.root = root.to_path_buf();
        self.documents.clear();
        self.by_id.clear();
        self.aliases.clear();
    }

    // ------------------------------------------------------------------------
    /// Apply one `IndexEvent` produced by [`index_vault`]: the id of the entry
    /// it added. An entry whose id the index already has is skipped: either the
    /// app made or restored that entity while the indexing walked the vault, so
    /// its own entry is the newer one, or the file is a copy of another, which
    /// stays out of the index. `Start`/`Done` are no-ops here; callers use them
    /// to drive progress reporting.
    pub fn apply(&mut self, event: IndexEvent) -> Option<Id> {
        match event {
            IndexEvent::Entry { mut entry, .. } => {
                if !entry.doc.adopted() && self.by_id.contains_key(&entry.doc.id()) {
                    entry.doc.known_as(Id::generate());
                }
                let id = entry.doc.id();
                if self.by_id.contains_key(&id) {
                    log::warn!("{:?}: {id} is in the vault already", entry.local);
                    return None;
                }
                self.insert(entry);
                Some(id)
            }
            IndexEvent::Start { .. } | IndexEvent::Failed { .. } | IndexEvent::Done => None,
        }
    }
}

// ----------------------------------------------------------------------------
/// Index `root` for eligible files (`*.md`, `*.yaml`, `*.yml`) and load them,
/// reporting progress through `on_event`. Touches no `Index` -- every event
/// carries owned, `Send` data, so this runs on a worker thread while the UI
/// thread owns the `Index` and applies the events as they arrive via
/// [`Index::apply`] (the app's `indexing`).
///
/// Phases: collect eligible files, emit `Start`, then `Failed` for each
/// folder that couldn't be read; load the files one by one, emitting
/// `Entry`/`Failed` per file; emit `Done`. `on_event` answering `Stop` ends
/// the indexing there.
///
/// `known` gives the text read before of a file, by vault-relative path. A
/// file whose stamp in the directory listing is its known text's is loaded
/// from that text, not read; a file read is sent with its text (`read`). It is
/// asked once per file, after `Start`: where it takes the texts from may be
/// slow to answer.
///
/// `id_of` gives the id a file without one of its own was known by before
/// (vault.md#files). Such a file comes after all others, so that an entity
/// with this `id` in its block has it (`Index::apply`).
pub fn index_vault(
    root: &Path,
    mut known: impl FnMut(&Path) -> Option<FileText>,
    mut id_of: impl FnMut(&Path) -> Option<Id>,
    mut on_event: impl FnMut(IndexEvent) -> IndexControl,
) {
    let Walk { files, failed, .. } = walk(root);

    let total = files.len();
    let start = IndexEvent::Start {
        name: root
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default()
            .to_string(),
        path: root.to_string_lossy().to_string(),
        total,
    };
    if matches!(on_event(start), IndexControl::Stop) {
        return;
    }
    for (path, error) in failed {
        if matches!(
            on_event(IndexEvent::Failed { path, error }),
            IndexControl::Stop
        ) {
            return;
        }
    }
    let mut index = 0;
    let mut last = Vec::new();
    for found in files {
        let Found {
            path,
            local,
            readonly,
            format,
            stamp,
        } = found;
        if local.to_str().is_none() {
            // The app's catalog keeps a file by its path as text.
            let error = "its name isn't valid Unicode".to_string();
            if matches!(
                on_event(IndexEvent::Failed { path, error }),
                IndexControl::Stop
            ) {
                return;
            }
            continue;
        }
        let (file, read) = match known(&local) {
            Some(file) if Some(file.stamp) == stamp => (Ok(file), false),
            _ => (read_file(&path), true),
        };
        let event = match file {
            Ok(file) => {
                let read = read.then(|| file.clone());
                let mut entry = parse_file(path, local, readonly, format, file);
                if !entry.doc.adopted()
                    && let Some(id) = id_of(&entry.local)
                {
                    entry.doc.known_as(id);
                    last.push((entry, read));
                    continue;
                }
                index += 1;
                IndexEvent::Entry {
                    index,
                    total,
                    entry,
                    read,
                }
            }
            Err(error) => IndexEvent::Failed {
                path,
                error: error.to_string(),
            },
        };
        if matches!(on_event(event), IndexControl::Stop) {
            return;
        }
    }
    for (entry, read) in last {
        index += 1;
        let event = IndexEvent::Entry {
            index,
            total,
            entry,
            read,
        };
        if matches!(on_event(event), IndexControl::Stop) {
            return;
        }
    }
    on_event(IndexEvent::Done);
}

// ----------------------------------------------------------------------------
/// A file the walk found, `local` relative to the walk's root.
pub(super) struct Found {
    pub(super) path: PathBuf,
    pub(super) local: PathBuf,
    pub(super) readonly: bool,
    pub(super) format: FileFormat,
    /// As the directory listing has it: on Windows it can lag behind a
    /// file another process holds open (saving.md#limits).
    pub(super) stamp: Option<FileStamp>,
}

// ----------------------------------------------------------------------------
fn visit(path: PathBuf, local: PathBuf, format: FileFormat, file: &DirEntry) -> Found {
    // On Windows from the directory listing, without opening the file.
    let metadata = file.metadata().ok();
    let readonly = metadata
        .as_ref()
        .is_some_and(|m| m.permissions().readonly());
    let stamp = metadata.as_ref().map(FileStamp::of);

    Found {
        path,
        local,
        readonly,
        format,
        stamp,
    }
}

// ----------------------------------------------------------------------------
/// What a walk found.
#[derive(Default)]
pub(super) struct Walk {
    pub(super) files: Vec<Found>,
    /// The folders it listed, the root the first.
    pub(super) folders: Vec<PathBuf>,
    /// The folders, or entries of one, that couldn't be read, with why.
    pub(super) failed: Vec<(PathBuf, String)>,
}

// ----------------------------------------------------------------------------
/// What a walk comes by: a folder, a file it finds, or another one, which it
/// leaves out.
pub(super) enum Met<'a> {
    Folder,
    File(FileFormat),
    Other(&'a Path),
}

// ----------------------------------------------------------------------------
/// Walk `root`, skipping every name that starts with a dot, files and
/// folders (`.obsidian`, `.trash`, …).
pub(super) fn walk(root: &Path) -> Walk {
    let mut found = Walk::default();
    walk_folder(root, Path::new(""), &mut found, &mut |_| {
        IndexControl::Continue
    });
    found
}

// ----------------------------------------------------------------------------
/// `walk`, telling `on_met` what it comes by, which answers `Stop` to end it:
/// `None`.
pub(super) fn walk_until(root: &Path, on_met: &mut dyn FnMut(Met) -> IndexControl) -> Option<Walk> {
    let mut found = Walk::default();
    let ended = walk_folder(root, Path::new(""), &mut found, on_met);
    matches!(ended, IndexControl::Continue).then_some(found)
}

// ----------------------------------------------------------------------------
fn walk_folder(
    root: &Path,
    folder: &Path,
    found: &mut Walk,
    on_met: &mut dyn FnMut(Met) -> IndexControl,
) -> IndexControl {
    let path = root.join(folder);
    let listed = match fs::read_dir(&path) {
        Ok(listed) => listed,
        Err(e) => {
            found.failed.push((path, e.to_string()));
            return IndexControl::Continue;
        }
    };
    found.folders.push(path.clone());
    let mut entries = Vec::new();
    for entry in listed {
        match entry {
            Ok(entry) => entries.push(entry),
            Err(e) => found.failed.push((path.clone(), e.to_string())),
        }
    }
    // Sorted: the index's order is the same on every file system.
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }

        let local = folder.join(entry.file_name());
        let path = root.join(&local);

        let met = match entry.file_type() {
            Ok(t) if t.is_dir() => {
                if let IndexControl::Stop = walk_folder(root, &local, found, on_met) {
                    return IndexControl::Stop;
                }
                Met::Folder
            }
            Ok(t) if t.is_file() => match FileFormat::of_path(&path) {
                Some(format) => {
                    found.files.push(visit(path, local, format, &entry));
                    Met::File(format)
                }
                None => Met::Other(&local),
            },
            // A symbolic link, which isn't followed.
            Ok(_) => continue,
            Err(e) => {
                found.failed.push((path, e.to_string()));
                continue;
            }
        };
        if let IndexControl::Stop = on_met(met) {
            return IndexControl::Stop;
        }
    }
    IndexControl::Continue
}
