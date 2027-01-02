//! The vault's lifecycle (`api.md#vault-cmds`): switching to another, making a
//! new one, looking through a folder that isn't one yet, opening it with its accounts, watches and settings (`open_vault`)
//! once the work bound to the one before has stopped, and rebuilding its
//! index.

use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::{Duration, Instant};

use av_store::catalog::Rows;
use av_utils::error::Error;
use av_vault::schema::layout;
use av_vault::vault::{IndexControl, Surveyed, survey};
use serde_json::json;

use crate::app::{App, Task};
use crate::open::reveal;
use crate::protocol::Req;
use crate::texts::{self, Text};
use crate::{
    accounts, calendar, chat, documents, email, google, new_entries, outside, sys, tasks,
    vault_settings, watches,
};

// ----------------------------------------------------------------------------
/// A vault switch under way (`App::vaults`).
#[derive(Default)]
pub struct VaultsState {
    /// The vault to open once the jobs of the open one have ended
    /// (`switch_to`).
    pending: Option<Pending>,
    /// The folder being looked through (`survey_folder`).
    survey: Option<Task>,
}

// ----------------------------------------------------------------------------
struct Pending {
    root: PathBuf,
    /// Whether its catalog starts over.
    rows: Rows,
    /// What is done before it is opened.
    first: Option<First>,
}

/// A step done before a vault is opened; a failure is shown in the status
/// bar, and the vault opened all the same.
pub(crate) type First = Box<dyn FnOnce(&mut App) -> Result<(), Text>>;

// ----------------------------------------------------------------------------
/// `switch_vault {path?, sure?}` (`api.md#vault-cmds`).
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
/// folder that isn't a vault yet, `{path, new}`, unless `sure`: then it is
/// made one, or opened all the same if it can't be written.
fn switch_answering(app: &mut App, req: Req, path: Option<PathBuf>, sure: bool) {
    if let Some(path) = &path {
        if let Some(why) = vault_settings::refused(path) {
            let what = "a vault of a newer format".to_string();
            return req.fail(Error::Unsupported { what }, why);
        }
        if let Some(new) = new_to_avelor(path, &sys::home_dir()) {
            if !sure {
                return req.ok(json!({ "path": path, "new": new }));
            }
            if path.is_dir()
                && let Err(e) = vault_settings::create(path)
            {
                log::warn!("{} stays without settings: {e}", path.display());
            }
        }
        switch_to(app, path.clone());
    }
    req.ok(json!({ "path": path }));
}

// ----------------------------------------------------------------------------
/// What a folder that isn't a vault yet (no `.avelor/`) is: the user's home
/// folder `home` (`home`), a drive's root (`root`) or any other (`folder`).
fn new_to_avelor(path: &Path, home: &Path) -> Option<&'static str> {
    if path.join(layout::VAULT_SETTINGS).parent()?.is_dir() {
        return None;
    }
    Some(if path == home {
        "home"
    } else if path.parent().is_none() {
        "root"
    } else {
        "folder"
    })
}

// ----------------------------------------------------------------------------
/// How often a survey tells how far it is.
const SURVEY_PAUSE: Duration = Duration::from_millis(100);

// ----------------------------------------------------------------------------
/// `survey_folder {path?}` (`api.md#vault-cmds`): look through the folder
/// `path` on a worker, its progress the event `survey`; the survey under way
/// ends, `cancelled`, and without `path` none begins.
pub fn survey_folder(app: &mut App, req: Req, path: Option<PathBuf>) {
    if let Some(survey) = app.vaults.survey.take() {
        survey.abort();
    }
    let Some(path) = path else {
        return req.ok(());
    };
    let folder = path.clone();
    let task = app.run_with_progress(
        move |progress, cancel| {
            let mut told = Instant::now();
            survey(&path, |at| {
                if told.elapsed() >= SURVEY_PAUSE {
                    told = Instant::now();
                    progress.send_latest(at);
                }
                if cancel.is_cancelled() {
                    IndexControl::Stop
                } else {
                    IndexControl::Continue
                }
            })
        },
        move |app, at: Surveyed| {
            let (found, read) = (at.found, at.read);
            let data = json!({ "path": folder, "found": found, "read": read });
            app.post_event("survey", data);
        },
        move |app, found| {
            app.vaults.survey = None;
            req.answer(found);
        },
    );
    app.vaults.survey = Some(task);
}

// ----------------------------------------------------------------------------
/// Where a new vault goes unless the user picks another place: `Avelor` in
/// the user's Documents.
pub fn vaults_in() -> PathBuf {
    sys::documents_dir().join("Avelor")
}

// ----------------------------------------------------------------------------
/// Where a new vault called `name` goes, or why it can't be made there.
fn new_vault_path(name: &str, parent: Option<PathBuf>) -> Result<PathBuf, (Error, Text)> {
    let name = name.trim();
    let mut parts = Path::new(name).components();
    if !matches!(
        (parts.next(), parts.next()),
        (Some(Component::Normal(_)), None)
    ) {
        let error = Error::InvalidArgument {
            arg: "name".to_string(),
        };
        return Err((error, Text::new("vault.bad_name").arg("name", name)));
    }
    let path = parent.unwrap_or_else(vaults_in).join(name);
    if fs::read_dir(&path).is_ok_and(|mut entries| entries.next().is_some()) {
        let text = Text::new("vault.not_empty").arg("folder", path.display().to_string());
        return Err((Error::FileExists { path }, text));
    }
    Ok(path)
}

// ----------------------------------------------------------------------------
/// `check_new_vault {name, parent?}` (`api.md#vault-cmds`): `new_vault`'s
/// refusal ahead of it, as the name is typed; nothing is made.
pub fn check_new_vault(req: Req, name: &str, parent: Option<PathBuf>) {
    match new_vault_path(name, parent) {
        Ok(path) => req.ok(json!({ "path": path })),
        Err((error, text)) => req.fail(error, text),
    }
}

// ----------------------------------------------------------------------------
/// `new_vault {name, parent?}` (`api.md#vault-cmds`): a vault from the start
/// (`vault_settings::create`).
pub fn new_vault(app: &mut App, req: Req, name: &str, parent: Option<PathBuf>) {
    let path = match new_vault_path(name, parent) {
        Ok(path) => path,
        Err((error, text)) => return req.fail(error, text),
    };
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
    switch_vault_when_stopped(app, root, Rows::Keep);
}

// ----------------------------------------------------------------------------
/// Open `root` once the work bound to the open vault has stopped: the
/// assistant's replies being written keep what they have so far (as Stop
/// does), and the vault's jobs are stopped, a sync first recording what it
/// already did. A newer switch replaces this one. `Rows::Empty` empties
/// the vault's catalog first (`vault.md#catalog`).
pub(crate) fn switch_vault_when_stopped(app: &mut App, root: PathBuf, rows: Rows) {
    let first = None;
    switch(app, Pending { root, rows, first });
}

// ----------------------------------------------------------------------------
/// `switch_vault_when_stopped` with its catalog emptied, and `first` done
/// before it is opened.
pub(crate) fn switch_vault_after(app: &mut App, root: PathBuf, first: First) {
    let (rows, first) = (Rows::Empty, Some(first));
    switch(app, Pending { root, rows, first });
}

// ----------------------------------------------------------------------------
fn switch(app: &mut App, pending: Pending) {
    chat::stop_all(app);
    app.vaults.pending = Some(pending);
    app.stop_vault_jobs(open_pending_vault);
}

// ----------------------------------------------------------------------------
/// Open the vault of a pending switch; a reply begun while it waited is
/// stopped first.
fn open_pending_vault(app: &mut App) {
    if let Some(Pending { root, rows, first }) = app.vaults.pending.take() {
        chat::stop_all(app);
        if let Some(Err(text)) = first.map(|first| first(app)) {
            app.notice(text);
        }
        open_vault(app, &root, rows);
    }
}

// ----------------------------------------------------------------------------
/// Rebuild index: open the vault again with its catalog emptied, as a
/// switch to it does. With a switch waiting, its vault is the one rebuilt.
fn rebuild_when_stopped(app: &mut App) {
    let waiting = app.vaults.pending.as_ref().map(|p| p.root.clone());
    if let Some(root) = waiting.or_else(|| app.vault.root().map(Path::to_path_buf)) {
        switch_vault_when_stopped(app, root, Rows::Empty);
    }
}

// ----------------------------------------------------------------------------
/// `rebuild_index` (`api.md#vault-cmds`).
pub fn rebuild_index(app: &mut App, req: Req) {
    rebuild_when_stopped(app);
    req.ok(());
}

// ----------------------------------------------------------------------------
/// Make `root` the open vault with its accounts and folder watches, then
/// kick off an indexing that streams progress and results back via
/// `on_index_event`, its catalog's `rows` kept or emptied first, and tells of
/// the account and watch files that couldn't be read with its own. A save of
/// the old vault still held for the conflict dialog is kept as a conflict
/// copy there first (`documents::keep_held`), and the card of a new entity
/// is left (`new_entries`). The vault is marked as being opened until the
/// page has shown it (`vault_shown`).
pub(crate) fn open_vault(app: &mut App, root: &Path, rows: Rows) {
    if let Some(why) = vault_settings::refused(root) {
        log::warn!("{}: {why}", root.display());
        return app.notice(why);
    }
    app.mark_opening(Some(root.to_path_buf()));
    documents::keep_held(app);
    new_entries::leave_all(app);
    app.vault.begin_open(root, rows);
    documents::vault_opened(app);
    outside::vault_opened(app);
    let mut unreadable = Vec::new();
    accounts::open(app, root, &mut unreadable);
    watches::folders::open(app, root, &mut unreadable);
    vault_settings::open(app, root);
    email::vault_opened(app);
    calendar::vault_opened(app);
    tasks::vault_opened(app);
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
        return;
    };
    reveal(app, req, root, Text::new("vault.show_failed"));
}

#[cfg(test)]
mod tests {
    use av_utils::id::Id;
    use serde_json::Value;

    use super::*;
    use crate::testing::{Harness, parse, reply, shown};
    use crate::{calendar, scans};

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

        open_vault(&mut h.app, &root, Rows::Keep);
        let sent = parse(&h.take());
        assert_eq!(events(&sent, "notice").len(), 1, "{sent:?}");
        assert!(events(&sent, "vault").is_empty() && h.app.vault.root().is_none());
        assert!(!root.join(".avelor/accounts").exists(), "nothing written");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_switch_opens_the_vault_and_tells_how_its_scan_went() {
        let mut h = Harness::new("switch");
        let root = h.vault();
        let note = format!(
            "---\ntitle: A\ndocument: {{}}\navelor:\n  id: {}\n---\nA\n",
            Id::generate()
        );
        fs::create_dir_all(root.join("Notes")).unwrap();
        fs::write(root.join("Notes/a.md"), note).unwrap();
        fs::write(root.join("Notes/b.md"), b"---\ntitle: \xff\n---\n").unwrap();

        let mut sent = h.call("switch_vault", json!({ "path": root, "sure": true }));
        h.wait_indexed();
        sent.extend(parse(&h.take()));
        let path = root.to_str().unwrap();
        let reply = sent.iter().find(|m| m["re"] == 1).unwrap();
        assert_eq!(reply["ok"], json!({ "path": path }));
        assert_eq!(h.app.config.vault(), Some(&*root));

        let vault = events(&sent, "vault");
        let opened = |state| json!({ "state": state, "name": "vault", "path": path, "total": 2, "sample": false, "back": false, "today": null });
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
                "---\ntitle: A\ndate: {date}\navelor:\n  id: {}\n---\nA\n",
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

        // Its folder isn't empty now, and a name must be one folder's; the
        // check ahead of it says the same.
        let code = |h: &mut Harness, name: &str| {
            let args = json!({ "name": name, "parent": parent });
            let checked = h.call("check_new_vault", args.clone())[0]["err"].clone();
            let refused = h.call("new_vault", args)[0]["err"].clone();
            assert_eq!(checked, refused, "{name:?}");
            refused["code"].clone()
        };
        assert_eq!(code(&mut h, "papers"), "file_exists");
        for name in ["", " ", "..", "a/b"] {
            assert_eq!(code(&mut h, name), "invalid_argument", "{name:?}");
        }
        let empty = parent.join("empty");
        let args = json!({ "name": "empty", "parent": parent });
        let sent = h.call("check_new_vault", args.clone());
        assert_eq!(sent[0]["ok"], json!({ "path": empty }));
        assert!(!empty.exists(), "the check makes nothing");
        fs::create_dir_all(&empty).unwrap();
        let sent = h.call("check_new_vault", args);
        assert_eq!(sent[0]["ok"], json!({ "path": empty }));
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
    fn a_folder_that_isnt_a_vault_yet_is_made_one_when_sure() {
        let mut h = Harness::new("new-folder");
        let folder = h.dir().join("Notes");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.md"), "x").unwrap();
        let sent = h.call("switch_vault", json!({ "path": folder }));
        let answer = json!({ "path": folder, "new": "folder" });
        assert_eq!(sent, [json!({ "re": 1, "ok": answer })]);
        assert!(h.app.config.vault().is_none() && !folder.join(".avelor").exists());

        let args = json!({ "path": folder, "sure": true });
        let sent = h.call("switch_vault", args);
        assert_eq!(reply(&sent)["ok"], json!({ "path": folder }));
        h.wait_indexed();
        assert_eq!(h.app.vault.root(), Some(&*folder));
        let settings = fs::read_to_string(folder.join(".avelor/vault.yaml")).unwrap();
        assert_eq!(settings, "format: 1\n");

        // A vault now, which opens at once; one that is gone isn't made.
        let sent = h.call("switch_vault", json!({ "path": folder }));
        assert_eq!(reply(&sent)["ok"], json!({ "path": folder }));
        let gone = h.dir().join("gone");
        h.call("switch_vault", json!({ "path": gone, "sure": true }));
        assert!(!gone.exists());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_home_folder_and_a_drive_are_told_apart() {
        let h = Harness::new("new-home");
        let folder = h.dir().join("Notes");
        fs::create_dir_all(&folder).unwrap();
        let elsewhere = h.dir().join("home");
        assert_eq!(new_to_avelor(&folder, &elsewhere), Some("folder"));
        assert_eq!(new_to_avelor(&folder, &folder), Some("home"));
        let root = Path::new(if cfg!(windows) { "C:\\" } else { "/" });
        assert_eq!(new_to_avelor(root, &elsewhere), Some("root"));
        fs::create_dir_all(folder.join(".avelor")).unwrap();
        assert_eq!(new_to_avelor(&folder, &folder), None, "a vault already");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_folder_is_looked_through_until_another_is() {
        let mut h = Harness::new("survey");
        let folder = h.dir().join("Notes");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join("a.md"), "x").unwrap();
        let args = json!({ "path": folder });
        let sent = h.call_waiting("survey_folder", args.clone());
        assert_eq!(reply(&sent)["ok"]["notes"], json!([{ "path": "a.md" }]));
        assert!(h.app.vaults.survey.is_none());

        // The second ends the first, and one without a folder the second.
        for (id, args) in [(2, args.clone()), (3, args), (4, json!({}))] {
            let request = json!({ "id": id, "cmd": "survey_folder", "args": args });
            h.app.on_web_message(request.to_string());
        }
        let replies = |sent: &[String]| {
            let sent = parse(sent);
            let codes = sent.iter().filter(|m| m["re"].is_number());
            let mut codes: Vec<_> = codes
                .map(|m| (m["re"].as_u64(), m["err"]["code"].clone()))
                .collect();
            codes.sort_by_key(|(id, _)| *id);
            codes
        };
        let sent = h.wait_for(|sent| replies(sent).len() == 3);
        let cancelled = json!("cancelled");
        let want = [
            (Some(2), cancelled.clone()),
            (Some(3), cancelled),
            (Some(4), json!(null)),
        ];
        assert_eq!(replies(&sent), want);

        let sent = h.call_waiting("survey_folder", json!({ "path": h.dir().join("gone") }));
        assert_eq!(reply(&sent)["err"]["code"], "file_read");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn revealing_the_vault_needs_one() {
        let mut h = Harness::new("reveal");
        let sent = h.call("reveal_vault", json!({}));
        let err = json!({ "code": "not_initialized", "text": { "key": "vault.none_open" } });
        assert_eq!(sent, [json!({ "re": 1, "err": err })]);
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
        format!("---\ntitle: Note {i}\ndocument: {{}}\navelor:\n  id: {id}\n---\nBody\n")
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
        rebuild_when_stopped(&mut h.app);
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
