//! Indexing: a vault read into the index on a worker, the events it sends and
//! how it is stopped.

use std::collections::HashMap;
use std::fs::{self, DirEntry};
use std::path::{Path, PathBuf};

use super::{Entry, FileText, Index, parse_file, read_file};
use crate::document::FileFormat;
use av_utils::fs::FileStamp;
use av_utils::id::Id;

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
    /// Convenience wrapper around [`index_vault`] for callers that don't need
    /// progress: indexes `root` and builds a complete `Index` synchronously.
    pub fn build(root: &Path) -> Index {
        let mut index = Index::default();
        index.begin(root);
        self::index_vault(root, &mut HashMap::new(), |event| {
            index.apply(event);
            IndexControl::Continue
        });
        index
    }

    /// Reset the index and set its root, ready to receive indexing events via
    /// [`Index::apply`]. Call this before starting a new indexing.
    pub fn begin(&mut self, root: &Path) {
        self.root = root.to_path_buf();
        self.documents.clear();
        self.by_id.clear();
    }

    /// Apply one `IndexEvent` produced by [`index_vault`]: the id of the entry
    /// it added. An entry whose id the index already has is skipped: either the
    /// app made or restored that entity while the indexing walked the vault, so
    /// its own entry is the newer one, or the file is a copy of another, which
    /// stays out of the index. `Start`/`Done` are no-ops here; callers use them
    /// to drive progress reporting.
    pub fn apply(&mut self, event: IndexEvent) -> Option<Id> {
        match event {
            IndexEvent::Entry { entry, .. } => {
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
/// `known` holds texts read before, by vault-relative path. A file whose
/// stamp in the directory listing is its known text's is loaded from that
/// text, not read; a file read is sent with its text (`read`). Either way
/// its path leaves `known`, so once `Done` is sent, what is left there is
/// gone or couldn't be read.
pub fn index_vault(
    root: &Path,
    known: &mut HashMap<PathBuf, FileText>,
    mut on_event: impl FnMut(IndexEvent) -> IndexControl,
) {
    let (mut files, mut failed) = (Vec::new(), Vec::new());
    walk(
        root,
        &PathBuf::new(),
        &mut |found| files.push(found),
        &mut failed,
    );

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
    for (i, found) in files.into_iter().enumerate() {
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
        let unchanged = known
            .get(&local)
            .is_some_and(|file| Some(file.stamp) == stamp);
        let (file, read) = if unchanged && let Some(file) = known.remove(&local) {
            (Ok(file), false)
        } else {
            (read_file(&path), true)
        };
        let event = match file {
            Ok(file) => {
                if read {
                    known.remove(&local);
                }
                let read = read.then(|| file.clone());
                IndexEvent::Entry {
                    index: i + 1,
                    total,
                    entry: parse_file(path, local, readonly, format, file),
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
    stamp: Option<FileStamp>,
}

// ----------------------------------------------------------------------------
fn visit(root: &Path, local: &Path, file: &DirEntry, cb: &mut impl FnMut(Found)) {
    let path = root.join(local);
    let Some(format) = FileFormat::of_path(&path) else {
        return;
    };

    // On Windows from the directory listing, without opening the file.
    let metadata = file.metadata().ok();
    let readonly = metadata
        .as_ref()
        .is_some_and(|m| m.permissions().readonly());
    let stamp = metadata.as_ref().map(FileStamp::of);

    cb(Found {
        path,
        local: local.to_path_buf(),
        readonly,
        format,
        stamp,
    });
}

// ----------------------------------------------------------------------------
/// Recursive walk, skipping every name that starts with a dot, files and
/// folders (`.obsidian`, `.trash`, …). A folder, or an entry of one, that
/// can't be read goes to `failed`, with why.
pub(super) fn walk(
    root: &Path,
    folders: &Path,
    cb: &mut impl FnMut(Found),
    failed: &mut Vec<(PathBuf, String)>,
) {
    let path = root.join(folders);
    let listed = match fs::read_dir(&path) {
        Ok(listed) => listed,
        Err(e) => return failed.push((path, e.to_string())),
    };
    let mut entries = Vec::new();
    for entry in listed {
        match entry {
            Ok(entry) => entries.push(entry),
            Err(e) => failed.push((path.clone(), e.to_string())),
        }
    }
    // Sorted: the index's order is the same on every file system.
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }

        let local = folders.join(entry.file_name());

        match entry.file_type() {
            Ok(t) if t.is_dir() => walk(root, &local, cb, failed),
            Ok(t) if t.is_file() => visit(root, &local, &entry, cb),
            // A symbolic link, which isn't followed.
            Ok(_) => {}
            Err(e) => failed.push((root.join(&local), e.to_string())),
        }
    }
}
