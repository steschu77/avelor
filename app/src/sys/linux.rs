//! The Linux backend: GTK4 through the `gtk4` crate.

mod dialogs;
mod images;
mod paths;

use gtk::glib;

pub use dialogs::open_url;
pub use dialogs::show_error;
pub use dialogs::{Owner, open_path, pick_file, pick_folder, show_in_folder};
pub use images::{ImageThread, preview, preview_bytes};
pub use paths::{collapse_env, documents_dir, expand_env, folders, home_dir, mark_downloaded};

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
