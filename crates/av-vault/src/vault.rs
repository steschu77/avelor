//! Indexing and the in-memory index.
//!
//! The vault is a folder tree; entities are markdown documents with a
//! YAML frontmatter and standalone YAML records, each with an `id` and
//! any number of role blocks.
//! Membership (topic → documents, kind → entities) is always computed
//! here, never stored on disk. This structure is built by an indexing, which
//! takes a file unchanged since its text was kept from that text instead
//! of reading it (the app's catalog, vault.md#catalog).

use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{ErrorKind, Read};
use std::path::{Component, Path, PathBuf};

use av_utils::error::{Error, Result};
use av_utils::fs::{FileStamp, write_atomic};
use av_utils::id::Id;
use av_utils::text::{LineEnding, normalize, renormalize};

use crate::change::Link;
use crate::document::{Document, FileFormat};
use crate::envelope::{DocumentType, Source, Statement};

mod create;
mod indexing;
mod look;
mod photos;
mod properties;
mod steps;
mod structure;
mod trash;

pub use self::create::{Copy, NewEntity};
pub use self::indexing::{IndexControl, IndexEvent, index_vault};
pub use self::look::{KnownFiles, Seen, Taken, look};
pub use self::properties::TransactionRef;
pub use self::steps::{Changes, FileStep, Op};
use self::steps::{FileState, InTrash};
pub use self::trash::Trashed;

// ----------------------------------------------------------------------------
/// A file's text as read, its BOM and line endings kept, with the stamp the
/// file had when it was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileText {
    pub stamp: FileStamp,
    pub text: String,
}

// ----------------------------------------------------------------------------
/// What a save does with a file changed outside the app since it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnConflict {
    /// Leave it: the save is a [`SaveOutcome::Conflict`].
    Refuse,
    Overwrite,
}

// ----------------------------------------------------------------------------
/// What a write did. A conflict is an expected outcome, not an error: the
/// entity's file changed outside the app since it was last read or written,
/// so nothing was written, and the user decides -- reload the file
/// ([`Index::reload`]) or overwrite it.
#[must_use]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SaveOutcome {
    /// At least one file was written.
    Saved,
    /// Nothing had changed, so nothing was written.
    Unchanged,
    /// This entity's file changed outside the app; nothing was written.
    Conflict(Id),
}

impl SaveOutcome {
    // ------------------------------------------------------------------------
    /// The outcome of this write followed by `next`: a conflict wins, then
    /// a write.
    pub fn and(self, next: SaveOutcome) -> SaveOutcome {
        match (self, next) {
            (conflict @ SaveOutcome::Conflict(_), _) | (_, conflict @ SaveOutcome::Conflict(_)) => {
                conflict
            }
            (SaveOutcome::Saved, _) | (_, SaveOutcome::Saved) => SaveOutcome::Saved,
            _ => SaveOutcome::Unchanged,
        }
    }
}

// ----------------------------------------------------------------------------
/// What [`Index::refresh`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refresh {
    /// The file is as the app last read or wrote it.
    Unchanged,
    /// The file changed or went away outside the app, and the app had only
    /// read it: taken in. The id the file has now; `None` if it is gone.
    TakenIn(Option<Id>),
    /// The file changed or went away outside the app after the app wrote
    /// its own edits to it: nothing was taken in.
    Conflict,
}

// ----------------------------------------------------------------------------
#[derive(Debug)]
pub struct Entry {
    path: PathBuf,
    local: PathBuf,
    readonly: bool,
    bom: String,
    crlf: LineEnding,
    /// Whether the app wrote the file since it last read it: a change made
    /// outside the app afterwards replaced the app's own edits
    /// ([`Index::refresh`]).
    written: bool,
    doc: Document,
}

impl Entry {
    // ------------------------------------------------------------------------
    /// An entry for an entity created in the app that has no file yet (see
    /// [`Document::create`]): no path, so [`Index::save`] refuses it.
    pub fn unsaved(doc: Document) -> Self {
        Self {
            path: PathBuf::new(),
            local: PathBuf::new(),
            readonly: false,
            bom: String::new(),
            crlf: LineEnding::default(),
            written: false,
            doc,
        }
    }

    // ------------------------------------------------------------------------
    /// Its file; empty while it has none ([`Entry::is_unsaved`]).
    pub fn path(&self) -> &Path {
        &self.path
    }

    // ------------------------------------------------------------------------
    /// Its file, vault-relative; empty while it has none.
    pub fn local(&self) -> &Path {
        &self.local
    }

    // ------------------------------------------------------------------------
    pub fn doc(&self) -> &Document {
        &self.doc
    }

    // ------------------------------------------------------------------------
    /// The text the app writes to the entry's file: its document, with the
    /// file's BOM and line endings.
    pub fn file_text(&self) -> Result<String> {
        Ok(renormalize(&self.bom, self.crlf, self.doc.save()?))
    }

    // ------------------------------------------------------------------------
    /// Whether this entry has no file yet.
    pub fn is_unsaved(&self) -> bool {
        self.path.as_os_str().is_empty()
    }

    // ------------------------------------------------------------------------
    /// Whether the file changed (or went away) since the app last read or
    /// wrote it.
    pub(crate) fn changed_on_disk(&self) -> Result<bool> {
        Ok(FileStamp::read(&self.path)? != self.doc.stamp())
    }

    // ------------------------------------------------------------------------
    /// Whether the WYSIWYG editor may edit this entry's content: a markdown
    /// file the app may write ([`Document::is_entity`]). Broken documents
    /// and YAML records wait for the source editor.
    pub fn is_editable(&self) -> bool {
        !self.readonly && self.doc.is_entity() && self.doc.format() == FileFormat::Markdown
    }

    // ------------------------------------------------------------------------
    /// Whether this entry's frontmatter may be rewritten, e.g. for a thread
    /// membership change: it has a file, the file is writable, and the app
    /// may write it ([`Document::is_entity`]). Unlike [`Entry::is_editable`], YAML files count.
    pub fn is_writable(&self) -> bool {
        !self.readonly && self.doc.is_entity() && !self.is_unsaved()
    }

    // ------------------------------------------------------------------------
    /// Whether [`Index::import_note`] may write this entry's file: one not
    /// imported yet, and not read-only.
    pub(crate) fn is_importable(&self) -> bool {
        !self.readonly && self.doc.is_foreign()
    }

    // ------------------------------------------------------------------------
    /// Whether this entry's file may be moved to `.trash`: it has a file,
    /// and the file isn't read-only. Broken frontmatter doesn't matter,
    /// since the file isn't rewritten.
    pub fn is_deletable(&self) -> bool {
        !self.readonly && !self.is_unsaved()
    }
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default)]
pub struct Index {
    root: PathBuf,
    documents: Vec<Entry>,
    by_id: HashMap<Id, usize>,
    /// Each contact merged into another (`contact.merged`), the kept one.
    aliases: HashMap<Id, Id>,
}

// ----------------------------------------------------------------------------
impl Index {
    // ------------------------------------------------------------------------
    fn insert(&mut self, entry: Entry) {
        self.by_id.insert(entry.doc.id(), self.documents.len());
        self.documents.push(entry);
        self.note_aliases(self.documents.len() - 1);
    }

    // ------------------------------------------------------------------------
    /// Take in the aliases of the entry at `i` afresh: those its contact
    /// lists, and none it listed before.
    fn note_aliases(&mut self, i: usize) {
        let doc = &self.documents[i].doc;
        let id = doc.id();
        let merged = doc.roles().contact.as_ref().map(|c| c.merged.clone());
        self.aliases.retain(|_, kept| *kept != id);
        for alias in merged.unwrap_or_default() {
            self.aliases.insert(alias, id);
        }
    }

    // ------------------------------------------------------------------------
    /// Add an entry that didn't come from an indexing, e.g. an entity created
    /// in the app ([`Entry::unsaved`]).
    pub fn add(&mut self, entry: Entry) -> &Entry {
        self.insert(entry);
        &self.documents[self.documents.len() - 1]
    }

    // ------------------------------------------------------------------------
    /// Drop `id`'s entry from the index and return it. Only the in-memory index
    /// changes: a file on disk stays, and comes back on the next indexing.
    pub(crate) fn remove(&mut self, id: &Id) -> Option<Entry> {
        let i = self.by_id.remove(id)?;
        self.aliases.retain(|_, kept| kept != id);
        let entry = self.documents.swap_remove(i);
        // swap_remove moved the former last entry into slot `i`.
        if let Some(moved) = self.documents.get(i) {
            self.by_id.insert(moved.doc.id(), i);
        }
        Some(entry)
    }

    // ------------------------------------------------------------------------
    /// Write `id`'s current in-memory content/envelope to disk (BOM/CRLF
    /// preserved) through a temporary file, then record what the file holds
    /// now (`Document::written`), so `Document::is_dirty` reflects "clean"
    /// again afterward. A file changed outside the app since the
    /// last read or write is a conflict and isn't touched, unless
    /// `on_conflict` says to overwrite it (which also recreates a deleted file).
    fn save(&mut self, id: &Id, on_conflict: OnConflict) -> Result<SaveOutcome> {
        let Some(&i) = self.by_id.get(id) else {
            return Err(Error::NotFound);
        };
        let entry = &self.documents[i];
        if entry.is_unsaved() {
            return Err(Error::Unsaved);
        }
        if on_conflict == OnConflict::Refuse && entry.changed_on_disk()? {
            return Ok(SaveOutcome::Conflict(*id));
        }
        write_atomic(&entry.path, entry.file_text()?.as_bytes())?;
        // Without a stamp the next save is a conflict: the safe side.
        let stamp = FileStamp::read(&entry.path).ok().flatten();

        let entry = &mut self.documents[i];
        entry.written = true;
        entry.doc.written(stamp);
        Ok(SaveOutcome::Saved)
    }

    // ------------------------------------------------------------------------
    /// Set `id`'s body content and write it to disk -- but only if that
    /// actually changed anything (`Document::is_dirty`); an unchanged
    /// document is never rewritten. On a conflict (see [`Index::save`]) or
    /// a failure, the in-memory content stays what the file holds. Its step
    /// goes into `changes`.
    pub fn save_content(
        &mut self,
        id: &Id,
        content: String,
        on_conflict: OnConflict,
        changes: &mut Changes,
    ) -> Result<SaveOutcome> {
        let before = self.exact(id).map(|e| e.doc.snapshot());
        let (outcome, _) = self.write_change(id, on_conflict, |doc| doc.set_content(content))?;
        if outcome == SaveOutcome::Saved {
            self.keep_step(id, before, changes);
        }
        Ok(outcome)
    }

    // ------------------------------------------------------------------------
    /// Read `id`'s file again and take in whatever it holds now: the
    /// user's answer to a conflict. Returns the id the file has now (a
    /// different one if its `id` was changed by hand), or `None` if the
    /// file is gone, in which case the entry leaves the index. So it does if
    /// the file now holds another entity's `id`: a copy, which an indexing
    /// leaves out too. `changes` gets what became of the entity.
    pub fn reload(&mut self, id: &Id, changes: &mut Changes) -> Result<Option<Id>> {
        let Some(&i) = self.by_id.get(id) else {
            return Err(Error::NotFound);
        };
        let entry = &self.documents[i];
        if entry.is_unsaved() {
            return Err(Error::Unsaved);
        }
        let readonly = match fs::metadata(&entry.path) {
            Ok(metadata) => metadata.permissions().readonly(),
            Err(err) if err.kind() == ErrorKind::NotFound => {
                self.leave(id, changes);
                return Ok(None);
            }
            Err(err) => return Err(Error::FileIo { err }),
        };
        let fresh = load(
            entry.path.clone(),
            entry.local.clone(),
            readonly,
            entry.doc.format(),
        )?;
        Ok(self.replace(id, fresh, changes))
    }

    // ------------------------------------------------------------------------
    /// `fresh`, just read, is `id`'s file now ([`Index::reload`]): the id it
    /// has, or `None` if that is another entity's, and `id` leaves.
    fn replace(&mut self, id: &Id, mut fresh: Entry, changes: &mut Changes) -> Option<Id> {
        let i = *self.by_id.get(id)?;
        if !fresh.doc.adopted() {
            fresh.doc.keep_id(*id); // a file without `id` keeps its entity
        }
        let fresh_id = fresh.doc.id();
        if fresh_id != *id
            && self.by_id.contains_key(&fresh_id)
            && !self.make_way(&fresh_id, changes)
        {
            log::warn!("{:?}: {fresh_id} is in the vault already", fresh.local);
            self.leave(id, changes);
            return None;
        }
        self.by_id.remove(id);
        self.by_id.insert(fresh_id, i);
        self.documents[i] = fresh;
        self.aliases.retain(|_, kept| kept != id);
        self.note_aliases(i);
        if fresh_id == *id {
            changes.saved.push(fresh_id);
        } else {
            changes.trashed.push(*id);
            changes.created.push(fresh_id);
        }
        changes.content.push(fresh_id);
        Some(fresh_id)
    }

    // ------------------------------------------------------------------------
    /// An entity with `id` in its block turned up: a file that is only known
    /// by it (vault.md#files) gets another one. Whether `id` is free now.
    fn make_way(&mut self, id: &Id, changes: &mut Changes) -> bool {
        let Some(&i) = self.by_id.get(id) else {
            return true;
        };
        if self.documents[i].doc.adopted() {
            return false;
        }
        let new = Id::generate();
        self.documents[i].doc.known_as(new);
        self.by_id.remove(id);
        self.by_id.insert(new, i);
        changes.created.push(new);
        changes.content.push(*id);
        true
    }

    // ------------------------------------------------------------------------
    /// `id`'s file is gone, or another entity's now: it leaves the index.
    fn leave(&mut self, id: &Id, changes: &mut Changes) {
        if let Some(entry) = self.remove(id) {
            changes.trashed.push(*id);
            changes.trashed_files.push(entry.local);
        }
    }

    // ------------------------------------------------------------------------
    /// Look at `id`'s file and take in a change made outside the app when
    /// that loses nothing of the app's (saving.md#file-checks):
    /// if the app had only read the file, it is read again
    /// ([`Index::reload`]); if the app had written its own edits to it,
    /// which the change replaced, it is left alone for the user to decide.
    /// For a document without unsaved edits; those go through a save.
    pub fn refresh(&mut self, id: &Id, changes: &mut Changes) -> Result<Refresh> {
        let Some(entry) = self.exact(id) else {
            return Err(Error::NotFound);
        };
        if entry.is_unsaved() || !entry.changed_on_disk()? {
            return Ok(Refresh::Unchanged);
        }
        if entry.written {
            return Ok(Refresh::Conflict);
        }
        Ok(Refresh::TakenIn(self.reload(id, changes)?))
    }

    // ------------------------------------------------------------------------
    /// Apply `change` to `id`'s document and save it if that changed
    /// anything ([`Index::write_change`]), recording a write in `changes`
    /// with its step.
    pub(crate) fn update(
        &mut self,
        id: &Id,
        changes: &mut Changes,
        change: impl FnOnce(&mut Document),
    ) -> Result<SaveOutcome> {
        let doc = self.exact(id).map(|e| &e.doc);
        let before = doc.map(Document::snapshot);
        let original = doc.and_then(original_file).map(str::to_string);
        let (outcome, body_changed) = self.write_change(id, OnConflict::Refuse, change)?;
        if outcome == SaveOutcome::Saved {
            changes.saved.push(*id);
            if body_changed {
                changes.content.push(*id);
            }
            self.follow_name(id, changes);
            if let Some(at) = original {
                self.follow_original(id, &at);
            }
            self.keep_step(id, before, changes);
        }
        Ok(outcome)
    }

    // ------------------------------------------------------------------------
    /// Apply `change` to `id`'s document and save it if that changed
    /// anything; also whether the body changed. On a conflict or a failed
    /// save the document's envelope and body -- all it holds -- are put back
    /// as they were, so memory keeps matching the file.
    fn write_change(
        &mut self,
        id: &Id,
        on_conflict: OnConflict,
        change: impl FnOnce(&mut Document),
    ) -> Result<(SaveOutcome, bool)> {
        let Some(&i) = self.by_id.get(id) else {
            return Err(Error::NotFound);
        };
        let doc = &mut self.documents[i].doc;
        let before = doc.snapshot();
        change(doc);
        let body_changed = doc.content() != before.1;
        // An overwrite writes even an unchanged document: the file is what
        // differs (Use ours after the app's own save was written over).
        if !doc.is_dirty() && on_conflict == OnConflict::Refuse {
            return Ok((SaveOutcome::Unchanged, false));
        }
        let saved = self.save(id, on_conflict);
        if !matches!(saved, Ok(SaveOutcome::Saved)) {
            self.documents[i].doc.restore(before);
        }
        self.note_aliases(i);
        Ok((saved?, body_changed))
    }

    // ------------------------------------------------------------------------
    fn check_writable(&self, id: &Id) -> Result<()> {
        match self.exact(id) {
            Some(e) if e.is_writable() => Ok(()),
            Some(e) => Err(Error::NotWritable {
                path: e.local.clone(),
            }),
            None => Err(Error::NotFound),
        }
    }

    // ------------------------------------------------------------------------
    /// The first of `ids` whose file changed outside the app since it was
    /// last read or written, so rewriting it would be a conflict.
    fn first_changed(&self, ids: &[Id]) -> Result<Option<Id>> {
        for id in ids {
            let Some(entry) = self.exact(id) else {
                return Err(Error::NotFound);
            };
            if entry.changed_on_disk()? {
                return Ok(Some(*id));
            }
        }
        Ok(None)
    }

    // ------------------------------------------------------------------------
    /// `id` may take the change `link`: one added is to another entity in
    /// the vault.
    fn check_link(&self, id: &Id, link: Link) -> Result<()> {
        match link {
            Link::Add(to) if to == *id => Err(Error::InvalidArgument { arg: "to".into() }),
            Link::Add(to) => self.check_named(&to, "to"),
            Link::Remove(_) => Ok(()),
        }
    }

    // ------------------------------------------------------------------------
    /// `id`, given as `arg`, may be named in another entity's file: it is in
    /// the vault, and its id is its file's own ([`Document::is_entity`]).
    pub fn check_named(&self, id: &Id, arg: &str) -> Result<()> {
        match self.get(id) {
            None => Err(Error::InvalidArgument { arg: arg.into() }),
            Some(doc) if !doc.is_entity() => Err(Error::Unsupported {
                what: "a link to a file without an id".to_string(),
            }),
            Some(_) => Ok(()),
        }
    }

    // ------------------------------------------------------------------------
    fn check_thread(&self, id: &Id) -> Result<()> {
        match self.get(id) {
            Some(doc) if doc.kind() == DocumentType::Thread => Ok(()),
            Some(_) => Err(Error::WrongKind),
            None => Err(Error::NotFound),
        }
    }

    // ------------------------------------------------------------------------
    /// The open vault's root: `InvalidPath` without one, as an index without
    /// a vault has an empty root.
    fn open_root(&self) -> Result<&Path> {
        if self.root.as_os_str().is_empty() {
            return Err(Error::InvalidPath {
                path: PathBuf::new(),
            });
        }
        Ok(&self.root)
    }

    // ------------------------------------------------------------------------
    fn check_topic(&self, id: &Id) -> Result<()> {
        match self.get(id) {
            Some(doc) if doc.kind() == DocumentType::Topic => Ok(()),
            Some(_) => Err(Error::WrongKind),
            None => Err(Error::NotFound),
        }
    }

    // ------------------------------------------------------------------------
    pub fn get(&self, id: &Id) -> Option<&Document> {
        self.entry(id).map(|e| &e.doc)
    }

    // ------------------------------------------------------------------------
    /// The entity `id`, else the contact it was merged into
    /// (`contact.merged`), so a reference to a merged contact finds the kept
    /// one.
    pub fn entry(&self, id: &Id) -> Option<&Entry> {
        self.exact(id).or_else(|| self.exact(self.aliases.get(id)?))
    }

    // ------------------------------------------------------------------------
    /// The entity `id` itself, never the contact an alias names: for writes,
    /// the trash and undo.
    pub fn exact(&self, id: &Id) -> Option<&Entry> {
        self.by_id.get(id).and_then(|&i| self.documents.get(i))
    }

    // ------------------------------------------------------------------------
    /// Each contact merged into another, by its id: the kept one's.
    pub fn aliases(&self) -> &HashMap<Id, Id> {
        &self.aliases
    }

    // ------------------------------------------------------------------------
    pub fn all(&self) -> &[Entry] {
        &self.documents
    }

    // ------------------------------------------------------------------------
    pub fn broken(&self) -> Vec<&Entry> {
        self.documents
            .iter()
            .filter(|e| e.doc.is_broken())
            .collect::<Vec<_>>()
    }

    // ------------------------------------------------------------------------
    pub fn members_of(&self, topic_id: &Id) -> Vec<&Entry> {
        self.documents
            .iter()
            .filter(|e| e.doc.topics().iter().any(|p| p == topic_id))
            .collect()
    }

    // ------------------------------------------------------------------------
    /// The first entity of the type `kind` whose `remote:` source block has
    /// the property `key: value` (e.g. `message-id`), from `account` if one
    /// is given. The type tells an email from its attachments, which name its
    /// message too.
    pub fn find_remote(
        &self,
        kind: DocumentType,
        account: Option<&Id>,
        key: &str,
        value: &str,
    ) -> Option<Id> {
        self.documents
            .iter()
            .filter(|e| e.doc.kind() == kind)
            .find(|e| remote_values(&e.doc, account, key).any(|v| v == value))
            .map(|e| e.doc.id())
    }

    // ------------------------------------------------------------------------
    /// Every value of the `remote:` property `key` on the entities of the
    /// type `kind`, from `account` if one is given.
    pub fn remote_values(
        &self,
        kind: DocumentType,
        account: Option<&Id>,
        key: &str,
    ) -> HashSet<String> {
        self.documents
            .iter()
            .filter(|e| e.doc.kind() == kind)
            .flat_map(|e| remote_values(&e.doc, account, key))
            .map(str::to_string)
            .collect()
    }

    // ------------------------------------------------------------------------
    /// The files imported from the folder watch `watch` (the `origin`s of
    /// every `scan:` block naming it), each with the entity it went into.
    pub fn scan_origins(&self, watch: &Id) -> HashMap<String, Id> {
        let mut origins = HashMap::new();
        for entry in &self.documents {
            let Some(Source::Scan(scan)) = entry.doc.source() else {
                continue;
            };
            if scan.watch.as_ref() == Some(watch) {
                for origin in scan.origin.as_slice() {
                    origins.insert(origin.clone(), entry.doc.id());
                }
            }
        }
        origins
    }

    // ------------------------------------------------------------------------
    /// The scanned files in the vault by their SHA-256 (the `hash`es of every
    /// `scan:` block), each with the entity it went into.
    pub fn scan_hashes(&self) -> HashMap<&str, Id> {
        let mut hashes = HashMap::new();
        for entry in &self.documents {
            if let Some(Source::Scan(scan)) = entry.doc.source() {
                for hash in scan.hash.as_slice() {
                    hashes.insert(hash.as_str(), entry.doc.id());
                }
            }
        }
        hashes
    }

    // ------------------------------------------------------------------------
    /// The members of `thread_id` -- entities whose `message.threads` lists
    /// it -- in thread order: by `date`, ties broken by `id` (UUIDv7).
    pub fn thread_members(&self, thread_id: &Id) -> Vec<&Entry> {
        let mut members: Vec<&Entry> = self
            .documents
            .iter()
            .filter(|e| {
                e.doc
                    .roles()
                    .message
                    .as_ref()
                    .is_some_and(|m| m.threads.contains(thread_id))
            })
            .collect();
        sort_by_date(&mut members);
        members
    }

    // ------------------------------------------------------------------------
    /// The statements of the bank account `account`, each with its entity.
    pub fn statements_of(&self, account: Id) -> impl Iterator<Item = (&Document, &Statement)> {
        self.documents.iter().filter_map(move |e| {
            let statement = e.doc.roles().statement.as_ref()?;
            (statement.account == Some(account)).then_some((&e.doc, statement))
        })
    }

    // ------------------------------------------------------------------------
    /// The entities linked to `id` that stand for a file
    /// (`document.original`): an email's attachments, in the index's order.
    pub fn attachments_of(&self, id: Id) -> impl Iterator<Item = &Entry> {
        self.documents
            .iter()
            .filter(move |e| e.doc.linked_to().contains(&id) && e.doc.original().is_some())
    }

    // ------------------------------------------------------------------------
    /// The subtasks of the task `id`, in the index's order.
    pub fn subtasks_of(&self, id: Id) -> impl Iterator<Item = &Entry> {
        self.documents
            .iter()
            .filter(move |e| e.doc.subtask_of() == Some(id))
    }
}

// ----------------------------------------------------------------------------
/// Sort `entries` by `date`, ties broken by `id` (UUIDv7, so creation
/// order), the undated ones first: thread order.
pub(crate) fn sort_by_date(entries: &mut [&Entry]) {
    entries.sort_by_key(|e| (e.doc.date(), e.doc.id()));
}

// ----------------------------------------------------------------------------
/// The values of the property `key` in `doc`'s `remote:` source block
/// (vault.md#remote: a list of `{key: value}` maps), if it came
/// from `account` (or any account, for `None`).
fn remote_values<'a>(
    doc: &'a Document,
    account: Option<&Id>,
    key: &'a str,
) -> impl Iterator<Item = &'a str> + 'a {
    doc.remote_from(account)
        .into_iter()
        .flat_map(move |remote| remote.values(key))
}

// ----------------------------------------------------------------------------
fn load(path: PathBuf, local: PathBuf, readonly: bool, format: FileFormat) -> Result<Entry> {
    let file = read_file(&path)?;
    Ok(parse_file(path, local, readonly, format, file))
}

// ----------------------------------------------------------------------------
/// The entity's file at `local` in the vault `root` as it is now, in no
/// index: its text and its entity.
pub fn read_document(root: &Path, local: &Path) -> Result<(FileText, Document)> {
    let format = FileFormat::of_path(local).ok_or(Error::NotFound)?;
    let path = root.join(local);
    let file = read_file(&path)?;
    let entry = parse_file(path, local.to_path_buf(), false, format, file.clone());
    Ok((file, entry.doc))
}

// ----------------------------------------------------------------------------
fn read_file(path: &Path) -> Result<FileText> {
    let mut file = fs::File::open(path)?;
    // Stamped before reading: a change in between shows up as a conflict
    // on the next save, never as an overwrite.
    let stamp = FileStamp::of(&file.metadata()?);
    let mut text = String::new();
    file.read_to_string(&mut text)?;
    Ok(FileText { stamp, text })
}

// ----------------------------------------------------------------------------
/// The entry of the file at `path` holding `file`'s text.
fn parse_file(
    path: PathBuf,
    local: PathBuf,
    readonly: bool,
    format: FileFormat,
    file: FileText,
) -> Entry {
    let (bom, crlf, text) = normalize(file.text);
    let name = local.file_stem().map(|stem| stem.to_string_lossy());
    let doc = Document::load(text, format)
        .named_by_file(&name.unwrap_or_default())
        .stamped(Some(file.stamp));
    if let Some(e) = doc.error() {
        log::error!("{path:?}: {e}");
    }

    Entry {
        path,
        local,
        readonly,
        bom,
        crlf,
        written: false,
        doc,
    }
}

// ----------------------------------------------------------------------------
/// The file name of `doc`'s original: the file beside its own that goes
/// with it, a document's (`document.original.file`) or a contact's photo
/// (`contact.photo`). Only a plain name and not an entity's: anything else
/// could point out of the entity's folder, or at another entity's file.
fn original_file(doc: &Document) -> Option<&str> {
    let file = match doc.original() {
        Some(original) => original.file.as_deref()?,
        None => doc.roles().contact.as_ref()?.photo.as_deref()?,
    };
    let mut parts = Path::new(file).components();
    let plain = matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    );
    (plain && FileFormat::of_path(Path::new(file)).is_none()).then_some(file)
}

// ----------------------------------------------------------------------------
/// Whether `doc` names an original ([`original_file`]), even one that
/// isn't a plain name.
fn names_original(doc: &Document) -> bool {
    let photo = doc.roles().contact.as_ref().map(|c| &c.photo);
    doc.original().is_some() || photo.is_some_and(Option::is_some)
}

// ----------------------------------------------------------------------------
/// Name `file` as `doc`'s original, where [`original_file`] reads it.
fn set_original_file(doc: &mut Document, file: String) {
    if let Some(mut original) = doc.original().cloned() {
        original.file = Some(file);
        doc.set_original(original);
    } else if let Some(mut contact) = doc.roles().contact.clone() {
        contact.photo = Some(file);
        doc.set_contact(Some(contact));
    }
}

#[cfg(test)]
mod tests;
