use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use av_utils::error::{Error, Result};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC, ICoreWebView2, ICoreWebView2Controller,
};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, w};

use crate::app::UiQueue;
use crate::config::{Theme, WindowState};
use crate::page;
use crate::shell::Shell;
use crate::sys::{Owner, WindowStep, Zoom};
use crate::window::win32::webview;

/// The app's queue has tasks to run (`UiSignal::wake`).
const WM_TASK: u32 = WM_USER + 1;
/// The app's close, once the page is ready (`UiSignal::close`).
const WM_CLOSE_NOW: u32 = WM_USER + 2;
/// The page's zoom or fullscreen (`UiSignal::step`): `wparam` is its place in
/// `STEPS`.
const WM_STEP: u32 = WM_USER + 3;
const STEPS: [WindowStep; 4] = [
    WindowStep::ZoomIn,
    WindowStep::ZoomOut,
    WindowStep::ZoomReset,
    WindowStep::Fullscreen,
];
/// The theme the user picked (`UiSignal::theme`): `wparam` is its place in
/// `THEMES`.
const WM_THEME: u32 = WM_USER + 4;
const THEMES: [Theme; 3] = [Theme::System, Theme::Light, Theme::Dark];
const WINDOW_CLASS: PCWSTR = w!("Avelor");
/// The clock's timer (`WM_TIMER`): `App::on_clock` once a minute.
const TIMER_CLOCK: usize = 1;
const CLOCK_MS: u32 = 60_000;

// ----------------------------------------------------------------------------
/// Wakes the app's queue from any thread: `WM_TASK`, posted to the main
/// window, runs it (`Shell::run_tasks`); and closes the window for the
/// app (`WM_CLOSE_NOW`).
pub struct UiSignal {
    hwnd: isize, // isize is Send+Sync, unlike HWND's raw pointer
}

impl UiSignal {
    // ------------------------------------------------------------------------
    fn new(hwnd: HWND) -> Self {
        Self {
            hwnd: hwnd.0 as isize,
        }
    }

    // ------------------------------------------------------------------------
    /// A signal without a window, for tests: they run the queue themselves.
    #[cfg(test)]
    pub fn none() -> Self {
        Self { hwnd: 0 }
    }

    // ------------------------------------------------------------------------
    /// Have the window run the queue (`WM_TASK`).
    pub fn wake(&self) {
        self.post(WM_TASK, 0);
    }

    // ------------------------------------------------------------------------
    /// Have the window close (`WM_CLOSE_NOW`).
    pub fn close(&self) {
        self.post(WM_CLOSE_NOW, 0);
    }

    // ------------------------------------------------------------------------
    /// Have the window do `step` (`WM_STEP`).
    pub fn step(&self, step: WindowStep) {
        if let Some(at) = STEPS.iter().position(|s| *s == step) {
            self.post(WM_STEP, at);
        }
    }

    // ------------------------------------------------------------------------
    /// Have the window follow `theme` (`WM_THEME`).
    pub fn theme(&self, theme: Theme) {
        if let Some(at) = THEMES.iter().position(|t| *t == theme) {
            self.post(WM_THEME, at);
        }
    }

    // ------------------------------------------------------------------------
    fn post(&self, msg: u32, wparam: usize) {
        if self.hwnd == 0 {
            return;
        }
        // SAFETY: Windows refuses the handle of a window that is gone.
        unsafe {
            let hwnd = HWND(self.hwnd as *mut _);
            let _ = PostMessageW(Some(hwnd), msg, WPARAM(wparam), LPARAM(0));
        }
    }
}

// ----------------------------------------------------------------------------
/// The main window and the shell behind it.
///
/// A modal loop (a dialog, `ShellExecuteW`) inside one message handler
/// dispatches further messages into this same object, so the window
/// procedure only ever hands out `&WindowProc`, and `run` owns the object
/// until the message loop has ended: destroying the window never frees it
/// under a running handler.
pub struct WindowProc {
    hwnd: Cell<HWND>,
    controller: RefCell<Option<ICoreWebView2Controller>>,
    shell: Shell,
    theme: Cell<Theme>,
    maximized: Cell<bool>,
    /// The placement before fullscreen, while the window is fullscreen.
    fullscreen: Cell<Option<WINDOWPLACEMENT>>,
    /// Why the web view didn't come up (`on_failed`).
    failure: RefCell<Option<Error>>,
}

impl WindowProc {
    // ------------------------------------------------------------------------
    /// Create the main window in the state the shell saved, or at the
    /// default size if there is none, with a web view whose profile is in
    /// `webview_dir`. The caller keeps the returned object until the message
    /// loop has ended.
    pub fn create(
        title: &str,
        icon: Option<&str>,
        webview_dir: PathBuf,
        shell: Shell,
    ) -> Result<Rc<Self>> {
        let title = HSTRING::from(title);
        let icon = icon.map(HSTRING::from);

        let h_module = unsafe { GetModuleHandleW(None).unwrap() };
        let h_instance = Into::<HINSTANCE>::into(h_module);
        let h_icon = icon.and_then(|i| unsafe { LoadIconW(Some(h_instance), &i).ok() });

        let wc = WNDCLASSW {
            hCursor: unsafe { LoadCursorW(None, IDC_ARROW).ok().unwrap() },
            hbrBackground: unsafe { HBRUSH(GetStockObject(NULL_BRUSH).0) },
            hInstance: h_instance,
            lpszClassName: WINDOW_CLASS,
            style: CS_HREDRAW | CS_VREDRAW,
            lpfnWndProc: Some(Self::wndproc),
            hIcon: h_icon.unwrap_or_default(),
            ..Default::default()
        };

        unsafe { RegisterClassW(&wc) };

        let state = shell.window_state();
        let theme = shell.theme();

        let window = Rc::new(WindowProc {
            hwnd: Cell::new(HWND::default()),
            controller: RefCell::new(None),
            shell,
            theme: Cell::new(theme),
            maximized: Cell::new(state.maximized),
            fullscreen: Cell::new(None),
            failure: RefCell::new(None),
        });

        // SAFETY: `window` lives as long as the window, whose messages read
        // it (`WindowProc`).
        let hwnd = unsafe {
            CreateWindowExW(
                Default::default(),
                WINDOW_CLASS,
                &title,
                WS_OVERLAPPEDWINDOW,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                state.width,
                state.height,
                None,
                None,
                Some(h_instance),
                Some(Rc::as_ptr(&window) as *const core::ffi::c_void),
            )
            .map_err(Error::from)?
        };

        // Once the window exists, not in `WM_CREATE`: a web view that fails,
        // here or later, closes the window (`on_failed`), whose quit ends the
        // message loop before the start's box. One that failed here isn't
        // shown.
        if let Err(e) = webview::init(hwnd, &webview_dir) {
            webview::failed(hwnd, e);
        }
        if window.failure.borrow().is_some() {
            return Ok(window);
        }

        window.follow_theme();
        let show = if state.maximized {
            SW_SHOWMAXIMIZED
        } else {
            SW_SHOW
        };
        let _ = unsafe { ShowWindow(hwnd, show) };
        // The clock: what the app does on its own (email auto-sync).
        if unsafe { SetTimer(Some(hwnd), TIMER_CLOCK, CLOCK_MS, None) } == 0 {
            log::warn!("Could not start the clock: auto-sync won't run");
        }

        Ok(window)
    }

    // ------------------------------------------------------------------------
    /// Run `f` with the window object of `hwnd`, unless the window is gone.
    pub fn with_window(hwnd: HWND, f: impl FnOnce(&WindowProc)) {
        let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *const WindowProc;
        // SAFETY: `ptr` is set from `WM_NCCREATE` to `WM_NCDESTROY`, while
        // the object is alive: its owner keeps it until the message loop has
        // ended.
        if let Some(window) = unsafe { ptr.as_ref() } {
            f(window);
        }
    }

    // ------------------------------------------------------------------------
    fn hwnd(&self) -> HWND {
        self.hwnd.get()
    }

    // ------------------------------------------------------------------------
    /// The controller finished creating; store it and size it to the window.
    /// The app starts, posting to the page in `webview`. Returns the page.
    pub fn on_controller(
        &self,
        controller: ICoreWebView2Controller,
        webview: &ICoreWebView2,
    ) -> String {
        unsafe {
            let mut rect = RECT::default();
            let _ = GetClientRect(self.hwnd(), &mut rect);
            let _ = controller.SetBounds(rect);
            let _ = controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC);
        }
        webview::set_background(&controller, self.dark());
        // Before the page is loaded, so it holds for it.
        if let Err(e) = unsafe { controller.SetZoomFactor(self.shell.zoom()) } {
            log::warn!("The page's zoom could not be set: {e}");
        }
        let ui = Arc::new(UiQueue::new(UiSignal::new(self.hwnd())));
        let owner = Owner::new(self.hwnd());
        let start = self.shell.without_vault();
        let prefs = self
            .shell
            .start(ui, owner, webview::outbox(webview.clone()));
        self.controller.replace(Some(controller));
        page::html(&prefs, self.theme.get(), start, webview::BRIDGE_JS)
    }

    // ------------------------------------------------------------------------
    /// A message arrived from the page's JS via `window.host.post`.
    pub fn on_web_message(&self, message: String) {
        self.shell.on_web_message(message);
    }

    // ------------------------------------------------------------------------
    /// The web view didn't come up: the window closes, and the run fails
    /// with `error` (`take_failure`).
    pub fn on_failed(&self, error: Error) {
        self.failure.replace(Some(error));
        let _ = unsafe { DestroyWindow(self.hwnd()) };
    }

    // ------------------------------------------------------------------------
    /// Why the web view didn't come up, once the message loop has ended.
    pub fn take_failure(&self) -> Option<Error> {
        self.failure.take()
    }

    // ------------------------------------------------------------------------
    /// The message loop has ended: whether what Avelor keeps on this PC is to
    /// go (`Shell::on_ended`).
    pub fn on_ended(&self) -> bool {
        self.shell.on_ended()
    }

    // ------------------------------------------------------------------------
    /// The title bar and the web view's ground before the page paints in
    /// the theme, as the page's colors are.
    fn follow_theme(&self) {
        let dark = BOOL::from(self.dark());
        let _ = unsafe {
            DwmSetWindowAttribute(
                self.hwnd(),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &dark as *const BOOL as *const core::ffi::c_void,
                std::mem::size_of::<BOOL>() as u32,
            )
        };
        if let Some(controller) = self.controller.borrow().as_ref() {
            webview::set_background(controller, dark.as_bool());
        }
    }

    // ------------------------------------------------------------------------
    /// Whether the theme is the dark one, by the user's pick or by Windows'
    /// theme for apps (WebView2 takes `prefers-color-scheme` from the same
    /// setting).
    fn dark(&self) -> bool {
        match self.theme.get() {
            Theme::System => apps_dark(),
            Theme::Light => false,
            Theme::Dark => true,
        }
    }

    // ------------------------------------------------------------------------
    /// The user picked the theme at `at` in `THEMES`.
    fn on_theme(&self, at: usize) -> LRESULT {
        if let Some(theme) = THEMES.get(at) {
            self.theme.set(*theme);
            self.follow_theme();
        }
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    /// The web view refused to leave the page for `url` (`webview::hold`).
    pub fn on_refused(&self, url: String) {
        self.shell.on_refused(url);
    }

    // ------------------------------------------------------------------------
    /// The page's zoom or fullscreen: the step at `at` in `STEPS`.
    fn on_step(&self, at: usize) -> LRESULT {
        match STEPS.get(at).map(|step| step.zoom()) {
            Some(Some(zoom)) => self.zoom(zoom),
            Some(None) => self.toggle_fullscreen(),
            None => {}
        }
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    /// The page was zoomed to `level` (`Shell::on_zoom`).
    pub fn on_zoomed(&self, level: f64) {
        self.shell.on_zoom(level);
    }

    // ------------------------------------------------------------------------
    /// Zoom the page a step.
    pub fn zoom(&self, zoom: Zoom) {
        if let Some(controller) = self.controller.borrow().as_ref()
            && let Err(e) = webview::zoom(controller, zoom)
        {
            log::warn!("The page could not be zoomed: {e}");
        }
    }

    // ------------------------------------------------------------------------
    /// F11: the window fills its monitor without a frame, or goes back to
    /// its placement from before (Raymond Chen, "How do I switch a window
    /// between normal and fullscreen?"). A maximized window stays maximized
    /// underneath, so it comes back maximized.
    pub fn toggle_fullscreen(&self) {
        let hwnd = self.hwnd();
        let style = unsafe { GetWindowLongPtrW(hwnd, GWL_STYLE) };
        let frame = WS_OVERLAPPEDWINDOW.0 as isize;
        if let Some(placement) = self.fullscreen.take() {
            unsafe {
                SetWindowLongPtrW(hwnd, GWL_STYLE, style | frame);
                let _ = SetWindowPlacement(hwnd, &placement);
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
                );
            }
            return;
        }

        let mut placement = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        let mut monitor = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        unsafe {
            if GetWindowPlacement(hwnd, &mut placement).is_err()
                || !GetMonitorInfoW(
                    MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                    &mut monitor,
                )
                .as_bool()
            {
                return;
            }
        }
        // Set before the window changes: its `WM_SIZE` must not save the
        // monitor as the window's size.
        self.fullscreen.set(Some(placement));
        let rect = monitor.rcMonitor;
        unsafe {
            SetWindowLongPtrW(hwnd, GWL_STYLE, style & !frame);
            let _ = SetWindowPos(
                hwnd,
                Some(HWND_TOP),
                rect.left,
                rect.top,
                rect.right - rect.left,
                rect.bottom - rect.top,
                SWP_NOOWNERZORDER | SWP_FRAMECHANGED,
            );
        }
    }

    // ------------------------------------------------------------------------
    unsafe extern "system" fn wndproc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        // SAFETY: `WM_NCCREATE`'s `lparam` is a `CREATESTRUCTW` with the
        // pointer `create` gave; until `WM_NCDESTROY` the window's data is
        // that pointer, to an object that outlives it (`WindowProc`).
        unsafe {
            if msg == WM_NCCREATE {
                let cs = lparam.0 as *const CREATESTRUCTW;
                let window = (*cs).lpCreateParams as *const WindowProc;
                (*window).hwnd.set(hwnd);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, window as isize);
            }

            let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const WindowProc;
            match ptr.as_ref() {
                None => DefWindowProcW(hwnd, msg, wparam, lparam),
                Some(window) => {
                    let result = window.handle_msg(msg, wparam, lparam);
                    if msg == WM_NCDESTROY {
                        // Detach the object from the window; its owner
                        // drops it after the message loop.
                        SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                    }
                    result
                }
            }
        }
    }

    // ------------------------------------------------------------------------
    fn handle_msg(&self, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
        match msg {
            WM_DESTROY => self.on_destroy(),
            WM_CLOSE => self.on_close(),
            WM_CLOSE_NOW => self.on_close_now(),
            WM_STEP => self.on_step(wparam.0),
            WM_THEME => self.on_theme(wparam.0),
            WM_QUERYENDSESSION => self.on_query_end_session(lparam),
            WM_ENDSESSION => self.on_end_session(wparam.0 != 0),
            WM_SIZE => {
                let kind = wparam.0 as u32;
                if kind != SIZE_MINIMIZED {
                    let cx = loword(lparam.0 as u32);
                    let cy = hiword(lparam.0 as u32);
                    self.on_size(kind == SIZE_MAXIMIZED, cx, cy)
                } else {
                    LRESULT(0)
                }
            }
            WM_SETFOCUS => self.on_set_focus(),
            WM_ACTIVATE => self.on_activate(loword(wparam.0 as u32) != WA_INACTIVE as i32),
            WM_EXITSIZEMOVE => self.on_exit_size_move(),
            WM_TASK => self.on_task(),
            WM_TIMER if wparam.0 == TIMER_CLOCK => self.on_clock(),
            WM_SETTINGCHANGE => {
                let area = PCWSTR(lparam.0 as *const u16);
                if !area.is_null()
                    // SAFETY: with `WM_SETTINGCHANGE`, `lparam` is null or a
                    // string ended by a null.
                    && unsafe { area.to_string() }.is_ok_and(|a| a == "ImmersiveColorSet")
                {
                    self.follow_theme();
                }
                unsafe { DefWindowProcW(self.hwnd(), msg, wparam, lparam) }
            }
            _ => unsafe { DefWindowProcW(self.hwnd(), msg, wparam, lparam) },
        }
    }

    // ------------------------------------------------------------------------
    fn on_destroy(&self) -> LRESULT {
        if let Some(controller) = self.controller.take() {
            let _ = unsafe { controller.Close() };
        }
        unsafe { PostQuitMessage(0) };
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    /// The window's Close: the app asks the page to save its open edits
    /// first, and closes the window once it is ready (`close`); before the
    /// WebView is up there is no page to ask. Refused while a dialog or a
    /// handler is still running: a modal loop dispatched this message (the
    /// taskbar's Close while a picker is open).
    fn on_close(&self) -> LRESULT {
        if self.shell.is_busy() {
            log::info!("Close refused: a dialog or a handler is still running");
            return LRESULT(0);
        }
        if !self.shell.on_close() {
            return self.on_close_now();
        }
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    /// The app closes the window (`UiQueue::close_window`). Refused
    /// like `WM_CLOSE` while a dialog or a handler runs; closing again asks
    /// again.
    fn on_close_now(&self) -> LRESULT {
        if self.shell.is_busy() {
            log::info!("Close refused: a dialog or a handler is still running");
            return LRESULT(0);
        }
        let _ = unsafe { DestroyWindow(self.hwnd()) };
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    /// Windows asks whether the session may end: yes, at once -- the app
    /// never blocks it, and the page isn't asked
    /// (`architecture.md#principles`, principle 8).
    fn on_query_end_session(&self, lparam: LPARAM) -> LRESULT {
        log::info!(
            "Windows asks to end the session (flags {:#x}): yes",
            lparam.0
        );
        LRESULT(1)
    }

    // ------------------------------------------------------------------------
    /// Windows ends the session (`WM_ENDSESSION`), or doesn't after all:
    /// `App` keeps what only it has (`close::on_session_end`), without
    /// asking the page -- the UI thread never waits for it. A handler holding
    /// `App` in a modal loop can't end before Windows ends the app;
    /// then nothing is kept. The window's state is saved as it changes.
    fn on_end_session(&self, ending: bool) -> LRESULT {
        if ending {
            log::info!("Windows is ending the session");
            self.shell.on_session_end();
        } else {
            log::info!("Windows doesn't end the session after all");
        }
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    fn on_size(&self, maximized: bool, cx: i32, cy: i32) -> LRESULT {
        // Maximize and restore don't end a size/move drag, so
        // `WM_EXITSIZEMOVE` never sees them; save on the change itself.
        // Creating the window sizes it as restored before it is shown
        // maximized: not a change to save.
        let shown = unsafe { IsWindowVisible(self.hwnd()) }.as_bool();
        if shown && maximized != self.maximized.get() {
            self.maximized.set(maximized);
            self.save_window_state();
        }

        let controller = self.controller.borrow().clone();
        if let Some(controller) = controller {
            let rect = RECT {
                left: 0,
                top: 0,
                right: cx,
                bottom: cy,
            };
            let _ = unsafe { controller.SetBounds(rect) };
        }
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    fn on_set_focus(&self) -> LRESULT {
        let controller = self.controller.borrow().clone();
        if let Some(controller) = controller {
            let _ = unsafe { controller.MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
        }
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    /// The window became active (or inactive). Back from another program,
    /// the page looks at the files it shows: one may have been changed
    /// there (`saving.md#held-saves`); so may a calendar in Google
    /// (`App::on_activated`).
    fn on_activate(&self, active: bool) -> LRESULT {
        if active {
            self.shell.on_activated();
        }
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    /// The clock ticked: the app starts what is due, from the UI queue
    /// like every other way in.
    fn on_clock(&self) -> LRESULT {
        self.shell.on_clock();
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    /// A move or resize drag ended: save the new size once, rather than on
    /// every intermediate `WM_SIZE`.
    fn on_exit_size_move(&self) -> LRESULT {
        self.save_window_state();
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    /// Run every queued task.
    fn on_task(&self) -> LRESULT {
        self.shell.run_tasks();
        LRESULT(0)
    }

    // ------------------------------------------------------------------------
    /// Hand the window state to the shell, which persists it. The size is
    /// the restored (non-maximized) one from the window placement, so
    /// maximizing never overwrites it. Fullscreen isn't kept: the window
    /// starts as it was before.
    fn save_window_state(&self) {
        if self.fullscreen.get().is_some() {
            return;
        }
        let mut placement = WINDOWPLACEMENT {
            length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
            ..Default::default()
        };
        if unsafe { GetWindowPlacement(self.hwnd(), &mut placement) }.is_ok() {
            let rect = placement.rcNormalPosition;
            let state = WindowState {
                width: rect.right - rect.left,
                height: rect.bottom - rect.top,
                maximized: self.maximized.get(),
            };
            self.shell.on_window_state(state);
        }
    }
}

// ----------------------------------------------------------------------------
pub fn run_message_loop() {
    unsafe {
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

// ----------------------------------------------------------------------------
/// Windows' apps are dark (Settings, Personalization, Colors). Without the
/// value, as before Windows 10, they are light.
fn apps_dark() -> bool {
    let mut light = 1u32;
    let mut size = std::mem::size_of::<u32>() as u32;
    let read = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some(&mut light as *mut u32 as *mut core::ffi::c_void),
            Some(&mut size),
        )
    };
    read.is_ok() && light == 0
}

// ----------------------------------------------------------------------------
fn loword(dword: u32) -> i32 {
    (dword & 0xffff) as i16 as i32
}

// ----------------------------------------------------------------------------
fn hiword(dword: u32) -> i32 {
    ((dword >> 16) & 0xffff) as i16 as i32
}
