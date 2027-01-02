//! App configuration, persisted in the config folder's config.yaml.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};

use av_utils::datetime::Date;
use av_utils::error::{Error, Result};
use av_utils::is_false;
use serde::{Deserialize, Serialize};

use crate::config::files::write_yaml;
use crate::sys::ZOOM_RANGE;

pub(crate) mod files;

const CONFIG_FILE: &str = "config.yaml";
const BROKEN_FILE: &str = "config.yaml.broken";
/// The settings' files in the config folder.
pub const FILES: [&str; 2] = [CONFIG_FILE, BROKEN_FILE];

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub vault: Option<PathBuf>,
    /// The vault being opened, until the page has shown it: a start that
    /// would open it asks first (`api::ready`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub opening: Option<PathBuf>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub window: Option<WindowState>,
    /// The language the user picked (`de`, `es-MX`, `system`), and how its
    /// texts address the user (`de, informal`), else the system's
    /// (`localization.md#language`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub language: Option<String>,
    /// The theme the user picked (`Theme::name`), else the system's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// The page's zoom in percent, none at 100%.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub zoom: Option<u32>,
    /// Who the user is (`me`): contacts' ids, at most one per vault.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub me: Vec<String>,
    /// UI preferences, owned by the frontend; the host only stores and
    /// replays them.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub prefs: BTreeMap<String, String>,
    /// The keys this version doesn't know, written back as they were read,
    /// so the settings of another version survive a save.
    #[serde(flatten)]
    pub other: BTreeMap<String, serde_yaml_ng::Value>,
}

// ----------------------------------------------------------------------------
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct WindowState {
    pub width: i32,
    pub height: i32,
    #[serde(default, skip_serializing_if = "is_false")]
    pub maximized: bool,
}

// ----------------------------------------------------------------------------
/// The colors of the page and the window's title bar.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Theme {
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    // ------------------------------------------------------------------------
    /// As `config.yaml` and the page (`data-theme`) name it; none is the
    /// system's.
    pub fn name(self) -> Option<&'static str> {
        match self {
            Theme::System => None,
            Theme::Light => Some("light"),
            Theme::Dark => Some("dark"),
        }
    }
}

// ----------------------------------------------------------------------------
#[derive(Debug, Default)]
pub struct ConfigStore {
    config: AppConfig,
    path: PathBuf,
    error: Option<Error>,
    /// The vault the command line names, or the sample: opened instead of the
    /// last session's, and not remembered.
    session_vault: Option<PathBuf>,
    /// The command line asks for the lessons, not told to the page yet.
    lessons: bool,
    /// The day the command line sets the vault's clock to (`clock`).
    session_day: Option<Date>,
}

// ----------------------------------------------------------------------------
impl ConfigStore {
    // ------------------------------------------------------------------------
    /// The config at `path`; the defaults if there is no file yet.
    fn load_from(path: &Path) -> Result<Self> {
        let config = match fs::read(path) {
            Ok(t) => serde_yaml_ng::from_slice(&t)?,
            Err(e) if e.kind() == ErrorKind::NotFound => AppConfig::default(),
            Err(e) => return Err(Error::from(e)),
        };

        Ok(Self {
            config,
            path: path.to_path_buf(),
            error: None,
            session_vault: None,
            lessons: false,
            session_day: None,
        })
    }

    // ------------------------------------------------------------------------
    /// The folder holding config.yaml.
    pub fn dir(&self) -> &Path {
        self.path.parent().unwrap_or(Path::new(""))
    }

    // ------------------------------------------------------------------------
    /// The vault to open: this session's, else the last one's.
    pub fn vault(&self) -> Option<&Path> {
        self.session_vault
            .as_deref()
            .or(self.config.vault.as_deref())
    }

    // ------------------------------------------------------------------------
    /// The vault remembered, whatever this session opens.
    pub fn own_vault(&self) -> Option<&Path> {
        self.config.vault.as_deref()
    }

    // ------------------------------------------------------------------------
    /// Open `root` in this session instead of the last session's vault,
    /// without remembering it; `None`: that one. Returns what it was before.
    pub fn set_session_vault(&mut self, root: Option<PathBuf>) -> Option<PathBuf> {
        std::mem::replace(&mut self.session_vault, root)
    }

    // ------------------------------------------------------------------------
    /// Start the lessons in this session.
    pub fn set_lessons(&mut self, lessons: bool) {
        self.lessons = lessons;
    }

    // ------------------------------------------------------------------------
    /// Whether the lessons are to start: once, as a reload doesn't start
    /// them over.
    pub fn take_lessons(&mut self) -> bool {
        std::mem::take(&mut self.lessons)
    }

    // ------------------------------------------------------------------------
    /// The day the vault's clock is set to in this session, if any.
    pub fn session_day(&self) -> Option<Date> {
        self.session_day
    }

    // ------------------------------------------------------------------------
    /// Set the vault's clock to `day` in this session.
    pub fn set_session_day(&mut self, day: Option<Date>) {
        self.session_day = day;
    }

    // ------------------------------------------------------------------------
    /// Remember `root` as the vault to open at the next start, and write the
    /// file.
    pub fn set_vault(&mut self, root: PathBuf) -> Result<()> {
        self.update(|config| config.vault = Some(root))?;
        self.session_vault = None;
        Ok(())
    }

    // ------------------------------------------------------------------------
    pub fn opening(&self) -> Option<&Path> {
        self.config.opening.as_deref()
    }

    // ------------------------------------------------------------------------
    /// Mark `root` as being opened, none once the page has shown it, and
    /// write the file if that changes it.
    pub fn set_opening(&mut self, root: Option<PathBuf>) -> Result<()> {
        if self.config.opening == root {
            return Ok(());
        }
        self.update(|config| config.opening = root)
    }

    // ------------------------------------------------------------------------
    pub fn window(&self) -> Option<WindowState> {
        self.config.window
    }

    // ------------------------------------------------------------------------
    pub fn language(&self) -> Option<&str> {
        self.config.language.as_deref()
    }

    // ------------------------------------------------------------------------
    /// Remember the language of the next start, as `language` writes it,
    /// none for the system's, and write the file.
    pub fn set_language(&mut self, language: Option<String>) -> Result<()> {
        self.update(|config| config.language = language)
    }

    // ------------------------------------------------------------------------
    /// The theme picked; one this version doesn't know is the system's.
    pub fn theme(&self) -> Theme {
        let named = |theme: &Theme| theme.name() == self.config.theme.as_deref();
        let themes = [Theme::Light, Theme::Dark];
        themes.into_iter().find(named).unwrap_or_default()
    }

    // ------------------------------------------------------------------------
    /// Remember `theme`, and write the file.
    pub fn set_theme(&mut self, theme: Theme) -> Result<()> {
        self.update(|config| config.theme = theme.name().map(str::to_string))
    }

    // ------------------------------------------------------------------------
    /// The page's zoom in percent, within its levels whatever the file says.
    pub fn zoom(&self) -> u32 {
        let (least, most) = ZOOM_RANGE;
        self.config.zoom.unwrap_or(100).clamp(least, most)
    }

    // ------------------------------------------------------------------------
    /// Remember the page's zoom, writing the file only if it changed.
    pub fn set_zoom(&mut self, percent: u32) -> Result<()> {
        if self.zoom() == percent {
            return Ok(());
        }
        self.update(|config| config.zoom = (percent != 100).then_some(percent))
    }

    // ------------------------------------------------------------------------
    /// Who the user is (`me`), as the file has it.
    pub fn me(&self) -> &[String] {
        &self.config.me
    }

    // ------------------------------------------------------------------------
    /// Remember `me`, and write the file.
    pub fn set_me(&mut self, me: Vec<String>) -> Result<()> {
        self.update(|config| config.me = me)
    }

    // ------------------------------------------------------------------------
    pub fn prefs(&self) -> &BTreeMap<String, String> {
        &self.config.prefs
    }

    // ------------------------------------------------------------------------
    /// Store the page's preferences as given, and write the file.
    pub fn set_prefs(&mut self, prefs: BTreeMap<String, String>) -> Result<()> {
        self.update(|config| config.prefs = prefs)
    }

    // ------------------------------------------------------------------------
    pub fn set_window(&mut self, state: WindowState) -> Result<()> {
        if self.config.window == Some(state) {
            return Ok(());
        }
        self.update(|config| config.window = Some(state))
    }

    // ------------------------------------------------------------------------
    pub fn take_error(&mut self) -> Option<Error> {
        self.error.take()
    }

    // ------------------------------------------------------------------------
    /// Change the config with `f` and write it; a failed write changes
    /// nothing.
    fn update(&mut self, f: impl FnOnce(&mut AppConfig)) -> Result<()> {
        let mut config = self.config.clone();
        f(&mut config);
        write_yaml(&self.path, &config)?;
        self.config = config;
        Ok(())
    }
}

// ----------------------------------------------------------------------------
/// The config of the last session in `dir`. A config file that can't be
/// parsed is set aside, so the defaults can be used and saved; `Err` means
/// the file is still there and must not be overwritten.
pub fn load_config(dir: &Path) -> Result<ConfigStore> {
    let path = dir.join(CONFIG_FILE);
    match ConfigStore::load_from(&path) {
        Ok(store) => Ok(store),
        Err(err @ Error::Serde { .. }) => {
            log::error!("Can't read {}: {err}", path.display());
            set_aside(dir)?;
            Ok(ConfigStore {
                config: AppConfig::default(),
                path,
                error: Some(err),
                session_vault: None,
                lessons: false,
                session_day: None,
            })
        }
        Err(err) => Err(err),
    }
}

// ----------------------------------------------------------------------------
/// Moves the broken config file in `dir` out of the way. An existing
/// `.broken` file is kept, as it may hold the user's config with a syntax
/// error; the config file is discarded then.
fn set_aside(dir: &Path) -> Result<()> {
    let config_file = dir.join(CONFIG_FILE);
    let broken_file = dir.join(BROKEN_FILE);

    // `fs::rename` replaces an existing target, so check first.
    if broken_file.exists() {
        fs::remove_file(&config_file)?;
        log::warn!(
            "Broken config file {} discarded, keeping {}",
            config_file.display(),
            broken_file.display()
        );
    } else {
        fs::rename(&config_file, &broken_file)?;
        log::warn!("Broken config file moved to {}", broken_file.display());
    }

    Ok(())
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::{env, fs, process};

    use super::*;

    // ------------------------------------------------------------------------
    fn temp_dir(name: &str) -> PathBuf {
        let dir = env::temp_dir().join(format!("avelor-config-{name}-{}", process::id()));
        println!("Temporary directory: {}", dir.display());
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_missing_config_loads_as_the_defaults() {
        let dir = temp_dir("missing");
        let config = load_config(&dir).unwrap();
        assert!(config.error.is_none());
        assert!(config.window().is_none());
        assert!(config.prefs().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_command_lines_vault_is_opened_not_remembered() {
        let dir = temp_dir("session");
        let mut config = load_config(&dir).unwrap();
        config.set_vault(PathBuf::from("last")).unwrap();
        config.set_session_vault(Some(PathBuf::from("named")));
        assert_eq!(config.vault(), Some(Path::new("named")));
        let saved = load_config(&dir).unwrap();
        assert_eq!(saved.vault(), Some(Path::new("last")));

        config.set_vault(PathBuf::from("switched")).unwrap();
        assert_eq!(config.vault(), Some(Path::new("switched")));
        fs::remove_dir_all(&dir).unwrap();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_failed_write_changes_nothing() {
        let dir = temp_dir("unwritable");
        let mut config = load_config(&dir).unwrap();
        config.set_vault(PathBuf::from("last")).unwrap();
        config.set_session_vault(Some(PathBuf::from("named")));
        fs::remove_file(dir.join("config.yaml")).unwrap();
        fs::create_dir(dir.join("config.yaml")).unwrap();

        assert!(config.set_theme(Theme::Dark).is_err());
        assert_eq!(config.theme(), Theme::default());
        assert!(config.set_vault(PathBuf::from("switched")).is_err());
        assert_eq!(config.vault(), Some(Path::new("named")));
        let prefs = BTreeMap::from([("panel".to_string(), "wide".to_string())]);
        assert!(config.set_prefs(prefs).is_err());
        assert!(config.prefs().is_empty());
        fs::remove_dir_all(&dir).unwrap();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_unreadable_config_is_left_in_place() {
        let dir = temp_dir("unreadable");

        // A directory can't be read as a file.
        let config_file = dir.join("config.yaml");
        fs::create_dir(&config_file).unwrap();
        assert!(matches!(load_config(&dir), Err(Error::FileIo { .. })));

        assert!(config_file.exists());
        assert!(!dir.join("config.yaml.broken").exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_broken_config_is_set_aside() {
        let broken_unopened = "window: unopened]\n";
        let broken_unclosed = "window: [unclosed\n";
        let dir = temp_dir("broken");

        let config_file = dir.join("config.yaml");
        let broken_file = dir.join("config.yaml.broken");

        fs::write(&config_file, broken_unopened).unwrap();
        let config = load_config(&dir).unwrap();
        assert!(matches!(config.error, Some(Error::Serde { .. })));
        assert!(config.window().is_none());

        assert!(broken_file.exists());
        assert_eq!(fs::read_to_string(&broken_file).unwrap(), broken_unopened);

        assert!(!config_file.exists());
        fs::write(&config_file, broken_unclosed).unwrap();
        let config = load_config(&dir).unwrap();
        assert!(matches!(config.error, Some(Error::Serde { .. })));
        assert!(config.window().is_none());

        // still the initial broken file
        assert!(broken_file.exists());
        assert_eq!(fs::read_to_string(&broken_file).unwrap(), broken_unopened);

        assert!(!config_file.exists());
        fs::remove_dir_all(&dir).unwrap();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_zoom_is_kept_within_its_levels() {
        let dir = temp_dir("zoom");
        let config_file = dir.join("config.yaml");
        let mut config = load_config(&dir).unwrap();
        assert_eq!(config.zoom(), 100);
        config.set_zoom(100).unwrap();
        assert!(!config_file.exists(), "nothing changed");

        config.set_zoom(125).unwrap();
        assert_eq!(load_config(&dir).unwrap().zoom(), 125);
        config.set_zoom(100).unwrap();
        let text = fs::read_to_string(&config_file).unwrap();
        assert!(!text.contains("zoom"), "{text}");

        for (stored, zoom) in [(0, 25), (9000, 500)] {
            fs::write(&config_file, format!("zoom: {stored}\n")).unwrap();
            assert_eq!(load_config(&dir).unwrap().zoom(), zoom);
        }
        fs::remove_dir_all(&dir).unwrap();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_save_keeps_the_keys_it_doesnt_know() {
        let dir = temp_dir("unknown");
        let config_file = dir.join("config.yaml");
        fs::write(&config_file, "font: 2\nlook:\n  theme: dark\n").unwrap();

        let mut config = load_config(&dir).unwrap();
        let state = WindowState {
            width: 800,
            height: 600,
            maximized: true,
        };
        config.set_window(state).unwrap();

        let text = fs::read_to_string(&config_file).unwrap();
        assert!(text.contains("font: 2"), "{text}");
        assert!(text.contains("theme: dark"), "{text}");
        assert_eq!(load_config(&dir).unwrap().window(), Some(state));
        fs::remove_dir_all(&dir).unwrap();
    }
}
