//! An entity: its envelope (`envelope.rs`) and its body, split from and
//! composed into its file (vault.md#files).

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::fs::FileStamp;
use av_utils::id::Id;
use serde_yaml_ng::Value;

use crate::change::Link;
use crate::envelope::{
    BankAccount, Bare, Calendar, Contact, Conversation, DocumentType, Email, Envelope, Event,
    IdDocument, Message, Original, RecurringPayment, Remote, Roles, Source, Statement, Task, Topic,
};
use crate::markdown;
use crate::shared::{Classification, ContactRef, DocType};

/// The most characters of a text's first line shown as a title.
const TITLE_CHARS: usize = 80;

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FileFormat {
    Markdown,
    YAML,
}

impl FileFormat {
    // ------------------------------------------------------------------------
    /// The format of a file with the extension `ext`, any case: `md`, `yaml`
    /// or `yml`; `None` for any other, which isn't an entity.
    pub(crate) fn of_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "md" => Some(Self::Markdown),
            "yaml" | "yml" => Some(Self::YAML),
            _ => None,
        }
    }

    // ------------------------------------------------------------------------
    /// The format of the file `path`, by its extension.
    pub(crate) fn of_path(path: &Path) -> Option<Self> {
        Self::of_extension(path.extension()?.to_str()?)
    }

    // ------------------------------------------------------------------------
    /// The extension a new file of the format gets.
    pub(crate) fn extension(self) -> &'static str {
        match self {
            Self::Markdown => "md",
            Self::YAML => "yaml",
        }
    }
}

// ----------------------------------------------------------------------------
/// The roles of a document without frontmatter.
static NO_ROLES: Roles = Roles {
    topic: None,
    thread: None,
    calendar: None,
    task_list: None,
    bank_account: None,
    document: None,
    message: None,
    statement: None,
    recurring_payment: None,
    event: None,
    task: None,
    contact: None,
    id_documents: None,
    record: None,
    list: None,
    email: None,
    conversation: None,
};

// ----------------------------------------------------------------------------
/// An entity: its frontmatter (the envelope) and its body. The envelope is
/// the only copy of the metadata; it is read through the accessors and
/// changed through the setters, which keep the file's shape (vault.md#files).
#[derive(Debug)]
pub struct Document {
    /// The entity's identity in the index: the envelope's `id`, or for a file
    /// without, the one the catalog knows it by, else one made up.
    id: Id,
    /// The frontmatter; `None` for a file without, or with a broken one.
    envelope: Option<Envelope>,
    content: String,
    format: FileFormat,
    /// What the file held when the app last read or wrote it; `None` for an
    /// entity made in the app that isn't written yet.
    disk: Option<OnDisk>,
    /// Why the frontmatter couldn't be read, of a broken file: it has an
    /// `avelor` block, but something doesn't fit, and it is never written
    /// (vault.md#files).
    error: Option<Error>,
}

// ----------------------------------------------------------------------------
/// The file as the app last read or wrote it.
#[derive(Debug)]
struct OnDisk {
    envelope: Option<Envelope>,
    content: String,
    /// Its modified time and size then; `None` if it couldn't be read,
    /// which makes the next write a conflict: the safe side.
    stamp: Option<FileStamp>,
}

// ----------------------------------------------------------------------------
impl Document {
    // ------------------------------------------------------------------------
    /// The document `text` of a file in `format`. Its stamp is set by the
    /// reader (`stamped`).
    pub fn load(text: String, format: FileFormat) -> Self {
        let (envelope, content, error) = parse_document(format, &text);
        let content = content.to_string();
        let id = envelope
            .as_ref()
            .and_then(|e| e.id)
            .unwrap_or_else(Id::generate);
        let disk = OnDisk {
            envelope: envelope.clone(),
            content: content.clone(),
            stamp: None,
        };
        Self {
            id,
            envelope,
            content,
            format,
            disk: Some(disk),
            error,
        }
    }

    // ------------------------------------------------------------------------
    /// A new entity made in the app (not loaded from a file): a fresh `id`,
    /// dated `date`, already adopted, with the envelope built from the given
    /// fields. It has no on-disk state yet, so it is dirty until saved.
    pub fn create(
        roles: Roles,
        source: Source,
        title: String,
        topics: Vec<Id>,
        format: FileFormat,
        date: DateTime,
    ) -> Self {
        let id = Id::generate();
        let envelope = Envelope {
            id: Some(id),
            title: Some(title),
            date: Some(date),
            topics,
            source: Some(source),
            roles,
            ..Default::default()
        };
        Self {
            id,
            envelope: Some(envelope),
            content: String::new(),
            format,
            disk: None,
            error: None,
        }
    }

    // ------------------------------------------------------------------------
    /// A copy of the entity as a new one made in the app: an `id` of its own,
    /// not written yet, everything else the entity says. Its original (a
    /// contact's photo) stays the entity's alone, as two can't share one
    /// file, and so do the email that came with, its star, its place in the
    /// archive and the file name it keeps.
    pub fn copied(&self) -> Self {
        let id = Id::generate();
        let mut envelope = self.envelope.clone().unwrap_or_default();
        envelope.id = Some(id);
        envelope.source = Some(Source::Created(Bare::default()));
        envelope.rename = None;
        envelope.starred = None;
        envelope.archived = None;
        if let Some(document) = &mut envelope.roles.document {
            document.original = None;
            document.attached_to = None;
        }
        if let Some(contact) = &mut envelope.roles.contact {
            contact.photo = None;
        }
        Self {
            id,
            envelope: Some(envelope),
            content: self.content.clone(),
            format: self.format,
            disk: None,
            error: None,
        }
    }

    // ------------------------------------------------------------------------
    /// A file not imported yet that gives no title goes by its file's name,
    /// `name` (vault.md#titles), unless that is a generated one, which says
    /// less than its text; any other document stays as it is.
    pub(crate) fn named_by_file(mut self, name: &str) -> Self {
        if self.is_foreign() && self.title().is_empty() && !crate::filename::is_generated(name) {
            self.envelope_mut().title = Some(name.to_string());
            if let Some(disk) = &mut self.disk {
                disk.envelope = self.envelope.clone();
            }
        }
        self
    }

    // ------------------------------------------------------------------------
    /// The document as read from a file stamped `stamp`.
    pub(crate) fn stamped(mut self, stamp: Option<FileStamp>) -> Self {
        if let Some(disk) = &mut self.disk {
            disk.stamp = stamp;
        }
        self
    }

    // ------------------------------------------------------------------------
    /// The document was written to its file, now stamped `stamp`: what it
    /// holds is what is on disk.
    pub(crate) fn written(&mut self, stamp: Option<FileStamp>) {
        self.disk = Some(OnDisk {
            envelope: self.envelope.clone(),
            content: self.content.clone(),
            stamp,
        });
    }

    // ------------------------------------------------------------------------
    /// Whether `file`, the same file read again, holds what this one held at
    /// the last read or write.
    pub(crate) fn holds_same(&self, file: &Document) -> bool {
        self.is_broken() == file.is_broken()
            && self
                .disk
                .as_ref()
                .is_some_and(|disk| disk.envelope == file.envelope && disk.content == file.content)
    }

    // ------------------------------------------------------------------------
    /// The file is stamped `stamp` now, and holds what it did.
    pub(crate) fn stamp_as(&mut self, stamp: Option<FileStamp>) {
        if let Some(disk) = &mut self.disk {
            disk.stamp = stamp;
        }
    }

    // ------------------------------------------------------------------------
    /// The file's stamp at the last read or write.
    pub(crate) fn stamp(&self) -> Option<FileStamp> {
        self.disk.as_ref().and_then(|disk| disk.stamp)
    }

    // ------------------------------------------------------------------------
    /// Give a document without `id` the identity `id` (a file read again
    /// keeps its entity).
    pub(crate) fn keep_id(&mut self, id: Id) {
        self.id = id;
    }

    // ------------------------------------------------------------------------
    /// The editable state -- envelope and body -- to put back with
    /// `restore` if a write doesn't go through.
    pub(crate) fn snapshot(&self) -> (Option<Envelope>, String) {
        (self.envelope.clone(), self.content.clone())
    }

    // ------------------------------------------------------------------------
    pub(crate) fn restore(&mut self, (envelope, content): (Option<Envelope>, String)) {
        self.envelope = envelope;
        self.content = content;
    }

    // ------------------------------------------------------------------------
    pub fn id(&self) -> Id {
        self.id
    }

    // ------------------------------------------------------------------------
    /// The envelope, the document's frontmatter; `None` without one.
    pub fn envelope(&self) -> Option<&Envelope> {
        self.envelope.as_ref()
    }

    // ------------------------------------------------------------------------
    /// The title someone gave it; empty without one (`shown_title`).
    pub fn title(&self) -> &str {
        self.envelope
            .as_ref()
            .and_then(|e| e.title.as_deref())
            .unwrap_or("")
    }

    // ------------------------------------------------------------------------
    /// What names it without its text: its title, else its email's subject,
    /// else the name its file came with, without the extension; empty without
    /// any.
    pub fn stored_name(&self) -> &str {
        let subject = self.roles().email.as_ref();
        let subject = subject.and_then(|email| email.subject.as_deref());
        let original = self.original().and_then(|o| o.name.as_deref());
        let scanned = match self.source() {
            Some(Source::Scan(scan)) => scan.origin.as_slice().first().map(String::as_str),
            _ => None,
        };
        let file = original.or(scanned).and_then(|name| {
            let stem = Path::new(name).file_stem()?;
            stem.to_str()
        });
        [self.title(), subject.unwrap_or(""), file.unwrap_or("")]
            .into_iter()
            .map(str::trim)
            .find(|name| !name.is_empty())
            .unwrap_or("")
    }

    // ------------------------------------------------------------------------
    /// The title it is shown with (vault.md#titles): its own, else its email's
    /// subject, else its text's first heading or line, else its file's name;
    /// empty without any.
    pub fn shown_title(&self) -> Cow<'_, str> {
        let subject = self.roles().email.as_ref();
        let subject = subject.and_then(|email| email.subject.as_deref());
        let given = [self.title(), subject.unwrap_or("")];
        if given.iter().all(|name| name.trim().is_empty()) && self.format == FileFormat::Markdown {
            let title = markdown::first_title(&self.content, TITLE_CHARS);
            if !title.is_empty() {
                return Cow::Owned(title);
            }
        }
        Cow::Borrowed(self.stored_name())
    }

    // ------------------------------------------------------------------------
    pub fn date(&self) -> Option<DateTime> {
        self.envelope.as_ref().and_then(|e| e.date)
    }

    // ------------------------------------------------------------------------
    pub fn source(&self) -> Option<&Source> {
        self.envelope.as_ref().and_then(|e| e.source.as_ref())
    }

    // ------------------------------------------------------------------------
    /// The `remote:` source block (vault.md#remote), if the entity came
    /// from `account` -- or from any account, for `None`.
    pub fn remote_from(&self, account: Option<&Id>) -> Option<&Remote> {
        match self.source() {
            Some(Source::Remote(remote))
                if account.is_none_or(|a| remote.account.as_ref() == Some(a)) =>
            {
                Some(remote)
            }
            _ => None,
        }
    }

    // ------------------------------------------------------------------------
    pub fn topics(&self) -> &[Id] {
        self.envelope.as_ref().map_or(&[], |e| &e.topics)
    }

    // ------------------------------------------------------------------------
    pub fn labels(&self) -> &[String] {
        self.envelope.as_ref().map_or(&[], |e| &e.labels)
    }

    // ------------------------------------------------------------------------
    /// The task this one is a subtask of (`task.subtask-of`).
    pub fn subtask_of(&self) -> Option<Id> {
        self.roles().task.as_ref().and_then(|t| t.subtask_of)
    }

    // ------------------------------------------------------------------------
    /// The email this one is an attachment of (`document.attached-to`).
    pub fn attached_to(&self) -> Option<Id> {
        self.roles().document.as_ref().and_then(|d| d.attached_to)
    }

    // ------------------------------------------------------------------------
    /// The entity this one is linked to (`linked-to`).
    pub fn linked_to(&self) -> &[Id] {
        self.envelope.as_ref().map_or(&[], |e| &e.linked_to)
    }

    // ------------------------------------------------------------------------
    /// The `rename` key.
    pub(crate) fn rename(&self) -> Option<bool> {
        self.envelope.as_ref().and_then(|e| e.rename)
    }

    // ------------------------------------------------------------------------
    /// Whether the entity is starred; a missing key is not starred.
    pub fn starred(&self) -> bool {
        self.envelope
            .as_ref()
            .and_then(|e| e.starred)
            .unwrap_or(false)
    }

    // ------------------------------------------------------------------------
    /// Whether the entity is archived; a missing key is not archived.
    pub fn archived(&self) -> bool {
        self.envelope
            .as_ref()
            .and_then(|e| e.archived)
            .unwrap_or(false)
    }

    // ------------------------------------------------------------------------
    pub fn roles(&self) -> &Roles {
        self.envelope.as_ref().map_or(&NO_ROLES, |e| &e.roles)
    }

    // ------------------------------------------------------------------------
    /// Change the role blocks by `change`.
    pub fn change_roles(&mut self, change: impl FnOnce(&mut Roles)) {
        change(&mut self.envelope_mut().roles);
    }

    // ------------------------------------------------------------------------
    /// The file the document stands for (`document.original`).
    pub fn original(&self) -> Option<&Original> {
        self.roles().document.as_ref()?.original.as_ref()
    }

    // ------------------------------------------------------------------------
    /// The body: markdown, empty for a YAML file -- or a broken file's whole
    /// text.
    pub fn content(&self) -> &str {
        &self.content
    }

    // ------------------------------------------------------------------------
    pub fn format(&self) -> FileFormat {
        self.format
    }

    // ------------------------------------------------------------------------
    /// Whether the entity has its own `id`.
    pub fn adopted(&self) -> bool {
        self.envelope.as_ref().is_some_and(|e| e.id.is_some())
    }

    // ------------------------------------------------------------------------
    /// Go by `id` in the app, the entity's before, as a file without an
    /// `id` of its own gets a new one each time it is read.
    pub(crate) fn known_as(&mut self, id: Id) {
        if !self.adopted() {
            self.id = id;
        }
    }

    // ------------------------------------------------------------------------
    /// Give an entity just made ([`Document::create`]) the id `id`.
    pub fn set_id(&mut self, id: Id) {
        self.id = id;
        self.envelope_mut().id = Some(id);
    }

    // ------------------------------------------------------------------------
    /// Why the frontmatter couldn't be read, if it couldn't.
    pub fn error(&self) -> Option<&Error> {
        self.error.as_ref()
    }

    // ------------------------------------------------------------------------
    /// The derived type: from the roles, or -- without any role -- a plain
    /// document (markdown) or a plain record (YAML).
    pub fn kind(&self) -> DocumentType {
        self.roles().derived_type().unwrap_or(match self.format {
            FileFormat::Markdown => DocumentType::Document,
            FileFormat::YAML => DocumentType::Record,
        })
    }

    // ------------------------------------------------------------------------
    /// The text a search reads besides the title and the labels
    /// (`vault.md#search`): the body as plain text, then the envelope's
    /// texts, a line each.
    pub fn plain_text(&self) -> String {
        let mut text = markdown::plain_text(&self.content);
        for line in self.envelope.iter().flat_map(Envelope::text) {
            if !text.is_empty() {
                text.push('\n');
            }
            text.push_str(line);
        }
        text
    }

    // ------------------------------------------------------------------------
    pub fn save(&self) -> Result<String> {
        write_content(&self.format, &self.envelope, &self.content)
    }

    // ------------------------------------------------------------------------
    /// Whether the document differs from what its file held at the last
    /// read or write; one made in the app is, until it is written.
    pub(crate) fn is_dirty(&self) -> bool {
        self.disk
            .as_ref()
            .is_none_or(|disk| disk.envelope != self.envelope || disk.content != self.content)
    }

    // ------------------------------------------------------------------------
    pub(crate) fn is_broken(&self) -> bool {
        self.error.is_some()
    }

    // ------------------------------------------------------------------------
    /// Whether the file isn't imported yet: it has no `avelor` block, so only
    /// the catalog knows its id, and nothing may refer to it.
    pub fn is_foreign(&self) -> bool {
        self.envelope.as_ref().is_some_and(|e| e.foreign.is_some())
    }

    // ------------------------------------------------------------------------
    /// Whether the app may write the file.
    pub(crate) fn is_entity(&self) -> bool {
        !self.is_broken() && !self.is_foreign()
    }

    // ------------------------------------------------------------------------
    /// Replace the body.
    pub fn set_content(&mut self, content: String) {
        self.content = content;
    }

    // ------------------------------------------------------------------------
    /// Set the type of the `document` role; `None` removes it. A document
    /// without roles (a plain markdown file) gets the role for a type, and so
    /// does a mail, beside its `email` block, its kind a mail's still; a mail's
    /// block goes with its type when nothing else is in it. Only a document
    /// or a mail has a type: for any other entity nothing changes and `false`
    /// is returned.
    pub fn set_doc_type(&mut self, doc_type: Option<DocType>) -> bool {
        let kind = self.kind();
        if kind != DocumentType::Document && kind != DocumentType::Email {
            return false;
        }
        let role = self
            .envelope
            .as_mut()
            .and_then(|e| e.roles.document.as_mut());
        match (role, doc_type) {
            (Some(document), doc_type) => document.doc_type = doc_type,
            (None, Some(doc_type)) => {
                let roles = &mut self.envelope_mut().roles;
                roles.document.get_or_insert_with(Default::default).doc_type = Some(doc_type);
            }
            (None, None) => {}
        }
        let empty = |role: &Option<_>| role.as_ref().is_some_and(|d| *d == Default::default());
        if kind == DocumentType::Email && empty(&self.roles().document) {
            self.envelope_mut().roles.document = None;
        }
        true
    }

    // ------------------------------------------------------------------------
    /// Set a task's `status` (vault.md#task): becoming `done` writes when
    /// (`done`, `now`), any other status removes it. Nothing changes for an
    /// entity that isn't a task, or a done task set to done again.
    pub(crate) fn set_task_status(&mut self, status: String, now: DateTime) {
        let Some(task) = self.task_mut() else {
            return;
        };
        if status != "done" {
            task.done = None;
        } else if task.status.as_deref() != Some("done") {
            task.done = Some(now);
        }
        task.status = Some(status);
    }

    // ------------------------------------------------------------------------
    /// Set a task's `due` date; `None` removes it. Nothing changes for an
    /// entity that isn't a task.
    pub(crate) fn set_task_due(&mut self, due: Option<DateTime>) {
        if let Some(task) = self.task_mut() {
            task.due = due;
        }
    }

    // ------------------------------------------------------------------------
    /// Set a task's `assignee`; `None` removes it. Nothing changes for an
    /// entity that isn't a task.
    pub(crate) fn set_task_assignee(&mut self, assignee: Option<ContactRef>) {
        if let Some(task) = self.task_mut() {
            task.assignee = assignee;
        }
    }

    // ------------------------------------------------------------------------
    /// The `task` block to change, if the entity has one.
    fn task_mut(&mut self) -> Option<&mut Task> {
        self.envelope.as_mut().and_then(|e| e.roles.task.as_mut())
    }

    // ------------------------------------------------------------------------
    /// Make the entity a member of `thread`, adding the `message` role if
    /// needed (vault.md#message).
    pub(crate) fn join_thread(&mut self, thread: Id) {
        let roles = &mut self.envelope_mut().roles;
        let message = roles.message.get_or_insert_with(Message::default);
        if !message.threads.contains(&thread) {
            message.threads.push(thread);
        }
    }

    // ------------------------------------------------------------------------
    /// Remove the entity from `thread`; drops the `message` role once its
    /// block is empty.
    pub(crate) fn leave_thread(&mut self, thread: &Id) {
        let Some(roles) = self.envelope.as_mut().map(|e| &mut e.roles) else {
            return;
        };
        let Some(message) = roles.message.as_mut() else {
            return;
        };
        message.threads.retain(|t| t != thread);
        if message.is_empty() {
            roles.message = None;
        }
    }

    // ------------------------------------------------------------------------
    /// Set the entity's `conversation` block (vault.md#conversation);
    /// `None` drops the role.
    pub(crate) fn set_conversation(&mut self, conversation: Option<Conversation>) {
        self.envelope_mut().roles.conversation = conversation;
    }

    // ------------------------------------------------------------------------
    /// Set the entity's `event` block (vault.md#event); `None` drops
    /// the role.
    pub fn set_event(&mut self, event: Option<Event>) {
        self.envelope_mut().roles.event = event;
    }

    // ------------------------------------------------------------------------
    /// Set the entity's `calendar` block (vault.md#calendar); `None` drops
    /// the role.
    pub(crate) fn set_calendar(&mut self, calendar: Option<Calendar>) {
        self.envelope_mut().roles.calendar = calendar;
    }

    // ------------------------------------------------------------------------
    /// Set the entity's `contact` block (vault.md#contact); `None` drops
    /// the role.
    pub fn set_contact(&mut self, contact: Option<Contact>) {
        self.envelope_mut().roles.contact = contact;
    }

    // ------------------------------------------------------------------------
    /// Set the contact's ID documents (vault.md#id-documents); `None` drops
    /// them.
    pub fn set_id_documents(&mut self, documents: Option<Vec<IdDocument>>) {
        self.envelope_mut().roles.id_documents = documents;
    }

    // ------------------------------------------------------------------------
    /// Set the entity's `email` block (vault.md#email); `None` drops the
    /// role.
    pub fn set_email(&mut self, email: Option<Email>) {
        self.envelope_mut().roles.email = email;
    }

    // ------------------------------------------------------------------------
    /// Set the entity's `bank-account` block; `None` drops the role.
    pub fn set_bank_account(&mut self, account: Option<BankAccount>) {
        self.envelope_mut().roles.bank_account = account;
    }

    // ------------------------------------------------------------------------
    /// Set the entity's `statement` block; `None` drops the role.
    pub fn set_statement(&mut self, statement: Option<Statement>) {
        self.envelope_mut().roles.statement = statement;
    }

    // ------------------------------------------------------------------------
    /// Set the entity's `topic` block; `None` drops the role.
    pub fn set_topic(&mut self, topic: Option<Topic>) {
        self.envelope_mut().roles.topic = topic;
    }

    // ------------------------------------------------------------------------
    /// Set the entity's `recurring-payment` block; `None` drops the role.
    pub fn set_recurring_payment(&mut self, recurring: Option<RecurringPayment>) {
        self.envelope_mut().roles.recurring_payment = recurring;
    }

    // ------------------------------------------------------------------------
    /// Name the file the document stands for; the entity gets the
    /// `document` role if it has none.
    pub fn set_original(&mut self, original: Original) {
        let roles = &mut self.envelope_mut().roles;
        roles.document.get_or_insert_with(Default::default).original = Some(original);
    }

    // ------------------------------------------------------------------------
    /// Make the document an attachment of `email`; the entity gets the
    /// `document` role if it has none.
    pub fn set_attached_to(&mut self, email: Id) {
        let roles = &mut self.envelope_mut().roles;
        roles
            .document
            .get_or_insert_with(Default::default)
            .attached_to = Some(email);
    }

    // ------------------------------------------------------------------------
    /// Set the entity's source block (vault.md#source).
    pub fn set_source(&mut self, source: Option<Source>) {
        self.envelope_mut().source = source;
    }

    // ------------------------------------------------------------------------
    /// Name `by` in the source block, unless it names someone already or
    /// there is no block.
    pub(crate) fn made_by(&mut self, by: Option<&ContactRef>) {
        let unnamed = self.source().is_some_and(|source| source.by().is_none());
        if let Some(by) = by.filter(|_| unnamed)
            && let Some(source) = &mut self.envelope_mut().source
        {
            source.set_by(Some(by.clone()));
        }
    }

    // ------------------------------------------------------------------------
    pub fn set_labels(&mut self, labels: Vec<String>) {
        self.envelope_mut().labels = labels;
    }

    // ------------------------------------------------------------------------
    /// Set the entity's own `classification`; `None` removes the key.
    pub(crate) fn set_classification(&mut self, class: Option<Classification>) {
        self.envelope_mut().classification = class;
    }

    // ------------------------------------------------------------------------
    /// Link the entity to `to` as well; nothing if it is already.
    pub fn add_link(&mut self, to: Id) {
        Link::Add(to).apply(&mut self.envelope_mut().linked_to);
    }

    // ------------------------------------------------------------------------
    /// Add or remove a link.
    pub(crate) fn change_link(&mut self, link: Link) {
        link.apply(&mut self.envelope_mut().linked_to);
    }

    // ------------------------------------------------------------------------
    /// Set the entity's title. An empty (or all-whitespace) title removes the
    /// `title` key altogether; a missing title loads as `""` again.
    pub fn set_title(&mut self, title: String) {
        let title = Some(title.trim().to_string()).filter(|t| !t.is_empty());
        self.envelope_mut().title = title;
    }

    // ------------------------------------------------------------------------
    /// Star or unstar the entity. Unstarring removes the `starred` key; a
    /// missing key loads as not starred.
    pub(crate) fn set_starred(&mut self, starred: bool) {
        self.envelope_mut().starred = starred.then_some(true);
    }

    // ------------------------------------------------------------------------
    /// Archive the entity or take it out of the archive. Unarchiving removes
    /// the `archived` key; a missing key loads as not archived.
    pub(crate) fn set_archived(&mut self, archived: bool) {
        self.envelope_mut().archived = archived.then_some(true);
    }

    // ------------------------------------------------------------------------
    pub fn set_date(&mut self, date: DateTime) {
        self.envelope_mut().date = Some(date);
    }

    // ------------------------------------------------------------------------
    /// Name the kept contact where the entity names one merged into it, by
    /// `aliases` (the merged one's id, the kept one's): each string of its
    /// envelope that is such an id, or holds one as an `id:` link or an `@`
    /// mention, whether the app reads its key or not, and each such link and
    /// mention in its text ([`rename_in_value`]). The aliases it named, also
    /// where an envelope that doesn't read back stays as it was.
    pub fn rename_refs(&mut self, aliases: &HashMap<Id, Id>) -> HashSet<Id> {
        rename_refs(self.envelope.as_mut(), &mut self.content, aliases)
    }

    // ------------------------------------------------------------------------
    /// The aliases the entity names, as [`Document::rename_refs`] finds them,
    /// leaving it as it is.
    pub fn named_aliases(&self, aliases: &HashMap<Id, Id>) -> HashSet<Id> {
        let mut envelope = self.envelope.clone();
        rename_refs(envelope.as_mut(), &mut self.content.clone(), aliases)
    }

    // ------------------------------------------------------------------------
    /// Add the entity to `topic`.
    pub fn join_topic(&mut self, topic: Id) {
        let topics = &mut self.envelope_mut().topics;
        if !topics.contains(&topic) {
            topics.push(topic);
        }
    }

    // ------------------------------------------------------------------------
    /// Remove the entity from `topic`.
    pub(crate) fn leave_topic(&mut self, topic: &Id) {
        if let Some(envelope) = &mut self.envelope {
            envelope.topics.retain(|p| p != topic);
        }
    }

    // ------------------------------------------------------------------------
    /// The envelope with `fields` set by path (vault.md#record); a map under
    /// an item id the list lacks adds the item. `None` if a path leads
    /// nowhere, if the result doesn't read as an envelope, or if it changes
    /// the fields that stay. The `message`, `thread`, `conversation`,
    /// `topic` and `event` blocks have their own commands, and the `email`
    /// block is as the mail came: their paths are refused, but for the
    /// sender and recipient of a document or of a message that isn't a mail
    /// (vault.md#message).
    pub(crate) fn with_fields(&self, fields: &BTreeMap<String, Value>) -> Option<Envelope> {
        const OWN_COMMANDS: [&str; 5] = ["message", "thread", "conversation", "topic", "event"];
        let roles = self.roles();
        let letter = roles.email.is_none()
            && (roles.message.is_some() || self.kind() == DocumentType::Document);
        let before = self.envelope.clone().unwrap_or_default();
        let mut value = serde_yaml_ng::to_value(&before).ok()?;
        for (path, new) in fields {
            let keys: Vec<&str> = match path.as_str() {
                "classification" => vec!["avelor", "classification"],
                path => path.split('.').collect(),
            };
            if matches!(path.split('.').next(), Some("avelor" | "via")) {
                return None;
            }
            let person = letter && matches!(keys[..], ["message", "sender" | "recipient"]);
            let as_it_came = keys[0] == "email";
            if keys.iter().any(|k| k.is_empty())
                || (OWN_COMMANDS.contains(&keys[0]) && !person)
                || as_it_came
            {
                return None;
            }
            set_at(&mut value, &keys, new.clone())?;
        }
        let mut after: Envelope = serde_yaml_ng::from_value(value).ok()?;
        if before.roles.message.is_none()
            && after.roles.message.as_ref().is_some_and(Message::is_empty)
        {
            after.roles.message = None;
        }
        if before.roles.derived_type().is_none() && after.roles.message.is_some() {
            after.roles.document.get_or_insert_with(Default::default);
        }
        let core = |e: &Envelope| {
            let task = e.roles.task.as_ref();
            (
                e.id,
                e.title.clone(),
                e.date,
                e.topics.clone(),
                e.labels.clone(),
                e.linked_to.clone(),
                (e.rename, e.starred, e.archived),
                task.and_then(|t| t.list),
                task.and_then(|t| t.subtask_of),
                e.roles.document.as_ref().and_then(|d| d.attached_to),
                e.source.clone(),
            )
        };
        (core(&after) == core(&before)).then_some(after)
    }

    // ------------------------------------------------------------------------
    /// Replace the entity's envelope (one `with_fields` gave).
    pub(crate) fn set_envelope(&mut self, envelope: Envelope) {
        self.envelope = Some(envelope);
    }

    // ------------------------------------------------------------------------
    /// The envelope to change.
    fn envelope_mut(&mut self) -> &mut Envelope {
        self.envelope.get_or_insert_default()
    }
}

// ----------------------------------------------------------------------------
/// `value` with `keys` set to `new` (null removes): a map's key, made if
/// missing on the way; a list's item by its `id`, else its index; a map
/// under an item id the list hasn't, added as that item. `None` if a key
/// leads into something else.
fn set_at(value: &mut Value, keys: &[&str], new: Value) -> Option<()> {
    let (key, rest) = keys.split_first()?;
    if value.is_null() {
        *value = Value::Mapping(Default::default());
    }
    match value {
        Value::Mapping(map) => {
            if rest.is_empty() {
                if new.is_null() {
                    map.remove(*key);
                } else {
                    map.insert(Value::from(*key), new);
                }
                return Some(());
            }
            let inner = map.entry(Value::from(*key)).or_insert(Value::Null);
            set_at(inner, rest, new)
        }
        Value::Sequence(items) => {
            let found = item_position(items, key);
            match (found, rest.is_empty()) {
                (Some(i), true) if new.is_null() => {
                    items.remove(i);
                    Some(())
                }
                (Some(i), true) => {
                    items[i] = new;
                    Some(())
                }
                (Some(i), false) => set_at(&mut items[i], rest, new),
                (None, true) if new.is_mapping() => {
                    let mut item = new;
                    if let Value::Mapping(map) = &mut item {
                        map.insert(Value::from("id"), Value::from(*key));
                    }
                    items.push(item);
                    Some(())
                }
                (None, true) if new.is_null() => Some(()),
                _ => None,
            }
        }
        _ => None,
    }
}

// ----------------------------------------------------------------------------
/// [`Document::rename_refs`] on an envelope and a text.
fn rename_refs(
    envelope: Option<&mut Envelope>,
    content: &mut String,
    aliases: &HashMap<Id, Id>,
) -> HashSet<Id> {
    let aliases: Vec<Alias> = aliases
        .iter()
        .map(|(alias, kept)| (*alias, alias.to_string(), kept.to_string()))
        .collect();
    let mut named = HashSet::new();
    if let Some(envelope) = envelope
        && let Ok(mut value) = serde_yaml_ng::to_value(&*envelope)
    {
        let mut found = HashSet::new();
        rename_in_value(&mut value, &aliases, &mut found);
        if !found.is_empty()
            && let Ok(after) = serde_yaml_ng::from_value(value)
        {
            *envelope = after;
            // it may have been linked to both
            let mut seen = HashSet::new();
            envelope.linked_to.retain(|id| seen.insert(*id));
        }
        named.extend(found);
    }
    rename_in_text(content, &aliases, &mut named);
    named
}

/// An alias, as written, and the kept contact's id, as written.
type Alias = (Id, String, String);

// ----------------------------------------------------------------------------
/// Each string in `value`, at any depth, that is an alias, the kept
/// contact's id, and each `id:` link and `@` mention in the others; but for
/// a contact's `merged`, which `contacts_tidy` trims itself.
fn rename_in_value(value: &mut Value, aliases: &[Alias], named: &mut HashSet<Id>) {
    match value {
        Value::String(text) => match aliases.iter().find(|(_, old, _)| old == text) {
            Some((alias, _, kept)) => {
                *text = kept.clone();
                named.insert(*alias);
            }
            None => rename_in_text(text, aliases, named),
        },
        Value::Sequence(values) => {
            for value in values {
                rename_in_value(value, aliases, named);
            }
        }
        Value::Mapping(map) => {
            for (_, value) in map
                .iter_mut()
                .filter(|(key, _)| key.as_str() != Some("merged"))
            {
                rename_in_value(value, aliases, named);
            }
        }
        Value::Tagged(tagged) => rename_in_value(&mut tagged.value, aliases, named),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

// ----------------------------------------------------------------------------
/// Each `id:<alias>` and `@<alias>` in `text` the kept contact's: the whole
/// id only, as it is written.
fn rename_in_text(text: &mut String, aliases: &[Alias], named: &mut HashSet<Id>) {
    for (alias, old, kept) in aliases {
        if !text.contains(old.as_str()) {
            continue;
        }
        for mark in ["id:", "@"] {
            let marked = format!("{mark}{old}");
            if text.contains(&marked) {
                *text = text.replace(&marked, &format!("{mark}{kept}"));
                named.insert(*alias);
            }
        }
    }
}

// ----------------------------------------------------------------------------
/// How a path into an entity's fields names a list's item
/// (vault.md#record): by its `id`, else by its index.
pub fn item_key(item: &Value, index: usize) -> String {
    item.get("id")
        .and_then(Value::as_str)
        .map_or_else(|| index.to_string(), str::to_string)
}

// ----------------------------------------------------------------------------
/// The position of the list item that `key` names in a path, as
/// [`item_key`] names it.
pub fn item_position(items: &[Value], key: &str) -> Option<usize> {
    items
        .iter()
        .position(|item| item.get("id").and_then(Value::as_str) == Some(key))
        .or_else(|| key.parse().ok().filter(|i: &usize| *i < items.len()))
}

// ----------------------------------------------------------------------------
/// Split a markdown document into (frontmatter YAML, body). The frontmatter
/// block is delimited by `---` lines and must start on the very first line.
/// We allow any characters after the delimiters `---`:
/// `--- abc` is accepted but removed in a round-trip.
pub(crate) fn split_markdown(text: &str) -> (Option<&str>, &str) {
    if !text.starts_with("---") {
        return (None, text);
    }
    let Some(pos) = text.find("\n") else {
        return (None, text);
    };
    let yaml = &text[pos + 1..];
    if let Some(end) = yaml.find("\n---") {
        let rest = &yaml[end + 4..];
        if let Some(pos) = rest.find("\n") {
            return (Some(&yaml[..end + 1]), &rest[pos + 1..]);
        } else {
            return (Some(&yaml[..end + 1]), "");
        }
    }
    (None, text)
}

// ----------------------------------------------------------------------------
fn combine_markdown(yaml: Option<String>, body: &str) -> String {
    match yaml {
        Some(yaml) => format!("---\n{yaml}---\n{body}"),
        None => body.to_string(),
    }
}

// ----------------------------------------------------------------------------
/// The envelope and the body of a file's `text`, and what is wrong with it if
/// it is broken. One that isn't an entity keeps as its body what can't be shown otherwise: a
/// broken one its whole text, and so do a record not imported yet and a note
/// whose first lines, though between two `---`, aren't a map of keys.
fn parse_document(format: FileFormat, text: &str) -> (Option<Envelope>, &str, Option<Error>) {
    let (yaml, content) = match format {
        FileFormat::Markdown => split_markdown(text),
        FileFormat::YAML => (Some(text), ""),
    };
    let Some(yaml) = yaml.filter(|yaml| has_own_block(yaml)) else {
        let envelope = yaml.and_then(Envelope::foreign);
        let content = match format {
            FileFormat::Markdown if envelope.is_some() => content,
            _ => text,
        };
        let envelope = Envelope {
            foreign: Some(text[..text.len() - content.len()].to_string()),
            ..envelope.unwrap_or_default()
        };
        return (Some(envelope), content, None);
    };
    let read = Envelope::parse(yaml).and_then(|envelope| match envelope.id {
        Some(_) => Ok(envelope),
        None => Err(Error::InvalidData {
            msg: "avelor.id: missing".to_string(),
        }),
    });
    match read {
        Ok(envelope) => (Some(envelope), content, None),
        Err(error) => (None, text, Some(error)),
    }
}

// ----------------------------------------------------------------------------
/// Whether a frontmatter has the `avelor` block, told from its lines, so that
/// a file of Avelor's whose YAML an edit broke still counts as one.
fn has_own_block(yaml: &str) -> bool {
    yaml.lines().any(|line| {
        line.strip_prefix("avelor")
            .is_some_and(|rest| rest.trim_start().starts_with(':'))
    })
}

// ----------------------------------------------------------------------------
fn write_content(
    doc_type: &FileFormat,
    envelope: &Option<Envelope>,
    content: &str,
) -> Result<String> {
    if let Some(head) = envelope.as_ref().and_then(|e| e.foreign.as_ref()) {
        return Ok(format!("{head}{content}"));
    }
    let yaml = envelope.as_ref().map(Envelope::compose).transpose()?;
    Ok(match doc_type {
        FileFormat::Markdown => combine_markdown(yaml, content),
        FileFormat::YAML => yaml.unwrap_or(content.to_string()),
    })
}

#[cfg(test)]
impl Document {
    // ------------------------------------------------------------------------
    /// The entity of a markdown file with the frontmatter `yaml`, which gets an
    /// `avelor` block.
    pub(crate) fn entity(yaml: &str, body: &str) -> Self {
        let id = Id::generate();
        let text = format!("---\n{yaml}avelor:\n  id: {id}\n---\n{body}");
        let doc = Self::load(text, FileFormat::Markdown);
        assert!(doc.is_entity(), "{yaml}: {:?}", doc.error());
        doc
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::envelope::Bare;

    const DOC: &str = "---\navelor:\n  id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5\ntitle: Test\ntags: [a, b]\ncustom_key: kept\n---\nBody line.\n";
    const ID: &str = "01a06d07-2b70-708c-9c71-7ddfaa46c0f5";

    // ------------------------------------------------------------------------
    #[test]
    fn splits_frontmatter_and_body() {
        let (yaml, body) = split_markdown(DOC);
        assert!(yaml.unwrap().contains(ID));
        assert_eq!(body, "Body line.\n");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn frontmatter_with_whitespace() {
        let (yaml, body) = split_markdown("--- \ntitle: Test\n---\t\nbody\n---");
        assert!(yaml.is_some());
        assert_eq!(body, "body\n---");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn no_frontmatter_passes_through() {
        let (yaml, body) = split_markdown("just text\n---\nnot frontmatter");
        assert!(yaml.is_none());
        assert!(body.starts_with("just text"));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn invalid_frontmatter_degrades_to_plain_document() {
        let text = "---\n: [ broken\navelor:\n  id: x\n---\nbody\n";
        let (envelope, body, error) = parse_document(FileFormat::Markdown, text);
        assert!(envelope.is_none());
        assert_eq!(body, text);
        assert!(error.is_some());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn load_extracts_roles_and_keeps_unknown_extra() {
        let text = "---\navelor:\n  id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5\nevent:\n  status: confirmed\n  location: Office\ncustom_key: kept\n---\nAgenda\n";
        let doc = Document::load(text.to_string(), FileFormat::Markdown);
        let event = doc.roles().event.as_ref().unwrap();
        assert_eq!(event.status.as_deref(), Some("confirmed"));
        assert_eq!(event.location.as_deref(), Some("Office"));
        assert_eq!(doc.kind(), DocumentType::Event);

        let envelope = doc.envelope().unwrap();
        assert!(
            !envelope.extra.contains_key("event")
                && !envelope.extra.contains_key("status")
                && !envelope.extra.contains_key("location"),
            "known role fields must not remain in extra"
        );
        assert_eq!(
            envelope.extra.get("custom_key").and_then(|v| v.as_str()),
            Some("kept")
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn create_builds_a_dirty_adopted_entity() {
        let topic = Id::generate();
        let roles = Roles {
            thread: Some(crate::envelope::Thread::default()),
            ..Default::default()
        };
        let doc = Document::create(
            roles,
            Source::Created(Bare::default()),
            "New thread".into(),
            vec![topic],
            FileFormat::YAML,
            DateTime::now(),
        );

        assert_eq!(doc.kind(), DocumentType::Thread);
        assert!(doc.adopted() && doc.is_dirty() && !doc.is_broken());
        assert!(doc.date().is_some());
        let saved = doc.save().unwrap();
        assert!(saved.contains(&format!(
            "avelor:
  id: {}",
            doc.id()
        )));
        assert!(saved.contains("via: created"));
        assert!(saved.contains("thread: {}"));
        assert!(saved.contains(&topic.to_string()));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_file_format_goes_by_its_extension() {
        assert_eq!(
            FileFormat::of_path(Path::new("Notes/a.MD")),
            Some(FileFormat::Markdown)
        );
        assert_eq!(
            FileFormat::of_path(Path::new("b.yml")),
            Some(FileFormat::YAML)
        );
        assert_eq!(FileFormat::of_path(Path::new("b.yaml.txt")), None);
        assert_eq!(FileFormat::of_path(Path::new("README")), None);
        assert_eq!(FileFormat::YAML.extension(), "yaml");
        assert_eq!(FileFormat::Markdown.extension(), "md");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn kind_falls_back_on_file_format() {
        let md = Document::entity("title: x\n", "");
        assert_eq!(md.kind(), DocumentType::Document);
        let yaml = Document::load("title: x\n".into(), FileFormat::YAML);
        assert_eq!(yaml.kind(), DocumentType::Record);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_plain_text_is_the_body_then_the_envelopes_texts() {
        let yaml = "title: Letter\ntags: [tax]\nevent:\n  location: Town hall\n";
        let doc = Document::entity(yaml, "# Dear *Jane*\n\nThe deadline.\n");
        assert_eq!(doc.plain_text(), "Dear Jane\nThe deadline.\nTown hall");
        let yaml = Document::load(
            format!("title: List\nlist:\n  items: Milk\navelor:\n  id: {ID}\n"),
            FileFormat::YAML,
        );
        assert_eq!(yaml.plain_text(), "Milk");
        let plain = Document::load("Body\n".into(), FileFormat::Markdown);
        assert_eq!(plain.plain_text(), "Body");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_file_without_the_block_gives_what_fits_and_is_no_entity() {
        let load = |yaml: &str| {
            let text = format!("---\n{yaml}---\nBody\n");
            Document::load(text, FileFormat::Markdown)
        };
        for yaml in [
            "project: Kitchen\n",
            "email: me@x.com\n",
            "date: May 2024\n",
            "id: 42\n",
            "file:\n",
            "task: {status: open}\n",
            "starred: true\narchived: true\n",
            "a: b: c\n",
        ] {
            let doc = load(yaml);
            assert!(doc.is_foreign() && doc.error().is_none(), "{yaml}");
            assert_eq!(doc.kind(), DocumentType::Document, "{yaml}");
            let shown = match yaml {
                "a: b: c\n" => "---\na: b: c\n---\nBody\n",
                _ => "Body\n",
            };
            assert_eq!(doc.content(), shown, "{yaml}");
            assert!(doc.source().is_none() && doc.date().is_none(), "{yaml}");
            assert!(!doc.starred() && !doc.archived(), "{yaml}");
        }
        let doc = load("title: Trip\ntags: [travel, 2024]\ndate: 2024-05-01\nid: 42\n");
        assert_eq!((doc.title(), doc.labels().len()), ("Trip", 2));
        assert_eq!(doc.date().unwrap().as_iso8601(), "2024-05-01");
        assert_eq!(load("tags: travel\n").labels(), ["travel"]);
        assert_eq!(load("title: 1984\n").title(), "1984");

        let plain = Document::load("Body\n".into(), FileFormat::Markdown);
        assert!(plain.is_foreign() && plain.title().is_empty());
        let yaml = Document::load("title: Pump\nbar: 3\n".into(), FileFormat::YAML);
        assert_eq!((yaml.kind(), yaml.title()), (DocumentType::Record, "Pump"));
        assert_eq!(yaml.content(), "title: Pump\nbar: 3\n", "all of it shows");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_doesnt_fit_beside_the_block_is_named() {
        let own = format!("avelor:\n  id: {ID}\n");
        for (yaml, named) in [
            ("topic: Kitchen\n", "topic"),
            ("email: me@x.com\n", "email"),
            ("date: May 2024\n", "date"),
            ("event:\n  start: soon\n", "event"),
            ("topics: [Kitchen]\n", "topics"),
            ("topics: Kitchen\n", "topics"),
            ("linked-to: Kitchen\n", "linked-to"),
            ("document:\n  attached-to: Kitchen\n", "document"),
            ("message:\n  threads: x\n", "message"),
            ("via: mail\n", "via: no source is called"),
            ("via: 3\n", "via"),
            ("via: {scan: {watch: x}}\n", "via: scan"),
            ("title: a\ntitle: b\n", "title"),
        ] {
            let text = format!("---\n{yaml}{own}---\nBody\n");
            let doc = Document::load(text.clone(), FileFormat::Markdown);
            let error = doc.error().map(ToString::to_string).unwrap_or_default();
            assert!(error.contains(named), "{yaml}: {error}");
            assert_eq!(doc.content(), text, "{yaml}");
        }
        for (own, named) in [
            ("avelor:\n", "avelor"),
            ("avelor: {}\n", "avelor.id"),
            ("avelor:\n  id: 42\n", "avelor"),
            ("avelor:\n  id: x\n", "avelor"),
        ] {
            let doc = Document::load(format!("---\n{own}---\n"), FileFormat::Markdown);
            let error = doc.error().map(ToString::to_string).unwrap_or_default();
            assert!(error.contains(named), "{own}: {error}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn set_type_requires_a_document() {
        let mut doc = Document::entity("task: {}\n", "");
        assert!(!doc.set_doc_type(Some(DocType::Letter)));

        let mut doc = Document::entity("document: {}\n", "");
        assert!(doc.set_doc_type(Some(DocType::Letter)));
        assert!(doc.save().unwrap().contains("type: letter"));
        assert!(doc.set_doc_type(None));
        assert!(
            doc.save().unwrap().contains("document: {}"),
            "{}",
            doc.save().unwrap()
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_plain_document_gets_the_role_for_a_type_only() {
        let mut doc = Document::entity("title: Plain\n", "Body\n");
        assert!(doc.set_doc_type(None));
        assert!(!doc.is_dirty(), "no role for no type");
        assert!(doc.set_doc_type(Some(DocType::Bill)));
        assert_eq!(doc.kind(), DocumentType::Document);
        assert!(
            doc.save().unwrap().contains("type: bill"),
            "{}",
            doc.save().unwrap()
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn done_is_written_with_the_status_done_and_removed_with_another() {
        let mut doc = Document::entity("task:\n  status: todo\n", "");
        let now = DateTime::from_iso8601("2026-10-12T08:30:00Z").unwrap();
        doc.set_task_status("done".into(), now);
        let task = doc.roles().task.clone().unwrap();
        assert_eq!(
            (task.status.as_deref(), task.done),
            (Some("done"), Some(now))
        );

        let later = DateTime::from_iso8601("2026-10-13T09:00:00Z").unwrap();
        doc.set_task_status("done".into(), later);
        assert_eq!(doc.roles().task.as_ref().unwrap().done, Some(now), "kept");

        doc.set_task_status("waiting".into(), later);
        let task = doc.roles().task.clone().unwrap();
        assert_eq!((task.status.as_deref(), task.done), (Some("waiting"), None));
        assert!(
            !doc.save().unwrap().contains("done"),
            "{}",
            doc.save().unwrap()
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn task_fields_change_only_on_a_task() {
        let mut doc = Document::entity("document: {}\n", "");
        let now = DateTime::from_iso8601("2026-10-12").unwrap();
        doc.set_task_status("done".into(), now);
        doc.set_task_due(Some(now));
        doc.set_task_assignee(Some(ContactRef::Name("Jane".into())));
        assert!(!doc.is_dirty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn joining_and_leaving_threads_manages_message_role() {
        let t1 = Id::generate();
        let t2 = Id::generate();
        let mut doc = Document::entity("document: {}\n", "");

        doc.join_thread(t1);
        doc.join_thread(t2);
        doc.join_thread(t1);
        assert_eq!(doc.roles().message.as_ref().unwrap().threads, [t1, t2]);
        assert_eq!(doc.kind(), DocumentType::Document);

        doc.leave_thread(&t1);
        assert_eq!(doc.roles().message.as_ref().unwrap().threads, [t2]);
        doc.leave_thread(&t2);
        assert!(
            doc.roles().message.is_none(),
            "empty message role is dropped"
        );
        assert!(!doc.save().unwrap().contains("message"));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn leaving_last_thread_keeps_message_with_sender() {
        let t = Id::generate();
        let yaml = format!("message:\n  sender: Jane\n  threads: [{t}]\n");
        let mut doc = Document::entity(&yaml, "");
        doc.leave_thread(&t);
        let message = doc.roles().message.as_ref().unwrap();
        assert!(message.threads.is_empty());
        assert!(message.sender.is_some());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn leaving_a_topic_updates_the_envelope() {
        let (p1, p2) = (Id::generate(), Id::generate());
        let yaml = format!("document: {{}}\ntopics: [{p1}, {p2}]\n");
        let mut doc = Document::entity(&yaml, "");
        doc.leave_topic(&p1);
        assert_eq!(doc.topics(), [p2]);
        assert!(doc.is_dirty());
        let saved = doc.save().unwrap();
        assert!(saved.contains(&p2.to_string()) && !saved.contains(&p1.to_string()));
        doc.leave_topic(&p2);
        assert!(
            !doc.save().unwrap().contains("topics"),
            "empty list is omitted"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn starring_round_trips_and_unstarring_drops_the_key() {
        let mut doc = Document::entity("topic: {}\n", "");
        assert!(!doc.starred());

        doc.set_starred(true);
        let saved = doc.save().unwrap();
        assert!(saved.contains("starred: true"));
        assert!(Document::load(saved, FileFormat::Markdown).starred());

        doc.set_starred(false);
        assert!(!doc.starred());
        assert!(
            !doc.save().unwrap().contains("starred"),
            "unstarring removes the key"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn archiving_round_trips_and_unarchiving_drops_the_key() {
        let mut doc = Document::entity("topic: {}\n", "");
        assert!(!doc.archived());

        doc.set_archived(true);
        let saved = doc.save().unwrap();
        assert!(saved.contains("archived: true"));
        assert!(Document::load(saved, FileFormat::Markdown).archived());

        doc.set_archived(false);
        assert!(!doc.archived());
        assert!(
            !doc.save().unwrap().contains("archived"),
            "unarchiving removes the key"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn links_are_added_and_the_last_removed_drops_the_key() {
        let mut doc = Document::entity("task: {}\n", "");
        assert!(doc.linked_to().is_empty());

        let (a, b) = (Id::generate(), Id::generate());
        doc.add_link(a);
        let saved = doc.save().unwrap();
        assert!(saved.contains(&format!("linked-to: {a}\n")), "{saved}");
        doc.add_link(b);
        doc.add_link(a);
        let saved = doc.save().unwrap();
        assert_eq!(
            Document::load(saved, FileFormat::Markdown).linked_to(),
            [a, b],
            "each once"
        );

        doc.change_link(Link::Remove(a));
        doc.change_link(Link::Remove(b));
        assert!(doc.linked_to().is_empty());
        assert!(
            !doc.save().unwrap().contains("linked-to"),
            "unlinking removes the key"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn invalid_yaml_degrades_to_plain_document() {
        let text = ": [ broken\navelor:\n";
        let (envelope, body, error) = parse_document(FileFormat::YAML, text);
        assert!(envelope.is_none());
        assert_eq!(body, text);
        assert!(error.is_some());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_names_a_document_without_a_title() {
        let doc = |front: &str, body: &str| Document::entity(&format!("{front}\n"), body);
        let email = "email:\n  subject: Lease";
        let file = "document:\n  original:\n    name: Scan 7.pdf";
        let scan = "document: {}\nvia:\n  scan:\n    origin: [2026/a.jpg, b.jpg]";
        let cases = [
            (
                "title: Mine\nemail:\n  subject: Lease",
                "Text",
                "Mine",
                "Mine",
            ),
            (email, "# Text", "Lease", "Lease"),
            ("email: {}", "Dear all,\n\nText", "Dear all,", ""),
            (file, "Date\n\n# Bill 4711", "Bill 4711", "Scan 7"),
            (file, "\n---\n", "Scan 7", "Scan 7"),
            (scan, "", "a", "a"),
            ("document: {}", "**Milk** and bread", "Milk and bread", ""),
            ("document: {}", "", "", ""),
        ];
        for (front, body, shown, stored) in cases {
            let doc = doc(front, body);
            assert_eq!(doc.shown_title(), shown, "{front} {body}");
            assert_eq!(doc.stored_name(), stored, "{front} {body}");
        }
    }
}
