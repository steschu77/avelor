//! The main window with the page in its web view, one backend a platform
//! (`architecture.md#platforms`): each turns its native events into calls on
//! the `Shell`, which decides what is the same on both. Each provides the same
//! items, re-exported here:
//!
//! - `run(folders: &Folders, config: ConfigStore) -> Result<bool>`: show the
//!   main window and run the main loop; returns once the window is gone, and
//!   whether what Avelor keeps on this PC is to go too (`Shell::on_ended`).
//! - `UiSignal` (`Send + Sync`): `wake()` has the UI thread run the app's
//!   queue (`Shell::run_tasks`), from any thread; tests use `UiSignal::none()`.
//! - `BRIDGE_JS`: the page's bridge to the host, `window.host.post(text)`
//!   and `window.host.receive(text)` (`architecture.md#platforms`).

#[cfg(target_os = "windows")]
mod win32;
#[cfg(all(test, target_os = "windows"))]
pub use self::win32::BRIDGE_JS;
#[cfg(target_os = "windows")]
pub use self::win32::{UiSignal, run};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(all(test, target_os = "linux"))]
pub use self::linux::BRIDGE_JS;
#[cfg(target_os = "linux")]
pub use self::linux::{UiSignal, run};
