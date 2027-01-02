//! `App`, the host's one coordinator (`architecture.md#principles`,
//! principle 7).
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Arc;

use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::change::Change;
use av_vault::envelope::{DocumentType, Roles, Source};
use av_vault::shared::{Classification, DocType};
use av_vault::vault::{Changes, Entry, Index, SaveOutcome};
use serde::Serialize;

use crate::ai::accounts::{AiAccounts, EnvKeys};
use crate::ai::calls::ModelCalls;
use crate::analysis::AnalysisState;
use crate::attachments::AttachmentState;
use crate::auto_sync::{self, AutoSyncs};
use crate::calendar::{CalendarAutoSync, CalendarState};
use crate::chat::ChatState;
use crate::close::CloseState;
use crate::config::{ConfigStore, WindowState};
use crate::documents::DocumentState;
use crate::email::{EmailAutoSync, EmailState};
use crate::google::accounts::GoogleAccounts;
use crate::google::contacts::{self, ContactsAutoSync};
use crate::google::sign_in::SignIn;
use crate::indexing::Indexing;
use crate::jobs::Jobs;
use crate::new_entries::NewEntries;
use crate::notes::ImportMeta;
use crate::outside::{self, OutsideChanges};
use crate::protocol::{self, Req};
use crate::sample::Sample;
use crate::scans::ScanState;
use crate::sys::Folders;
use crate::tasks::{self, TasksAutoSync, TasksState};
use crate::texts::Text;
use crate::vault_settings::VaultSettings;
use crate::vaults::VaultsState;
use crate::watches::Watches;
use crate::{attachments, calendar, me};

mod runtime;
mod vault;

pub use self::runtime::{Progress, Task, UiQueue, UiTask};
pub use self::vault::{Vault, catalog_key};

// ----------------------------------------------------------------------------
pub type Prefs = BTreeMap<String, String>;

/// Where messages to the page go: the web view in the app, a list in
/// tests.
pub type Outbox = Box<dyn Fn(&str)>;

// ----------------------------------------------------------------------------
/// An entity as the page sees it (the `entity` event): one shape for every
/// kind -- a topic, a thread, every other entity as a table row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EntityMeta {
    pub id: Id,
    /// The title it is shown with (`Document::shown_title`).
    pub title: String,
    /// Whether that is its own.
    pub titled: bool,
    pub path: String,
    pub kind: DocumentType,
    pub source: Option<Source>,
    #[serde(rename = "type")]
    pub doc_type: Option<DocType>,
    pub date: Option<DateTime>,
    pub topics: Vec<Id>,
    pub labels: Vec<String>,
    /// The entity this one is linked to (`linked-to`).
    pub linked_to: Vec<Id>,
    pub starred: bool,
    pub archived: bool,
    /// The threads this entity is a member of (`message.threads`).
    pub threads: Vec<Id>,
    pub editable: bool,
    /// Whether the host may rewrite its frontmatter (`Entry::is_writable`):
    /// labels, title, membership.
    pub writable: bool,
    /// Whether the delete button may move the file to `.trash`.
    pub deletable: bool,
    /// False for a file not imported yet (`Document::is_foreign`), whose id
    /// nothing may name; else absent.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub imported: Option<bool>,
    /// What its import would do, of a file not imported yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub import: Option<ImportMeta>,
    /// Whether it has a file to read and no text (`attachments::is_unread`).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub unread: bool,
    /// Its own classification (vault.md#metadata), if it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classification: Option<Classification>,
    /// A record's own fields (vault.md#record), edited on its card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<BTreeMap<String, serde_yaml_ng::Value>>,
    /// A synced calendar's or task list's: what becomes of a change to what is
    /// in it in Google (`calendar::access`, `tasks::access`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<calendar::Access>,
    #[serde(flatten)]
    pub roles: Roles,
}

// ----------------------------------------------------------------------------
/// Everything that only makes sense once the web view is live: the channel
/// back to the page, and the host-side app state it drives.
pub struct App {
    outbox: Outbox,
    pub config: ConfigStore,

    /// The app's folders (`kept`).
    pub folders: Folders,

    /// The open vault: read through `Vault::index`, edited through
    /// `App::edit`.
    pub vault: Vault,
    ui: Arc<UiQueue>,

    /// The open vault's Google accounts (`accounts::open`).
    pub google: GoogleAccounts,

    /// Signing in to Google (`google::sign_in`): the client it is done with,
    /// and the connect waiting for the browser.
    pub sign_in: SignIn,

    /// The open vault's AI accounts (`accounts::open`).
    pub ai: AiAccounts,

    /// The AI keys the environment held at the start, for the accounts
    /// without a stored one (accounts.md#env-keys).
    pub env_keys: EnvKeys,

    /// The open vault's folder watches (`watches::folders::open`).
    pub watches: Watches,

    /// The open vault's own settings (`vault_settings::open`).
    pub settings: VaultSettings,

    /// The indexing running (`indexing`); a new one replaces it.
    pub indexing: Indexing,

    /// The looks at files changed outside the app (`outside`).
    pub outside: OutsideChanges,

    /// Per channel, the latest request of `run_superseding` and its task, to
    /// abort when a newer one arrives.
    superseding: HashMap<&'static str, (String, Task)>,

    /// The long operations running (`jobs`).
    pub jobs: Jobs,

    /// The vault switch waiting for the open vault's jobs to end (`vaults`).
    pub vaults: VaultsState,

    /// The sample vault (`sample`).
    pub sample: Sample,

    /// The documents in the page's editors (`documents`): those in edit
    /// mode, and the app's version of each one in conflict.
    pub documents: DocumentState,

    /// The new entities whose card is open (`new_entries`).
    pub new_entries: NewEntries,

    /// Fetch email (`email`): the fetch in progress; one at a time.
    pub email: EmailState,

    /// The calendar sync (`calendar`): the sync in progress, one at a
    /// time, and the auto-syncs' schedule.
    pub calendar: CalendarState,
    /// The task lists' sync (`tasks`): the one in progress, one at a time.
    pub tasks: TasksState,

    /// The daily reads of Google's contacts (`ContactsAutoSync`).
    pub contacts_sync: AutoSyncs<Id>,

    /// The close asked of the page (`close`).
    pub close: CloseState,

    /// Import scans (`scans`): the files read so far, and the read in
    /// progress.
    pub scans: ScanState,

    /// The assistant's replies being written, and the failed ones
    /// (`chat`); neither is in the vault.
    pub chat: ChatState,

    /// The calls to the models on this PC, which take turns (`ai::calls`).
    pub calls: ModelCalls,

    /// The email analyses running (`analysis`), each a job.
    pub analysis: AnalysisState,

    /// The reads of emails' attachments running (`attachments`), each a job.
    pub attachments: AttachmentState,
}

impl App {
    // ------------------------------------------------------------------------
    /// `ui` is the window's task queue: the shell runs what is queued on it
    /// (`Shell::run_tasks`). Every message to the page goes to `outbox`.
    pub fn new(
        ui: Arc<UiQueue>,
        outbox: Outbox,
        config: ConfigStore,
        folders: Folders,
        env_keys: EnvKeys,
    ) -> Self {
        let sign_in = SignIn::start(config.dir());
        Self {
            outbox,
            config,
            vault: Vault::new(folders.catalog.clone()),
            folders,
            ui,
            google: GoogleAccounts::default(),
            sign_in,
            ai: AiAccounts::default(),
            env_keys,
            watches: Watches::default(),
            settings: VaultSettings::default(),
            indexing: Indexing::default(),
            outside: OutsideChanges::default(),
            superseding: HashMap::new(),
            jobs: Jobs::default(),
            vaults: VaultsState::default(),
            sample: Sample::default(),
            documents: DocumentState::default(),
            new_entries: NewEntries::default(),
            email: EmailState::default(),
            calendar: CalendarState::default(),
            tasks: TasksState::default(),
            contacts_sync: AutoSyncs::every(contacts::READ_EVERY),
            close: CloseState::default(),
            scans: ScanState::default(),
            chat: ChatState::default(),
            calls: ModelCalls::default(),
            analysis: AnalysisState::default(),
            attachments: AttachmentState::default(),
        }
    }

    // ------------------------------------------------------------------------
    /// A message arrived from the page's JS via `window.host.post`: a
    /// request of the protocol (`protocol`).
    pub fn on_web_message(&mut self, message: String) {
        protocol::on_message(self, &message);
    }

    // ------------------------------------------------------------------------
    /// Send `text` to the page as it is: a reply or an event.
    pub fn post_text(&self, text: &str) {
        (self.outbox)(text);
    }

    // ------------------------------------------------------------------------
    /// Push the event `ev` with `data` to the page: `{"ev": ev, "data": data}`
    /// (`api.md#events`).
    pub fn post_event(&self, ev: &str, data: impl Serialize) {
        #[derive(Serialize)]
        struct Event<'a, T> {
            ev: &'a str,
            data: T,
        }
        match serde_json::to_string(&Event { ev, data }) {
            Ok(text) => self.post_text(&text),
            Err(e) => log::warn!("Could not send the event {ev}: {e}"),
        }
    }

    // ------------------------------------------------------------------------
    /// Show `text` in the page's status bar as an error (the event
    /// `notice`, level error). `text` is the host's own words; the error
    /// behind it goes to the log.
    pub fn notice(&self, text: Text) {
        let notice = serde_json::json!({ "level": "error", "text": text });
        self.post_event("notice", notice);
    }

    // ------------------------------------------------------------------------
    /// Tell the page `text` in its status bar (the event `notice`, level
    /// info), and log its key: what an undo or a redo did, what a job
    /// brought, e.g. new email, whose subject stays out of the log; `entity`
    /// is the one a click on it shows.
    pub fn inform(&self, text: Text, entity: Option<Id>) {
        log::info!("Notice: {}", text.key);
        let notice = serde_json::json!({ "level": "info", "text": text, "entity": entity });
        self.post_event("notice", notice);
    }

    // ------------------------------------------------------------------------
    /// The answer token for the page's request `id`: it must be answered
    /// (`Req::ok`, `Req::err`), or it answers `cancelled` when dropped.
    pub fn req(&self, id: u64) -> Req {
        Req::new(id, Arc::clone(&self.ui))
    }

    // ------------------------------------------------------------------------
    /// Remember the main window's state in the app config, writing it only
    /// if it changed (a plain move ends a drag too).
    pub fn save_window_state(&mut self, state: WindowState) {
        let saved = self.config.set_window(state);
        self.config_saved(saved);
    }

    // ------------------------------------------------------------------------
    /// Remember the page's zoom, in percent, in the app config, and tell the
    /// page (the event `zoom`).
    pub fn save_zoom(&mut self, percent: u32) {
        let saved = self.config.set_zoom(percent);
        self.config_saved(saved);
        self.post_event("zoom", serde_json::json!({ "percent": percent }));
    }

    // ------------------------------------------------------------------------
    /// Remember `root` in the app config as the vault to open at the next
    /// start (`vaults::switch_to`).
    pub fn remember_vault(&mut self, root: PathBuf) {
        let saved = self.config.set_vault(root);
        self.config_saved(saved);
    }

    // ------------------------------------------------------------------------
    /// Mark `root` in the app config as being opened, none once the page has
    /// shown it (`vaults::open_vault`, `vaults::vault_shown`).
    pub fn mark_opening(&mut self, root: Option<PathBuf>) {
        let saved = self.config.set_opening(root);
        self.config_saved(saved);
    }

    // ------------------------------------------------------------------------
    /// How a write of the config for a change no request asked for went (the
    /// window's state, the zoom, the vault remembered on a switch, the vault
    /// being opened): a failure is shown in the status bar (`notice`), the error
    /// logged.
    fn config_saved(&self, saved: Result<()>) {
        if let Err(e) = saved {
            log::warn!("Could not save the settings: {e}");
            self.notice(Text::new("save.settings"));
        }
    }

    // ------------------------------------------------------------------------
    /// The clock ticked (the window's timer, every minute), or the indexing
    /// ended: start what the app does on its own -- the email, calendar and
    /// contacts auto-syncs that are due.
    pub fn on_clock(&mut self) {
        let now = DateTime::now();
        auto_sync::tick::<EmailAutoSync>(self, now);
        auto_sync::tick::<CalendarAutoSync>(self, now);
        auto_sync::tick::<TasksAutoSync>(self, now);
        auto_sync::tick::<ContactsAutoSync>(self, now);
    }

    // ------------------------------------------------------------------------
    /// What the account `id` may do has changed, or whether it is connected:
    /// its calendars and task lists go to the page again, their access with
    /// them (`calendar::access`, `tasks::access`).
    pub fn access_changed(&self, id: Id) {
        calendar::post_calendars(self, id);
        tasks::post_lists(self, id);
    }

    // ------------------------------------------------------------------------
    /// Why the entity `id` can't take `change` -- none: a new text, or its
    /// delete -- if it is one Google keeps as it is: an event
    /// (`calendar::kept_by_google`), or a task (`tasks::kept_by_google`).
    pub fn kept_by_google(&self, id: &Id, change: Option<&Change>) -> Option<(Error, Text)> {
        let event = calendar::kept_by_google(self, id, change);
        let event = event.map(|err| (err, Text::new("calendar.read_only")));
        event.or_else(|| {
            let task = tasks::kept_by_google(self, id, change)?;
            Some((task, Text::new("tasks.read_only")))
        })
    }

    // ------------------------------------------------------------------------
    /// Send one entity to the page: the `entity` event, for indexed entries
    /// and for entities written in the app alike.
    pub fn post_entity(&self, entry: &Entry) {
        let doc = entry.doc();
        let meta = EntityMeta {
            id: doc.id(),
            title: doc.shown_title().into_owned(),
            titled: !doc.title().is_empty(),
            path: entry.local().display().to_string(),
            kind: doc.kind(),
            source: doc.source().cloned(),
            doc_type: doc
                .roles()
                .document
                .as_ref()
                .and_then(|d| d.doc_type.clone()),
            date: doc.date(),
            topics: doc.topics().to_vec(),
            labels: doc.labels().to_vec(),
            linked_to: doc.linked_to().to_vec(),
            starred: doc.starred(),
            archived: doc.archived(),
            threads: doc
                .roles()
                .message
                .as_ref()
                .map(|m| m.threads.clone())
                .unwrap_or_default(),
            editable: entry.is_editable(),
            writable: entry.is_writable(),
            deletable: entry.is_deletable(),
            imported: doc.is_foreign().then_some(false),
            import: ImportMeta::of(doc),
            unread: attachments::is_unread(doc),
            classification: doc.envelope().and_then(|e| e.classification.clone()),
            fields: (doc.kind() == DocumentType::Record)
                .then(|| doc.envelope().map(|e| e.extra.clone()).unwrap_or_default()),
            access: (doc.kind() == DocumentType::Calendar)
                .then(|| calendar::access(self, doc))
                .or_else(|| {
                    (doc.kind() == DocumentType::TaskList).then(|| tasks::access(self, doc))
                })
                .flatten(),
            roles: doc.roles().clone(),
        };
        self.post_event("entity", meta);
    }

    // ------------------------------------------------------------------------
    /// Tell the page that `id` left the vault (trashed, or its file gone):
    /// the `entity_deleted` event.
    pub fn post_entity_deleted(&self, id: &Id) {
        self.post_event("entity_deleted", serde_json::json!({ "id": id }));
    }

    // ------------------------------------------------------------------------
    /// The window is active again: the page saves its edits and looks at the
    /// files it shows (the `activated` event, `saving.md#file-checks`), the
    /// host at all of the vault's (`outside::look`), and the calendars and
    /// task lists that haven't looked at Google for a while sync
    /// (`auto_sync::activated`).
    pub fn on_activated(&mut self) {
        self.post_event("activated", ());
        outside::look(self);
        let now = DateTime::now();
        auto_sync::activated::<CalendarAutoSync>(self, now);
        auto_sync::activated::<TasksAutoSync>(self, now);
    }

    // ------------------------------------------------------------------------
    /// One of the mouse's buttons to go back (`step` -1) or forward (1): the
    /// page does it (the `history` event, `ui.md#back-and-forward`). Only
    /// where the web view doesn't give the page these buttons.
    #[cfg(target_os = "linux")]
    pub fn on_history(&mut self, step: i32) {
        self.post_event("history", serde_json::json!({ "step": step }));
    }

    // ------------------------------------------------------------------------
    /// Send `id`'s body as it is now, unasked -- a view showing an older one
    /// loads it: the `content` event, the markdown source and its editor
    /// HTML.
    pub fn post_content(&self, id: &Id) {
        let (source, html) = self.vault.content(id);
        let content = serde_json::json!({ "id": id, "source": source, "html": html });
        self.post_event("content", content);
    }

    // ------------------------------------------------------------------------
    /// Run the vault edit `f` and send the page everything it wrote -- also
    /// when it failed part-way, since a multi-file edit stays part-way
    /// (`panel.md#saving-structure`). Every change of the vault comes through
    /// here, one made outside the app that is taken in (`Index::refresh`)
    /// too; only the editor's own save is answered with what it wrote
    /// (`Vault::save_content`). An event or task it wrote may wait to be
    /// pushed to Google (`changed`). A new entity's source names the user
    /// (`me::by`). The steps to undo follow the files it renamed.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Index, &mut Changes) -> Result<R>) -> Result<R> {
        let mut changes = Changes {
            by: me::by(self),
            ..Changes::default()
        };
        let result = self.vault.edit(f, &mut changes);
        self.post_changes(&changes);
        if !changes.trashed.is_empty() {
            self.outside.entity_left();
        }
        self.changed(&[changes.created, changes.saved].concat());
        result
    }

    // ------------------------------------------------------------------------
    /// The vault holds the entities `ids` differently now -- written by the
    /// app (`edit`), saved from an editor, taken in from outside -- or they
    /// left edit mode (`documents::set_editing`): what syncs on its own and
    /// waits to be written to Google is due (`auto_sync::changed`).
    pub(crate) fn changed(&mut self, ids: &[Id]) {
        auto_sync::changed::<CalendarAutoSync>(self, ids);
        auto_sync::changed::<TasksAutoSync>(self, ids);
    }

    // ------------------------------------------------------------------------
    /// `edit` for a writer that can't let the user choose (a sync, a read, an
    /// import): a file changed outside the app fails it
    /// (`Vault::require_written`). Whether a file was written.
    pub fn edit_written(
        &mut self,
        f: impl FnOnce(&mut Index, &mut Changes) -> Result<SaveOutcome>,
    ) -> Result<bool> {
        let outcome = self.edit(f)?;
        let written = matches!(outcome, SaveOutcome::Saved);
        self.vault.require_written(outcome)?;
        Ok(written)
    }

    // ------------------------------------------------------------------------
    /// Send what an edit wrote: every created or rewritten entity
    /// (`entity`), a rewritten body (`content`), a contact's photo written
    /// or removed (`contact_photo`), every trashed entity
    /// (`entity_deleted`).
    fn post_changes(&self, changes: &Changes) {
        for id in changes.created.iter().chain(&changes.saved) {
            if let Some(entry) = self.vault.index().entry(id) {
                self.post_entity(entry);
            }
        }
        for id in &changes.content {
            self.post_content(id);
        }
        for id in &changes.photos {
            self.post_event("contact_photo", serde_json::json!({ "id": id }));
        }
        for id in &changes.trashed {
            self.post_entity_deleted(id);
        }
    }
}
