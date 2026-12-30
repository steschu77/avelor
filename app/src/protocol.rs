//! The protocol between host and page (`api.md#transport`,
//! `api.md#rules`): a JSON envelope per request, exactly
//! one reply to each, events pushed.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use crate::about;
use crate::api;
use crate::app::Prefs;
use crate::app::{App, UiQueue};
use crate::bank;
use crate::calendar;
use crate::close;
use crate::contacts;
use crate::documents;
use crate::google;
use crate::google::accounts::{CalendarSource, Level, TaskListSource};
use crate::kept;
use crate::me;
use crate::open;
use crate::proposals;
use crate::recurring_payments;
use crate::scans;
use crate::search;
use crate::settings;
use crate::structure;
use crate::sys::WindowStep;
use crate::tasks;
use crate::texts::Text;
use crate::trash;
use crate::undo;
use crate::vaults;
use crate::watches;
use crate::{accounts, ai};
use crate::{chat, vault_settings};
use crate::{email, jobs};
use av_llm::Provider;
use av_utils::error::Error;
use av_utils::error::Result;
use av_utils::id::Id;
use av_vault::change::Change;
use av_vault::vault::NewEntity;
use av_vault::vault::{Index, Op};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

// ----------------------------------------------------------------------------
/// A request from the page: `{"id": 17, "cmd": "open_url", "args": {…}}`,
/// read before its command (`api.md#rules`).
#[derive(Deserialize)]
struct Envelope {
    id: u64,
    cmd: String,
    #[serde(default)]
    args: Value,
    /// The group of edits the page makes one step of (`saving.md#undo`).
    #[serde(default)]
    step: Option<String>,
}

// ----------------------------------------------------------------------------
/// The commands of the typed protocol: one variant per command, holding the
/// command's `args`. Decoded by hand (`decode`, `api.md#rules`).
enum Command {
    // The vault and the page's preferences (`api`).
    Ready,
    SwitchVault(SwitchTo),
    NewVault(NewVault),
    SetPrefs(PagePrefs),
    // The Settings page (`settings`).
    SetLanguage(settings::LanguageChange),
    SetTheme(settings::ThemeChange),
    SetMe(me::Pick),
    // What Avelor keeps on this PC (`kept`).
    Kept,
    RevealData,
    RemoveData,
    // About (`about`).
    About,
    RevealLog,
    /// The vault's own settings (`vault_settings`).
    SetVaultSettings(vault_settings::SettingsChange),
    RevealVault,
    RebuildIndex,
    VaultShown,
    /// The window's zoom or fullscreen (`api::window`).
    Window(Step),
    /// The entities holding the words (`search`).
    Search(Query),
    /// Open a web, email or phone link in its default app.
    OpenUrl(Url),
    /// Open a document's original in its default app.
    OpenFile(Target),
    /// Show an entity's file in the file manager, picked out in its folder.
    ShowFile(Target),
    /// Stop the job `id` (`jobs::cancel_job`).
    CancelJob(Target),
    /// Pause the job `id` (`jobs::pause_job`).
    PauseJob(Target),
    /// Go on with it (`jobs::resume_job`).
    ResumeJob(Target),
    /// An error the page didn't expect, to the log.
    PageError(PageError),
    /// The page's answer to the event `close` (`close::close_ready`).
    CloseReady(close::Answer),
    // A document's content in the editors (`documents`).
    LoadDocContent(Target),
    SaveDocContent(Save),
    CheckFiles(Ids),
    SetEditing(Ids),
    // The structural commands (`structure`).
    CreateEntity(Box<NewEntity>),
    DuplicateEntity(structure::NewCopy),
    CreateThread(NewThread),
    CreateProject(structure::NewProject),
    SetProject(Box<structure::ProjectChange>),
    JoinThread(InThread),
    LeaveThread(InThread),
    JoinProject(InProject),
    LeaveProject(InProject),
    SetTitle(Retitle),
    SetStarred(Star),
    SetArchived(Archive),
    SetLabels(Relabel),
    SetLink(Relink),
    SetTransactionLink(TransactionLink),
    UnpairTransfer(TransactionRef),
    PairTransfer(PairRef),
    EditEntities(EditEntities),
    DeleteEntity(Target),
    ReloadEntity(Target),
    // The trash (`trash`).
    ListTrash,
    RestoreEntity(TrashPath),
    DeleteTrashed(TrashPath),
    EmptyTrash,
    // The steps undone and redone (`undo`): `Undo` the step of a group
    // alone, if it names one (a notice's Undo).
    Undo(Option<String>),
    Redo,
    // Google accounts (`google`), and what both kinds of account do alike
    // (`accounts`).
    ConnectGoogle(Connect),
    CancelConnect,
    SetGoogleClient(OwnClient),
    LoadGoogleClient,
    ListCalendars(OfAccount),
    SetCalendarSource(CalendarChoice),
    ListTaskLists(OfAccount),
    SetTaskListSource(TaskListChoice),
    // Google's contacts imported (`google::contacts`).
    ContactsRead(OfAccount),
    ContactsImport(google::contacts::ImportRequest),
    // Two contacts made one, and contacts' photos (`contacts`).
    ContactsMerge(contacts::MergeRequest),
    ContactsTidy(contacts::TidyRequest),
    ContactPhotos(Ids),
    ContactPhotoChoose(Target),
    ContactPhotoSet(contacts::photos::PhotoRequest),
    ContactPhotoRemove(Target),
    DisconnectAccount(OfAccount),
    RemoveAccount(OfAccount),
    // AI accounts (`ai`).
    ConnectAi(ConnectAi),
    ListAiModels(OfAccount),
    SetAiSettings(ai::SettingsChange),
    // Folder watches (`watches::folders`).
    CreateWatch(watches::folders::NewWatch),
    SetWatch(watches::folders::WatchChange),
    RemoveWatch(OfWatch),
    PickFolder(PickFolder),
    // Import scans (`scans`).
    ScanList(OfWatch),
    ScanRead(scans::ReadRequest),
    ScanPreviews(scans::PreviewRequest),
    ScanOpen(scans::OpenRequest),
    ScanImport(scans::ImportRequest),
    // Account statements (`bank`).
    StatementsImport(OfWatch),
    SetBankAccount(bank::AccountChange),
    // Recurring payments (`recurring_payments`).
    CreateRecurringPayment(Box<recurring_payments::NewRecurringPayment>),
    SetRecurringPayment(Box<recurring_payments::RecurringPaymentChange>),
    SetTransactionRecurringPayment(recurring_payments::TransactionsRecurringPayment),
    // Fetch email (`email`).
    EmailLabels(OfAccount),
    EmailSearch(email::SearchRequest),
    EmailHeaders(email::HeadersRequest),
    EmailFetch(email::FetchRequest),
    SetEmailSync(email::SyncChange),
    SetFetchEmail(email::FetchChange),
    // Calendar sync (`calendar`).
    CalendarSync(calendar::SyncRequest),
    SetCalendarSync(calendar::SyncSetting),
    SetContactsSync(google::contacts::SyncSetting),
    // The task lists' sync (`tasks`).
    TaskListSync(tasks::SyncRequest),
    SetTaskListSync(tasks::SyncSetting),
    // The assistant's conversations (`chat`).
    ChatOpen(Target),
    ChatSend(chat::SendRequest),
    ChatStop(OfConversation),
    ChatSelect(chat::SelectRequest),
    // The proposals under a reply (`proposals`).
    ApplyProposals(proposals::ApplyRequest),
    DropProposal(proposals::DropRequest),
}

/// `{path?, sure?}`: no `path` shows the folder picker; `sure`: opened
/// without asking first.
#[derive(Deserialize)]
struct SwitchTo {
    #[serde(default)]
    path: Option<PathBuf>,
    #[serde(default)]
    sure: bool,
}

/// `{name, parent?}`: the new vault's folder name, and where it goes; none:
/// the default (`vaults::vaults_in`).
#[derive(Deserialize)]
struct NewVault {
    name: String,
    #[serde(default)]
    parent: Option<PathBuf>,
}

/// `{prefs}`: the page's preferences, strings.
#[derive(Deserialize)]
struct PagePrefs {
    prefs: Prefs,
}

/// `{url}`
#[derive(Deserialize)]
struct Url {
    url: String,
}

/// `{step}`
#[derive(Deserialize)]
struct Step {
    step: WindowStep,
}

/// `{message, at}`: an error the page didn't expect, and where it was
/// thrown.
#[derive(Deserialize)]
struct PageError {
    message: String,
    #[serde(default)]
    at: String,
}

/// `{id}`: the entity or job the command is about.
#[derive(Deserialize)]
struct Target {
    id: Id,
}

/// `{group?}`: `undo`'s, the group of the step to take back alone.
#[derive(Deserialize)]
struct Group {
    #[serde(default)]
    group: Option<String>,
}

/// `{id, markdown, overwrite?}`: `overwrite` writes over a file changed
/// outside the app (the conflict dialog's Use ours).
#[derive(Deserialize)]
struct Save {
    id: Id,
    markdown: String,
    #[serde(default)]
    overwrite: bool,
}

/// `{ids}`
#[derive(Deserialize)]
struct Ids {
    ids: Vec<Id>,
}

/// `{title, members}`
#[derive(Deserialize)]
struct NewThread {
    title: String,
    members: Vec<Id>,
}

/// `{text}`
#[derive(Deserialize)]
struct Query {
    text: String,
}

/// `{id, thread}`
#[derive(Deserialize)]
struct InThread {
    id: Id,
    thread: Id,
}

/// `{id, project}`
#[derive(Deserialize)]
struct InProject {
    id: Id,
    project: Id,
}

/// `{id, title}`
#[derive(Deserialize)]
struct Retitle {
    id: Id,
    title: String,
}

/// `{id, labels}`
#[derive(Deserialize)]
struct Relabel {
    id: Id,
    labels: Vec<String>,
}

/// `{path}`: a file in the trash, relative to `.trash`.
#[derive(Deserialize)]
struct TrashPath {
    path: String,
}

/// `{id, to}`: `to` null removes the link.
#[derive(Deserialize)]
struct Relink {
    id: Id,
    to: Option<Id>,
}

/// `{id, transaction, to}`: the transaction `transaction` of the statement
/// `id`; `to` null removes its link.
#[derive(Deserialize)]
struct TransactionLink {
    id: Id,
    transaction: Id,
    to: Option<Id>,
}

/// `{id, transaction}`: the transaction `transaction` of the statement `id`.
#[derive(Deserialize)]
pub(crate) struct TransactionRef {
    pub id: Id,
    pub transaction: Id,
}

/// `{id, transaction, other: {id, transaction}}`: a transaction and the one it
/// pairs with as a transfer's other half.
#[derive(Deserialize)]
pub(crate) struct PairRef {
    pub id: Id,
    pub transaction: Id,
    pub other: TransactionRef,
}

/// `{ids, change}`: one change to every entity named.
#[derive(Deserialize)]
struct EditEntities {
    ids: Vec<Id>,
    change: Change,
}

/// `{id, starred}`
#[derive(Deserialize)]
struct Star {
    id: Id,
    starred: bool,
}

/// `{id, archived}`
#[derive(Deserialize)]
struct Archive {
    id: Id,
    archived: bool,
}

/// `{account?, levels}`: no `account` connects a new one.
#[derive(Deserialize)]
struct Connect {
    #[serde(default)]
    account: Option<Id>,
    levels: BTreeMap<String, Level>,
}

/// `{id, secret}`: the user's own Google client.
#[derive(Deserialize)]
struct OwnClient {
    id: String,
    secret: String,
}

/// `{account?, provider?, key?, address?}`: no `account` connects a new
/// one of `provider`.
#[derive(Deserialize)]
struct ConnectAi {
    #[serde(default)]
    account: Option<Id>,
    #[serde(default)]
    provider: Option<Provider>,
    #[serde(default)]
    key: Option<String>,
    #[serde(default)]
    address: Option<String>,
}

/// `{conversation}`
#[derive(Deserialize)]
struct OfConversation {
    conversation: Id,
}

/// `{account}`
#[derive(Deserialize)]
struct OfAccount {
    account: Id,
}

/// `{account, calendar: {id, name, color, access}, selected}`
#[derive(Deserialize)]
struct CalendarChoice {
    account: Id,
    calendar: CalendarSource,
    selected: bool,
}

/// `{account, list: {id, name}, selected}`
#[derive(Deserialize)]
struct TaskListChoice {
    account: Id,
    list: TaskListSource,
    selected: bool,
}

/// `{watch}`
#[derive(Deserialize)]
struct OfWatch {
    watch: Id,
}

/// `{title, full?}`: the folder picker's heading; `full`: the folder's
/// whole path, not as a watch stores it.
#[derive(Deserialize)]
struct PickFolder {
    title: String,
    #[serde(default)]
    full: bool,
}

impl Command {
    // ------------------------------------------------------------------------
    /// The command `cmd` with its `args`.
    fn decode(cmd: &str, args: Value) -> serde_json::Result<Self> {
        use serde_json::from_value;
        Ok(match cmd {
            "ready" => Command::Ready,
            "switch_vault" => Command::SwitchVault(from_value(args)?),
            "new_vault" => Command::NewVault(from_value(args)?),
            "set_prefs" => Command::SetPrefs(from_value(args)?),
            "set_language" => Command::SetLanguage(from_value(args)?),
            "set_theme" => Command::SetTheme(from_value(args)?),
            "set_me" => Command::SetMe(from_value(args)?),
            "kept" => Command::Kept,
            "reveal_data" => Command::RevealData,
            "remove_data" => Command::RemoveData,
            "about" => Command::About,
            "reveal_log" => Command::RevealLog,
            "set_vault_settings" => Command::SetVaultSettings(from_value(args)?),
            "reveal_vault" => Command::RevealVault,
            "rebuild_index" => Command::RebuildIndex,
            "vault_shown" => Command::VaultShown,
            "window" => Command::Window(from_value(args)?),
            "search" => Command::Search(from_value(args)?),
            "open_url" => Command::OpenUrl(from_value(args)?),
            "open_file" => Command::OpenFile(from_value(args)?),
            "show_file" => Command::ShowFile(from_value(args)?),
            "cancel_job" => Command::CancelJob(from_value(args)?),
            "pause_job" => Command::PauseJob(from_value(args)?),
            "resume_job" => Command::ResumeJob(from_value(args)?),
            "page_error" => Command::PageError(from_value(args)?),
            "close_ready" => Command::CloseReady(from_value(args)?),
            "load_doc_content" => Command::LoadDocContent(from_value(args)?),
            "save_doc_content" => Command::SaveDocContent(from_value(args)?),
            "check_files" => Command::CheckFiles(from_value(args)?),
            "set_editing" => Command::SetEditing(from_value(args)?),
            "create_entity" => Command::CreateEntity(from_value(args)?),
            "duplicate_entity" => Command::DuplicateEntity(from_value(args)?),
            "create_thread" => Command::CreateThread(from_value(args)?),
            "create_project" => Command::CreateProject(from_value(args)?),
            "set_project" => Command::SetProject(from_value(args)?),
            "join_thread" => Command::JoinThread(from_value(args)?),
            "leave_thread" => Command::LeaveThread(from_value(args)?),
            "join_project" => Command::JoinProject(from_value(args)?),
            "leave_project" => Command::LeaveProject(from_value(args)?),
            "set_title" => Command::SetTitle(from_value(args)?),
            "set_starred" => Command::SetStarred(from_value(args)?),
            "set_archived" => Command::SetArchived(from_value(args)?),
            "set_labels" => Command::SetLabels(from_value(args)?),
            "set_link" => Command::SetLink(from_value(args)?),
            "set_transaction_link" => Command::SetTransactionLink(from_value(args)?),
            "unpair_transfer" => Command::UnpairTransfer(from_value(args)?),
            "pair_transfer" => Command::PairTransfer(from_value(args)?),
            "edit_entities" => Command::EditEntities(from_value(args)?),
            "delete_entity" => Command::DeleteEntity(from_value(args)?),
            "reload_entity" => Command::ReloadEntity(from_value(args)?),
            "list_trash" => Command::ListTrash,
            "restore_entity" => Command::RestoreEntity(from_value(args)?),
            "delete_trashed" => Command::DeleteTrashed(from_value(args)?),
            "empty_trash" => Command::EmptyTrash,
            "undo" => Command::Undo(from_value::<Option<Group>>(args)?.and_then(|a| a.group)),
            "redo" => Command::Redo,
            "connect_google" => Command::ConnectGoogle(from_value(args)?),
            "cancel_connect" => Command::CancelConnect,
            "set_google_client" => Command::SetGoogleClient(from_value(args)?),
            "load_google_client" => Command::LoadGoogleClient,
            "list_calendars" => Command::ListCalendars(from_value(args)?),
            "set_calendar_source" => Command::SetCalendarSource(from_value(args)?),
            "list_task_lists" => Command::ListTaskLists(from_value(args)?),
            "set_task_list_source" => Command::SetTaskListSource(from_value(args)?),
            "contacts_read" => Command::ContactsRead(from_value(args)?),
            "contacts_import" => Command::ContactsImport(from_value(args)?),
            "contacts_merge" => Command::ContactsMerge(from_value(args)?),
            "contacts_tidy" => Command::ContactsTidy(from_value(args)?),
            "contact_photos" => Command::ContactPhotos(from_value(args)?),
            "contact_photo_choose" => Command::ContactPhotoChoose(from_value(args)?),
            "contact_photo_set" => Command::ContactPhotoSet(from_value(args)?),
            "contact_photo_remove" => Command::ContactPhotoRemove(from_value(args)?),
            "disconnect_account" => Command::DisconnectAccount(from_value(args)?),
            "remove_account" => Command::RemoveAccount(from_value(args)?),
            "connect_ai" => Command::ConnectAi(from_value(args)?),
            "list_ai_models" => Command::ListAiModels(from_value(args)?),
            "set_ai_settings" => Command::SetAiSettings(from_value(args)?),
            "create_watch" => Command::CreateWatch(from_value(args)?),
            "set_watch" => Command::SetWatch(from_value(args)?),
            "remove_watch" => Command::RemoveWatch(from_value(args)?),
            "pick_folder" => Command::PickFolder(from_value(args)?),
            "scan_list" => Command::ScanList(from_value(args)?),
            "scan_read" => Command::ScanRead(from_value(args)?),
            "scan_previews" => Command::ScanPreviews(from_value(args)?),
            "scan_open" => Command::ScanOpen(from_value(args)?),
            "scan_import" => Command::ScanImport(from_value(args)?),
            "statements_import" => Command::StatementsImport(from_value(args)?),
            "set_bank_account" => Command::SetBankAccount(from_value(args)?),
            "create_recurring_payment" => Command::CreateRecurringPayment(from_value(args)?),
            "set_recurring_payment" => Command::SetRecurringPayment(from_value(args)?),
            "set_transaction_recurring_payment" => {
                Command::SetTransactionRecurringPayment(from_value(args)?)
            }
            "email_labels" => Command::EmailLabels(from_value(args)?),
            "email_search" => Command::EmailSearch(from_value(args)?),
            "email_headers" => Command::EmailHeaders(from_value(args)?),
            "email_fetch" => Command::EmailFetch(from_value(args)?),
            "set_email_sync" => Command::SetEmailSync(from_value(args)?),
            "set_fetch_email" => Command::SetFetchEmail(from_value(args)?),
            "calendar_sync" => Command::CalendarSync(from_value(args)?),
            "set_calendar_sync" => Command::SetCalendarSync(from_value(args)?),
            "task_list_sync" => Command::TaskListSync(from_value(args)?),
            "set_task_list_sync" => Command::SetTaskListSync(from_value(args)?),
            "set_contacts_sync" => Command::SetContactsSync(from_value(args)?),
            "chat_open" => Command::ChatOpen(from_value(args)?),
            "chat_send" => Command::ChatSend(from_value(args)?),
            "chat_stop" => Command::ChatStop(from_value(args)?),
            "chat_select" => Command::ChatSelect(from_value(args)?),
            "apply_proposals" => Command::ApplyProposals(from_value(args)?),
            "drop_proposal" => Command::DropProposal(from_value(args)?),
            _ => {
                let unknown = format!("unknown command `{cmd}`");
                return Err(serde::de::Error::custom(unknown));
            }
        })
    }
}

// ----------------------------------------------------------------------------
/// A message of the typed protocol arrived from the page. One that isn't a
/// request can't be answered, and is only logged.
pub fn on_message(app: &mut App, text: &str) {
    let envelope = match serde_json::from_str::<Envelope>(text) {
        Ok(envelope) => envelope,
        Err(e) => return log::warn!("A message from the page isn't a request: {e}"),
    };
    let req = app
        .req(envelope.id)
        .in_group(envelope.step)
        .for_command(&envelope.cmd);
    match Command::decode(&envelope.cmd, envelope.args) {
        Ok(command) => route(app, req, command),
        Err(e) => req.err(Error::BadRequest { msg: e.to_string() }),
    }
}

// ----------------------------------------------------------------------------
fn route(app: &mut App, req: Req, command: Command) {
    use Index as S;
    match command {
        Command::Ready => api::ready(app, req),
        Command::SwitchVault(a) => vaults::switch_vault(app, req, a.path, a.sure),
        Command::NewVault(a) => vaults::new_vault(app, req, &a.name, a.parent),
        Command::SetPrefs(a) => api::set_prefs(app, req, a.prefs),
        Command::SetLanguage(a) => settings::set_language(app, req, a),
        Command::SetTheme(a) => settings::set_theme(app, req, a),
        Command::SetMe(a) => me::set_me(app, req, a),
        Command::Kept => kept::kept(app, req),
        Command::RevealData => kept::reveal_data(app, req),
        Command::RemoveData => kept::remove_data(app, req),
        Command::About => about::about(app, req),
        Command::RevealLog => about::reveal_log(app, req),
        Command::SetVaultSettings(a) => vault_settings::set_vault_settings(app, req, a),
        Command::RevealVault => vaults::reveal_vault(app, req),
        Command::RebuildIndex => vaults::rebuild_index(app, req),
        Command::VaultShown => vaults::vault_shown(app, req),
        Command::Window(a) => api::window(app, req, a.step),
        Command::Search(a) => search::search(app, req, a.text),
        Command::OpenUrl(a) => open::open_url(app, req, a.url),
        Command::OpenFile(a) => open::open_file(app, req, a.id),
        Command::ShowFile(a) => open::show_file(app, req, a.id),
        Command::CancelJob(a) => jobs::cancel_job(app, req, a.id),
        Command::PauseJob(a) => jobs::pause_job(app, req, a.id),
        Command::ResumeJob(a) => jobs::resume_job(app, req, a.id),
        Command::PageError(a) => api::page_error(req, &a.message, &a.at),
        Command::CloseReady(a) => close::close_ready(app, req, a),
        Command::LoadDocContent(a) => documents::load_doc_content(app, req, a.id),
        Command::SaveDocContent(a) => {
            documents::save_doc_content(app, req, a.id, a.markdown, a.overwrite)
        }
        Command::CheckFiles(a) => documents::check_files(app, req, a.ids),
        Command::SetEditing(a) => documents::set_editing(app, req, a.ids),
        Command::CreateEntity(a) => structure::create_entity(app, req, *a),
        Command::DuplicateEntity(a) => structure::duplicate_entity(app, req, a),
        Command::CreateThread(a) => structure::create_thread(app, req, a.title, a.members),
        Command::CreateProject(a) => structure::create_project(app, req, a),
        Command::SetProject(a) => structure::set_project(app, req, *a),
        Command::JoinThread(a) => structure::membership(
            app,
            req,
            a.id,
            a.thread,
            Text::new("undo.join_thread"),
            S::join_thread,
        ),
        Command::LeaveThread(a) => structure::membership(
            app,
            req,
            a.id,
            a.thread,
            Text::new("undo.leave_thread"),
            S::leave_thread,
        ),
        Command::JoinProject(a) => structure::membership(
            app,
            req,
            a.id,
            a.project,
            Text::new("undo.join_project"),
            S::join_project,
        ),
        Command::LeaveProject(a) => structure::membership(
            app,
            req,
            a.id,
            a.project,
            Text::new("undo.leave_project"),
            S::leave_project,
        ),
        Command::SetTitle(a) => structure::set_title(app, req, a.id, a.title),
        Command::SetStarred(a) => structure::set_starred(app, req, a.id, a.starred),
        Command::SetArchived(a) => structure::set_archived(app, req, a.id, a.archived),
        Command::SetLabels(a) => structure::set_labels(app, req, a.id, a.labels),
        Command::SetLink(a) => structure::set_link(app, req, a.id, a.to),
        Command::SetTransactionLink(a) => {
            structure::set_transaction_link(app, req, a.id, a.transaction, a.to)
        }
        Command::UnpairTransfer(a) => structure::unpair_transfer(app, req, a.id, a.transaction),
        Command::PairTransfer(a) => structure::pair_transfer(
            app,
            req,
            a.id,
            a.transaction,
            a.other.id,
            a.other.transaction,
        ),
        Command::EditEntities(a) => structure::edit_entities(app, req, a.ids, a.change),
        Command::DeleteEntity(a) => structure::delete_entity(app, req, a.id),
        Command::ReloadEntity(a) => structure::reload_entity(app, req, a.id),
        Command::ListTrash => trash::list_trash(app, req),
        Command::RestoreEntity(a) => trash::restore_entity(app, req, a.path),
        Command::DeleteTrashed(a) => trash::delete_trashed(app, req, a.path),
        Command::EmptyTrash => trash::empty_trash(app, req),
        Command::Undo(group) => undo::replay(app, req, Op::Undo, group),
        Command::Redo => undo::replay(app, req, Op::Redo, None),
        Command::ConnectGoogle(a) => google::sign_in::connect_google(app, req, a.account, a.levels),
        Command::CancelConnect => google::sign_in::cancel_connect(app, req),
        Command::SetGoogleClient(a) => google::oauth::set_google_client(app, req, &a.id, &a.secret),
        Command::LoadGoogleClient => google::oauth::load_google_client(app, req),
        Command::ListCalendars(a) => calendar::list_calendars(app, req, a.account),
        Command::SetCalendarSource(a) => {
            calendar::set_calendar_source(app, req, a.account, a.calendar, a.selected)
        }
        Command::ListTaskLists(a) => tasks::list_task_lists(app, req, a.account),
        Command::SetTaskListSource(a) => {
            tasks::set_task_list_source(app, req, a.account, a.list, a.selected)
        }
        Command::ContactsRead(a) => google::contacts::contacts_read(app, req, a.account),
        Command::ContactsImport(a) => google::contacts::contacts_import(app, req, a),
        Command::ContactsMerge(a) => contacts::contacts_merge(app, req, a),
        Command::ContactsTidy(a) => contacts::contacts_tidy(app, req, a),
        Command::ContactPhotos(a) => contacts::photos::contact_photos(app, req, a.ids),
        Command::ContactPhotoChoose(a) => contacts::photos::contact_photo_choose(app, req, a.id),
        Command::ContactPhotoSet(a) => contacts::photos::contact_photo_set(app, req, a),
        Command::ContactPhotoRemove(a) => contacts::photos::contact_photo_remove(app, req, a.id),
        Command::DisconnectAccount(a) => accounts::disconnect_account(app, req, a.account),
        Command::RemoveAccount(a) => accounts::remove_account(app, req, a.account),
        Command::ConnectAi(a) => ai::connect_ai(app, req, a.account, a.provider, a.key, a.address),
        Command::ListAiModels(a) => ai::list_ai_models(app, req, a.account),
        Command::SetAiSettings(a) => ai::set_ai_settings(app, req, a),
        Command::CreateWatch(a) => watches::folders::create_watch(app, req, a),
        Command::SetWatch(a) => watches::folders::set_watch(app, req, a),
        Command::RemoveWatch(a) => watches::folders::remove_watch(app, req, a.watch),
        Command::PickFolder(a) => watches::folders::pick_folder(app, req, a.title, a.full),
        Command::ScanList(a) => scans::scan_list(app, req, a.watch),
        Command::ScanRead(a) => scans::scan_read(app, req, a),
        Command::ScanPreviews(a) => scans::scan_previews(app, req, a),
        Command::ScanOpen(a) => scans::scan_open(app, req, a),
        Command::ScanImport(a) => scans::scan_import(app, req, a),
        Command::StatementsImport(a) => bank::statements_import(app, req, a.watch),
        Command::SetBankAccount(a) => bank::set_bank_account(app, req, a),
        Command::CreateRecurringPayment(a) => {
            recurring_payments::create_recurring_payment(app, req, *a)
        }
        Command::SetRecurringPayment(a) => recurring_payments::set_recurring_payment(app, req, *a),
        Command::SetTransactionRecurringPayment(a) => {
            recurring_payments::set_transaction_recurring_payment(app, req, a)
        }
        Command::EmailLabels(a) => email::email_labels(app, req, a.account),
        Command::EmailSearch(a) => email::email_search(app, req, a),
        Command::EmailHeaders(a) => email::email_headers(app, req, a),
        Command::EmailFetch(a) => email::email_fetch(app, req, a),
        Command::SetEmailSync(a) => email::set_email_sync(app, req, a),
        Command::SetFetchEmail(a) => email::set_fetch_email(app, req, a),
        Command::CalendarSync(a) => calendar::calendar_sync(app, req, a),
        Command::SetCalendarSync(a) => calendar::set_calendar_sync(app, req, a),
        Command::TaskListSync(a) => tasks::task_list_sync(app, req, a),
        Command::SetTaskListSync(a) => tasks::set_task_list_sync(app, req, a),
        Command::SetContactsSync(a) => google::contacts::set_contacts_sync(app, req, a),
        Command::ChatOpen(a) => chat::chat_open(app, req, a.id),
        Command::ChatSend(a) => chat::chat_send(app, req, a),
        Command::ChatStop(a) => chat::chat_stop(app, req, a.conversation),
        Command::ChatSelect(a) => chat::chat_select(app, req, a),
        Command::ApplyProposals(a) => proposals::apply_proposals(app, req, a),
        Command::DropProposal(a) => proposals::drop_proposal(app, req, a),
    }
}

// ----------------------------------------------------------------------------
/// The answer to the page's request `id`, a must-answer token
/// (`api.md#rules`): `ok`, `err`, `fail`, `save_failed` and `answer`
/// consume it.
pub struct Req {
    id: u64,
    cmd: String,
    ui: Arc<UiQueue>,
    answered: bool,
    group: Option<String>,
}

impl Req {
    // ------------------------------------------------------------------------
    pub fn new(id: u64, ui: Arc<UiQueue>) -> Self {
        Self {
            id,
            cmd: String::new(),
            ui,
            answered: false,
            group: None,
        }
    }

    // ------------------------------------------------------------------------
    /// The request, `cmd` its command, which the log names where it fails.
    pub fn for_command(mut self, cmd: &str) -> Self {
        self.cmd = cmd.to_string();
        self
    }

    // ------------------------------------------------------------------------
    /// The request, its edit one step with the others of `group`
    /// (`saving.md#undo`).
    pub fn in_group(mut self, group: Option<String>) -> Self {
        self.group = group;
        self
    }

    // ------------------------------------------------------------------------
    /// The group of edits the request's is one step with, if the page named
    /// one.
    pub fn group(&self) -> Option<&str> {
        self.group.as_deref()
    }

    // ------------------------------------------------------------------------
    /// Answer with `data`: `{"re": id, "ok": data}`.
    pub fn ok(mut self, data: impl Serialize) {
        match serde_json::to_value(data) {
            Ok(data) => self.send(json!({ "re": self.id, "ok": data })),
            Err(e) => self.send_error(&Error::from(e)),
        }
    }

    // ------------------------------------------------------------------------
    /// Answer with `error`: `{"re": id, "err": {"code", "text"}}`, the text
    /// naming the code (an expired sign-in's asking to reconnect); the error
    /// goes to the log.
    pub fn err(mut self, error: Error) {
        self.send_error(&error);
    }

    // ------------------------------------------------------------------------
    /// Answer with `error`, but with `text` to show instead of the code's:
    /// the host words what went wrong (e.g. "The key was rejected: ..."),
    /// the page still sees its code.
    pub fn fail(mut self, error: Error, text: Text) {
        let err = json!({ "code": error.code(), "text": text });
        let reply = json!({ "re": self.id, "err": err });
        self.send(reply);
    }

    // ------------------------------------------------------------------------
    /// Answer a save that failed with `text`, a sentence for the page
    /// ("Could not save the account."); the error is logged.
    pub fn save_failed(self, error: Error, text: Text) {
        log::warn!("{} ({}): {error}", text.key, self.cmd);
        self.fail(error, text);
    }

    // ------------------------------------------------------------------------
    /// Answer with `result`: its value (`ok`), or its error (`err`).
    pub fn answer<T: Serialize>(self, result: Result<T>) {
        match result {
            Ok(data) => self.ok(data),
            Err(error) => self.err(error),
        }
    }

    // ------------------------------------------------------------------------
    fn send_error(&mut self, error: &Error) {
        log::info!("Request {} ({}) failed: {error}", self.id, self.cmd);
        let reply = error_reply(self.id, error);
        self.send(reply);
    }

    // ------------------------------------------------------------------------
    fn send(&mut self, reply: Value) {
        self.answered = true;
        let text = reply.to_string();
        self.ui.send_to_ui(move |app| app.post_text(&text));
    }
}

impl Drop for Req {
    fn drop(&mut self) {
        if !self.answered {
            self.send_error(&Error::Cancelled);
        }
    }
}

// ----------------------------------------------------------------------------
fn error_reply(id: u64, error: &Error) -> Value {
    let mut text = Text::new("error.code").arg("code", error.code());
    match error {
        // The argument named, for the page that sent it (not shown).
        Error::InvalidArgument { arg } => text = text.arg("arg", arg.as_str()),
        // The one code the user acts on: the account signs in again.
        Error::Expired => text = Text::new("error.expired"),
        _ => {}
    }
    let err = json!({ "code": error.code(), "text": text });
    json!({ "re": id, "err": err })
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::UiTask;
    use crate::testing::{Harness, parse};

    // ------------------------------------------------------------------------
    fn error_code(reply: &Value, id: u64) -> &str {
        assert_eq!(reply["re"], id, "{reply}");
        reply["err"]["code"].as_str().unwrap()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn links_that_are_no_web_email_or_phone_links_are_refused() {
        let mut h = Harness::new("refused");
        let urls = [
            "file:///C:/Windows/notepad.exe",
            "javascript:alert(1)",
            "C:/Windows/notepad.exe",
            "notes/a.md",
        ];
        for (id, url) in (1..).zip(urls) {
            let request = json!({ "id": id, "cmd": "open_url", "args": { "url": url } });
            let replies = parse(&h.send(&request.to_string()));
            assert_eq!(replies.len(), 1, "{url}");
            assert_eq!(error_code(&replies[0], id), "invalid_argument", "{url}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_web_link_is_opened_after_the_handler_and_answered_once() {
        let mut h = Harness::new("web-link");
        let request =
            r#"{"id": 7, "cmd": "open_url", "args": {"url": "HTTPS://example.com/a?b=1"}}"#;
        h.app.on_web_message(request.to_string());
        // The shell runs as a dialog does, after the handler: nothing is
        // opened or answered yet.
        let Some(UiTask::Modal(open)) = h.ui.pop() else {
            panic!("expected the link to be opened outside the handler");
        };
        assert!(h.take().is_empty());
        // Dropped without running (the app closed), it still answers.
        drop(open);
        h.run_queue();
        let replies = parse(&h.take());
        assert_eq!(error_code(&replies[0], 7), "cancelled");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_page_s_own_error_is_logged_and_answered() {
        let mut h = Harness::new("page-error");
        let args = json!({ "message": "x is undefined", "at": "at f (about:blank:9:3)" });
        let request = json!({ "id": 4, "cmd": "page_error", "args": args });
        assert_eq!(
            parse(&h.send(&request.to_string())),
            [json!({ "re": 4, "ok": null })]
        );
        let request = json!({ "id": 5, "cmd": "page_error", "args": { "message": "y" } });
        assert_eq!(
            parse(&h.send(&request.to_string())),
            [json!({ "re": 5, "ok": null })]
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_request_that_does_not_decode_is_answered_as_a_bad_request() {
        let mut h = Harness::new("bad-request");
        let requests = [
            (2, r#"{"id": 2, "cmd": "no_such_command"}"#),
            (3, r#"{"id": 3, "cmd": "open_url", "args": {}}"#),
            (4, r#"{"id": 4, "cmd": "open_url"}"#),
            (5, r#"{"id": 5, "cmd": "open_url", "args": {"url": 5}}"#),
        ];
        for (id, request) in requests {
            let replies = parse(&h.send(request));
            assert_eq!(replies.len(), 1, "{request}");
            assert_eq!(error_code(&replies[0], id), "bad_request", "{request}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_message_without_an_id_is_not_answered() {
        let mut h = Harness::new("no-id");
        for message in [
            r#"{"cmd": "open_url"}"#,
            r#"{"id": "x", "cmd": "open_url"}"#,
            "{oops",
        ] {
            assert!(h.send(message).is_empty(), "{message}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_req_answers_once_and_cancelled_when_dropped_anywhere() {
        let mut h = Harness::new("req");
        h.app.req(1).ok(json!({ "a": 1 }));
        h.app.req(2).answer(Ok(()));
        let req = h.app.req(3);
        std::thread::spawn(move || drop(req)).join().unwrap();
        h.run_queue();
        let replies = parse(&h.take());
        assert_eq!(replies[0], json!({ "re": 1, "ok": { "a": 1 } }));
        assert_eq!(replies[1], json!({ "re": 2, "ok": null }));
        assert_eq!(error_code(&replies[2], 3), "cancelled");
        assert_eq!(replies.len(), 3);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_reply_follows_the_events_of_its_handler() {
        let mut h = Harness::new("order");
        let req = h.app.req(1);
        req.ok("done");
        h.app.post_event("entity", json!({ "id": "x" }));
        h.run_queue();
        let sent = parse(&h.take());
        assert_eq!(sent[0], json!({ "ev": "entity", "data": { "id": "x" } }));
        assert_eq!(sent[1], json!({ "re": 1, "ok": "done" }));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_expired_sign_in_asks_to_reconnect() {
        let reply = error_reply(1, &Error::Expired);
        assert_eq!(error_code(&reply, 1), "expired");
        assert_eq!(reply["err"]["text"]["key"], "error.expired");
        let other = error_reply(2, &Error::Timeout);
        assert_eq!(other["err"]["text"]["key"], "error.code");
    }
}
