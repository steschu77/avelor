//! The main window on Linux: GTK4 and WebKitGTK.

mod webview;
mod window;

use std::rc::Rc;
use std::sync::Arc;

use av_utils::error::Result;
use gtk::gio;
use gtk::prelude::*;
use webkit6::prelude::WebViewExt;

pub use self::webview::BRIDGE_JS;
pub use self::window::UiSignal;
use crate::app::UiQueue;
use crate::config::ConfigStore;
use crate::page;
use crate::shell::Shell;
use crate::sys::{Folders, Owner};

// ----------------------------------------------------------------------------
/// The app's id with the session manager and D-Bus.
const APP_ID: &str = "io.github.steschu77.Avelor";

// ----------------------------------------------------------------------------
/// Show the main window in the state `config` saved, with the page in its
/// web view, and run the main loop until the window is gone. Each start is
/// a process of its own (`NON_UNIQUE`), as on Windows.
pub fn run(folders: &Folders, config: ConfigStore) -> Result<bool> {
    let (data_dir, cache_dir) = (folders.web_data.clone(), folders.web_cache.clone());
    let app = gtk::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .register_session(true)
        .build();
    let shell = Rc::new(Shell::new(config, folders.clone()));
    let ended = Rc::clone(&shell);
    app.connect_activate(move |app| {
        let webview = webview::create(&data_dir, cache_dir.as_deref(), &shell);
        let window = window::create(app, &webview, &shell);
        end_session_on_request(app, &window, &shell);
        let ui = Arc::new(UiQueue::new(UiSignal::new(&shell, &window)));
        let owner = Owner::new(window.clone());
        let (theme, start) = (shell.theme(), shell.without_vault());
        let prefs = shell.start(ui, owner, webview::outbox(&webview));
        webview.load_html(&page::html(&prefs, theme, start, BRIDGE_JS), None);
    });
    // GTK isn't handed the command line: it has no options of its own.
    app.run_with_args::<&str>(&[]);
    Ok(ended.on_ended())
}

// ----------------------------------------------------------------------------
/// The session ends: the session manager's `query-end` (the app registers
/// with it), or SIGTERM, SIGHUP or SIGINT. The window's state is kept, and
/// `App` keeps what only it has (`close::on_session_end`), without asking
/// anything (`architecture.md#principles`, principle 8); a signal also ends
/// the app. Nor is the page asked at SIGINT: Ctrl+C in a terminal ends
/// WebKit's web process as well.
fn end_session_on_request(
    app: &gtk::Application,
    window: &gtk::ApplicationWindow,
    shell: &Rc<Shell>,
) {
    let (w, s) = (window.clone(), Rc::clone(shell));
    app.connect_query_end(move |_| {
        log::info!("The session manager is ending the session");
        window::save_window_state(&w, &s);
        s.on_session_end();
    });

    for (signal, name) in [
        (libc::SIGTERM, "SIGTERM"),
        (libc::SIGHUP, "SIGHUP"),
        (libc::SIGINT, "SIGINT"),
    ] {
        let (a, w, s) = (app.clone(), window.clone(), Rc::clone(shell));
        glib_unix::unix_signal_add_local_once(signal, move || {
            log::info!("{name}: the session ends");
            window::save_window_state(&w, &s);
            s.on_session_end();
            a.quit();
        });
    }
}
