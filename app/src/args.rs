//! The command line, `avelor [--lessons] [<folder>]`
//! (`development.md#command-line`).

use std::ffi::OsString;
use std::path::PathBuf;

// ----------------------------------------------------------------------------
/// What the command line asks for, for this run alone.
#[derive(Debug, Default, PartialEq)]
pub struct Args {
    /// The vault to open.
    pub vault: Option<PathBuf>,
    /// The lessons start with the vault.
    pub lessons: bool,
}

// ----------------------------------------------------------------------------
/// Reads the arguments after the program's name, in any order. An unknown
/// switch is no folder's name: it is logged and left out, as is a second
/// folder.
pub fn read(args: impl IntoIterator<Item = OsString>) -> Args {
    let mut read = Args::default();
    for arg in args {
        if arg == "--lessons" {
            read.lessons = true;
        } else if arg.to_string_lossy().starts_with("--") || read.vault.is_some() {
            log::warn!("Argument ignored: {}", arg.display());
        } else {
            read.vault = Some(arg.into());
        }
    }
    read
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn the_switch_and_the_folder_come_in_any_order() {
        let read = |args: &[&str]| read(args.iter().map(OsString::from));
        let args = |vault: Option<&str>, lessons| Args {
            vault: vault.map(PathBuf::from),
            lessons,
        };
        assert_eq!(read(&[]), args(None, false));
        assert_eq!(read(&["my vault"]), args(Some("my vault"), false));
        assert_eq!(read(&["--lessons"]), args(None, true));
        assert_eq!(read(&["--lessons", "vault"]), args(Some("vault"), true));
        assert_eq!(read(&["vault", "--lessons"]), args(Some("vault"), true));
        assert_eq!(read(&["--lesson", "vault"]), args(Some("vault"), false));
        assert_eq!(read(&["vault", "other"]), args(Some("vault"), false));
    }
}
