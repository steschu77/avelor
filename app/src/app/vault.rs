//! The open vault as `App` holds it: every change of its index goes through
//! here, so that the catalog gets it too.

use std::path::{Path, PathBuf};
use std::time::SystemTime;

use av_store::catalog::{FileRow, Read, Words};
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::fs::FileStamp;
use av_utils::id::Id;
use av_vault::markdown;
use av_vault::vault::{self, Changes, Index, IndexEvent, Refresh, SaveOutcome};

use crate::catalog::CatalogThread;
use crate::search;
use crate::undo::History;

// ----------------------------------------------------------------------------
/// The open vault: its folder, av-vault's `Index` and the catalog, private so
/// nothing else can change the index unseen, and every change of it goes
/// to the catalog (`vault.md#catalog`), and the user's steps to undo. The
/// indexing has its methods here.
pub struct Vault {
    root: Option<PathBuf>,
    index: Index,
    /// The folder of the vaults' catalogs.
    catalog_dir: PathBuf,
    catalog: CatalogThread,
    /// The reads of the indexing's batch the index took, for the catalog
    /// (`keep_indexed`).
    indexed: Vec<FileRow>,
    /// The steps of this vault's edits (`App::step`).
    pub history: History,
}

// ----------------------------------------------------------------------------
impl Vault {
    // ------------------------------------------------------------------------
    /// No vault open yet; its catalog will be in `catalog_dir`.
    pub fn new(catalog_dir: PathBuf) -> Self {
        Self {
            root: None,
            index: Index::default(),
            catalog_dir,
            catalog: CatalogThread::start(),
            indexed: Vec::new(),
            history: History::default(),
        }
    }

    // ------------------------------------------------------------------------
    /// Make `root` the open vault with its catalog, emptied for `rebuild`, and
    /// reset the index ready to receive indexing events (`App::run_indexing`).
    pub fn begin_open(&mut self, root: &Path, rebuild: bool) {
        self.index.begin(root);
        self.indexed.clear();
        self.catalog
            .open(self.catalog_dir.clone(), root.to_path_buf(), rebuild);
        self.root = Some(root.to_path_buf());
        self.history = History::default();
    }

    // ------------------------------------------------------------------------
    /// Put one event of the vault's indexing into the index (`Index::apply`),
    /// with the time of a read and its words: the id of the entry it added.
    /// A read the index took goes to the catalog with its batch
    /// (`keep_indexed`).
    pub fn apply_indexed(
        &mut self,
        mut event: IndexEvent,
        read: Option<(SystemTime, Words)>,
    ) -> Option<Id> {
        let text = match &mut event {
            IndexEvent::Entry { entry, read, .. } => read.take().zip(catalog_key(entry.local())),
            _ => None,
        };
        let added = self.index.apply(event);
        if added.is_some()
            && let (Some((file, local)), Some((at, words))) = (text, read)
        {
            let read = Read {
                stamp: file.stamp,
                at,
            };
            self.indexed.push(FileRow {
                local,
                text: file.text,
                read: Some(read),
                words,
            });
        }
        added
    }

    // ------------------------------------------------------------------------
    /// The indexing's batch is in the index: its reads go to the catalog,
    /// their texts too unless too many wait there already; those files are
    /// read again (`CatalogThread::put_later`).
    pub fn keep_indexed(&mut self) {
        let rows = std::mem::take(&mut self.indexed);
        match &self.root {
            Some(root) if self.catalog.is_full() => {
                let bytes = |row: &FileRow| row.text.len() + row.words.body.len();
                let files = rows.into_iter().map(|row| (bytes(&row), row.local));
                let files = files.map(|(bytes, local)| (local, bytes)).collect();
                let root = root.clone();
                let read = move |local: &str| read_row(&root, local);
                self.catalog.put_later(files, read);
            }
            _ => self.catalog.put(rows),
        }
    }

    // ------------------------------------------------------------------------
    /// The indexing read every file: the catalog keeps exactly the index's.
    pub fn indexing_done(&mut self) {
        self.keep_indexed();
        let locals = self
            .index
            .all()
            .iter()
            .filter(|entry| !entry.is_unsaved())
            .filter_map(|entry| catalog_key(entry.local()))
            .collect();
        self.catalog.keep_only(locals);
    }

    // ------------------------------------------------------------------------
    /// The way to the catalog, for the indexing's worker.
    pub fn catalog(&self) -> &CatalogThread {
        &self.catalog
    }

    // ------------------------------------------------------------------------
    /// Keep the catalogs in `dir` from the next open on.
    #[cfg(test)]
    pub fn set_catalog_dir(&mut self, dir: PathBuf) {
        self.catalog_dir = dir;
    }

    // ------------------------------------------------------------------------
    pub fn root(&self) -> Option<&Path> {
        self.root.as_deref()
    }

    // ------------------------------------------------------------------------
    /// The index, for reading; edits go through `App::edit`.
    pub fn index(&self) -> &Index {
        &self.index
    }

    // ------------------------------------------------------------------------
    /// A document's content by its ID, as `(markdown source, editor HTML)`.
    /// Both are empty for an unknown ID; the HTML is empty for YAML records,
    /// which have no markdown body.
    pub fn content(&self, id: &Id) -> (String, String) {
        match self.index.get(id) {
            Some(doc) => (doc.content().to_string(), markdown::to_html(doc.content())),
            None => (String::new(), String::new()),
        }
    }

    // ------------------------------------------------------------------------
    /// Save `markdown` (serialized from the editor's DOM by the webview,
    /// `app/static/editor/markdown.js`) as `id`'s new content: write it to
    /// disk if that changed anything (`saving.md#messages`,
    /// `markdown.md#round-trip`). A file changed outside the app is a
    /// conflict and isn't written, unless `overwrite`. Its step goes into
    /// `changes`.
    pub fn save_content(
        &mut self,
        id: &Id,
        markdown: &str,
        overwrite: bool,
        changes: &mut Changes,
    ) -> Result<SaveOutcome> {
        let outcome = self
            .index
            .save_content(id, markdown.to_string(), overwrite, changes)?;
        if outcome == SaveOutcome::Saved {
            self.keep_written([id]);
        }
        Ok(outcome)
    }

    // ------------------------------------------------------------------------
    /// Read `id`'s file again (`Index::reload`): the id it has now, `None`
    /// if it is gone.
    pub fn reload(&mut self, id: &Id) -> Result<Option<Id>> {
        let local = self.local_of(id);
        let now = self.index.reload(id)?;
        self.keep_read_again(local, now);
        Ok(now)
    }

    // ------------------------------------------------------------------------
    /// Take in a change made outside the app to `id`'s file, unless it
    /// replaced the app's own edits (`Index::refresh`).
    pub fn refresh(&mut self, id: &Id) -> Result<Refresh> {
        let local = self.local_of(id);
        let refresh = self.index.refresh(id)?;
        if let Refresh::TakenIn(now) = refresh {
            self.keep_read_again(local, now);
        }
        Ok(refresh)
    }

    // ------------------------------------------------------------------------
    /// The vault-relative path of `id`'s file, as the catalog keeps it.
    fn local_of(&self, id: &Id) -> Option<String> {
        let entry = self.index.entry(id).filter(|entry| !entry.is_unsaved())?;
        catalog_key(entry.local())
    }

    // ------------------------------------------------------------------------
    /// The rows of `ids` hold their entries as the index does now: the text
    /// the app writes, without a stamp, so their files are read again at
    /// the next open.
    fn keep_written<'a>(&self, ids: impl IntoIterator<Item = &'a Id>) {
        let rows = ids
            .into_iter()
            .filter_map(|id| {
                let local = self.local_of(id)?;
                let entry = self.index.entry(id)?;
                Some(FileRow {
                    local,
                    text: entry.file_text().ok()?,
                    read: None,
                    words: search::words_of(entry.doc()),
                })
            })
            .collect();
        self.catalog.put(rows);
    }

    // ------------------------------------------------------------------------
    /// The file at `local` was read again and has the entity `now`, or is
    /// gone.
    fn keep_read_again(&self, local: Option<String>, now: Option<Id>) {
        match now {
            Some(now) => self.keep_written([&now]),
            None => self.catalog.forget(local.into_iter().collect()),
        }
    }

    // ------------------------------------------------------------------------
    /// Run the edit `f` of the index (`App::edit`): the steps to undo follow
    /// the files it renamed, and the catalog gets what it wrote.
    pub(super) fn edit<R>(
        &mut self,
        f: impl FnOnce(&mut Index, &mut Changes) -> Result<R>,
        changes: &mut Changes,
    ) -> Result<R> {
        let result = f(&mut self.index, changes);
        for id in &changes.renamed {
            if let Some(entry) = self.index.entry(id) {
                self.history.renamed(id, entry.local());
            }
        }
        self.keep_edited(changes);
        result
    }

    // ------------------------------------------------------------------------
    /// What a vault edit wrote, in the catalog.
    fn keep_edited(&self, changes: &Changes) {
        self.keep_written(changes.created.iter().chain(&changes.saved));
        let trashed = changes
            .trashed_files
            .iter()
            .filter_map(|local| catalog_key(local))
            .collect();
        self.catalog.forget(trashed);
    }

    // ------------------------------------------------------------------------
    /// When `id`'s file was last modified, as it is now: for a conflict, the
    /// time of the change made outside the app. `None` if the file is gone.
    pub fn changed_at(&self, id: &Id) -> Option<DateTime> {
        let stamp = FileStamp::read(self.index.entry(id)?.path()).ok()??;
        Some(DateTime::from_system_time(stamp.modified()))
    }

    // ------------------------------------------------------------------------
    /// For writers that can't let the user choose (a sync, the assistant):
    /// a conflict as a failure, `Error::ChangedOutside`.
    pub fn require_written(&self, outcome: SaveOutcome) -> Result<()> {
        match outcome {
            SaveOutcome::Conflict(id) => Err(Error::ChangedOutside {
                path: self
                    .index
                    .entry(&id)
                    .map(|e| e.local().to_path_buf())
                    .unwrap_or_default(),
            }),
            SaveOutcome::Saved | SaveOutcome::Unchanged => Ok(()),
        }
    }
}

// ----------------------------------------------------------------------------
/// The row of the file at `local` in `root`, read now.
fn read_row(root: &Path, local: &str) -> Result<FileRow> {
    let (file, doc) = vault::read_document(root, Path::new(local))?;
    let read = Read {
        stamp: file.stamp,
        at: SystemTime::now(),
    };
    Ok(FileRow {
        local: local.to_string(),
        text: file.text,
        read: Some(read),
        words: search::words_of(&doc),
    })
}

// ----------------------------------------------------------------------------
/// A vault-relative path as the catalog keeps it: its parts joined by `/`,
/// whichever separator it was written with; `None` if it isn't Unicode.
pub fn catalog_key(local: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = local
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect();
    parts.map(|parts| parts.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    // ------------------------------------------------------------------------
    #[test]
    fn a_row_read_later_is_the_one_the_indexing_would_keep() {
        let text = "\u{feff}---\r\ntitle: Rent\r\nlabels: [Flat]\r\n---\r\n*Due* soon\r\n";
        let h = Harness::with_vault("vault-read-row", &[("Notes/n.md", text)]);
        let row = read_row(&h.vault(), "Notes/n.md").unwrap();
        assert_eq!(row.text, text, "as read");
        let stamp = FileStamp::read(&h.vault().join("Notes/n.md")).unwrap();
        assert_eq!(row.read.map(|read| read.stamp), stamp);
        let entry = &h.app.vault.index().all()[0];
        assert_eq!(row.words, search::words_of(entry.doc()));
        assert_eq!(row.words.title, "Rent");
        assert!(read_row(&h.vault(), "Notes/gone.md").is_err());
    }
}
