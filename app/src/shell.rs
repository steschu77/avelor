//! What the main window decides, the same on every platform
//! (`architecture.md#platforms`). Each platform's window only turns its
//! native events into calls on it.

use std::cell::{Cell, OnceCell, RefCell};
use std::sync::Arc;
use std::time::Duration;

use av_utils::error::{Error, Result};

use crate::ai::accounts::EnvKeys;
use crate::app::{App, Outbox, Prefs, UiQueue, UiTask};
use crate::close;
use crate::config::{ConfigStore, Theme, WindowState};
use crate::sys::{Folders, Owner, zoom_percent};

// ----------------------------------------------------------------------------
/// The main window's title.
pub const TITLE: &str = "Avelor";

/// The main window's size until one is saved.
const DEFAULT_STATE: WindowState = WindowState {
    width: 1280,
    height: 720,
    maximized: false,
};

/// How long the app's end waits for the catalog's thread: for one write, or
/// the texts of a vault being opened.
const CATALOG_WAIT: Duration = Duration::from_secs(5);

// ----------------------------------------------------------------------------
pub struct Shell {
    /// The app config, held until `App` exists and takes it over.
    config: RefCell<Option<ConfigStore>>,
    /// The app's folders, handed to `App`.
    folders: Folders,
    /// Taken by `run_tasks` for one task at a time
    /// (`architecture.md#one-way-in`).
    app: RefCell<Option<App>>,
    /// The app's task queue.
    ui: OnceCell<Arc<UiQueue>>,
    /// A task waits in the queue because it found `App` taken; the
    /// task holding it wakes the queue when it returns.
    deferred: Cell<bool>,
    /// The owner of the dialogs of `UiTask::Modal` tasks: the main window.
    owner: OnceCell<Owner>,
    /// The dialogs of `UiTask::Modal` tasks that are open; the window can't
    /// be closed meanwhile.
    modal: Cell<u32>,
}

impl Shell {
    // ------------------------------------------------------------------------
    pub fn new(config: ConfigStore, folders: Folders) -> Self {
        Self {
            config: RefCell::new(Some(config)),
            folders,
            app: RefCell::new(None),
            ui: OnceCell::new(),
            deferred: Cell::new(false),
            owner: OnceCell::new(),
            modal: Cell::new(0),
        }
    }

    // ------------------------------------------------------------------------
    /// The theme to start with. `App` tells the window when another is picked
    /// (`UiQueue::window_theme`).
    pub fn theme(&self) -> Theme {
        let config = self.config.borrow();
        config.as_ref().map(ConfigStore::theme).unwrap_or_default()
    }

    // ------------------------------------------------------------------------
    /// The web view's zoom level to start with, 1.0 being 100%.
    pub fn zoom(&self) -> f64 {
        let config = self.config.borrow();
        f64::from(config.as_ref().map_or(100, ConfigStore::zoom)) / 100.0
    }

    // ------------------------------------------------------------------------
    /// Whether there is no vault to open, so that the page starts with the
    /// first screen.
    pub fn without_vault(&self) -> bool {
        let config = self.config.borrow();
        config
            .as_ref()
            .is_some_and(|config| config.vault().is_none())
    }

    // ------------------------------------------------------------------------
    /// The web view is up: `App` starts with the config, posting to the
    /// page through `outbox`, its tasks in `ui`, its dialogs owned by
    /// `owner`. Returns the page's preferences, which the page is loaded
    /// with.
    pub fn start(&self, ui: Arc<UiQueue>, owner: Owner, outbox: Outbox) -> Prefs {
        let Some(config) = self.config.take() else {
            return Prefs::new();
        };
        let prefs = config.prefs().clone();
        let folders = self.folders.clone();
        let mut app = App::new(Arc::clone(&ui), outbox, config, folders, EnvKeys::read());
        crate::outside::watch(&mut app);
        if let Ok(mut slot) = self.app.try_borrow_mut() {
            *slot = Some(app);
        }
        let _ = self.ui.set(ui);
        let _ = self.owner.set(owner);
        prefs
    }

    // ------------------------------------------------------------------------
    /// A message arrived from the page's JS via `window.host.post`.
    pub fn on_web_message(&self, message: String) {
        let _ = self.queue(move |app| app.on_web_message(message));
    }

    // ------------------------------------------------------------------------
    /// The web view refused to leave the page for `url`: a navigation or a
    /// new window (`architecture.md#platforms`). `App` opens a link in its
    /// default app (`open::open_refused`).
    pub fn on_refused(&self, url: String) {
        let _ = self.queue(move |app| crate::open::open_refused(app, url));
    }

    // ------------------------------------------------------------------------
    /// Run `f` with `App` after everything queued before it: right
    /// away, or -- if a handler further up the stack holds it, and
    /// this message came from a modal loop inside it -- once that handler
    /// has returned.
    fn queue(&self, f: impl FnOnce(&mut App) + Send + 'static) -> Result<()> {
        let Some(ui) = self.ui.get() else {
            return Err(Error::NotInitialized);
        };
        ui.push(UiTask::App(Box::new(f)));
        self.run_tasks();
        Ok(())
    }

    // ------------------------------------------------------------------------
    /// The window's Close: `App` asks the page first (`close::on_close`) and
    /// closes the window once it is ready. False before `App` is up: there
    /// is no page to ask, and the window closes at once.
    pub fn on_close(&self) -> bool {
        self.queue(close::on_close).is_ok()
    }

    // ------------------------------------------------------------------------
    /// The window is gone, and the process is about to be: the catalog's
    /// thread ends its work (`CatalogThread::finish`). Whether what Avelor
    /// keeps on this PC is to go too (`kept::remove`); the catalog is closed
    /// then, for its file to go.
    pub fn on_ended(&self) -> bool {
        let Ok(app) = self.app.try_borrow() else {
            return false;
        };
        let Some(app) = app.as_ref() else {
            return false;
        };
        let removes = app.close.removes();
        if removes {
            app.vault.catalog().close();
        }
        app.vault.catalog().finish(CATALOG_WAIT);
        removes
    }

    // ------------------------------------------------------------------------
    /// The session ends: `App` keeps what only it has
    /// (`close::on_session_end`); before `App` is up nothing is held.
    pub fn on_session_end(&self) {
        let _ = self.queue(close::on_session_end);
    }

    // ------------------------------------------------------------------------
    /// The window became active again (`App::on_activated`); before `App`
    /// is up there is no page to tell.
    pub fn on_activated(&self) {
        let _ = self.queue(App::on_activated);
    }

    // ------------------------------------------------------------------------
    /// The mouse's back button (`step` -1) or its forward one (1)
    /// (`App::on_history`); before `App` is up there is no page to tell.
    #[cfg(target_os = "linux")]
    pub fn on_history(&self, step: i32) {
        let _ = self.queue(move |app| app.on_history(step));
    }

    // ------------------------------------------------------------------------
    /// The clock ticked: the app starts what is due, from the UI queue
    /// like every other way in (`App::on_clock`); before `App` is up
    /// nothing is due.
    pub fn on_clock(&self) {
        let _ = self.queue(App::on_clock);
    }

    // ------------------------------------------------------------------------
    /// Whether a dialog or a handler is running further up the stack: a
    /// modal loop dispatched this message. The window's Close is refused
    /// then.
    pub fn is_busy(&self) -> bool {
        self.modal.get() > 0 || self.app.try_borrow_mut().is_err()
    }

    // ------------------------------------------------------------------------
    /// Run the tasks queued so far, one at a time, each with `App` taken
    /// while it runs (`architecture.md#one-way-in`). A dialog
    /// (`UiTask::Modal`) runs without `App`, so what its modal loop
    /// dispatches runs normally meanwhile.
    pub fn run_tasks(&self) {
        let Some(ui) = self.ui.get() else {
            return;
        };
        for _ in 0..ui.queued() {
            let Ok(mut slot) = self.app.try_borrow_mut() else {
                log::debug!("UI tasks wait for a handler in a modal loop");
                self.deferred.set(true);
                return;
            };
            let Some(task) = ui.pop() else {
                return;
            };
            match task {
                UiTask::App(task) => {
                    if let Some(app) = slot.as_mut() {
                        task(app);
                    }
                    drop(slot);
                }
                UiTask::Modal(work) => {
                    drop(slot);
                    if let Some(owner) = self.owner.get() {
                        self.modal.set(self.modal.get() + 1);
                        let apply = work(owner);
                        self.modal.set(self.modal.get() - 1);
                        // Free again: whatever the dialog's loop ran has
                        // returned.
                        if let Ok(mut slot) = self.app.try_borrow_mut()
                            && let Some(app) = slot.as_mut()
                        {
                            apply(app);
                        }
                    }
                }
            }
            // `App` is free again: wake the queue for what waited.
            if self.deferred.take() {
                ui.wake();
            }
        }
    }

    // ------------------------------------------------------------------------
    /// The state the main window opens in: as it was last saved, or the
    /// default size.
    pub fn window_state(&self) -> WindowState {
        let config = self.config.borrow();
        config
            .as_ref()
            .and_then(ConfigStore::window)
            .unwrap_or(DEFAULT_STATE)
    }

    // ------------------------------------------------------------------------
    /// The window's state changed: a drag ended, it was maximized or
    /// restored, or it closes. `App` persists it (`App::save_window_state`).
    pub fn on_window_state(&self, state: WindowState) {
        let _ = self.queue(move |app| app.save_window_state(state));
    }

    // ------------------------------------------------------------------------
    /// The page was zoomed to `level`, however: `App` persists it
    /// (`App::save_zoom`).
    pub fn on_zoom(&self, level: f64) {
        let percent = zoom_percent(level);
        let _ = self.queue(move |app| app.save_zoom(percent));
    }
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::load_config;
    use crate::window::UiSignal;

    // ------------------------------------------------------------------------
    #[test]
    fn the_window_opens_as_it_was_saved() {
        let dir = std::env::temp_dir().join(format!("avelor-shell-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        let shell = Shell::new(load_config(&dir).unwrap(), Folders::in_dir(&dir));
        assert_eq!(shell.window_state(), DEFAULT_STATE);
        assert_eq!(shell.zoom(), 1.0);
        shell.start(
            Arc::new(UiQueue::new(UiSignal::none())),
            Owner::none(),
            Box::new(|_| {}),
        );
        let state = WindowState {
            width: 900,
            height: 700,
            maximized: true,
        };
        shell.on_window_state(state);
        shell.on_zoom(1.1);

        let shell = Shell::new(load_config(&dir).unwrap(), Folders::in_dir(&dir));
        assert_eq!(shell.window_state(), state);
        assert_eq!(shell.zoom(), 1.1);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_removal_closes_the_open_vault_s_catalog() {
        let dir = std::env::temp_dir().join(format!("avelor-shell-removes-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("vault")).unwrap();
        let shell = Shell::new(load_config(&dir).unwrap(), Folders::in_dir(&dir));
        assert!(!shell.on_ended(), "before the app is up");
        shell.start(
            Arc::new(UiQueue::new(UiSignal::none())),
            Owner::none(),
            Box::new(|_| {}),
        );
        let root = dir.join("vault");
        let _ = shell.queue(move |app| crate::vaults::switch_to(app, root));
        assert!(!shell.on_ended());

        let opened = |shell: &Shell| {
            let app = shell.app.borrow();
            let catalog = app.as_ref().unwrap().vault.catalog();
            catalog.ask(|catalog| catalog.is_some()).unwrap()
        };
        assert!(opened(&shell));
        let _ = shell.queue(close::and_remove);
        assert!(shell.on_ended() && !opened(&shell));
        drop(shell);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
