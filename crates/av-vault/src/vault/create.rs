//! New entities written: a thread, a topic, a document with its original
//! file.

use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::fs::FileStamp;
use av_utils::id::Id;
use av_utils::text::{LineEnding, unique_trimmed};
use serde::Deserialize;

use super::{
    Changes, Entry, FileStep, Index, OnConflict, Op, SaveOutcome, names_original, original_file,
    set_original_file,
};
use crate::document::{Document, FileFormat};
use crate::envelope::{Bare, DocumentType, Original, Roles, Source, Thread, Topic};
use crate::filename;
use crate::schema::layout;
use crate::shared::{Classification, one_or_many};

// ----------------------------------------------------------------------------
/// An entity to make in the app (New, [`Index::create_new`]): its role
/// blocks, which decide its type, and the well-known fields it starts with.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
pub struct NewEntity {
    /// The id it gets (an applied proposal's); none, a fresh one. The page
    /// can't give it.
    #[serde(skip)]
    pub id: Option<Id>,
    pub roles: Roles,
    /// Empty: none, an untitled entity.
    pub title: String,
    /// Not given: the `now` of [`Index::create_new`]; an event's is its `start`.
    pub date: Option<DateTime>,
    pub topics: Vec<Id>,
    pub labels: Vec<String>,
    /// The entities it is linked to (`linked-to`); the page gives one.
    #[serde(deserialize_with = "one_or_many")]
    pub linked_to: Vec<Id>,
    /// The markdown body; a list or a record has none.
    pub content: String,
    /// Its own classification (vault.md#metadata); none, the vault's
    /// default.
    pub classification: Option<Classification>,
    /// Its own fields by path (`Document::with_fields`): a record's keys.
    pub fields: BTreeMap<String, serde_yaml_ng::Value>,
}

// ----------------------------------------------------------------------------
/// What a copy of an entity gets of its own ([`Index::duplicate`]).
#[derive(Debug)]
pub struct Copy {
    pub id: Id,
    /// Empty: none, an untitled entity.
    pub title: String,
    /// The calendar an event's copy goes into; `None` for none.
    pub calendar: Option<Id>,
    /// The task list a task's copy goes into; `None` for none.
    pub list: Option<Id>,
}

// ----------------------------------------------------------------------------
impl Index {
    // Structural operations: each validates everything it will touch first
    // -- including that no file to rewrite changed outside the app, so a
    // conflict writes nothing -- then changes and saves entity by entity,
    // recording each file it wrote in `changes`. A failed save restores that
    // entity's in-memory state, so the index always matches the disk.

    // ------------------------------------------------------------------------
    /// Create a new thread titled `title` with `members` as its members; its
    /// id is the first of `changes.created`. It has no topics of its own:
    /// its topics are its members' (vault.md#thread). The thread's file
    /// gets its generated name (`filename::generated_name`) in the first
    /// member's folder, and is never written over an existing file.
    pub fn create_thread(
        &mut self,
        title: String,
        members: &[Id],
        now: DateTime,
        changes: &mut Changes,
    ) -> Result<SaveOutcome> {
        let Some(first) = members.first() else {
            return Err(Error::InvalidArgument {
                arg: "members".into(),
            });
        };
        for id in members {
            self.check_writable(id)?;
        }
        if let Some(changed) = self.first_changed(members)? {
            return Ok(SaveOutcome::Conflict(changed));
        }
        let folder = self.exact(first).and_then(|e| e.local.parent());
        let folder = folder.map(Path::to_path_buf).unwrap_or_default();

        let roles = Roles {
            thread: Some(Thread::default()),
            ..Default::default()
        };
        let doc = Document::create(
            roles,
            Source::Created(Bare::default()),
            title,
            Vec::new(),
            FileFormat::YAML,
            now,
        );
        let id = self.create(doc, &folder, changes)?;

        for member in members {
            if let conflict @ SaveOutcome::Conflict(_) =
                self.update(member, changes, |doc| doc.join_thread(id))?
            {
                return Ok(conflict);
            }
        }
        Ok(SaveOutcome::Saved)
    }

    // ------------------------------------------------------------------------
    /// Create a new topic titled `title`, its block `topic` (a
    /// blueprint's, or empty). Its file gets its generated name
    /// (`filename::generated_name`) in `Topics/`, the conventional folder
    /// (vault.md#vault-layout), and is markdown, so its body can serve as
    /// the topic's readme.
    pub fn create_topic(
        &mut self,
        title: String,
        topic: Topic,
        now: DateTime,
        changes: &mut Changes,
    ) -> Result<Id> {
        let roles = Roles {
            topic: Some(topic),
            ..Default::default()
        };
        let doc = Document::create(
            roles,
            Source::Created(Bare::default()),
            title,
            Vec::new(),
            FileFormat::Markdown,
            now,
        );
        self.create(doc, Path::new(layout::TOPICS), changes)
    }

    // ------------------------------------------------------------------------
    /// Make the entity `new` (New in the app): a document, task, event,
    /// contact, list or record, as its roles derive -- the other types have
    /// flows of their own, and are refused. It is created here (`created:
    /// {}`), a list or record as YAML without a body, the others as markdown,
    /// in the conventional folder of its type ([`layout`]). Its `date` is an
    /// event's start, else the one given, else `now`. Nothing is written if an
    /// event has no start or names a calendar that isn't one of the vault's,
    /// a task a list that isn't one, one of `topics` isn't a topic,
    /// `linked_to` isn't in the vault, a task is to be a subtask of anything
    /// but a task that is none itself, a message block names threads (a
    /// thread's own command adds them), or its `fields` reach more than its
    /// own fields, or its `id` is in the vault.
    pub fn create_new(
        &mut self,
        new: NewEntity,
        now: DateTime,
        changes: &mut Changes,
    ) -> Result<Id> {
        let invalid = |arg: &str| Error::InvalidArgument { arg: arg.into() };
        let kind = new.roles.derived_type();
        let (format, folder) = kind.and_then(made_in).ok_or_else(|| invalid("roles"))?;
        if new.id.is_some_and(|id| self.get(&id).is_some()) {
            return Err(invalid("id"));
        }
        if new
            .roles
            .message
            .as_ref()
            .is_some_and(|m| !m.threads.is_empty())
        {
            return Err(invalid("message.threads"));
        }
        let date = match &new.roles.event {
            Some(event) => Some(event.start.ok_or_else(|| invalid("event.start"))?),
            None => new.date,
        };
        let is_a = |id: &Id, kind| self.get(id).is_some_and(|d| d.kind() == kind);
        let calendar = new.roles.event.as_ref().and_then(|e| e.calendar);
        if calendar.is_some_and(|id| !is_a(&id, DocumentType::Calendar)) {
            return Err(invalid("event.calendar"));
        }
        let list = new.roles.task.as_ref().and_then(|t| t.list);
        if list.is_some_and(|id| !is_a(&id, DocumentType::TaskList)) {
            return Err(invalid("task.list"));
        }
        let is_topic = |id: &Id| is_a(id, DocumentType::Topic);
        if !new.topics.iter().all(is_topic) {
            return Err(invalid("topics"));
        }
        for to in &new.linked_to {
            self.check_named(to, "linked_to")?;
        }
        let parent = new.roles.task.as_ref().and_then(|t| t.subtask_of);
        let takes_subtasks = |id| {
            self.get(&id)
                .is_some_and(|d| d.roles().task.is_some() && d.subtask_of().is_none())
        };
        if !parent.is_none_or(takes_subtasks) {
            return Err(invalid("task.subtask-of"));
        }

        let mut doc = Document::create(
            new.roles,
            Source::Created(Bare::default()),
            String::new(),
            new.topics,
            format,
            now,
        );
        doc.set_title(new.title);
        if let Some(id) = new.id {
            doc.set_id(id);
        }
        if let Some(date) = date {
            doc.set_date(date);
        }
        doc.set_labels(unique_trimmed(new.labels));
        for to in new.linked_to {
            doc.add_link(to);
        }
        doc.set_classification(new.classification);
        if !new.fields.is_empty() {
            let envelope = doc
                .with_fields(&new.fields)
                .ok_or_else(|| invalid("fields"))?;
            doc.set_envelope(envelope);
        }
        let body = new.content.trim_end();
        if format == FileFormat::Markdown && !body.is_empty() {
            doc.set_content(format!("{body}\n"));
        }
        self.create(doc, Path::new(folder), changes)
    }

    // ------------------------------------------------------------------------
    /// Copy the entity `id`, a document, task, event, list or record, as a
    /// new one made here ([`Document::copied`]) that is `copy`'s own, in the
    /// folder New makes its type in. Dated `now`, an event its start. It is
    /// in no thread; a task starts open; an event comes without its guests
    /// and exceptions, which are Google's, and isn't cancelled. `WrongKind`
    /// for another type (a contact's copy would be a second person with its
    /// emails), `NotWritable` for one the app can't write; nothing is written if
    /// `calendar` or `list` isn't one of the vault's.
    pub fn duplicate(
        &mut self,
        id: &Id,
        copy: Copy,
        now: DateTime,
        changes: &mut Changes,
    ) -> Result<Id> {
        let source = self.get(id).ok_or(Error::NotFound)?;
        let kind = source.kind();
        if kind == DocumentType::Contact {
            return Err(Error::WrongKind);
        }
        let (_, folder) = made_in(kind).ok_or(Error::WrongKind)?;
        self.check_writable(id)?;
        let is_a = |id: &Id, kind| self.get(id).is_some_and(|d| d.kind() == kind);
        let named = [
            (copy.calendar, DocumentType::Calendar, "calendar"),
            (copy.list, DocumentType::TaskList, "list"),
        ];
        for (id, kind, arg) in named {
            if id.is_some_and(|id| !is_a(&id, kind)) {
                return Err(Error::InvalidArgument { arg: arg.into() });
            }
        }

        let mut doc = source.copied();
        doc.set_id(copy.id);
        doc.set_title(copy.title);
        doc.change_roles(|roles| {
            if let Some(message) = &mut roles.message {
                message.threads.clear();
            }
            roles.message.take_if(|message| message.is_empty());
            if let Some(task) = &mut roles.task {
                task.status = Some("todo".into());
                task.done = None;
                task.list = copy.list;
            }
            if let Some(event) = &mut roles.event {
                event.calendar = copy.calendar;
                event.guests.clear();
                event.exceptions.clear();
                event.status.take_if(|status| status == "cancelled");
            }
        });
        let start = doc.roles().event.as_ref().and_then(|e| e.start);
        doc.set_date(start.unwrap_or(now));
        self.create(doc, Path::new(folder), changes)
    }

    // ------------------------------------------------------------------------
    /// Write the new entity `doc` to a file with its generated name in
    /// `folder` (vault-relative), never over an existing file, and add it to
    /// the index. Its source names who the operation is by (`changes.by`).
    /// Without an open vault (no root) it is `InvalidPath`.
    pub fn create(
        &mut self,
        mut doc: Document,
        folder: &Path,
        changes: &mut Changes,
    ) -> Result<Id> {
        self.open_root()?;
        doc.made_by(changes.by.as_ref());
        let local = folder.join(filename::generated_name(&doc));
        let step = FileStep::created(local.clone(), &doc);
        let id = self.create_at(doc, local)?;
        changes.wrote(step);
        changes.created.push(id);
        Ok(id)
    }

    // ------------------------------------------------------------------------
    /// Take back the making of a new entity, `made` its file's part in that
    /// step: its file is removed, not trashed, as if it had never been made
    /// (saving.md#new-entries). Whether it was taken back: only an entity
    /// that still holds what it was made with, in memory and on disk, that
    /// says nothing ([`says_nothing`]) and that nothing links to.
    pub fn take_back(&mut self, made: &FileStep, changes: &mut Changes) -> Result<bool> {
        let id = made.id;
        let Some(entry) = self.exact(&id) else {
            return Ok(false);
        };
        let (held, gone) = made.transition(Op::Undo);
        if !self.holds(made, held, gone)? || !says_nothing(&entry.doc) || self.is_linked(&id) {
            return Ok(false);
        }
        fs::remove_file(&entry.path)?;
        if let Some(entry) = self.remove(&id) {
            changes.trashed_files.push(entry.local);
            changes.trashed.push(id);
        }
        Ok(true)
    }

    // ------------------------------------------------------------------------
    /// After a save of `id`: its file gets the name its date, title and type
    /// give now ([`filename::renamed`]), if its name is one generated for
    /// it and it doesn't say `rename: false`. A rename that fails leaves the
    /// name, in the log; the next save tries again.
    pub(super) fn follow_name(&mut self, id: &Id, changes: &mut Changes) {
        let Some(&i) = self.by_id.get(id) else {
            return;
        };
        let entry = &self.documents[i];
        let name = entry.local.file_name().and_then(|n| n.to_str());
        let Some(name) = name.and_then(|name| filename::renamed(name, &entry.doc)) else {
            return;
        };
        if entry.doc.rename() == Some(false) || entry.doc.is_foreign() {
            return;
        }
        let (path, local) = (
            entry.path.with_file_name(&name),
            entry.local.with_file_name(&name),
        );
        if let Err(err) = rename_new(&entry.path, &path) {
            log::warn!("{:?} keeps its name: {err}", entry.local);
            return;
        }
        let entry = &mut self.documents[i];
        entry.path = path;
        let before = std::mem::replace(&mut entry.local, local);
        changes.trashed_files.push(before);
        changes.renamed.push(*id);
    }

    // ------------------------------------------------------------------------
    /// After a save of `id`, whose original was at `was` in its folder before
    /// it: the original gets the name that goes with its document's
    /// ([`filename::original_renamed`]), and `original.file` (a contact's
    /// `photo`) says where it is. The original is the file the document
    /// names, if there is one, else the one at `was`: an Undo puts back a
    /// name its file doesn't have yet. A rename that fails leaves the
    /// original where it is, in the log.
    pub(super) fn follow_original(&mut self, id: &Id, was: &str) {
        let Some(entry) = self.exact(id) else {
            return;
        };
        let Some(dir) = entry.path.parent().filter(|_| names_original(&entry.doc)) else {
            return;
        };
        let at = match original_file(&entry.doc) {
            Some(file) if dir.join(file).exists() => file.to_string(),
            _ => was.to_string(),
        };
        let name = entry.local.file_name().and_then(|n| n.to_str());
        let to = name.and_then(|name| filename::original_renamed(&at, &entry.doc, name));
        let mut place = at.clone();
        if let Some(to) = to.filter(|_| entry.doc.rename() != Some(false)) {
            match rename_new(&dir.join(&at), &dir.join(&to)) {
                Ok(()) => place = to,
                Err(err) => log::warn!("{:?}: its original keeps its name: {err}", entry.local),
            }
        }
        if original_file(&entry.doc) == Some(place.as_str()) {
            return;
        }
        let (dir, local) = (dir.to_path_buf(), entry.local.clone());
        let said = self.write_change(id, OnConflict::Refuse, |d| {
            set_original_file(d, place.clone())
        });
        if !matches!(said, Ok((SaveOutcome::Saved, _))) {
            log::warn!("{local:?}: where its original is wasn't written");
            if place != at {
                fs::rename(dir.join(&place), dir.join(&at)).ok();
            }
        }
    }

    // ------------------------------------------------------------------------
    /// Whether an entity or a transaction of the vault is linked to `id`, or
    /// a subtask or an attachment of it.
    fn is_linked(&self, id: &Id) -> bool {
        self.documents.iter().any(|entry| {
            let statement = entry.doc.roles().statement.as_ref();
            let mut transactions = statement.iter().flat_map(|s| &s.transactions);
            entry.doc.linked_to().contains(id)
                || entry.doc.subtask_of() == Some(*id)
                || entry.doc.attached_to() == Some(*id)
                || transactions.any(|t| t.linked_to.as_slice().contains(id))
        })
    }

    // ------------------------------------------------------------------------
    /// Write the new entity `doc` to the file `local` (vault-relative),
    /// never over an existing file, and add it to the index.
    pub(super) fn create_at(&mut self, doc: Document, local: PathBuf) -> Result<Id> {
        let path = self.root.join(&local);
        write_new(&path, doc.save()?.as_bytes())?;
        let stamp = FileStamp::read(&path).ok().flatten();

        let id = doc.id();
        let mut entry = Entry {
            path,
            local,
            readonly: false,
            bom: String::new(),
            crlf: LineEnding::default(),
            written: true,
            doc,
        };
        entry.doc.written(stamp);
        self.insert(entry);
        Ok(id)
    }

    // ------------------------------------------------------------------------
    /// Write the new document `doc` with its original (vault.md#document):
    /// `bytes`, the file that came as `name`. The file is written first,
    /// named after the document ([`filename::original_name`]), then the
    /// document as [`Index::create`] writes it; if that fails, the file is
    /// removed again. Flags of the original `doc` has already
    /// (`Original::encrypted`) are kept.
    pub fn create_with_original(
        &mut self,
        mut doc: Document,
        folder: &Path,
        name: &str,
        bytes: &[u8],
        changes: &mut Changes,
    ) -> Result<Id> {
        self.open_root()?;
        let mut original = Original {
            file: None,
            name: Some(name.to_string()),
            size: Some(bytes.len() as u64),
            ..doc.original().cloned().unwrap_or_default()
        };
        // Named once the role is set: the role decides the type in the name.
        doc.set_original(original.clone());
        let ext = Path::new(name).extension().and_then(|e| e.to_str());
        let file = filename::original_name(&doc, ext.unwrap_or_default());
        let path = self.root.join(folder).join(&file);
        write_new(&path, bytes)?;
        original.file = Some(file);
        doc.set_original(original);
        self.create(doc, folder, changes).inspect_err(|_| {
            fs::remove_file(&path).ok();
        })
    }

    // ------------------------------------------------------------------------
    /// Where `id`'s original is: its file next to the entity's
    /// ([`original_file`]); `None` without one.
    pub fn original_path(&self, id: &Id) -> Option<PathBuf> {
        let entry = self.exact(id)?;
        Some(entry.path.with_file_name(original_file(&entry.doc)?))
    }
}

// ----------------------------------------------------------------------------
/// The format and the conventional folder ([`layout`]) New makes an entity of
/// the type `kind` in; `None` for a type with a flow of its own.
fn made_in(kind: DocumentType) -> Option<(FileFormat, &'static str)> {
    Some(match kind {
        DocumentType::Document => (FileFormat::Markdown, layout::DOCUMENTS),
        DocumentType::Task => (FileFormat::Markdown, layout::TASKS),
        DocumentType::Event => (FileFormat::Markdown, layout::CREATED_EVENTS),
        DocumentType::Contact => (FileFormat::Markdown, layout::CONTACTS),
        DocumentType::List => (FileFormat::YAML, layout::LISTS),
        DocumentType::Record => (FileFormat::YAML, layout::RECORDS),
        _ => return None,
    })
}

// ----------------------------------------------------------------------------
/// Rename `from` to `to`, never over an existing file.
fn rename_new(from: &Path, to: &Path) -> Result<()> {
    if to.try_exists()? {
        return Err(Error::FileExists {
            path: to.to_path_buf(),
        });
    }
    Ok(fs::rename(from, to)?)
}

// ----------------------------------------------------------------------------
/// Whether the new entity `doc` says nothing yet: no title and no body, an
/// event no more than its time, and no other program has it either (a
/// calendar it was synced to). A trip's stay or journey, which New makes
/// with its days and places, says something.
fn says_nothing(doc: &Document) -> bool {
    doc.title().is_empty()
        && doc.content().trim().is_empty()
        && doc
            .roles()
            .event
            .as_ref()
            .is_none_or(|e| e.event_type.is_none())
        && matches!(doc.source(), Some(Source::Created(_)))
}

// ----------------------------------------------------------------------------
/// Write `bytes` to a new file at `path`, creating its folder; fails rather
/// than replace a file that already exists. A write that fails (a full
/// disk) removes the file again, so no cut-off one is left; a rename can't
/// do that here, as it would replace a file there. A failure is
/// `Error::FileWrite` with `path`.
fn write_new(path: &Path, bytes: &[u8]) -> Result<()> {
    let written = (|| {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)?;
        file.write_all(bytes)
            .and_then(|()| file.sync_all())
            .inspect_err(|_| {
                drop(file);
                let _ = fs::remove_file(path); // best effort, as write_atomic's
            })
    })();
    written.map_err(|err| Error::FileWrite {
        path: path.to_path_buf(),
        err,
    })
}
