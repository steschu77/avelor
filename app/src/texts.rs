//! The app's texts in the user's language (`localization.md`): the catalogs
//! the build checked and wrote (`build.rs`), the language a run shows, the
//! texts the host shows or writes itself, and those it gives the page.

use std::sync::OnceLock;

use av_utils::datetime::Date;
use serde::Serialize;
use serde_json::{Map, Value};

use crate::embedded;

// ----------------------------------------------------------------------------
/// A language's catalog, its texts over English's, as compressed JSON
/// (`read`). A formal one has only the texts that differ from its language's.
/// `form` is how it addresses the user as the language itself calls it ("du",
/// "Sie"), `says` a sentence in that form.
pub struct Catalog {
    pub language: &'static str,
    pub formal: bool,
    form: &'static str,
    says: &'static str,
    json: &'static [u8],
}

include!(concat!(env!("OUT_DIR"), "/texts.rs"));

// ----------------------------------------------------------------------------
/// The language a run shows: its catalog, its tag with the system's
/// region for it (`de-AT`), which the page's dates and numbers and the web
/// view follow, and how it addresses the user.
pub struct Locale {
    pub catalog: &'static Catalog,
    pub tag: String,
    pub address: Address,
}

// ----------------------------------------------------------------------------
/// How the texts address the user, as the config's `language` says after
/// its tag (`de, informal`): informally ("du", "tú"), or formally where the
/// language has a formal catalog (`de.formal.json`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Address {
    Informal,
    Formal,
}

/// The config's `language` that is the system's, to say how it addresses the
/// user (`system, formal`); no catalog has it.
const SYSTEM: &str = "system";

static LOCALE: OnceLock<Locale> = OnceLock::new();
/// The system's languages, the first first (`init`).
static LANGUAGES: OnceLock<Vec<String>> = OnceLock::new();

// ----------------------------------------------------------------------------
/// A language to pick (`settings.rs`): the forms its texts address the user
/// in, the informal one first, none where the language has one.
#[derive(Serialize)]
pub struct Language {
    pub id: &'static str,
    forms: Vec<Form>,
}

// ----------------------------------------------------------------------------
#[derive(Serialize)]
struct Form {
    name: &'static str,
    says: &'static str,
}

// ----------------------------------------------------------------------------
/// Choose the run's language, once, at the start: `configured`, the
/// config's `language`, if a catalog has it, else the first of `system`, the
/// system's, that one has (`localization.md#language`). Once chosen, it stays.
pub fn init(configured: Option<&str>, system: Vec<String>) {
    let system = LANGUAGES.get_or_init(|| system);
    LOCALE.get_or_init(|| {
        let locale = choose(configured, system);
        log::info!(
            "Language: {} ({}), {:?}",
            locale.tag,
            locale.catalog.language,
            locale.address
        );
        locale
    });
}

// ----------------------------------------------------------------------------
/// The run's language; English in the tests, which don't call `init`.
pub fn locale() -> &'static Locale {
    LOCALE.get_or_init(|| choose(None, &[]))
}

// ----------------------------------------------------------------------------
/// The languages of the catalogs, English first.
pub fn languages() -> Vec<Language> {
    let informal = CATALOGS.iter().filter(|catalog| !catalog.formal);
    informal.map(|catalog| language(catalog.language)).collect()
}

// ----------------------------------------------------------------------------
fn language(id: &'static str) -> Language {
    let catalogs = CATALOGS.iter().filter(|catalog| catalog.language == id);
    let mut forms: Vec<Form> = catalogs
        .map(|catalog| Form {
            name: catalog.form,
            says: catalog.says,
        })
        .collect();
    if forms.len() < 2 {
        forms.clear();
    }
    Language { id, forms }
}

// ----------------------------------------------------------------------------
/// The language the system's take.
pub fn system() -> &'static str {
    choose(None, LANGUAGES.get().map_or(&[], Vec::as_slice))
        .catalog
        .language
}

// ----------------------------------------------------------------------------
/// The language `configured`, the config's `language`, picks, none where it
/// is the system's, and how it addresses the user.
pub fn picked(configured: Option<&str>) -> (Option<&'static str>, Address) {
    let (tag, address) = parsed(configured);
    let language = tag.map(|tag| primary(&normalized(tag)));
    let mut catalogs = CATALOGS.iter();
    let catalog = catalogs.find(|catalog| Some(catalog.language) == language.as_deref());
    (catalog.map(|catalog| catalog.language), address)
}

// ----------------------------------------------------------------------------
/// The config's `language` that picks `language`, none for the system's, and
/// addresses the user as `address`. `before`, what it was, keeps its region
/// (`de-CH`) while the language stays.
pub fn configured(
    before: Option<&str>,
    language: Option<&str>,
    address: Address,
) -> Option<String> {
    let kept = parsed(before).0.filter(|_| picked(before).0 == language);
    let tag = language.map(|language| kept.unwrap_or(language));
    match address {
        Address::Formal => Some(format!("{}, formal", tag.unwrap_or(SYSTEM))),
        Address::Informal => tag.map(str::to_string),
    }
}

// ----------------------------------------------------------------------------
/// The text of `key` in the run's language, one the host shows or writes
/// itself; the build checked that every language has it, plain.
pub fn text(key: &'static str) -> &'static str {
    texts().get(key).and_then(Value::as_str).unwrap_or(key)
}

// ----------------------------------------------------------------------------
/// The run's texts, read once.
fn texts() -> &'static Map<String, Value> {
    static TEXTS: OnceLock<Map<String, Value>> = OnceLock::new();
    TEXTS.get_or_init(|| read(locale().catalog))
}

// ----------------------------------------------------------------------------
/// The texts of `catalog`, a formal one's over its language's: a key's text
/// is replaced whole, as the build does it (`av_bundle::texts`,
/// `Catalog::over`).
fn read(catalog: &Catalog) -> Map<String, Value> {
    let own = |catalog: &Catalog| -> Map<String, Value> {
        serde_json::from_str(&embedded::text(catalog.json)).unwrap_or_default()
    };
    let mut catalogs = CATALOGS.iter();
    let base = catalogs.find(|c| catalog.formal && !c.formal && c.language == catalog.language);
    let mut texts = base.map(own).unwrap_or_default();
    texts.extend(own(catalog));
    texts
}

// ----------------------------------------------------------------------------
/// The run's texts as the page reads them (`core/text.js`): one JSON object.
pub fn json() -> String {
    serde_json::to_string(texts()).unwrap_or_else(|_| "{}".to_string())
}

// ----------------------------------------------------------------------------
/// The text of `key` as a data file of the app names it (a blueprint's
/// words, `blueprints.rs`), whose keys the build reads from the file.
pub fn of(key: &str) -> String {
    texts()
        .get(key)
        .and_then(Value::as_str)
        .unwrap_or(key)
        .to_string()
}

// ----------------------------------------------------------------------------
/// `text`'s text of `key` with its placeholders filled in from `args`.
pub fn filled(key: &'static str, args: &[(&str, &str)]) -> String {
    let mut text = text(key).to_string();
    for (name, value) in args {
        text = text.replace(&format!("{{{name}}}"), value);
    }
    text
}

// ----------------------------------------------------------------------------
/// `date` for a text's placeholder: the page writes it as the locale does
/// (`core/text.js`), the host as ISO 8601.
pub fn date(date: Date) -> Value {
    serde_json::json!({ "date": date.as_iso8601() })
}

// ----------------------------------------------------------------------------
/// `amount` in `currency`, an ISO code, for a text's placeholder: the page
/// writes it as the locale writes money.
pub fn money(amount: f64, currency: &str) -> Value {
    serde_json::json!({ "amount": amount, "currency": currency })
}

// ----------------------------------------------------------------------------
/// A text the page shows in its language (`localization.md#host-texts`):
/// a key of the catalogs and what its placeholders are given, each a
/// string, a number or a text itself. The page gets `{key, args}`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Text {
    pub key: &'static str,
    #[serde(skip_serializing_if = "Map::is_empty")]
    pub args: Map<String, Value>,
}

impl Text {
    // ------------------------------------------------------------------------
    pub fn new(key: &'static str) -> Text {
        Text {
            key,
            args: Map::new(),
        }
    }

    // ------------------------------------------------------------------------
    /// The text with `value` for its placeholder `{name}`.
    pub fn arg(mut self, name: &str, value: impl Into<Value>) -> Text {
        self.args.insert(name.to_string(), value.into());
        self
    }

    // ------------------------------------------------------------------------
    /// The text in the run's language, for what the host writes into the
    /// vault itself: its placeholders filled in, a text given rendered too,
    /// a count's form `one` for 1 and `other` else.
    pub fn render(&self) -> String {
        rendered(self.key, &self.args)
    }
}

// ----------------------------------------------------------------------------
/// The text of `key` with `args`, as `Text::render` writes it.
pub(crate) fn rendered(key: &str, args: &Map<String, Value>) -> String {
    let form = match args.get("n").and_then(Value::as_u64) {
        Some(1) => "one",
        _ => "other",
    };
    let text = match texts().get(key) {
        Some(Value::String(text)) => text.as_str(),
        Some(Value::Object(forms)) => {
            let text = forms.get(form).or_else(|| forms.get("other"));
            text.and_then(Value::as_str).unwrap_or(key)
        }
        _ => key,
    };
    let mut out = text.to_string();
    for (name, value) in args {
        let value = match value {
            Value::String(value) => value.clone(),
            Value::Object(text) => match (text.get("key"), text.get("args"), text.get("date")) {
                (Some(Value::String(key)), Some(Value::Object(args)), _) => rendered(key, args),
                (Some(Value::String(key)), ..) => rendered(key, &Map::new()),
                (.., Some(Value::String(date))) => date.clone(),
                _ => match (
                    text.get("amount").and_then(Value::as_f64),
                    text.get("currency"),
                ) {
                    (Some(amount), Some(Value::String(currency))) if currency == "USD" => {
                        format!("${amount:.2}")
                    }
                    (Some(amount), Some(Value::String(currency))) => {
                        format!("{amount:.2} {currency}")
                    }
                    _ => value.to_string(),
                },
            },
            value => value.to_string(),
        };
        out = out.replace(&format!("{{{name}}}"), &value);
    }
    out
}

impl From<Text> for Value {
    // ------------------------------------------------------------------------
    fn from(text: Text) -> Value {
        serde_json::to_value(text).unwrap_or_default()
    }
}

/// For the log: the key and what it is given.
impl std::fmt::Display for Text {
    // ------------------------------------------------------------------------
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        write!(f, "{}", self.key)?;
        if !self.args.is_empty() {
            write!(f, " {}", Value::Object(self.args.clone()))?;
        }
        Ok(())
    }
}

// ----------------------------------------------------------------------------
/// The language of `configured`, else of the first of the `system`'s
/// languages a catalog has, else English. A configured language without a
/// region takes the system's for it.
fn choose(configured: Option<&str>, system: &[String]) -> Locale {
    let (configured, address) = parsed(configured);
    let catalog_of = |tag: &str| {
        let language = primary(tag);
        let of = |formal| {
            let mut catalogs = CATALOGS.iter();
            catalogs.find(|c| c.language == language && c.formal == formal)
        };
        match address {
            Address::Formal => of(true).or_else(|| of(false)),
            Address::Informal => of(false),
        }
    };
    let system: Vec<String> = system.iter().map(|tag| normalized(tag)).collect();
    if let Some(tag) = configured.map(normalized) {
        if let Some(catalog) = catalog_of(&tag) {
            let regional = system
                .iter()
                .find(|system| primary(system) == catalog.language && system.contains('-'));
            let tag = match regional {
                Some(regional) if !tag.contains('-') => regional.clone(),
                _ => tag,
            };
            return Locale {
                catalog,
                tag,
                address,
            };
        }
    }
    for tag in system {
        if let Some(catalog) = catalog_of(&tag) {
            return Locale {
                catalog,
                tag,
                address,
            };
        }
    }
    let catalog = catalog_of("en").expect("the catalogs have English");
    Locale {
        catalog,
        tag: "en".to_string(),
        address,
    }
}

// ----------------------------------------------------------------------------
/// The config's `language` in its parts: the tag, and how it addresses the
/// user.
fn parsed(configured: Option<&str>) -> (Option<&str>, Address) {
    match configured.map(|c| c.split_once(',')) {
        Some(Some((tag, address))) if address.trim().eq_ignore_ascii_case("formal") => {
            (Some(tag), Address::Formal)
        }
        Some(Some((tag, _))) => (Some(tag), Address::Informal),
        _ => (configured, Address::Informal),
    }
}

// ----------------------------------------------------------------------------
/// `tag` as BCP 47 writes it: `de_AT.UTF-8` is `de-AT`; letters, digits and
/// hyphens only, as it goes into the page's `lang`.
fn normalized(tag: &str) -> String {
    let tag = tag.split(['.', '@']).next().unwrap_or_default();
    let tag = tag.replace('_', "-");
    tag.chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == '-')
        .collect()
}

// ----------------------------------------------------------------------------
/// The language of `tag`, lowercase: `de` of `de-AT`.
fn primary(tag: &str) -> String {
    let language = tag.split('-').next().unwrap_or_default();
    language.to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    fn tags(tags: &[&str]) -> Vec<String> {
        tags.iter().map(|tag| tag.to_string()).collect()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_system_s_first_language_with_a_catalog_is_shown() {
        let locale = choose(None, &tags(&["fy-NL", "de-AT", "en-US"]));
        assert_eq!(locale.catalog.language, "de");
        assert_eq!(locale.tag, "de-AT");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_configured_language_comes_first_with_the_system_s_region() {
        let locale = choose(Some("es"), &tags(&["de-DE", "es-MX"]));
        assert_eq!(locale.catalog.language, "es");
        assert_eq!(locale.tag, "es-MX");

        let locale = choose(Some("de-CH"), &tags(&["de-DE"]));
        assert_eq!(locale.tag, "de-CH");

        let locale = choose(Some("de"), &tags(&["en-US"]));
        assert_eq!(locale.tag, "de");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_system_s_language_may_be_taken_formally() {
        let locale = choose(Some("system, formal"), &tags(&["fy-NL", "de-AT"]));
        assert_eq!(
            (locale.tag.as_str(), locale.catalog.formal),
            ("de-AT", true)
        );
        let locale = choose(Some("system, formal"), &tags(&["en-US"]));
        assert_eq!(
            (locale.tag.as_str(), locale.catalog.formal),
            ("en-US", false)
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_the_config_picks_is_a_catalog_s_language() {
        assert_eq!(picked(Some("de-AT, formal")), (Some("de"), Address::Formal));
        assert_eq!(picked(Some("ES")), (Some("es"), Address::Informal));
        assert_eq!(picked(Some("system, formal")), (None, Address::Formal));
        assert_eq!(picked(Some("tlh, informal")), (None, Address::Informal));
        assert_eq!(picked(None), (None, Address::Informal));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_language_picked_keeps_the_region_it_had() {
        let of = configured;
        let (formal, informal) = (Address::Formal, Address::Informal);
        let de = Some("de");
        assert_eq!(of(Some("de-CH"), de, formal).unwrap(), "de-CH, formal");
        assert_eq!(of(Some("de-CH, formal"), de, informal).unwrap(), "de-CH");
        assert_eq!(of(Some("de-CH"), Some("es"), formal).unwrap(), "es, formal");
        assert_eq!(of(Some("tlh"), None, informal), None);
        assert_eq!(of(Some("tlh"), None, formal).unwrap(), "system, formal");
        assert_eq!(of(None, None, informal), None);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_language_without_a_catalog_falls_back() {
        let locale = choose(Some("tlh"), &tags(&["C", "fy-NL"]));
        assert_eq!(locale.catalog.language, "en");
        assert_eq!(locale.tag, "en");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_configured_language_may_say_how_it_addresses_the_user() {
        let locale = choose(Some("de, informal"), &tags(&["de-AT"]));
        assert_eq!(
            (locale.tag.as_str(), locale.address),
            ("de-AT", Address::Informal)
        );
        assert!(!locale.catalog.formal);
        let locale = choose(Some("es,formal"), &[]);
        assert_eq!(
            (locale.catalog.language, locale.address),
            ("es", Address::Formal)
        );
        assert!(locale.catalog.formal);
        assert_eq!(choose(Some("de"), &[]).address, Address::Informal);
        let english = choose(Some("en, formal"), &[]);
        assert_eq!(
            (english.catalog.language, english.catalog.formal),
            ("en", false)
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn linux_s_names_are_read_as_tags() {
        let locale = choose(None, &tags(&["de_AT.UTF-8", "de_AT", "de", "C"]));
        assert_eq!(locale.tag, "de-AT");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_host_s_texts_are_the_language_s() {
        assert_eq!(locale().catalog.language, "en");
        assert!(text("start.failed").starts_with("Avelor could not start."));
        let de = choose(Some("de"), &[]);
        let texts = read(de.catalog);
        assert!(
            texts["start.failed"]
                .as_str()
                .unwrap()
                .starts_with("Avelor konnte nicht")
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_catalog_reads_as_the_build_lays_it_over() {
        use av_bundle::texts::Catalog as Source;
        let source = |name: &str| {
            let path = format!("{}/texts/{name}.json", env!("CARGO_MANIFEST_DIR"));
            Source::parse(name, &std::fs::read_to_string(path).unwrap()).unwrap()
        };
        let english = source("en");
        for catalog in CATALOGS {
            let mut whole = source(catalog.language).over(&english);
            if catalog.formal {
                whole = source(&format!("{}.formal", catalog.language)).over(&whole);
            }
            let whole: Map<String, Value> = serde_json::from_str(&whole.to_json()).unwrap();
            assert!(read(catalog) == whole, "{}", catalog.language);
        }
    }
}
