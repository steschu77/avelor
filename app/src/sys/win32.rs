//! The Windows backend: Win32 through the `windows` crate.

mod dialogs;
mod images;
mod paths;

use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::core::PWSTR;

pub use dialogs::open_url;
pub use dialogs::show_error;
pub use dialogs::{Owner, open_path, pick_file, pick_folder, show_in_folder};
pub use images::{ComThread as ImageThread, preview, preview_bytes};
pub use paths::{collapse_env, documents_dir, expand_env, folders, home_dir, mark_downloaded};

// ----------------------------------------------------------------------------
/// The user's preferred UI languages, the one Windows shows first
/// (`de-DE`, `en-US`); none if Windows can't tell.
pub fn languages() -> Vec<String> {
    let (mut count, mut len) = (0u32, 0u32);
    let mut buffer = Vec::new();
    unsafe {
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, None, &mut len).is_err() {
            return Vec::new();
        }
        buffer.resize(len as usize, 0u16);
        let names = Some(PWSTR(buffer.as_mut_ptr()));
        if GetUserPreferredUILanguages(MUI_LANGUAGE_NAME, &mut count, names, &mut len).is_err() {
            return Vec::new();
        }
    }
    buffer
        .split(|&c| c == 0)
        .filter(|name| !name.is_empty())
        .map(String::from_utf16_lossy)
        .collect()
}
