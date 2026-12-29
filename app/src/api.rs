//! The app's own commands (`api.md#vault-cmds`): `ready`, switching,
//! making, revealing and rebuilding the vault, opening a link or a document's
//! original, and the page's preferences; and opening a vault with its
//! accounts, watches and settings (`open_vault`).

use std::fs;
use std::path::{Component, Path, PathBuf};

use crate::accounts;
use crate::app::App;
use crate::app::Prefs;
use crate::calendar;
use crate::chat;
use crate::documents;
use crate::email;
use crate::google;
use crate::google::oauth;
use crate::new_entries;
use crate::protocol::Req;
use crate::settings;
use crate::sys::{self, WindowStep};
use crate::texts::{self, Text};
use crate::vault_settings;
use crate::watches;
use av_utils::error::Error;
use av_utils::id::Id;
use av_utils::url::{is_link, without_query};
use av_vault::schema::layout;
use serde_json::json;

// ----------------------------------------------------------------------------
/// `ready` (`api.md#vault-cmds`). The config set aside at start is
/// `config::load_config`'s, which logs why. At the start, a vault whose
/// opening the page didn't show, as the app was closed or the page hung, is
/// left to the user (`unfinished`); a reload opens the vault again.
pub fn ready(app: &mut App, req: Req) {
    if app.config.take_error().is_some() {
        app.notice(Text::new("config.unread"));
    }
    let root = app.config.vault().map(Path::to_path_buf);
    let starting = app.vault.root().is_none();
    let unfinished = root
        .clone()
        .filter(|root| starting && app.config.opening() == Some(root.as_path()));
    if let Some(root) = root.filter(|_| unfinished.is_none()) {
        open_vault(app, &root, false);
    }
    let unfinished = unfinished.map(|root| {
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        json!({ "path": root, "name": name })
    });
    req.ok(json!({
        "vault": app.vault.root(),
        "unfinished": unfinished,
        "google_client": oauth::meta(app),
        "language": settings::language(app),
        "me": app.config.me(),
        "vaults_in": vaults_in(),
        "env_keys": app.env_keys.meta(),
    }));
}

// ----------------------------------------------------------------------------
/// How many files a folder that isn't a vault yet may hold before opening
/// it is asked about first (`asking`).
const FOLDER_ASK_FILES: usize = 10_000;

// ----------------------------------------------------------------------------
/// `switch_vault {path?, sure?}` (`api.md#vault-cmds`); the folders asked
/// about first are `asking`'s.
pub fn switch_vault(app: &mut App, req: Req, path: Option<PathBuf>, sure: bool) {
    match path {
        Some(path) => switch_answering(app, req, Some(path), sure),
        None => app.on_ui(
            |owner| sys::pick_folder(owner, texts::text("vault.pick")),
            move |app, picked| switch_answering(app, req, picked, sure),
        ),
    }
}

// ----------------------------------------------------------------------------
/// Switch to `path` (none: the dialog was cancelled) and answer `{path}`; a
/// vault of a newer format is `unsupported`, in words
/// (`vault_settings::refused`), and the open vault stays; so it does for a
/// folder to ask about first, unless `sure`.
fn switch_answering(app: &mut App, req: Req, path: Option<PathBuf>, sure: bool) {
    if let Some(path) = &path {
        if let Some(why) = vault_settings::refused(path) {
            let what = "a vault of a newer format".to_string();
            return req.fail(Error::Unsupported { what }, why);
        }
        let ask = || asking(path, &sys::home_dir(), FOLDER_ASK_FILES);
        if let Some(ask) = (!sure).then(ask).flatten() {
            return req.ok(json!({ "path": path, "ask": ask }));
        }
        switch_to(app, path.clone());
    }
    req.ok(json!({ "path": path }));
}

// ----------------------------------------------------------------------------
/// Why opening `path` is asked about first, `{why, files}`: a folder that
/// isn't a vault yet (no `.avelor/`) and is the user's home folder `home`
/// (`home`), a drive's root (`root`), or holds `limit` files or more
/// (`many`); `files`, how many it holds, counted up to `limit` as the
/// indexing walks it, without dot-folders.
fn asking(path: &Path, home: &Path, limit: usize) -> Option<serde_json::Value> {
    if path.join(layout::VAULT_SETTINGS).parent()?.is_dir() {
        return None;
    }
    let files = count_files(path, limit);
    let why = if path == home {
        "home"
    } else if path.parent().is_none() {
        "root"
    } else if files >= limit {
        "many"
    } else {
        return None;
    };
    Some(json!({ "why": why, "files": files }))
}

// ----------------------------------------------------------------------------
/// The files in `root` and its folders but dot-folders, up to `limit`.
fn count_files(root: &Path, limit: usize) -> usize {
    let mut files = 0;
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            match entry.file_type() {
                Ok(t) if t.is_dir() => folders.push(entry.path()),
                Ok(t) if t.is_file() => files += 1,
                _ => {}
            }
            if files >= limit {
                return files;
            }
        }
    }
    files
}

// ----------------------------------------------------------------------------
/// Where a new vault goes unless the user picks another place: `Avelor` in
/// the user's Documents.
fn vaults_in() -> PathBuf {
    sys::documents_dir().join("Avelor")
}

// ----------------------------------------------------------------------------
/// `new_vault {name, parent?}` (`api.md#vault-cmds`): a vault from the start
/// (`vault_settings::create`).
pub fn new_vault(app: &mut App, req: Req, name: &str, parent: Option<PathBuf>) {
    let name = name.trim();
    let mut parts = Path::new(name).components();
    if !matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    ) {
        let error = Error::InvalidArgument {
            arg: "name".to_string(),
        };
        return req.fail(error, Text::new("vault.bad_name").arg("name", name));
    }
    let path = parent.unwrap_or_else(vaults_in).join(name);
    if fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_some()) {
        let text = Text::new("vault.not_empty").arg("folder", path.display().to_string());
        return req.fail(Error::FileExists { path }, text);
    }
    let made = fs::create_dir_all(&path)
        .map_err(Error::from)
        .and_then(|()| vault_settings::create(&path));
    if let Err(e) = made {
        let text = Text::new("vault.not_made").arg("folder", path.display().to_string());
        return req.save_failed(e, text);
    }
    switch_to(app, path.clone());
    req.ok(json!({ "path": path }));
}

// ----------------------------------------------------------------------------
/// Remember `root` as the vault, then open it once the work bound to the
/// open vault has stopped (`switch_vault_when_stopped`).
pub(crate) fn switch_to(app: &mut App, root: PathBuf) {
    app.remember_vault(root.clone());
    switch_vault_when_stopped(app, root, false);
}

// ----------------------------------------------------------------------------
/// Open `root` once the work bound to the open vault has stopped: the
/// assistant's replies being written keep what they have so far (as Stop
/// does), and the vault's jobs are stopped, a sync first recording what it
/// already did. A newer switch replaces this one. `rebuild` empties the
/// vault's catalog first (`vault.md#catalog`).
fn switch_vault_when_stopped(app: &mut App, root: PathBuf, rebuild: bool) {
    chat::stop_all(app);
    app.pending_vault = Some((root, rebuild));
    app.stop_vault_jobs(open_pending_vault);
}

// ----------------------------------------------------------------------------
/// Open the vault of a pending switch; a reply begun while it waited is
/// stopped first.
fn open_pending_vault(app: &mut App) {
    if let Some((root, rebuild)) = app.pending_vault.take() {
        chat::stop_all(app);
        open_vault(app, &root, rebuild);
    }
}

// ----------------------------------------------------------------------------
/// Rebuild index: open the vault again with its catalog emptied, as a
/// switch to it does. With a switch waiting, its vault is the one rebuilt.
/// False when no vault is open or waiting.
fn rebuild_when_stopped(app: &mut App) -> bool {
    let waiting = app.pending_vault.as_ref().map(|(root, _)| root.clone());
    let Some(root) = waiting.or_else(|| app.vault.root().map(Path::to_path_buf)) else {
        return false;
    };
    switch_vault_when_stopped(app, root, true);
    true
}

// ----------------------------------------------------------------------------
/// `rebuild_index` (`api.md#vault-cmds`).
pub fn rebuild_index(app: &mut App, req: Req) {
    if rebuild_when_stopped(app) {
        req.ok(());
    } else {
        req.fail(Error::NotInitialized, Text::new("vault.none_open"));
    }
}

// ----------------------------------------------------------------------------
/// Make `root` the open vault with its accounts and folder watches, then
/// kick off an indexing that streams progress and results back via
/// `on_index_event`, its catalog emptied first for `rebuild`, and tells of
/// the account and watch files that couldn't be read with its own. A save of
/// the old vault still held for the conflict dialog is kept as a conflict
/// copy there first (`documents::keep_held`), and the card of a new entity
/// is left (`new_entries`). The vault is marked as being opened until the
/// page has shown it (`vault_shown`).
pub(crate) fn open_vault(app: &mut App, root: &Path, rebuild: bool) {
    if let Some(why) = vault_settings::refused(root) {
        log::warn!("{}: {why}", root.display());
        return app.notice(why);
    }
    app.mark_opening(Some(root.to_path_buf()));
    documents::keep_held(app);
    new_entries::leave_all(app);
    app.vault.begin_open(root, rebuild);
    documents::vault_opened(app);
    let mut unreadable = Vec::new();
    accounts::open(app, root, &mut unreadable);
    watches::folders::open(app, root, &mut unreadable);
    vault_settings::open(app, root);
    email::vault_opened(app);
    calendar::vault_opened(app);
    google::contacts::vault_opened(app);
    app.run_indexing(root.to_path_buf(), unreadable);
}

// ----------------------------------------------------------------------------
/// `vault_shown` (`api.md#vault-cmds`).
pub fn vault_shown(app: &mut App, req: Req) {
    app.mark_opening(None);
    req.ok(());
}

// ----------------------------------------------------------------------------
/// `reveal_vault` (`api.md#vault-cmds`).
pub fn reveal_vault(app: &mut App, req: Req) {
    let Some(root) = app.vault.root().map(Path::to_path_buf) else {
        let error = Error::InvalidPath {
            path: PathBuf::new(),
        };
        return req.fail(error, Text::new("vault.none_open"));
    };
    reveal(app, req, root, Text::new("vault.show_failed"));
}

// ----------------------------------------------------------------------------
/// Show the folder `path` in the file manager once the handler has returned.
/// Answers `null`, or the shell's error with `failed`.
pub fn reveal(app: &mut App, req: Req, path: PathBuf, failed: Text) {
    app.on_ui(
        {
            let path = path.clone();
            move |_| sys::open_path(&path)
        },
        move |_, opened| match opened {
            Ok(()) => req.ok(()),
            Err(e) => {
                log::warn!("Could not show {} in its folder: {e}", path.display());
                req.fail(e, failed);
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// `window {step}` (`api.md#vault-cmds`).
pub fn window(app: &mut App, req: Req, step: WindowStep) {
    app.ui().window_step(step);
    req.ok(());
}

// ----------------------------------------------------------------------------
/// `open_url {url}` (`api.md#vault-cmds`), opened once the handler has
/// returned: `ShellExecuteW` may run a modal loop.
pub fn open_url(app: &mut App, req: Req, url: String) {
    if !is_link(&url) {
        let arg = format!("not a web, email or phone link: {url}");
        return req.err(Error::InvalidArgument { arg });
    }
    app.on_ui(
        {
            let url = url.clone();
            move |_| sys::open_url(&url)
        },
        move |_, opened| match opened {
            Ok(()) => req.ok(()),
            Err(e) => {
                log::warn!("Could not open {}: {e}", without_query(&url));
                req.fail(e, Text::new("open.url_failed").arg("url", url.as_str()));
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// `page_error {message, at}`: an error the page didn't expect (an exception,
/// a rejection that isn't a failed call), which it shows in its status bar,
/// logged with where it was thrown, `at`. Answers `null`.
pub fn page_error(req: Req, message: &str, at: &str) {
    log::error!("Page: {message} ({at})");
    req.ok(());
}

// ----------------------------------------------------------------------------
/// The web view refused to leave the page for `url` (`Shell::on_refused`): a
/// link the page let through, clicked with the middle button or dropped onto
/// the window. A web, email or phone link opens in its default app as
/// `open_url` opens it; anything else (a dropped file, a `javascript:` link)
/// is only logged.
pub fn open_refused(app: &mut App, url: String) {
    if !is_link(&url) {
        let scheme = url.split_once(':').map_or("", |(scheme, _)| scheme);
        return log::warn!("Leaving the page refused: a {scheme}: address");
    }
    app.on_ui(
        {
            let url = url.clone();
            move |_| sys::open_url(&url)
        },
        move |_, opened| {
            if let Err(e) = opened {
                log::warn!("Could not open {}: {e}", without_query(&url));
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// `show_file {id}` (`api.md#vault-cmds`), shown once the handler has
/// returned, as `open_url`.
pub fn show_file(app: &mut App, req: Req, id: Id) {
    let index = app.vault.index();
    let Some(path) = index
        .entry(&id)
        .map(|entry| entry.path().to_path_buf())
        .filter(|p| p.is_file())
    else {
        return req.err(Error::NotFound);
    };
    app.on_ui(
        {
            let path = path.clone();
            move |_| sys::show_in_folder(&path)
        },
        move |_, shown| match shown {
            Ok(()) => req.ok(()),
            Err(e) => {
                log::warn!("Could not show {} in its folder: {e}", path.display());
                req.fail(e, Text::new("card.show_file_failed"));
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// `open_file {id}` (`api.md#vault-cmds`), opened once the handler has
/// returned, as `open_url`; only what [`may_open`] allows.
pub fn open_file(app: &mut App, req: Req, id: Id) {
    let index = app.vault.index();
    let Some(path) = index.original_path(&id).filter(|p| p.is_file()) else {
        return req.err(Error::NotFound);
    };
    let original = index.get(&id).and_then(|doc| doc.original());
    let name = match original.and_then(|o| o.name.clone()) {
        Some(name) => name,
        None => path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
    };
    if !may_open(&path) {
        let arg = format!("a type the app doesn't open: {name}");
        let text = Text::new("open.other_type").arg("name", name.as_str());
        return req.fail(Error::InvalidArgument { arg }, text);
    }
    app.on_ui(
        {
            let path = path.clone();
            move |_| sys::open_path(&path)
        },
        move |_, opened| match opened {
            Ok(()) => req.ok(()),
            Err(e) => {
                log::warn!("Could not open {}: {e}", path.display());
                req.fail(e, Text::new("open.file_failed").arg("name", name.as_str()));
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// Whether the app opens the file at `path` in its default app: only a PDF
/// or an image, the types it takes in itself (the watches', the
/// attachments'). Any other could be a program, a script or a shortcut.
pub fn may_open(path: &Path) -> bool {
    const OPENED: [&str; 5] = ["pdf", "png", "jpg", "jpeg", "webp"];
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    OPENED.contains(&ext.to_ascii_lowercase().as_str())
}

// ----------------------------------------------------------------------------
/// `set_prefs {prefs}` (`api.md#vault-cmds`). The host never reads them; it
/// fills them into the page it loads next (`page::html`).
pub fn set_prefs(app: &mut App, req: Req, prefs: Prefs) {
    match app.config.set_prefs(prefs) {
        Ok(()) => req.ok(()),
        Err(e) => req.save_failed(e, Text::new("save.settings")),
    }
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::accounts::EnvKeys;
    use crate::config::load_config;
    use crate::google::oauth::GoogleClient;
    use crate::testing::parse;
    use crate::testing::{Harness, shown};
    use crate::{calendar, scans};
    use av_google::auth::OAuth;
    use av_llm::Provider;
    use serde_json::Value;
    use std::fs;

    // ------------------------------------------------------------------------
    /// The events `ev` among what the page got.
    fn events<'a>(sent: &'a [Value], ev: &str) -> Vec<&'a Value> {
        sent.iter().filter(|m| m["ev"] == ev).collect()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_vault_of_a_newer_format_isnt_opened() {
        let mut h = Harness::new("newer-format");
        let root = h.vault();
        fs::create_dir_all(root.join(".avelor")).unwrap();
        fs::write(root.join(".avelor/vault.yaml"), "format: 2\n").unwrap();

        let sent = h.call("switch_vault", json!({ "path": root }));
        assert_eq!(sent.len(), 1, "only the answer: {sent:?}");
        assert_eq!(sent[0]["err"]["code"], "unsupported");
        let message = shown(&sent[0]["err"]["text"]);
        assert!(
            message.contains("vault format 2; this one reads 1"),
            "{message}"
        );
        assert_ne!(h.app.config.vault(), Some(&*root), "not remembered");

        open_vault(&mut h.app, &root, false);
        let sent = parse(&h.take());
        assert_eq!(events(&sent, "notice").len(), 1, "{sent:?}");
        assert!(events(&sent, "vault").is_empty() && h.app.vault.root().is_none());
        assert!(!root.join(".avelor/accounts").exists(), "nothing written");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn ready_answers_at_once() {
        let mut h = Harness::new("ready");
        let client = |h: &mut Harness| {
            let sent = h.call("ready", json!({}));
            assert_eq!(sent.len(), 1, "{sent:?}");
            sent[0]["ok"]["google_client"].clone()
        };
        assert_eq!(client(&mut h), json!("built-in"));

        // A build that takes the user's own client, before one is given.
        h.app.google_client = GoogleClient::Own;
        h.app.oauth = OAuth::default();
        assert_eq!(client(&mut h), json!(null));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn ready_names_the_keys_in_the_environment() {
        let mut h = Harness::new("ready-env");
        h.app.env_keys = EnvKeys::holding(Provider::OpenAi, "sk-from-the-env-0123");
        let sent = h.call("ready", json!({}));
        let keys = &sent[0]["ok"]["env_keys"];
        let openai = json!({ "variable": "OPENAI_API_KEY", "key": "sk-…0123" });
        assert_eq!(keys["openai"], openai);
        assert_eq!(keys["anthropic"]["key"], json!(null));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_config_that_could_not_be_read_is_told_once_the_page_listens() {
        let mut h = Harness::new("unread");
        std::fs::write(h.dir().join("config.yaml"), "window: [unclosed\n").unwrap();
        h.app.config = load_config(h.dir()).unwrap();

        let sent = h.call("ready", json!({}));
        let notice = json!({ "level": "error", "text": { "key": "config.unread" } });
        assert_eq!(sent.len(), 2, "{sent:?}");
        assert_eq!(sent[0], json!({ "ev": "notice", "data": notice }));
        assert_eq!(sent[1]["ok"]["google_client"], json!("built-in"));
        assert_eq!(h.call("ready", json!({})), [sent[1].clone()], "told once");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_vault_whose_opening_wasnt_shown_waits_for_the_user_at_the_start() {
        let mut h = Harness::new("unfinished");
        let root = h.vault();
        let path = root.to_str().unwrap().to_string();
        h.app.config.set_vault(root.clone()).unwrap();
        h.app.config.set_opening(Some(root.clone())).unwrap();
        let ready = |h: &mut Harness| {
            let sent = h.call("ready", json!({}));
            let reply = sent.iter().find(|m| m["re"].is_number()).unwrap();
            (
                reply["ok"]["vault"].clone(),
                reply["ok"]["unfinished"].clone(),
            )
        };
        let asked = json!({ "path": path, "name": "vault" });
        assert_eq!(ready(&mut h), (json!(null), asked));
        assert!(h.app.vault.root().is_none(), "not opened");

        h.call("switch_vault", json!({ "path": root }));
        h.wait_indexed();
        h.take();
        assert_eq!(h.app.config.opening(), Some(&*root), "not shown yet");
        assert_eq!(h.call("vault_shown", json!({}))[0]["ok"], json!(null));
        assert_eq!(load_config(h.dir()).unwrap().opening(), None, "written");

        // A reload opens it again, marked again.
        assert_eq!(ready(&mut h), (json!(path), json!(null)));
        assert_eq!(h.app.config.opening(), Some(&*root));
        h.wait_indexed();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_refused_navigation_opens_only_a_link() {
        let mut h = Harness::new("refused-navigation");
        open_refused(&mut h.app, "file:///C:/Users/a/bill.pdf".to_string());
        open_refused(&mut h.app, "javascript:alert(1)".to_string());
        assert!(h.ui.pop().is_none(), "nothing opened");
        open_refused(&mut h.app, "https://example.com/a".to_string());
        assert!(matches!(h.ui.pop(), Some(crate::app::UiTask::Modal(_))));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_switch_opens_the_vault_and_tells_how_its_scan_went() {
        let mut h = Harness::new("switch");
        let root = h.vault();
        let note = format!(
            "---\nid: {}\ntitle: A\ndocument: {{}}\n---\nA\n",
            Id::generate()
        );
        fs::create_dir_all(root.join("Notes")).unwrap();
        fs::write(root.join("Notes/a.md"), note).unwrap();
        fs::write(root.join("Notes/b.md"), b"---\ntitle: \xff\n---\n").unwrap();

        let mut sent = h.call("switch_vault", json!({ "path": root }));
        h.wait_indexed();
        sent.extend(parse(&h.take()));
        let path = root.to_str().unwrap();
        let reply = sent.iter().find(|m| m["re"] == 1).unwrap();
        assert_eq!(reply["ok"], json!({ "path": path }));
        assert_eq!(h.app.config.vault(), Some(&*root));

        let vault = events(&sent, "vault");
        let opened = |state| json!({ "state": state, "name": "vault", "path": path, "total": 2 });
        assert_eq!(vault.len(), 2, "{sent:?}");
        assert_eq!(vault[0]["data"], opened("indexing"));
        assert_eq!(vault[1]["data"], opened("open"));
        let [failed] = &events(&sent, "vault_error")[..] else {
            panic!("one file couldn't be read: {sent:?}");
        };
        assert!(failed["data"]["path"].as_str().unwrap().ends_with("b.md"));
        assert!(!failed["data"]["error"].as_str().unwrap().is_empty());
        let at = |m: &Value| sent.iter().position(|s| s == m).unwrap();
        assert!(at(vault[0]) < at(failed) && at(failed) < at(vault[1]));
        assert_eq!(events(&sent, "entity").len(), 1);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_couldnt_be_read_is_told_once_the_indexing_started() {
        let mut h = Harness::new("switch-unreadable");
        let root = h.vault();
        let note = |date| {
            format!(
                "---\nid: {}\ntitle: A\ndate: {date}\n---\nA\n",
                Id::generate()
            )
        };
        fs::create_dir_all(root.join("Notes")).unwrap();
        fs::write(root.join("Notes/a.md"), note("2026-12-18")).unwrap();
        fs::write(root.join("Notes/b.md"), note("someday")).unwrap();
        for folder in ["accounts", "watches"] {
            fs::create_dir_all(root.join(".avelor").join(folder)).unwrap();
        }
        fs::write(
            root.join(".avelor/accounts/broken.yaml"),
            "google: [unclosed\n",
        )
        .unwrap();
        fs::write(
            root.join(".avelor/watches/broken.yaml"),
            "folder-watch: [unclosed\n",
        )
        .unwrap();

        let mut sent = h.call("switch_vault", json!({ "path": root }));
        h.wait_indexed();
        sent.extend(parse(&h.take()));

        let failed = events(&sent, "vault_error");
        let paths: Vec<_> = failed
            .iter()
            .map(|m| PathBuf::from(m["data"]["path"].as_str().unwrap()))
            .collect();
        let at = |part: &str| root.join(part);
        let want = [
            at(".avelor/accounts/broken.yaml"),
            at(".avelor/watches/broken.yaml"),
            at("Notes/b.md"),
        ];
        assert_eq!(paths, want, "{sent:?}");
        let vault = events(&sent, "vault");
        let pos = |m: &Value| sent.iter().position(|s| s == m).unwrap();
        assert!(pos(vault[0]) < pos(failed[0]) && pos(failed[2]) < pos(vault[1]));
        assert_eq!(
            events(&sent, "entity").len(),
            2,
            "b.md is indexed as its body"
        );
        let jobs = events(&sent, "job");
        let summary = &jobs.last().unwrap()["data"]["summary"][0];
        assert_eq!(shown(summary), "3 files couldn't be read");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_new_vault_is_made_a_vault_and_opened() {
        let mut h = Harness::new("new-vault");
        let parent = h.dir().join("Vaults");
        let root = parent.join("papers");
        let mut sent = h.call("new_vault", json!({ "name": " papers ", "parent": parent }));
        h.wait_indexed();
        sent.extend(parse(&h.take()));
        let reply = sent.iter().find(|m| m["re"] == 1).unwrap();
        assert_eq!(reply["ok"], json!({ "path": root }));
        let settings = fs::read_to_string(root.join(".avelor/vault.yaml")).unwrap();
        assert_eq!(
            settings,
            "format: 1
"
        );
        assert_eq!(h.app.config.vault(), Some(&*root));
        assert_eq!(
            events(&sent, "vault").len(),
            2,
            "indexing, then open: {sent:?}"
        );

        // Its folder isn't empty now, and a name must be one folder's.
        let code = |h: &mut Harness, name: &str| {
            let sent = h.call("new_vault", json!({ "name": name, "parent": parent }));
            sent[0]["err"]["code"].clone()
        };
        assert_eq!(code(&mut h, "papers"), "file_exists");
        for name in ["", " ", "..", "a/b"] {
            assert_eq!(code(&mut h, name), "invalid_argument", "{name:?}");
        }
        let empty = parent.join("empty");
        fs::create_dir_all(&empty).unwrap();
        let sent = h.call("new_vault", json!({ "name": "empty", "parent": parent }));
        let reply = sent.iter().find(|m| m.get("re").is_some()).unwrap();
        assert_eq!(
            reply["ok"],
            json!({ "path": empty }),
            "an empty folder is taken"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_folder_that_isnt_a_vault_yet_is_asked_about_first() {
        let h = Harness::new("ask-first");
        let folder = h.dir().join("Notes");
        for file in ["a.md", "b.md", "Sub/c.md", ".git/d", ".git/e"] {
            fs::create_dir_all(folder.join(file).parent().unwrap()).unwrap();
            fs::write(folder.join(file), "x").unwrap();
        }
        let elsewhere = h.dir().join("home");
        let ask = |path: &Path, home: &Path, limit| asking(path, home, limit);
        let many = json!({ "why": "many", "files": 3 });
        assert_eq!(
            ask(&folder, &elsewhere, 3),
            Some(many),
            "dot-folders aren't counted"
        );
        assert_eq!(ask(&folder, &elsewhere, 4), None);
        let home = json!({ "why": "home", "files": 3 });
        assert_eq!(ask(&folder, &folder, 100), Some(home));
        let root = Path::new(if cfg!(windows) { "C:\\" } else { "/" });
        assert_eq!(ask(root, &elsewhere, 1).unwrap()["why"], "root");

        fs::create_dir_all(folder.join(".avelor")).unwrap();
        assert_eq!(ask(&folder, &folder, 1), None, "a vault already");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_page_zooms_and_goes_fullscreen() {
        let mut h = Harness::new("window-step");
        for step in ["zoom_in", "zoom_out", "zoom_reset", "fullscreen"] {
            let sent = h.call("window", json!({ "step": step }));
            assert_eq!(sent, [json!({ "re": 1, "ok": null })], "{step}");
        }
        let steps = [
            WindowStep::ZoomIn,
            WindowStep::ZoomOut,
            WindowStep::ZoomReset,
            WindowStep::Fullscreen,
        ];
        assert_eq!(h.ui.window_steps(), steps);

        let sent = h.call("window", json!({ "step": "close" }));
        assert_eq!(sent[0]["err"]["code"], "bad_request");
        assert!(h.ui.window_steps().is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn revealing_the_vault_needs_one() {
        let mut h = Harness::new("reveal");
        let sent = h.call("reveal_vault", json!({}));
        let err = json!({ "code": "invalid_path", "text": { "key": "vault.none_open" } });
        assert_eq!(sent, [json!({ "re": 1, "err": err })]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn only_an_original_that_is_a_pdf_or_an_image_is_opened() {
        let (setup, note, gone) = (Id::generate(), Id::generate(), Id::generate());
        let document =
            |id: Id, original: &str| format!("---\nid: {id}\ndocument:{original}\n---\n");
        let files = [
            (
                "A/setup.md",
                document(
                    setup,
                    "\n  original:\n    file: setup.EXE\n    name: Rechnung.exe",
                ),
            ),
            ("A/setup.EXE", "MZ".to_string()),
            ("A/note.md", document(note, " {}")),
            (
                "A/gone.md",
                document(gone, "\n  original:\n    file: gone.pdf"),
            ),
        ];
        let mut h = Harness::with_vault("open-file", &files);
        let sent = h.call("open_file", json!({ "id": setup }));
        let message = "Rechnung.exe isn't opened from the app: only PDFs and images are.";
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
        assert_eq!(shown(&sent[0]["err"]["text"]), message);
        for id in [note, gone, Id::generate()] {
            let sent = h.call("open_file", json!({ "id": id }));
            assert_eq!(sent[0]["err"]["code"], "not_found", "{id}");
        }
        for opened in ["bill.pdf", "a/Scan.JPG", "photo.jpeg", "p.png", "p.webp"] {
            assert!(may_open(Path::new(opened)), "{opened}");
        }
        for refused in ["setup.exe", "link.url", "a.docx", "t.csv", "README"] {
            assert!(!may_open(Path::new(refused)), "{refused}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn rebuilding_the_index_needs_a_vault() {
        let mut h = Harness::new("rebuild");
        let sent = h.call("rebuild_index", json!({}));
        let err = json!({ "code": "not_initialized", "text": { "key": "vault.none_open" } });
        assert_eq!(sent, [json!({ "re": 1, "err": err })]);
        assert!(!h.app.indexing());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_pages_preferences_are_stored_as_given() {
        let mut h = Harness::new("prefs");
        let prefs = json!({ "panel_width": "420", "sidebar_width": "240" });
        let sent = h.call("set_prefs", json!({ "prefs": prefs }));
        assert_eq!(sent, [json!({ "re": 1, "ok": null })]);
        let stored = load_config(h.dir()).unwrap();
        assert_eq!(json!(stored.prefs()), prefs);

        let sent = h.call("set_prefs", json!({ "prefs": { "panel_width": 420 } }));
        assert_eq!(sent[0]["err"]["code"], "bad_request", "strings only");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_window_active_again_is_an_event() {
        let mut h = Harness::new("activated");
        h.app.on_activated();
        h.run_queue();
        let sent = parse(&h.take());
        assert_eq!(sent, [json!({ "ev": "activated", "data": null })]);
    }

    // ------------------------------------------------------------------------
    #[cfg(target_os = "linux")]
    #[test]
    fn the_mouses_back_button_is_an_event() {
        let mut h = Harness::new("history");
        h.app.on_history(-1);
        h.run_queue();
        let sent = parse(&h.take());
        assert_eq!(sent, [json!({ "ev": "history", "data": { "step": -1 } })]);
    }

    // ------------------------------------------------------------------------
    /// A vault with a note, beside the harness's own.
    fn other_vault(h: &Harness) -> PathBuf {
        let other = h.vault().parent().unwrap().join("other");
        fs::create_dir_all(&other).unwrap();
        fs::write(other.join("n1.md"), note(1)).unwrap();
        other
    }

    // ------------------------------------------------------------------------
    fn note(i: usize) -> String {
        let id = Id::generate();
        format!("---\nid: {id}\ntitle: Note {i}\ndocument: {{}}\n---\nBody\n")
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_vault_switch_waits_for_the_jobs_bound_to_the_vault() {
        let mut h = Harness::with_vault("switch-wait", &[("n0.md", note(0))]);
        let other = other_vault(&h);

        let sync = h
            .app
            .start_job(&calendar::SYNC, Text::new("email.fetching"), 1);
        h.take();
        switch_to(&mut h.app, other.clone());
        h.run_queue();
        let sent = parse(&h.take());
        assert_eq!(
            events(&sent, "job")[0]["data"]["state"],
            "stopping",
            "the sync was stopped"
        );
        assert!(events(&sent, "vault").is_empty(), "{sent:?}");
        assert_eq!(h.app.vault.root(), Some(h.vault().as_path()));

        h.app.end_job(sync, vec![Text::new("job.stopped")]);
        h.wait_indexed();
        let sent = parse(&h.take());
        assert!(!events(&sent, "vault").is_empty(), "{sent:?}");
        assert_eq!(h.app.vault.root(), Some(other.as_path()));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_rebuild_while_a_switch_waits_rebuilds_the_vault_switched_to() {
        let mut h = Harness::with_vault("switch-rebuild", &[("n0.md", note(0))]);
        let other = other_vault(&h);

        let sync = h
            .app
            .start_job(&calendar::SYNC, Text::new("email.fetching"), 1);
        switch_to(&mut h.app, other.clone());
        assert!(rebuild_when_stopped(&mut h.app));
        h.run_queue();
        assert_eq!(h.app.vault.root(), Some(h.vault().as_path()), "still waits");

        h.app.end_job(sync, vec![Text::new("job.stopped")]);
        h.wait_indexed();
        assert_eq!(h.app.vault.root(), Some(other.as_path()));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_vault_switch_stops_the_reading_of_scans_too() {
        let mut h = Harness::with_vault("switch-read", &[("n0.md", note(0))]);
        let other = other_vault(&h);

        // Its watch and its AI account belong to the vault.
        let read = h
            .app
            .start_job(&scans::READ, Text::new("email.fetching"), 2);
        h.take();
        switch_to(&mut h.app, other.clone());
        h.run_queue();
        let sent = parse(&h.take());
        assert_eq!(events(&sent, "job")[0]["data"]["state"], "stopping");
        assert_eq!(h.app.vault.root(), Some(h.vault().as_path()));

        h.app.end_job(read, vec![Text::new("job.stopped")]);
        h.wait_indexed();
        assert_eq!(h.app.vault.root(), Some(other.as_path()));
    }
}
