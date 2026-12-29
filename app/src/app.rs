//! `App`, the host's one coordinator (`architecture.md#principles`,
//! principle 7).
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::collections::VecDeque;
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

use crate::ai::accounts::{AiAccounts, EnvKeys};
use crate::ai::calls::ModelCalls;
use crate::analysis::AnalysisState;
use crate::attachments::AttachmentState;
use crate::calendar;
use crate::calendar::CalendarState;
use crate::catalog::{CatalogState, CatalogThread};
use crate::chat::ChatState;
use crate::close::CloseState;
use crate::config::{ConfigStore, Theme, WindowState};
use crate::documents::DocumentState;
use crate::email;
use crate::email::EmailState;
use crate::google::AutoSyncs;
use crate::google::accounts::GoogleAccounts;
use crate::google::contacts;
use crate::google::oauth::{self, GoogleClient};
use crate::indexing::Indexing;
use crate::jobs::Jobs;
use crate::me;
use crate::new_entries::NewEntries;
use crate::protocol::{self, Req};
use crate::scans::ScanState;
use crate::search;
use crate::sys::Folders;
use crate::sys::Owner;
use crate::sys::WindowStep;
use crate::texts::Text;
use crate::undo::History;
use crate::vault_settings::VaultSettings;
use crate::watches::Watches;
use crate::window::UiSignal;
use av_google::auth::OAuth;
use av_store::catalog::{FileRow, Read, Words};
use av_utils::cancel::Cancel;
use av_utils::datetime::DateTime;
use av_utils::error::Error;
use av_utils::error::Result;
use av_utils::fs::FileStamp;
use av_utils::id::Id;
use av_vault::envelope::{DocumentType, Roles, Source};
use av_vault::markdown;
use av_vault::shared::{Classification, DocType};
use av_vault::vault::Changes;
use av_vault::vault::Refresh;
use av_vault::vault::SaveOutcome;
use av_vault::vault::{Entry, Index, IndexEvent};
use serde::Serialize;

// ----------------------------------------------------------------------------
pub type Prefs = BTreeMap<String, String>;

/// Where messages to the page go: the web view in the app, a list in
/// tests.
pub type Outbox = Box<dyn Fn(&str)>;

// ----------------------------------------------------------------------------
/// An entity as the page sees it (the `entity` event): one shape for every
/// kind -- a project, a thread, every other entity as a table row.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct EntityMeta {
    pub id: Id,
    pub title: String,
    pub path: String,
    pub kind: DocumentType,
    pub source: Option<Source>,
    #[serde(rename = "type")]
    pub doc_type: Option<DocType>,
    pub date: Option<DateTime>,
    pub projects: Vec<Id>,
    pub labels: Vec<String>,
    /// The entity this one is linked to (`linked-to`).
    pub linked_to: Option<Id>,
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
    /// Its own classification (vault.md#metadata), if it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub classification: Option<Classification>,
    /// A record's own fields (vault.md#record), edited on its card.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fields: Option<BTreeMap<String, serde_yaml_ng::Value>>,
    /// A synced calendar's: what becomes of a change to its events in Google
    /// (`calendar::access`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub access: Option<calendar::Access>,
    #[serde(flatten)]
    pub roles: Roles,
}

// ----------------------------------------------------------------------------
/// An account connect between opening the browser and saving the account.
struct PendingConnect {
    /// Names the connect in its continuations (`google::connect_google`).
    id: Id,
    /// Ends the wait for the browser redirect early, and the requests that
    /// redeem the code.
    cancel: Cancel,
}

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
    /// The indexing's batch is in the index: its reads go to the catalog.
    pub fn keep_indexed(&mut self) {
        self.catalog.put(std::mem::take(&mut self.indexed));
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
/// A vault-relative path as the catalog keeps it: its parts joined by `/`,
/// whichever separator it was written with; `None` if it isn't Unicode.
pub fn catalog_key(local: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = local
        .components()
        .map(|part| part.as_os_str().to_str())
        .collect();
    parts.map(|parts| parts.join("/"))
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

    /// Where Google's OAuth client comes from (`google::oauth`).
    pub google_client: GoogleClient,

    /// The OAuth client Google's accounts sign in and refresh with: the
    /// build's, or the user's own once given.
    pub oauth: OAuth,

    /// The open vault's AI accounts (`accounts::open`).
    pub ai: AiAccounts,

    /// The AI keys the environment held at the start, for the accounts
    /// without a stored one (accounts.md#env-keys).
    pub env_keys: EnvKeys,

    /// The open vault's folder watches (`watches::folders::open`).
    pub watches: Watches,

    /// The open vault's own settings (`vault_settings::open`).
    pub settings: VaultSettings,

    /// The account connect waiting for the browser sign-in. Starting
    /// another replaces (and so cancels) it, like `indexing`; so does opening a
    /// vault.
    connect: Option<PendingConnect>,

    /// The indexing running (`indexing`); a new one replaces it.
    pub indexing: Indexing,

    /// Per channel, the latest request of `run_superseding` and its task, to
    /// abort when a newer one arrives.
    superseding: HashMap<&'static str, (String, Task)>,

    /// The long operations running (`jobs`).
    pub jobs: Jobs,

    /// The vault to open once the jobs of the open one have ended
    /// (`api::switch_to`), and whether its catalog starts over.
    pub pending_vault: Option<(PathBuf, bool)>,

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

    /// The daily reads of Google's contacts (`google::contacts::auto_sync`).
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
        let (google_client, oauth) = oauth::start(config.dir());
        Self {
            outbox,
            config,
            vault: Vault::new(folders.catalog.clone()),
            folders,
            ui,
            google: GoogleAccounts::default(),
            google_client,
            oauth,
            ai: AiAccounts::default(),
            env_keys,
            watches: Watches::default(),
            settings: VaultSettings::default(),
            connect: None,
            indexing: Indexing::default(),
            superseding: HashMap::new(),
            jobs: Jobs::default(),
            pending_vault: None,
            documents: DocumentState::default(),
            new_entries: NewEntries::default(),
            email: EmailState::default(),
            calendar: CalendarState::default(),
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
    /// Run blocking `work` (requests, filesystem, hashing, …) on a worker
    /// thread, then apply its output on the UI thread. Aborting the returned
    /// task cancels `work` through its `Cancel` and skips `apply`.
    pub fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) -> Task {
        let cancel = Cancel::new();
        let _ = self.spawn(cancel.clone(), false, work, apply);
        Task(cancel)
    }

    // ------------------------------------------------------------------------
    /// Run `work` on a new worker thread under `cancel`, then `apply` its
    /// output on the UI thread -- unless `cancel` was cancelled meanwhile
    /// and not `apply_if_cancelled` (`run`; a job's continuation always runs,
    /// `App::run_job`). If the thread can't start, which is logged, neither
    /// runs, and the caller ends what waits for them.
    pub(crate) fn spawn<T: Send + 'static>(
        &self,
        cancel: Cancel,
        apply_if_cancelled: bool,
        work: impl FnOnce(&Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) -> std::io::Result<()> {
        let ui = Arc::clone(&self.ui);
        let spawned = std::thread::Builder::new()
            .name("avelor-worker".to_string())
            .spawn(move || {
                let out = work(&cancel);
                if apply_if_cancelled || !cancel.is_cancelled() {
                    ui.send_to_ui(move |app| apply(app, out));
                }
            });
        if let Err(e) = &spawned {
            log::error!("Could not start a worker thread: {e}");
        }
        spawned.map(drop)
    }

    // ------------------------------------------------------------------------
    /// Run `work` like `run`, handing it a `Progress` to report along the
    /// way: each `Progress::send` queues `on_progress` on the UI thread, in
    /// order (`send_latest` replaces what hasn't arrived yet), and `apply`
    /// runs after the last of them. Aborting the returned task cancels
    /// `work` and skips `apply`; progress queued before still arrives, so
    /// `on_progress` must check it is still wanted.
    pub fn run_with_progress<P, T>(
        &self,
        work: impl FnOnce(Progress<P>, &Cancel) -> T + Send + 'static,
        on_progress: impl FnMut(&mut App, P) + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) -> Task
    where
        P: Send + 'static,
        T: Send + 'static,
    {
        let progress = self.progress(on_progress);
        self.run(move |cancel| work(progress, cancel), apply)
    }

    // ------------------------------------------------------------------------
    /// The `Progress` that queues `on_progress` on the UI thread.
    pub(crate) fn progress<P: Send + 'static>(
        &self,
        on_progress: impl FnMut(&mut App, P) + Send + 'static,
    ) -> Progress<P> {
        Progress {
            ui: Arc::clone(&self.ui),
            on_progress: Arc::new(Mutex::new(Box::new(on_progress))),
            latest: Arc::new(Mutex::new(None)),
        }
    }

    // ------------------------------------------------------------------------
    /// Run `work` like `run`, but on the catalog's thread (`catalog.rs`),
    /// after every change of the index queued before it, so what it reads of
    /// the catalog is as the index is now. Aborting the returned task skips
    /// `work` if it hasn't started, and `apply`.
    pub fn run_on_catalog<T: Send + 'static>(
        &self,
        work: impl FnOnce(&CatalogState, &Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) -> Task {
        let cancel = Cancel::new();
        let task = Task(cancel.clone());
        let ui = Arc::clone(&self.ui);
        self.vault.catalog.queue(move |state| {
            if cancel.is_cancelled() {
                return;
            }
            let out = work(state, &cancel);
            if !cancel.is_cancelled() {
                ui.send_to_ui(move |app| apply(app, out));
            }
        });
        task
    }

    // ------------------------------------------------------------------------
    /// The UI queue, for what must run after the current task.
    pub(crate) fn ui(&self) -> &UiQueue {
        &self.ui
    }

    // ------------------------------------------------------------------------
    /// Run `work` like `run`, as the request `req_id` on `channel`, where
    /// only the latest request counts (a preview while the user types): it
    /// aborts the channel's previous work, and `apply` only runs while
    /// `req_id` is still the channel's latest -- so a superseded reply is
    /// never applied, whatever order the network answers in.
    pub fn run_superseding<T: Send + 'static>(
        &mut self,
        channel: &'static str,
        req_id: &str,
        work: impl FnOnce(&Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        self.supersede(channel, req_id, apply, |app, apply| app.run(work, apply));
    }

    // ------------------------------------------------------------------------
    /// `run_superseding` on the catalog's thread (`run_on_catalog`).
    pub fn run_superseding_on_catalog<T: Send + 'static>(
        &mut self,
        channel: &'static str,
        req_id: &str,
        work: impl FnOnce(&CatalogState, &Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        self.supersede(channel, req_id, apply, |app, apply| {
            app.run_on_catalog(work, apply)
        });
    }

    // ------------------------------------------------------------------------
    /// Make the request `req_id`, which `start` starts, the latest on
    /// `channel`: the one before is aborted, and `apply` runs only while
    /// `req_id` is still the latest (`run_superseding`).
    fn supersede<T: Send + 'static>(
        &mut self,
        channel: &'static str,
        req_id: &str,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
        start: impl FnOnce(&App, Box<dyn FnOnce(&mut App, T) + Send>) -> Task,
    ) {
        let latest = req_id.to_string();
        let task = start(
            self,
            Box::new(move |app, out| {
                let current = app.superseding.get(channel);
                if current.is_some_and(|(req_id, _)| *req_id == latest) {
                    app.superseding.remove(channel);
                    apply(app, out);
                }
            }),
        );
        // `apply` runs on this (the UI) thread, so it can't look before
        // this insert.
        let previous = self.superseding.insert(channel, (req_id.to_string(), task));
        if let Some((old, task)) = previous {
            log::debug!("{channel}: {req_id} supersedes {old}");
            task.abort();
        }
    }

    // ------------------------------------------------------------------------
    /// Run `work` on the UI thread once the current handler has returned and
    /// released `App`, with the main window as the dialog's owner;
    /// then `apply` its result with `App`. A modal dialog runs its own
    /// message loop: shown from inside a handler, it would dispatch messages
    /// into an `App` still in use. Messages that arrive while the dialog is
    /// open run normally; the window can't be closed until it ends.
    pub fn on_ui<T: 'static>(
        &self,
        work: impl FnOnce(&Owner) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        self.ui.send(UiTask::Modal(Box::new(move |owner| {
            let out = work(owner);
            Box::new(move |app: &mut App| apply(app, out))
        })));
    }

    // ------------------------------------------------------------------------
    /// Remember the main window's state in the app config, writing it only
    /// if it changed (a plain move ends a drag too).
    pub fn save_window_state(&mut self, state: WindowState) {
        let saved = self.config.set_window(state);
        self.config_saved(saved);
    }

    // ------------------------------------------------------------------------
    /// Remember `root` in the app config as the vault to open at the next
    /// start (`api::switch_to`).
    pub fn remember_vault(&mut self, root: PathBuf) {
        let saved = self.config.set_vault(root);
        self.config_saved(saved);
    }

    // ------------------------------------------------------------------------
    /// Mark `root` in the app config as being opened, none once the page has
    /// shown it (`api::open_vault`, `api::vault_shown`).
    pub fn mark_opening(&mut self, root: Option<PathBuf>) {
        let saved = self.config.set_opening(root);
        self.config_saved(saved);
    }

    // ------------------------------------------------------------------------
    /// How a write of the config for a change no request asked for went (the
    /// window's state, the vault remembered on a switch, the vault being
    /// opened): a failure is shown
    /// in the status bar (`notice`), the error logged.
    fn config_saved(&self, saved: Result<()>) {
        if let Err(e) = saved {
            log::warn!("Could not save the settings: {e}");
            self.notice(Text::new("save.settings"));
        }
    }

    // ------------------------------------------------------------------------
    /// The clock ticked (the window's timer, every minute): start what the
    /// app does on its own -- the email, calendar and contacts auto-syncs
    /// that are due.
    pub fn on_clock(&mut self) {
        let now = DateTime::now();
        email::auto_sync(self, now);
        calendar::auto_sync(self, now);
        contacts::auto_sync(self, now);
    }

    // ------------------------------------------------------------------------
    /// What the account `id` may do has changed, or whether it is connected:
    /// its calendar entities go to the page again, their access with them
    /// (`calendar::access`).
    pub fn access_changed(&self, id: Id) {
        calendar::post_calendars(self, id);
    }

    // ------------------------------------------------------------------------
    /// Make `id` the pending account connect. The one it replaces is
    /// cancelled; its own continuation then answers `cancelled`.
    pub fn begin_connect(&mut self, id: Id, cancel: Cancel) {
        let pending = PendingConnect { id, cancel };
        if let Some(old) = self.connect.replace(pending) {
            log::info!("Connect {}: replaced by {id}", old.id);
            old.cancel.cancel();
        }
    }

    // ------------------------------------------------------------------------
    /// Whether `id` is still the pending connect (not cancelled or
    /// replaced). Every continuation of a connect checks this first.
    pub fn is_connect_pending(&self, id: Id) -> bool {
        self.connect.as_ref().is_some_and(|c| c.id == id)
    }

    // ------------------------------------------------------------------------
    pub fn cancel_connect(&mut self) {
        if let Some(old) = self.connect.take() {
            log::info!("Connect {}: cancelling", old.id);
            old.cancel.cancel();
        }
    }

    // ------------------------------------------------------------------------
    /// The connect `id` is over (connected or failed).
    pub fn end_connect(&mut self, id: Id) {
        if self.is_connect_pending(id) {
            self.connect = None;
        }
    }

    // ------------------------------------------------------------------------
    /// Send one entity to the page: the `entity` event, for indexed entries
    /// and for entities written in the app alike.
    pub fn post_entity(&self, entry: &Entry) {
        let doc = entry.doc();
        let meta = EntityMeta {
            id: doc.id(),
            title: doc.title().to_string(),
            path: entry.local().display().to_string(),
            kind: doc.kind(),
            source: doc.source().cloned(),
            doc_type: doc
                .roles()
                .document
                .as_ref()
                .and_then(|d| d.doc_type.clone()),
            date: doc.date(),
            projects: doc.projects().to_vec(),
            labels: doc.labels().to_vec(),
            linked_to: doc.linked_to(),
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
            classification: doc.envelope().and_then(|e| e.classification.clone()),
            fields: (doc.kind() == DocumentType::Record)
                .then(|| doc.envelope().map(|e| e.extra.clone()).unwrap_or_default()),
            access: (doc.kind() == DocumentType::Calendar)
                .then(|| calendar::access(self, doc))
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
    /// The window is active again: the page looks at the files it shows
    /// (the `activated` event, `saving.md#file-checks`), and the calendars that
    /// haven't looked at Google for a while sync (`calendar::activated`).
    pub fn on_activated(&mut self) {
        self.post_event("activated", ());
        calendar::activated(self, DateTime::now());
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
    /// (`panel.md#saving-structure`). The one way the app edits the vault:
    /// the editor's own save, which is answered with what it wrote
    /// (`Vault::save_content`), and taking in a change made outside the app
    /// (`Vault::reload`, `Vault::refresh`) are not edits by the app. An
    /// event it wrote may wait to be pushed to Google (`calendar::changed`).
    /// A new entity's source names the user (`me::by`). The steps to undo
    /// follow the files it renamed.
    pub fn edit<R>(&mut self, f: impl FnOnce(&mut Index, &mut Changes) -> Result<R>) -> Result<R> {
        let mut changes = Changes {
            by: me::by(self),
            ..Changes::default()
        };
        let result = f(&mut self.vault.index, &mut changes);
        for id in &changes.renamed {
            if let Some(entry) = self.vault.index.entry(id) {
                self.vault.history.renamed(id, entry.local());
            }
        }
        self.vault.keep_edited(&changes);
        self.post_changes(&changes);
        calendar::changed(self, changes.created.iter().chain(&changes.saved));
        result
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

// ----------------------------------------------------------------------------
/// Work started by `App::run` and its variants. Dropping it leaves the
/// work running.
pub struct Task(Cancel);

impl Task {
    // ------------------------------------------------------------------------
    /// Cancel the work and skip its `apply`. Too late once `apply` is
    /// queued, so continuations check they are still wanted.
    pub fn abort(&self) {
        self.0.cancel();
    }
}

// ----------------------------------------------------------------------------
/// Work queued for the UI thread, run in order by `Shell::run_tasks`.
pub enum UiTask {
    /// Runs with `App` (`UiQueue::send_to_ui`, the window's own
    /// messages).
    App(Box<dyn FnOnce(&mut App) + Send>),
    /// Runs without `App` -- a modal dialog, owned by the main window
    /// -- then returns what to apply with it (`App::on_ui`).
    Modal(Box<dyn FnOnce(&Owner) -> Apply + Send>),
}

/// What a `UiTask::Modal` applies once its dialog has closed.
pub type Apply = Box<dyn FnOnce(&mut App)>;
type OnProgress<P> = Box<dyn FnMut(&mut App, P) + Send>;

// ----------------------------------------------------------------------------
/// What `App::run_with_progress` hands its work: `send` queues the
/// run's `on_progress` on the UI thread, `send_latest` coalesces. It never
/// reaches the webview itself; only the queued continuation runs, with the
/// `App`.
pub struct Progress<P> {
    ui: Arc<UiQueue>,
    on_progress: Arc<Mutex<OnProgress<P>>>,
    /// The item of `send_latest` waiting for its queued task.
    latest: Arc<Mutex<Option<P>>>,
}

impl<P> Clone for Progress<P> {
    fn clone(&self) -> Self {
        Self {
            ui: Arc::clone(&self.ui),
            on_progress: Arc::clone(&self.on_progress),
            latest: Arc::clone(&self.latest),
        }
    }
}

impl<P: Send + 'static> Progress<P> {
    // ------------------------------------------------------------------------
    /// Queue `on_progress(app, item)` on the UI thread: every item
    /// arrives (a preview each).
    pub fn send(&self, item: P) {
        let on_progress = Arc::clone(&self.on_progress);
        self.ui.send_to_ui(move |app| {
            let mut on_progress = on_progress.lock().unwrap();
            on_progress(app, item);
        });
    }

    // ------------------------------------------------------------------------
    /// Queue `on_progress(app, item)` on the UI thread, replacing an
    /// item sent this way that hasn't arrived yet: for state so far (a
    /// reply's text, the words read), at most one per run of the UI queue
    /// however fast the work sends. A run uses either this or `send`.
    pub fn send_latest(&self, item: P) {
        if self.latest.lock().unwrap().replace(item).is_some() {
            return; // its task is queued already
        }
        let (latest, on_progress) = (Arc::clone(&self.latest), Arc::clone(&self.on_progress));
        self.ui.send_to_ui(move |app| {
            let Some(item) = latest.lock().unwrap().take() else {
                return;
            };
            let mut on_progress = on_progress.lock().unwrap();
            on_progress(app, item);
        });
    }
}

// ----------------------------------------------------------------------------
pub struct UiQueue {
    signal: UiSignal,
    tasks: Mutex<VecDeque<UiTask>>,
    /// Whether `close_window` was called (`window_closed`).
    #[cfg(test)]
    closed: AtomicBool,
    /// What the window was asked (`window_step`).
    #[cfg(test)]
    steps: Mutex<Vec<WindowStep>>,
    /// The theme the window was told last (`window_theme`).
    #[cfg(test)]
    theme: Mutex<Option<Theme>>,
}

// ----------------------------------------------------------------------------
impl UiQueue {
    // ------------------------------------------------------------------------
    pub fn new(signal: UiSignal) -> Self {
        Self {
            signal,
            tasks: Mutex::new(VecDeque::new()),
            #[cfg(test)]
            closed: AtomicBool::new(false),
            #[cfg(test)]
            steps: Mutex::default(),
            #[cfg(test)]
            theme: Mutex::default(),
        }
    }

    // ------------------------------------------------------------------------
    /// Have the window close (`UiSignal::close`): how `App` ends the program
    /// once the page is ready (`close`). A queue without a window (in
    /// tests) only remembers it.
    pub fn close_window(&self) {
        #[cfg(test)]
        self.closed.store(true, Ordering::Relaxed);
        self.signal.close();
    }

    // ------------------------------------------------------------------------
    /// Whether the window was asked to close (`close_window`).
    #[cfg(test)]
    pub fn window_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    // ------------------------------------------------------------------------
    /// Have the window do `step` (`UiSignal::step`), a zoom or fullscreen. A
    /// queue without a window (in tests) only remembers it.
    pub fn window_step(&self, step: WindowStep) {
        #[cfg(test)]
        self.steps.lock().unwrap().push(step);
        self.signal.step(step);
    }

    // ------------------------------------------------------------------------
    /// What the window was asked since, taken (`window_step`).
    #[cfg(test)]
    pub fn window_steps(&self) -> Vec<WindowStep> {
        std::mem::take(&mut *self.steps.lock().unwrap())
    }

    // ------------------------------------------------------------------------
    /// Have the window's frame follow `theme` (`UiSignal::theme`). A queue
    /// without a window (in tests) only remembers it.
    pub fn window_theme(&self, theme: Theme) {
        #[cfg(test)]
        self.theme.lock().unwrap().replace(theme);
        self.signal.theme(theme);
    }

    // ------------------------------------------------------------------------
    /// The theme the window was told since, taken (`window_theme`).
    #[cfg(test)]
    pub fn theme_told(&self) -> Option<Theme> {
        self.theme.lock().unwrap().take()
    }

    // ------------------------------------------------------------------------
    /// Queue `apply` to run on the UI thread and wake the queue.
    pub fn send_to_ui(&self, apply: impl FnOnce(&mut App) + Send + 'static) {
        self.send(UiTask::App(Box::new(apply)));
    }

    // ------------------------------------------------------------------------
    /// Queue `task` and wake the queue.
    fn send(&self, task: UiTask) {
        self.push(task);
        self.wake();
    }

    // ------------------------------------------------------------------------
    /// Have the UI thread run the queue (`UiSignal::wake`). A queue without a
    /// window (in tests) only queues; the test runs the queue itself.
    pub fn wake(&self) {
        self.signal.wake();
    }

    // ------------------------------------------------------------------------
    /// Queue `task` without waking the queue: for the window's own
    /// messages, which run the queue right after.
    pub fn push(&self, task: UiTask) {
        self.tasks.lock().unwrap().push_back(task);
    }

    // ------------------------------------------------------------------------
    /// Take the oldest queued task.
    pub fn pop(&self) -> Option<UiTask> {
        self.tasks.lock().unwrap().pop_front()
    }

    // ------------------------------------------------------------------------
    /// How many tasks are queued.
    pub fn queued(&self) -> usize {
        self.tasks.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    // ------------------------------------------------------------------------
    #[test]
    fn latest_progress_replaces_what_has_not_arrived() {
        let mut h = Harness::new("latest-progress");
        let got = Arc::new(Mutex::new(Vec::new()));
        let progress = {
            let got = Arc::clone(&got);
            h.app
                .progress(move |_app, n: u32| got.lock().unwrap().push(n))
        };
        for n in 1..=3 {
            progress.send_latest(n);
        }
        assert_eq!(h.ui.queued(), 1, "one task for all three");
        h.run_queue();
        progress.send_latest(4);
        h.run_queue();
        assert_eq!(*got.lock().unwrap(), [3, 4]);
    }
}
