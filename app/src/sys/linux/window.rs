use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use gtk::prelude::*;
use gtk::{gdk, glib};
use webkit6::prelude::WebViewExt;

use crate::config::{Theme, WindowState};
use crate::shell::{Shell, TITLE};
use crate::sys::{WindowStep, Zoom};

/// The clock's period: `App::on_clock` once a minute.
const CLOCK_SECONDS: u32 = 60;

thread_local! {
    /// The shell whose queue `UiSignal::wake` runs, on the UI thread.
    static SHELL: RefCell<Weak<Shell>> = const { RefCell::new(Weak::new()) };
    /// The window `UiSignal::close` closes.
    static WINDOW: RefCell<glib::WeakRef<gtk::ApplicationWindow>> =
        RefCell::new(glib::WeakRef::new());
}

// ----------------------------------------------------------------------------
/// Wakes the app's queue from any thread: an idle callback of GTK's main loop
/// runs it (`Shell::run_tasks`); and closes the window for the app. Not
/// `MainContext::invoke`, which on the UI thread calls at once, inside the task
/// that woke the queue; the queue runs once the main loop gets to it, as on
/// Windows (`architecture.md#one-way-in`).
pub struct UiSignal {
    live: bool,
}

impl UiSignal {
    // ------------------------------------------------------------------------
    /// The signal of `shell`'s queue and `window`; on the UI thread.
    pub fn new(shell: &Rc<Shell>, window: &gtk::ApplicationWindow) -> Self {
        SHELL.with(|s| *s.borrow_mut() = Rc::downgrade(shell));
        WINDOW.with(|w| w.borrow().set(Some(window)));
        Self { live: true }
    }

    // ------------------------------------------------------------------------
    /// A signal without a main loop, for tests: they run the queue themselves.
    #[cfg(test)]
    pub fn none() -> Self {
        Self { live: false }
    }

    // ------------------------------------------------------------------------
    /// Have the main loop run the queue.
    pub fn wake(&self) {
        if !self.live {
            return;
        }
        glib::idle_add_once(|| {
            if let Some(shell) = SHELL.with(|s| s.borrow().upgrade()) {
                shell.run_tasks();
            }
        });
    }

    // ------------------------------------------------------------------------
    /// Have the main loop close the window, its state kept: the app's close,
    /// once the page is ready. Closing the window ends the app.
    pub fn close(&self) {
        if !self.live {
            return;
        }
        glib::idle_add_once(|| {
            let shell = SHELL.with(|s| s.borrow().upgrade());
            let window = WINDOW.with(|w| w.borrow().upgrade());
            if let (Some(shell), Some(window)) = (shell, window) {
                save_window_state(&window, &shell);
                window.destroy();
            }
        });
    }

    // ------------------------------------------------------------------------
    /// Have the main loop do `step`: the page's zoom or fullscreen.
    pub fn step(&self, step: WindowStep) {
        if !self.live {
            return;
        }
        glib::idle_add_once(move || {
            let shell = SHELL.with(|s| s.borrow().upgrade());
            let window = WINDOW.with(|w| w.borrow().upgrade());
            let (Some(shell), Some(window)) = (shell, window) else {
                return;
            };
            match step.zoom() {
                Some(zoom) => {
                    if let Some(webview) = window.child().and_downcast::<webkit6::WebView>() {
                        webview.set_zoom_level(zoom.level_after(webview.zoom_level()));
                    }
                }
                None => toggle_fullscreen(&window, &shell),
            }
        });
    }

    // ------------------------------------------------------------------------
    /// The window's frame is in GTK's theme, whatever the page's is.
    pub fn theme(&self, _theme: Theme) {}
}

// ----------------------------------------------------------------------------
/// Create the main window of `app` in the state the shell saved, or at the
/// default size if there is none, with `webview` filling it, and show it.
pub fn create(
    app: &gtk::Application,
    webview: &webkit6::WebView,
    shell: &Rc<Shell>,
) -> gtk::ApplicationWindow {
    let state = shell.window_state();
    let window = gtk::ApplicationWindow::builder()
        .application(app)
        .title(TITLE)
        .default_width(state.width)
        .default_height(state.height)
        .maximized(state.maximized)
        .child(webview)
        .build();

    // The window's Close asks the app first, which closes the window once the
    // page is ready (`UiSignal::close`); before the app is up there is no page
    // to ask. Refused while a dialog or a handler is still running: a nested
    // loop dispatched it. GTK has no end of a resize drag: the size is saved
    // when the window closes, a change of maximized when it happens.
    let closing = Rc::clone(shell);
    window.connect_close_request(move |window| {
        if closing.is_busy() {
            log::info!("Close refused: a dialog or a handler is still running");
            return glib::Propagation::Stop;
        }
        if closing.on_close() {
            return glib::Propagation::Stop;
        }
        save_window_state(window, &closing);
        glib::Propagation::Proceed
    });
    let saving = Rc::clone(shell);
    window.connect_maximized_notify(move |window| save_window_state(window, &saving));
    // Back from another program, the page looks at the files it shows: one
    // may have been changed there (`saving.md#held-saves`); so may a calendar
    // in Google (`App::on_activated`). Not while the page loads, as the
    // window first becomes active: it doesn't listen yet.
    let activating = Rc::clone(shell);
    let loading = webview.clone();
    window.connect_is_active_notify(move |window| {
        if window.is_active() && !loading.is_loading() {
            activating.on_activated();
        }
    });

    // F11 enters and leaves fullscreen, as in a browser, and the zoom keys
    // zoom the page (`zoom_key`): the window takes them in the capture phase,
    // before the web view. GTK has no repeat flag; a held F11's repeats come
    // before its release.
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let held = Rc::new(Cell::new(false));
    let pressing = Rc::clone(&held);
    let fullscreening = Rc::clone(shell);
    let zooming = webview.clone();
    keys.connect_key_pressed(move |keys, key, _, state| {
        if let Some(zoom) = zoom_key(key, state) {
            zooming.set_zoom_level(zoom.level_after(zooming.zoom_level()));
            return glib::Propagation::Stop;
        }
        if key != gdk::Key::F11 {
            return glib::Propagation::Proceed;
        }
        let window = keys.widget().and_downcast::<gtk::ApplicationWindow>();
        if let Some(window) = window
            && !pressing.replace(true)
        {
            toggle_fullscreen(&window, &fullscreening);
        }
        glib::Propagation::Stop
    });
    keys.connect_key_released(move |_, key, _, _| {
        if key == gdk::Key::F11 {
            held.set(false);
        }
    });
    window.add_controller(keys);

    // Ctrl+wheel zooms the page, as WebView2 does: the window takes it before
    // the web view, which would scroll. A touchpad's small deltas add up to
    // whole steps; its pinch is WebKitGTK's own.
    let wheel = gtk::EventControllerScroll::new(
        gtk::EventControllerScrollFlags::VERTICAL | gtk::EventControllerScrollFlags::DISCRETE,
    );
    wheel.set_propagation_phase(gtk::PropagationPhase::Capture);
    let zooming = webview.clone();
    wheel.connect_scroll(move |wheel, _, dy| {
        let state = wheel.current_event_state();
        if !state.contains(gdk::ModifierType::CONTROL_MASK) {
            return glib::Propagation::Proceed;
        }
        let zoom = if dy < 0.0 { Zoom::In } else { Zoom::Out };
        zooming.set_zoom_level(zoom.level_after(zooming.zoom_level()));
        glib::Propagation::Stop
    });
    window.add_controller(wheel);

    // The mouse's back and forward buttons: the web view would give them to
    // the page as no button at all, so the window takes them before it.
    for (button, step) in [(8, -1), (9, 1)] {
        let click = gtk::GestureClick::new();
        click.set_button(button);
        click.set_propagation_phase(gtk::PropagationPhase::Capture);
        let going = Rc::clone(shell);
        click.connect_pressed(move |click, _, _, _| {
            click.set_state(gtk::EventSequenceState::Claimed);
            going.on_history(step);
        });
        window.add_controller(click);
    }

    // The clock: what the app does on its own (email auto-sync).
    let ticking = Rc::clone(shell);
    glib::timeout_add_seconds_local(CLOCK_SECONDS, move || {
        ticking.on_clock();
        glib::ControlFlow::Continue
    });

    window.present();
    window
}

// ----------------------------------------------------------------------------
/// F11: fullscreen, or back. Fullscreen isn't kept, so the state from
/// before is saved first: GTK saves the size only on close.
fn toggle_fullscreen(window: &gtk::ApplicationWindow, shell: &Shell) {
    if window.is_fullscreen() {
        window.unfullscreen();
    } else {
        save_window_state(window, shell);
        window.fullscreen();
    }
}

// ----------------------------------------------------------------------------
/// The zoom of `key` with Ctrl, as on Windows: Plus (or `=`, on its key on
/// a US keyboard), Minus or 0, on the main keys or the number pad; not with
/// Alt.
fn zoom_key(key: gdk::Key, state: gdk::ModifierType) -> Option<Zoom> {
    if !state.contains(gdk::ModifierType::CONTROL_MASK)
        || state.contains(gdk::ModifierType::ALT_MASK)
    {
        return None;
    }
    match key {
        gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => Some(Zoom::In),
        gdk::Key::minus | gdk::Key::underscore | gdk::Key::KP_Subtract => Some(Zoom::Out),
        gdk::Key::_0 | gdk::Key::KP_0 => Some(Zoom::Reset),
        _ => None,
    }
}

// ----------------------------------------------------------------------------
/// Hand the window state to the shell, which persists it. The size is the
/// restored (non-maximized) one: GTK keeps it as the default size. Never
/// while fullscreen: the window starts as it was before.
pub fn save_window_state(window: &gtk::ApplicationWindow, shell: &Shell) {
    if window.is_fullscreen() {
        return;
    }
    let (width, height) = window.default_size();
    let state = WindowState {
        width,
        height,
        maximized: window.is_maximized(),
    };
    shell.on_window_state(state);
}
