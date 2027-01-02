//! The page's commands (`api.md#rules`), each declared once: its name and
//! what it runs.

use std::collections::BTreeMap;
use std::path::PathBuf;

use av_llm::Provider;
use av_utils::error::Error;
use av_utils::id::Id;
use av_vault::change::{Change, Link};
use av_vault::vault::{self, Index, OnConflict, Op};
use serde::Deserialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::ai::accounts::ConnectTo;
use crate::app::{App, Prefs};
use crate::google::accounts::{CalendarSource, Level, TaskListSource};
use crate::protocol::Req;
use crate::sys::WindowStep;
use crate::texts::Text;
use crate::{
    about, accounts, ai, api, attachments, bank, calendar, chat, close, contacts, documents, email,
    google, jobs, kept, me, notes, open, proposals, recurring_payments, sample, scans, search,
    settings, structure, tasks, trash, undo, vault_settings, vaults, watches,
};

// ----------------------------------------------------------------------------
/// A command of the page.
struct Command {
    name: &'static str,
    needs: Needs,
    run: fn(Call),
}

// ----------------------------------------------------------------------------
/// What a command needs of the vault; without it, it is refused before its
/// `args` are decoded.
#[derive(Clone, Copy, PartialEq)]
pub enum Needs {
    Nothing,
    /// A vault open, or being read.
    Vault,
    /// The vault read to its end: for what looks up in the index whether the
    /// vault has an entity already, and would make one not read yet a second
    /// time.
    Indexed,
}

impl Needs {
    // ------------------------------------------------------------------------
    /// Why `app` can't run what needs this now; none if it can.
    pub fn missing(self, app: &App) -> Option<Text> {
        if self == Needs::Nothing {
            None
        } else if app.vault.root().is_none() {
            Some(Text::new("vault.none_open"))
        } else if self == Needs::Indexed && app.indexing() {
            Some(Text::new("vault.being_read"))
        } else {
            None
        }
    }
}

// ----------------------------------------------------------------------------
/// A command that needs nothing, or checks for itself what it needs.
const fn command(name: &'static str, run: fn(Call)) -> Command {
    let needs = Needs::Nothing;
    Command { name, needs, run }
}

// ----------------------------------------------------------------------------
const fn in_vault(name: &'static str, run: fn(Call)) -> Command {
    let needs = Needs::Vault;
    Command { name, needs, run }
}

// ----------------------------------------------------------------------------
const fn once_read(name: &'static str, run: fn(Call)) -> Command {
    let needs = Needs::Indexed;
    Command { name, needs, run }
}

// ----------------------------------------------------------------------------
/// A request for a command, its `args` not decoded yet.
struct Call<'a> {
    app: &'a mut App,
    req: Req,
    args: Value,
}

impl Call<'_> {
    // ------------------------------------------------------------------------
    /// `run` with the `args` decoded; those that don't decode are a bad
    /// request.
    fn with<A: DeserializeOwned>(self, run: impl FnOnce(&mut App, Req, A)) {
        match serde_json::from_value(self.args) {
            Ok(args) => run(self.app, self.req, args),
            Err(e) => self.req.err(Error::BadRequest { msg: e.to_string() }),
        }
    }
}

// ----------------------------------------------------------------------------
/// Run the command `name` for `req`, unless what it needs is missing; an
/// unknown one is a bad request.
pub fn run(app: &mut App, req: Req, name: &str, args: Value) {
    let Some(command) = COMMANDS.iter().find(|c| c.name == name) else {
        let msg = format!("unknown command `{name}`");
        return req.err(Error::BadRequest { msg });
    };
    if let Some(why) = command.needs.missing(app) {
        return req.fail(Error::NotInitialized, why);
    }
    (command.run)(Call { app, req, args });
}

// ----------------------------------------------------------------------------
/// The commands that need a vault, and those that need it read, by name, as
/// `ready` tells the page.
pub fn needs() -> Value {
    let names = |needs| -> Vec<&str> {
        let with = COMMANDS.iter().filter(|c| c.needs == needs);
        with.map(|c| c.name).collect()
    };
    json!({ "vault": names(Needs::Vault), "indexed": names(Needs::Indexed) })
}

// ----------------------------------------------------------------------------
const COMMANDS: &[Command] = &[
    // The vault and the page's preferences (`api`).
    command("ready", |c| api::ready(c.app, c.req)),
    command("switch_vault", |c| {
        c.with(|app, req, a: SwitchTo| vaults::switch_vault(app, req, a.path, a.sure))
    }),
    command("survey_folder", |c| {
        c.with(|app, req, a: Folder| vaults::survey_folder(app, req, a.path))
    }),
    command("check_new_vault", |c| {
        c.with(|_, req, a: NewVault| vaults::check_new_vault(req, &a.name, a.parent))
    }),
    command("new_vault", |c| {
        c.with(|app, req, a: NewVault| vaults::new_vault(app, req, &a.name, a.parent))
    }),
    // The sample vault (`sample`).
    command("open_sample", |c| c.with(sample::open_sample)),
    in_vault("leave_sample", |c| sample::leave_sample(c.app, c.req)),
    in_vault("restart_sample", |c| c.with(sample::restart_sample)),
    in_vault("undo_restart_sample", |c| {
        sample::undo_restart_sample(c.app, c.req)
    }),
    command("set_prefs", |c| {
        c.with(|app, req, a: PagePrefs| api::set_prefs(app, req, a.prefs))
    }),
    // The Settings page (`settings`).
    command("set_language", |c| c.with(settings::set_language)),
    command("set_theme", |c| c.with(settings::set_theme)),
    once_read("set_me", |c| c.with(me::set_me)),
    // What Avelor keeps on this PC (`kept`).
    command("kept", |c| kept::kept(c.app, c.req)),
    command("reveal_data", |c| kept::reveal_data(c.app, c.req)),
    command("remove_data", |c| kept::remove_data(c.app, c.req)),
    // About (`about`).
    command("about", |c| about::about(c.app, c.req)),
    command("reveal_log", |c| about::reveal_log(c.app, c.req)),
    // The vault's own settings (`vault_settings`).
    in_vault("set_vault_settings", |c| {
        c.with(vault_settings::set_vault_settings)
    }),
    in_vault("reveal_vault", |c| vaults::reveal_vault(c.app, c.req)),
    in_vault("rebuild_index", |c| vaults::rebuild_index(c.app, c.req)),
    command("vault_shown", |c| vaults::vault_shown(c.app, c.req)),
    // The window's zoom or fullscreen (`api::window`).
    command("window", |c| {
        c.with(|app, req, a: Step| api::window(app, req, a.step))
    }),
    // The entities holding the words (`search`).
    in_vault("search", |c| {
        c.with(|app, req, a: Query| search::search(app, req, a.text, a.by))
    }),
    // What opens outside the app (`open`).
    command("open_url", |c| {
        c.with(|app, req, a: Url| open::open_url(app, req, a.url))
    }),
    command("open_file", |c| {
        c.with(|app, req, a: Target| open::open_file(app, req, a.id))
    }),
    command("show_file", |c| {
        c.with(|app, req, a: Target| open::show_file(app, req, a.id))
    }),
    // Jobs (`jobs`).
    command("cancel_job", |c| {
        c.with(|app, req, a: Target| jobs::cancel_job(app, req, a.id))
    }),
    command("pause_job", |c| {
        c.with(|app, req, a: Target| jobs::pause_job(app, req, a.id))
    }),
    command("resume_job", |c| {
        c.with(|app, req, a: Target| jobs::resume_job(app, req, a.id))
    }),
    // An error the page didn't expect, to the log.
    command("page_error", |c| {
        c.with(|_, req, a: PageError| api::page_error(req, &a.message, &a.at))
    }),
    // The page's answer to the event `close` (`close::close_ready`).
    command("close_ready", |c| c.with(close::close_ready)),
    // A document's content in the editors (`documents`).
    command("load_doc_content", |c| {
        c.with(|app, req, a: Target| documents::load_doc_content(app, req, a.id))
    }),
    command("save_doc_content", |c| {
        c.with(|app, req, a: Save| {
            let on_conflict = if a.overwrite {
                OnConflict::Overwrite
            } else {
                OnConflict::Refuse
            };
            documents::save_doc_content(app, req, a.id, a.markdown, on_conflict)
        })
    }),
    command("check_files", |c| {
        c.with(|app, req, a: Ids| documents::check_files(app, req, a.ids))
    }),
    command("set_editing", |c| {
        c.with(|app, req, a: Ids| documents::set_editing(app, req, a.ids))
    }),
    // Read text and Analyse, on a card (`attachments::on_request`).
    command("read_text", |c| {
        c.with(|app, req, a: Target| attachments::on_request(app, req, a.id, false))
    }),
    command("analyse", |c| {
        c.with(|app, req, a: Target| attachments::on_request(app, req, a.id, true))
    }),
    // The structural commands (`structure`).
    command("create_entity", |c| c.with(structure::create_entity)),
    command("duplicate_entity", |c| c.with(structure::duplicate_entity)),
    command("create_thread", |c| {
        c.with(|app, req, a: NewThread| structure::create_thread(app, req, a.title, a.members))
    }),
    command("create_topic", |c| c.with(structure::create_topic)),
    command("set_topic", |c| c.with(structure::set_topic)),
    command("join_thread", |c| {
        c.with(|app, req, a: InThread| {
            structure::membership(
                app,
                req,
                a.id,
                a.thread,
                Text::new("undo.join_thread"),
                Index::join_thread,
            )
        })
    }),
    command("leave_thread", |c| {
        c.with(|app, req, a: InThread| {
            structure::membership(
                app,
                req,
                a.id,
                a.thread,
                Text::new("undo.leave_thread"),
                Index::leave_thread,
            )
        })
    }),
    command("set_transaction_link", |c| {
        c.with(|app, req, a: TransactionLink| {
            structure::set_transaction_link(app, req, a.id, a.transaction, a.link)
        })
    }),
    command("unpair_transfer", |c| {
        c.with(|app, req, a: TransactionRef| {
            structure::unpair_transfer(app, req, a.id, a.transaction)
        })
    }),
    command("pair_transfer", |c| {
        c.with(|app, req, a: PairRef| {
            structure::pair_transfer(app, req, a.half.into(), a.other.into())
        })
    }),
    command("edit_entities", |c| {
        c.with(|app, req, a: EditEntities| structure::edit_entities(app, req, a.ids, a.change))
    }),
    command("delete_entity", |c| {
        c.with(|app, req, a: Target| structure::delete_entity(app, req, a.id))
    }),
    // A file not imported yet (`notes`).
    command("import_note", |c| {
        c.with(|app, req, a: Target| notes::import_note(app, req, a.id))
    }),
    once_read("import_notes", |c| {
        c.with(|app, req, a: ImportNotes| notes::import_notes(app, req, a.ids, a.backup))
    }),
    command("reload_entity", |c| {
        c.with(|app, req, a: Target| structure::reload_entity(app, req, a.id))
    }),
    // The trash (`trash`).
    command("list_trash", |c| trash::list_trash(c.app, c.req)),
    command("restore_entity", |c| {
        c.with(|app, req, a: TrashPath| trash::restore_entity(app, req, a.path))
    }),
    command("delete_trashed", |c| {
        c.with(|app, req, a: TrashPath| trash::delete_trashed(app, req, a.path))
    }),
    command("empty_trash", |c| trash::empty_trash(c.app, c.req)),
    // The steps undone and redone (`undo`): `undo` the step of a group
    // alone, if it names one (a notice's Undo).
    command("undo", |c| {
        c.with(|app, req, a: Option<Group>| {
            undo::replay(app, req, Op::Undo, a.and_then(|a| a.group))
        })
    }),
    command("redo", |c| undo::replay(c.app, c.req, Op::Redo, None)),
    // Google accounts (`google`), and what both kinds of account do alike
    // (`accounts`).
    in_vault("connect_google", |c| {
        c.with(|app, req, a: Connect| {
            google::sign_in::connect_google(app, req, a.account, a.levels)
        })
    }),
    command("cancel_connect", |c| {
        google::sign_in::cancel_connect(c.app, c.req)
    }),
    command("set_google_client", |c| {
        c.with(|app, req, a: OwnClient| {
            google::oauth::set_google_client(app, req, &a.id, &a.secret)
        })
    }),
    command("load_google_client", |c| {
        google::oauth::load_google_client(c.app, c.req)
    }),
    command("list_calendars", |c| {
        c.with(|app, req, a: OfAccount| calendar::list_calendars(app, req, a.account))
    }),
    command("set_calendar_source", |c| {
        c.with(|app, req, a: CalendarChoice| {
            calendar::set_calendar_source(app, req, a.account, a.calendar, a.selected)
        })
    }),
    command("list_task_lists", |c| {
        c.with(|app, req, a: OfAccount| tasks::list_task_lists(app, req, a.account))
    }),
    command("set_task_list_source", |c| {
        c.with(|app, req, a: TaskListChoice| {
            tasks::set_task_list_source(app, req, a.account, a.list, a.selected)
        })
    }),
    // Google's contacts imported (`google::contacts`).
    once_read("contacts_read", |c| {
        c.with(|app, req, a: OfAccount| google::contacts::contacts_read(app, req, a.account))
    }),
    once_read("contacts_import", |c| {
        c.with(google::contacts::contacts_import)
    }),
    // Two contacts made one, and contacts' photos (`contacts`).
    command("contacts_merge", |c| c.with(contacts::contacts_merge)),
    once_read("contacts_tidy", |c| c.with(contacts::contacts_tidy)),
    command("contact_photos", |c| {
        c.with(|app, req, a: Ids| contacts::photos::contact_photos(app, req, a.ids))
    }),
    command("contact_photo_choose", |c| {
        c.with(|app, req, a: Target| contacts::photos::contact_photo_choose(app, req, a.id))
    }),
    command("contact_photo_set", |c| {
        c.with(contacts::photos::contact_photo_set)
    }),
    command("contact_photo_remove", |c| {
        c.with(|app, req, a: Target| contacts::photos::contact_photo_remove(app, req, a.id))
    }),
    command("disconnect_account", |c| {
        c.with(|app, req, a: OfAccount| accounts::disconnect_account(app, req, a.account))
    }),
    command("remove_account", |c| {
        c.with(|app, req, a: OfAccount| accounts::remove_account(app, req, a.account))
    }),
    // AI accounts (`ai`).
    command("check_ai", |c| c.with(ai::check_ai)),
    command("sample_ai", |c| sample::ai::sample_ai(c.app, c.req)),
    in_vault("take_sample_ai", |c| {
        sample::ai::take_sample_ai(c.app, c.req)
    }),
    in_vault("connect_ai", |c| {
        c.with(|app, req, a: ConnectAi| {
            let target = match (a.account, a.provider) {
                (Some(id), _) => ConnectTo::Account(id),
                (None, Some(provider)) => ConnectTo::New(provider),
                (None, None) => {
                    let arg = "provider".to_string();
                    let text = Text::new("ai.choose_provider");
                    return req.fail(Error::InvalidArgument { arg }, text);
                }
            };
            ai::connect_ai(app, req, target, a.key, a.address)
        })
    }),
    command("list_ai_models", |c| {
        c.with(|app, req, a: OfAccount| ai::list_ai_models(app, req, a.account))
    }),
    command("set_ai_settings", |c| c.with(ai::set_ai_settings)),
    // Folder watches (`watches::folders`).
    in_vault("create_watch", |c| c.with(watches::folders::create_watch)),
    command("set_watch", |c| c.with(watches::folders::set_watch)),
    command("remove_watch", |c| {
        c.with(|app, req, a: OfWatch| watches::folders::remove_watch(app, req, a.watch))
    }),
    command("pick_folder", |c| {
        c.with(|app, req, a: PickFolder| watches::folders::pick_folder(app, req, a.title, a.full))
    }),
    // Import scans (`scans`).
    in_vault("scan_folder", |c| c.with(scans::scan_folder)),
    once_read("scan_list", |c| {
        c.with(|app, req, a: OfWatch| scans::scan_list(app, req, a.watch))
    }),
    command("scan_read", |c| c.with(scans::scan_read)),
    command("scan_previews", |c| c.with(scans::scan_previews)),
    command("scan_open", |c| c.with(scans::scan_open)),
    once_read("scan_import", |c| c.with(scans::scan_import)),
    command("pick_files", |c| scans::pick_files(c.app, c.req)),
    once_read("import_files", |c| c.with(scans::import_files)),
    // Account statements (`bank`).
    once_read("statements_import", |c| {
        c.with(|app, req, a: OfWatch| bank::statements_import(app, req, a.watch))
    }),
    command("set_bank_account", |c| c.with(bank::set_bank_account)),
    // Recurring payments (`recurring_payments`).
    command("create_recurring_payment", |c| {
        c.with(recurring_payments::create_recurring_payment)
    }),
    command("set_recurring_payment", |c| {
        c.with(recurring_payments::set_recurring_payment)
    }),
    command("set_transaction_recurring_payment", |c| {
        c.with(recurring_payments::set_transaction_recurring_payment)
    }),
    // Fetch email (`email`).
    command("email_labels", |c| {
        c.with(|app, req, a: OfAccount| email::email_labels(app, req, a.account))
    }),
    once_read("email_search", |c| c.with(email::email_search)),
    command("email_headers", |c| c.with(email::email_headers)),
    once_read("email_fetch", |c| c.with(email::email_fetch)),
    command("set_email_sync", |c| c.with(email::set_email_sync)),
    command("set_fetch_email", |c| c.with(email::set_fetch_email)),
    // Emails from a folder (`email::folder`).
    in_vault("email_folder", |c| {
        c.with(|app, req, a: PickEmails| email::email_folder(app, req, a.title))
    }),
    once_read("email_folder_search", |c| {
        c.with(email::email_folder_search)
    }),
    once_read("email_folder_import", |c| {
        c.with(scans::email_folder_import)
    }),
    // Calendar sync (`calendar`).
    once_read("calendar_sync", |c| c.with(calendar::calendar_sync)),
    command("set_calendar_sync", |c| c.with(calendar::set_calendar_sync)),
    command("set_contacts_sync", |c| {
        c.with(google::contacts::set_contacts_sync)
    }),
    // The task lists' sync (`tasks`).
    once_read("task_list_sync", |c| c.with(tasks::task_list_sync)),
    command("set_task_list_sync", |c| c.with(tasks::set_task_list_sync)),
    // The assistant's conversations (`chat`).
    command("chat_open", |c| {
        c.with(|app, req, a: Target| chat::chat_open(app, req, a.id))
    }),
    command("chat_send", |c| c.with(chat::chat_send)),
    command("chat_stop", |c| {
        c.with(|app, req, a: OfConversation| chat::chat_stop(app, req, a.conversation))
    }),
    command("chat_select", |c| c.with(chat::chat_select)),
    // The proposals under a reply (`proposals`).
    once_read("apply_proposals", |c| c.with(proposals::apply_proposals)),
    command("drop_proposal", |c| c.with(proposals::drop_proposal)),
];

// ----------------------------------------------------------------------------
/// `{path?, sure?}`: no `path` shows the folder picker; `sure`: opened even
/// if it isn't a vault yet.
#[derive(Deserialize)]
struct SwitchTo {
    #[serde(default)]
    path: Option<PathBuf>,
    #[serde(default)]
    sure: bool,
}

// ----------------------------------------------------------------------------
/// `{path?}`: a folder, or none.
#[derive(Deserialize)]
struct Folder {
    #[serde(default)]
    path: Option<PathBuf>,
}

// ----------------------------------------------------------------------------
/// `{name, parent?}`: the new vault's folder name, and where it goes; none:
/// the default (`vaults::vaults_in`).
#[derive(Deserialize)]
struct NewVault {
    name: String,
    #[serde(default)]
    parent: Option<PathBuf>,
}

// ----------------------------------------------------------------------------
/// `{prefs}`: the page's preferences, strings.
#[derive(Deserialize)]
struct PagePrefs {
    prefs: Prefs,
}

// ----------------------------------------------------------------------------
/// `{url}`
#[derive(Deserialize)]
struct Url {
    url: String,
}

// ----------------------------------------------------------------------------
/// `{step}`
#[derive(Deserialize)]
struct Step {
    step: WindowStep,
}

// ----------------------------------------------------------------------------
/// `{message, at}`: an error the page didn't expect, and where it was
/// thrown.
#[derive(Deserialize)]
struct PageError {
    message: String,
    #[serde(default)]
    at: String,
}

// ----------------------------------------------------------------------------
/// `{id}`: the entity or job the command is about.
#[derive(Deserialize)]
struct Target {
    id: Id,
}

// ----------------------------------------------------------------------------
/// `{group?}`: `undo`'s, the group of the step to take back alone.
#[derive(Deserialize)]
struct Group {
    #[serde(default)]
    group: Option<String>,
}

// ----------------------------------------------------------------------------
/// `{id, markdown, overwrite?}`: `overwrite` writes over a file changed
/// outside the app (the conflict dialog's Use ours).
#[derive(Deserialize)]
struct Save {
    id: Id,
    markdown: String,
    #[serde(default)]
    overwrite: bool,
}

// ----------------------------------------------------------------------------
/// `{ids}`
#[derive(Deserialize)]
struct Ids {
    ids: Vec<Id>,
}

// ----------------------------------------------------------------------------
/// `{ids, backup?}`
#[derive(Deserialize)]
struct ImportNotes {
    ids: Vec<Id>,
    #[serde(default)]
    backup: bool,
}

// ----------------------------------------------------------------------------
/// `{title, members}`
#[derive(Deserialize)]
struct NewThread {
    title: String,
    members: Vec<Id>,
}

// ----------------------------------------------------------------------------
/// `{text, by}`
#[derive(Deserialize)]
struct Query {
    text: String,
    by: search::By,
}

// ----------------------------------------------------------------------------
/// `{id, thread}`
#[derive(Deserialize)]
struct InThread {
    id: Id,
    thread: Id,
}

// ----------------------------------------------------------------------------
/// `{path}`: a file in the trash, relative to `.trash`.
#[derive(Deserialize)]
struct TrashPath {
    path: String,
}

// ----------------------------------------------------------------------------
/// `{id, transaction, link}`: the transaction `transaction` of the statement
/// `id`; `link` is `{add}` or `{remove}`, the id of what it is linked to.
#[derive(Deserialize)]
struct TransactionLink {
    id: Id,
    transaction: Id,
    link: Link,
}

// ----------------------------------------------------------------------------
/// `{id, transaction}`: the transaction `transaction` of the statement `id`.
#[derive(Deserialize)]
pub(crate) struct TransactionRef {
    pub id: Id,
    pub transaction: Id,
}

impl From<TransactionRef> for vault::TransactionRef {
    // ------------------------------------------------------------------------
    fn from(it: TransactionRef) -> Self {
        vault::TransactionRef {
            statement: it.id,
            transaction: it.transaction,
        }
    }
}

// ----------------------------------------------------------------------------
/// `{id, transaction, other: {id, transaction}}`: a transaction and the one it
/// pairs with as a transfer's other half.
#[derive(Deserialize)]
struct PairRef {
    #[serde(flatten)]
    half: TransactionRef,
    other: TransactionRef,
}

// ----------------------------------------------------------------------------
/// `{ids, change}`: one change to every entity named.
#[derive(Deserialize)]
struct EditEntities {
    ids: Vec<Id>,
    change: Change,
}

// ----------------------------------------------------------------------------
/// `{account?, levels}`: no `account` connects a new one.
#[derive(Deserialize)]
struct Connect {
    #[serde(default)]
    account: Option<Id>,
    levels: BTreeMap<String, Level>,
}

// ----------------------------------------------------------------------------
/// `{id, secret}`: the user's own Google client.
#[derive(Deserialize)]
struct OwnClient {
    id: String,
    secret: String,
}

// ----------------------------------------------------------------------------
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

// ----------------------------------------------------------------------------
/// `{conversation}`
#[derive(Deserialize)]
struct OfConversation {
    conversation: Id,
}

// ----------------------------------------------------------------------------
/// `{account}`
#[derive(Deserialize)]
struct OfAccount {
    account: Id,
}

// ----------------------------------------------------------------------------
/// `{account, calendar: {id, name, color, access}, selected}`
#[derive(Deserialize)]
struct CalendarChoice {
    account: Id,
    calendar: CalendarSource,
    selected: bool,
}

// ----------------------------------------------------------------------------
/// `{account, list: {id, name}, selected}`
#[derive(Deserialize)]
struct TaskListChoice {
    account: Id,
    list: TaskListSource,
    selected: bool,
}

// ----------------------------------------------------------------------------
/// `{watch}`
#[derive(Deserialize)]
struct OfWatch {
    watch: Id,
}

// ----------------------------------------------------------------------------
/// `{title}`: the folder picker's heading.
#[derive(Deserialize)]
struct PickEmails {
    title: String,
}

// ----------------------------------------------------------------------------
/// `{title, full?}`: the folder picker's heading; `full`: the folder's
/// whole path, not as a watch stores it.
#[derive(Deserialize)]
struct PickFolder {
    title: String,
    #[serde(default)]
    full: bool,
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;
    use crate::testing::Harness;

    // ------------------------------------------------------------------------
    #[test]
    fn each_command_is_declared_once_and_documented() {
        let api = include_str!("../../docs/api.md");
        let mut names = BTreeSet::new();
        for Command { name, .. } in COMMANDS {
            assert!(names.insert(name), "{name} is declared twice");
            assert!(api.contains(&format!("| `{name}`")), "{name} in api.md");
        }
    }

    // ------------------------------------------------------------------------
    /// The command `name` sent without `args`: the key of the refusal's text.
    fn refusal(h: &mut Harness, name: &str) -> Value {
        h.take();
        let request = json!({ "id": 7, "cmd": name, "args": null });
        h.app.on_web_message(request.to_string());
        let sent = h.call("vault_shown", json!({}));
        let reply = sent.iter().find(|m| m["re"] == 7).unwrap();
        assert_eq!(reply["err"]["code"], "not_initialized", "{name}: {reply}");
        reply["err"]["text"]["key"].clone()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_a_command_needs_is_checked_before_its_args() {
        let mut h = Harness::new("needs");
        for Command { name, .. } in COMMANDS.iter().filter(|c| c.needs != Needs::Nothing) {
            assert_eq!(refusal(&mut h, name), "vault.none_open", "{name}");
        }
        for Command { name, .. } in COMMANDS.iter().filter(|c| c.needs == Needs::Indexed) {
            // Opened again each time: the reading's end comes through the
            // queue, which runs after the request.
            let root = h.vault();
            crate::vaults::switch_to(&mut h.app, root);
            assert_eq!(refusal(&mut h, name), "vault.being_read", "{name}");
            h.wait_indexed();
        }
    }
}
