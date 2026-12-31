//! The Windows backend: Win32 through the `windows` crate.

mod dialogs;
mod images;
mod paths;

use windows::Win32::Foundation::FILETIME;
use windows::Win32::Globalization::{GetUserPreferredUILanguages, MUI_LANGUAGE_NAME};
use windows::Win32::System::Time::{
    FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime,
};
use windows::core::PWSTR;

pub use self::dialogs::{
    Owner, open_path, open_url, pick_file, pick_files, pick_folder, show_error, show_in_folder,
};
pub use self::images::{ComThread as ImageThread, preview, preview_bytes};
pub use self::paths::{
    collapse_env, documents_dir, expand_env, folders, home_dir, mark_downloaded,
};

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

// ----------------------------------------------------------------------------
/// How many seconds the local time is ahead of UTC at `unix`; 0 if unknown.
pub fn utc_offset(unix: i64) -> i64 {
    // FILETIME counts from 1601, in tenths of a microsecond.
    let ticks = (unix + 11_644_473_600) * 10_000_000;
    let time = FILETIME {
        dwLowDateTime: ticks as u32,
        dwHighDateTime: (ticks >> 32) as u32,
    };
    let (mut utc, mut local, mut back) = Default::default();
    let read = unsafe {
        FileTimeToSystemTime(&time, &mut utc)
            .and_then(|()| SystemTimeToTzSpecificLocalTime(None, &utc, &mut local))
            .and_then(|()| SystemTimeToFileTime(&local, &mut back))
    };
    if read.is_err() {
        return 0;
    }
    let back: FILETIME = back;
    let local = (i64::from(back.dwHighDateTime) << 32) | i64::from(back.dwLowDateTime);
    (local - ticks) / 10_000_000
}

// ----------------------------------------------------------------------------
/// Nothing: every thread shares the process's heap, which gives large blocks
/// back as they are freed.
pub fn release_memory() {}

// ----------------------------------------------------------------------------
/// Watches nothing: the look when the window becomes active finds the changes.
pub struct FolderWatch;

impl FolderWatch {
    // ------------------------------------------------------------------------
    pub fn new(_ring: impl Fn() + 'static) -> Self {
        Self
    }

    // ------------------------------------------------------------------------
    pub fn set(&mut self, _folders: Vec<std::path::PathBuf>) -> bool {
        false
    }
}
