use std::path::{Path, PathBuf};

use av_utils::error::{Error, Result};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_ALLOWMULTISELECT, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, ILCreateFromPathW,
    ILFree, IShellItem, SHOpenFolderAndSelectItems, SIGDN_FILESYSPATH, ShellExecuteW,
};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_OK, MessageBoxW, SW_SHOWNORMAL};
use windows::core::{HSTRING, PCWSTR};

// ----------------------------------------------------------------------------
/// The owner of the app's dialogs: the main window.
pub struct Owner(HWND);

impl Owner {
    // ------------------------------------------------------------------------
    pub fn new(hwnd: HWND) -> Self {
        Self(hwnd)
    }

    // ------------------------------------------------------------------------
    /// An owner without a window, for tests: they open no dialogs.
    #[cfg(test)]
    pub fn none() -> Self {
        Self(HWND::default())
    }
}

// ----------------------------------------------------------------------------
pub fn show_error(title: &str, text: &str) {
    let style = MB_OK | MB_ICONERROR;
    unsafe { MessageBoxW(None, &HSTRING::from(text), &HSTRING::from(title), style) };
}

// ----------------------------------------------------------------------------
/// The folder the user picks in a dialog owned by `owner`; `None` if the
/// dialog was cancelled.
pub fn pick_folder(owner: &Owner, title: &str) -> Option<PathBuf> {
    // SAFETY: COM is up on the UI thread, which alone opens dialogs.
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dialog.SetTitle(&HSTRING::from(title));
        if let Ok(opts) = dialog.GetOptions() {
            let _ = dialog.SetOptions(opts | FOS_PICKFOLDERS);
        }
        dialog.Show(Some(owner.0)).ok()?;
        item_path(&dialog.GetResult().ok()?)
    }
}

// ----------------------------------------------------------------------------
/// The file the user picks in a dialog owned by `owner`, of the files
/// `pattern` matches (`*.json`), named `kind`; `None` if the dialog was
/// cancelled.
pub fn pick_file(owner: &Owner, title: &str, kind: &str, pattern: &str) -> Option<PathBuf> {
    let dialog = show_file_dialog(owner, title, kind, pattern, false)?;
    unsafe { item_path(&dialog.GetResult().ok()?) }
}

// ----------------------------------------------------------------------------
/// The files the user picks, one or several, as `pick_file`; none if the
/// dialog was cancelled.
pub fn pick_files(owner: &Owner, title: &str, kind: &str, pattern: &str) -> Vec<PathBuf> {
    let Some(dialog) = show_file_dialog(owner, title, kind, pattern, true) else {
        return Vec::new();
    };
    unsafe {
        let Ok(items) = dialog.GetResults() else {
            return Vec::new();
        };
        let count = items.GetCount().unwrap_or(0);
        (0..count)
            .filter_map(|at| item_path(&items.GetItemAt(at).ok()?))
            .collect()
    }
}

// ----------------------------------------------------------------------------
/// The dialog of `pick_file`, or with `several` of `pick_files`, once the user
/// has picked; `None` if it was cancelled.
fn show_file_dialog(
    owner: &Owner,
    title: &str,
    kind: &str,
    pattern: &str,
    several: bool,
) -> Option<IFileOpenDialog> {
    let (kind, pattern) = (HSTRING::from(kind), HSTRING::from(pattern));
    let types = [COMDLG_FILTERSPEC {
        pszName: PCWSTR(kind.as_ptr()),
        pszSpec: PCWSTR(pattern.as_ptr()),
    }];
    unsafe {
        let dialog: IFileOpenDialog =
            CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let _ = dialog.SetTitle(&HSTRING::from(title));
        let _ = dialog.SetFileTypes(&types);
        if several {
            let options = dialog.GetOptions().ok()?;
            dialog.SetOptions(options | FOS_ALLOWMULTISELECT).ok()?;
        }
        dialog.Show(Some(owner.0)).ok()?;
        Some(dialog)
    }
}

// ----------------------------------------------------------------------------
fn item_path(item: &IShellItem) -> Option<PathBuf> {
    // SAFETY: the shell leaves freeing the string to us.
    unsafe {
        let raw = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let path = raw.to_string().ok().map(PathBuf::from);
        CoTaskMemFree(Some(raw.as_ptr() as *const _));
        path
    }
}

// ----------------------------------------------------------------------------
/// Open `url` in the default browser.
pub fn open_url(url: &str) -> Result<()> {
    shell_open(&HSTRING::from(url))
}

// ----------------------------------------------------------------------------
/// Open `path` in its default app: a folder in Explorer.
pub fn open_path(path: &Path) -> Result<()> {
    shell_open(&HSTRING::from(path))
}

// ----------------------------------------------------------------------------
/// Show the file `path` in Explorer, picked out in its folder.
pub fn show_in_folder(path: &Path) -> Result<()> {
    let item = unsafe { ILCreateFromPathW(&HSTRING::from(path)) };
    if item.is_null() {
        return Err(Error::NotFound);
    }
    let shown = unsafe { SHOpenFolderAndSelectItems(item, None, 0) };
    unsafe { ILFree(Some(item)) };
    Ok(shown?)
}

// ----------------------------------------------------------------------------
/// Hand `target` (a URL or a file) to the shell's "open".
fn shell_open(target: &HSTRING) -> Result<()> {
    let result = unsafe {
        ShellExecuteW(
            None,
            &HSTRING::from("open"),
            target,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    // Anything above 32 is success; below is a legacy error code.
    let code = result.0 as isize;
    if code > 32 {
        Ok(())
    } else {
        Err(Error::Win32 { code: code as i32 })
    }
}
