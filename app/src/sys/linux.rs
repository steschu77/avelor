//! The Linux backend: GTK4 through the `gtk4` crate.

mod dialogs;
mod images;
mod paths;
mod watch;

use gtk::glib;

pub use self::dialogs::{
    Owner, open_path, open_url, pick_file, pick_files, pick_folder, show_error, show_in_folder,
};
pub use self::images::{ImageThread, preview, preview_bytes};
pub use self::paths::{
    collapse_env, documents_dir, expand_env, folders, home_dir, mark_downloaded,
};
pub use self::watch::FolderWatch;

// ----------------------------------------------------------------------------
/// The user's languages as GLib reads them from the environment
/// (`LANGUAGE`, `LC_ALL`, `LC_MESSAGES`, `LANG`), the first first: `de_AT`,
/// `de`; `C` last.
pub fn languages() -> Vec<String> {
    glib::language_names()
        .into_iter()
        .map(|name| name.to_string())
        .collect()
}

// ----------------------------------------------------------------------------
/// How many seconds the local time is ahead of UTC at `unix`; 0 if unknown.
pub fn utc_offset(unix: i64) -> i64 {
    glib::DateTime::from_unix_local(unix).map_or(0, |time| time.utc_offset().as_seconds())
}

// ----------------------------------------------------------------------------
/// Give the memory freed so far back to the system. glibc keeps what a thread
/// freed in a pool of its own; a new thread may get another pool, and take as
/// much again.
pub fn release_memory() {
    unsafe {
        libc::malloc_trim(0);
    }
}
