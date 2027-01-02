//! The command line, `avelor [--lessons] [--today <day>] [<folder>]`
//! (`development.md#command-line`).

use std::ffi::{OsStr, OsString};
use std::path::PathBuf;

use av_utils::datetime::{Date, DateTime};

// ----------------------------------------------------------------------------
/// What the command line asks for, for this run alone.
#[derive(Debug, Default, PartialEq)]
pub struct Args {
    /// The vault to open.
    pub vault: Option<PathBuf>,
    /// The lessons start with the vault.
    pub lessons: bool,
    /// The day the vault's clock is set to.
    pub today: Option<Date>,
}

// ----------------------------------------------------------------------------
/// Reads the arguments after the program's name, in any order. An unknown
/// switch is no folder's name: it is logged and left out, as are a second
/// folder and a `--today` without a day.
pub fn read(args: impl IntoIterator<Item = OsString>) -> Args {
    let mut read = Args::default();
    let mut args = args.into_iter().peekable();
    while let Some(arg) = args.next() {
        if arg == "--lessons" {
            read.lessons = true;
        } else if arg == "--today" && args.peek().is_some_and(|next| day_of(next).is_some()) {
            read.today = args.next().as_deref().and_then(day_of);
        } else if arg.to_string_lossy().starts_with("--") || read.vault.is_some() {
            log::warn!("Argument ignored: {}", arg.display());
        } else {
            read.vault = Some(arg.into());
        }
    }
    read
}

// ----------------------------------------------------------------------------
/// The day `arg` names, `YYYY-MM-DD`; `None` for anything else.
fn day_of(arg: &OsStr) -> Option<Date> {
    let day = DateTime::from_iso8601(arg.to_str()?).ok()?;
    day.time.is_none().then_some(day.date)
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
            today: None,
        };
        assert_eq!(read(&[]), args(None, false));
        assert_eq!(read(&["my vault"]), args(Some("my vault"), false));
        assert_eq!(read(&["--lessons"]), args(None, true));
        assert_eq!(read(&["--lessons", "vault"]), args(Some("vault"), true));
        assert_eq!(read(&["vault", "--lessons"]), args(Some("vault"), true));
        assert_eq!(read(&["--lesson", "vault"]), args(Some("vault"), false));
        assert_eq!(read(&["vault", "other"]), args(Some("vault"), false));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_day_follows_its_switch() {
        let read = |args: &[&str]| read(args.iter().map(OsString::from));
        let args = |vault: Option<&str>, today: Option<(i32, i32, i32)>| Args {
            vault: vault.map(PathBuf::from),
            lessons: false,
            today: today.map(|(y, m, d)| Date::from_ymd(y, m, d).unwrap()),
        };
        let day = Some((2027, 1, 2));
        assert_eq!(read(&["--today", "2027-01-02"]), args(None, day));
        assert_eq!(
            read(&["--today", "2027-01-02", "vault"]),
            args(Some("vault"), day)
        );
        assert_eq!(
            read(&["vault", "--today", "2027-01-02"]),
            args(Some("vault"), day)
        );
        assert_eq!(read(&["--today"]), args(None, None));
        assert_eq!(read(&["--today", "vault"]), args(Some("vault"), None));
        assert_eq!(read(&["2027-01-02"]), args(Some("2027-01-02"), None));
    }
}
