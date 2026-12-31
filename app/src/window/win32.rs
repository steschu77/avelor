//! The main window on Windows: Win32 and WebView2.

mod webview;
mod window;

use av_utils::error::Result;

#[cfg(test)]
pub use self::webview::BRIDGE_JS;
pub use self::window::UiSignal;
use crate::config::ConfigStore;
use crate::shell::{Shell, TITLE};
use crate::sys::Folders;

// ----------------------------------------------------------------------------
/// Show the main window in the state `config` saved, with the page in its
/// web view, and run the message loop until the window is gone; an error if
/// the web view didn't come up.
pub fn run(folders: &Folders, config: ConfigStore) -> Result<bool> {
    let shell = Shell::new(config, folders.clone());
    let window =
        window::WindowProc::create(TITLE, Some("APP_ICON"), folders.web_data.clone(), shell)?;
    window::run_message_loop();
    let failure = window.take_failure();
    let removes = window.on_ended();
    drop(window);
    failure.map_or(Ok(removes), Err)
}
