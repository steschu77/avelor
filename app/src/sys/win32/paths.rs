use std::path::{Path, PathBuf};

use av_utils::error::{Error, Result};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{
    FOLDERID_Documents, FOLDERID_LocalAppData, FOLDERID_Profile, KF_FLAG_DEFAULT,
    SHGetKnownFolderPath,
};

use crate::sys::Folders;

// ----------------------------------------------------------------------------
/// The app's folders, all in `%LOCALAPPDATA%\Avelor`, the settings in it
/// themselves.
pub fn folders() -> Result<Folders> {
    let app_dir = known_folder(&FOLDERID_LocalAppData)?.join("Avelor");
    Ok(Folders {
        catalog: app_dir.join("catalog"),
        journal: app_dir.join("journal"),
        log: app_dir.join("log"),
        web_data: app_dir.join("WebView2"),
        web_cache: None,
        sample: app_dir.join("sample"),
        config: app_dir,
    })
}

// ----------------------------------------------------------------------------
/// The user's profile folder, `%USERPROFILE%`.
pub fn home_dir() -> PathBuf {
    known_folder(&FOLDERID_Profile)
        .unwrap_or_else(|_| PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()))
}

// ----------------------------------------------------------------------------
/// The user's Documents folder, where a new vault goes unless the user picks
/// another (`vaults::new_vault`); the profile's `Documents` if Windows names
/// none.
pub fn documents_dir() -> PathBuf {
    known_folder(&FOLDERID_Documents).unwrap_or_else(|e| {
        log::warn!("No Documents folder: {e}");
        home_dir().join("Documents")
    })
}

// ----------------------------------------------------------------------------
/// `text` with each `%NAME%` replaced by the environment variable `NAME`;
/// a name that isn't set is left as it is (like Windows does).
pub fn expand_env(text: &str) -> PathBuf {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('%') {
        let after = &rest[start + 1..];
        let Some(len) = after.find('%') else {
            break;
        };
        let name = &after[..len];
        out.push_str(&rest[..start]);
        match std::env::var(name) {
            Ok(value) if !name.is_empty() => out.push_str(&value),
            _ => {
                out.push('%');
                out.push_str(name);
                out.push('%');
            }
        }
        rest = &after[len + 1..];
    }
    out.push_str(rest);
    PathBuf::from(out)
}

// ----------------------------------------------------------------------------
/// `path` as a watch stores it: under the user's profile as
/// `%USERPROFILE%\…`, so the file still fits after the profile moves.
pub fn collapse_env(path: &Path) -> String {
    if let Some(home) = std::env::var_os("USERPROFILE").map(PathBuf::from) {
        if let Ok(rest) = path.strip_prefix(&home) {
            let rest = rest.to_string_lossy();
            return if rest.is_empty() {
                "%USERPROFILE%".to_string()
            } else {
                format!("%USERPROFILE%\\{rest}")
            };
        }
    }
    path.to_string_lossy().into_owned()
}

// ----------------------------------------------------------------------------
/// Mark the file at `path` as downloaded from the internet: the mark of the
/// web, zone 3 in its `Zone.Identifier` stream, so SmartScreen and Office's
/// Protected View treat it as such. A file system without streams (FAT, some
/// network shares) keeps no mark.
pub fn mark_downloaded(path: &Path) {
    let mut stream = path.as_os_str().to_owned();
    stream.push(":Zone.Identifier");
    if let Err(e) = std::fs::write(&stream, "[ZoneTransfer]\r\nZoneId=3\r\n") {
        log::info!("{}: no mark of the web: {e}", path.display());
    }
}

// ----------------------------------------------------------------------------
fn known_folder(id: &windows::core::GUID) -> Result<PathBuf> {
    // SAFETY: the shell leaves freeing the string to us.
    unsafe {
        let path = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).map_err(Error::from)?;
        let result = path.to_string().map(PathBuf::from);
        CoTaskMemFree(Some(path.as_ptr() as *const _));
        result.map_err(Error::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn the_profile_is_expanded_and_collapsed() {
        let home = PathBuf::from(std::env::var("USERPROFILE").unwrap());
        assert_eq!(expand_env(r"%USERPROFILE%\Scans"), home.join("Scans"));
        assert_eq!(
            expand_env(r"%AVELOR_SURELY_NOT_SET%\x %%"),
            PathBuf::from(r"%AVELOR_SURELY_NOT_SET%\x %%"),
            "unknown names stay"
        );
        assert_eq!(expand_env("C:\\100%"), PathBuf::from("C:\\100%"));
        assert_eq!(collapse_env(&home.join("Scans")), r"%USERPROFILE%\Scans");
        assert_eq!(collapse_env(&home), "%USERPROFILE%");
        assert_eq!(collapse_env(Path::new(r"D:\Scans")), r"D:\Scans");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_downloaded_file_carries_the_mark_of_the_web() {
        let dir = std::env::temp_dir().join(format!("avelor-motw-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("bill.pdf");
        std::fs::write(&file, "%PDF-").unwrap();
        mark_downloaded(&file);
        let stream = std::fs::read_to_string(dir.join("bill.pdf:Zone.Identifier"));
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(stream.unwrap(), "[ZoneTransfer]\r\nZoneId=3\r\n");
    }
}
