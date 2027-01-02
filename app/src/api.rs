//! The app's own commands (`api.md#vault-cmds`): `ready`, the page's
//! preferences and errors, and the window's zoom and fullscreen.

use std::path::Path;

use av_store::catalog::Rows;
use serde_json::json;

use crate::app::{App, Prefs};
use crate::google::oauth;
use crate::protocol::Req;
use crate::sys::WindowStep;
use crate::texts::Text;
use crate::vaults::{open_vault, vaults_in};
use crate::{ai, commands, settings, vault_settings};

// ----------------------------------------------------------------------------
/// `ready` (`api.md#vault-cmds`). The config set aside at start is
/// `config::load_config`'s, which logs why. At the start, a vault whose
/// opening the page didn't show, as the app was closed or the page hung, is
/// left to the user (`closed`); a reload opens the vault again. So is one of
/// a newer format, which isn't opened at all.
pub fn ready(app: &mut App, req: Req) {
    if app.config.take_error().is_some() {
        app.notice(Text::new("config.unread"));
    }
    let root = app.config.vault().map(Path::to_path_buf);
    let starting = app.vault.root().is_none();
    let closed = root.as_deref().and_then(|root| {
        let why = if vault_settings::refused(root).is_some() {
            "newer"
        } else if starting && app.config.opening() == Some(root) {
            "unfinished"
        } else {
            return None;
        };
        let name = root.file_name().unwrap_or_default().to_string_lossy();
        Some(json!({ "path": root, "name": name, "why": why }))
    });
    if let Some(root) = root.filter(|_| closed.is_none()) {
        open_vault(app, &root, Rows::Keep);
    }
    req.ok(json!({
        "vault": app.vault.root(),
        "closed": closed,
        "google_client": oauth::meta(app),
        "language": settings::language(app),
        "zoom": app.config.zoom(),
        "me": app.config.me(),
        "vaults_in": vaults_in(),
        "env_keys": app.env_keys.meta(),
        "proposed_models": ai::proposed_models(),
        "needs": commands::needs(),
        "lessons": app.config.take_lessons(),
    }));
}

// ----------------------------------------------------------------------------
/// `window {step}` (`api.md#vault-cmds`).
pub fn window(app: &mut App, req: Req, step: WindowStep) {
    app.ui().window_step(step);
    req.ok(());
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
    use av_google::auth::OAuth;
    use av_llm::Provider;

    use super::*;
    use crate::ai::accounts::EnvKeys;
    use crate::config::load_config;
    use crate::google::oauth::GoogleClient;
    use crate::testing::{Harness, parse};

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
        h.app.sign_in.client = GoogleClient::Own;
        h.app.sign_in.oauth = OAuth::default();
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
    fn ready_starts_the_lessons_once_if_the_command_line_asks_for_them() {
        let mut h = Harness::new("ready-lessons");
        let lessons = |h: &mut Harness| h.call("ready", json!({}))[0]["ok"]["lessons"].clone();
        assert_eq!(lessons(&mut h), json!(false));
        h.app.config.set_lessons(true);
        assert_eq!(lessons(&mut h), json!(true));
        assert_eq!(lessons(&mut h), json!(false));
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
            (reply["ok"]["vault"].clone(), reply["ok"]["closed"].clone())
        };
        let asked = json!({ "path": path, "name": "vault", "why": "unfinished" });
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
    fn a_vault_of_a_newer_format_is_answered_as_closed_at_every_load() {
        let mut h = Harness::new("ready-newer");
        let root = h.vault();
        std::fs::create_dir_all(root.join(".avelor")).unwrap();
        std::fs::write(root.join(".avelor/vault.yaml"), "format: 2\n").unwrap();
        h.app.config.set_vault(root.clone()).unwrap();
        for _ in 0..2 {
            let sent = h.call("ready", json!({}));
            assert_eq!(sent.len(), 1, "no notice beside it: {sent:?}");
            let closed = json!({ "path": root, "name": "vault", "why": "newer" });
            assert_eq!(sent[0]["ok"]["closed"], closed);
            assert_eq!(sent[0]["ok"]["vault"], json!(null));
            assert_eq!(h.app.config.opening(), None, "not marked as being opened");
        }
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
    fn the_page_is_told_the_zoom() {
        let mut h = Harness::new("zoom");
        assert_eq!(h.call("ready", json!({}))[0]["ok"]["zoom"], 100);
        h.app.save_zoom(125);
        let told = json!({ "ev": "zoom", "data": { "percent": 125 } });
        assert_eq!(parse(&h.take()), [told]);
        assert_eq!(h.call("ready", json!({}))[0]["ok"]["zoom"], 125);
        assert_eq!(load_config(h.dir()).unwrap().zoom(), 125);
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
}
