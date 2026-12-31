//! What reaches a model (vault.md#metadata, assistant.md#context): an
//! entity's classification, and whether the model runs on this PC. The one
//! gate every request to a model asks: the chat's context, the analysis of
//! emails and documents, the reading of attachments and scans.
//!
//! A cloud model gets a `masked` entity's values as placeholders
//! (`with_placeholders`), and the reply shows the vault's values in their
//! place (`fill`): assistant.md#context.

use std::collections::{BTreeMap, HashSet};
use std::net::IpAddr;

use av_llm::Provider;
use av_utils::id::Id;
use av_vault::document::{Document, item_key, item_position};
use av_vault::envelope::Placeholder;
use av_vault::shared::{Classification, ContactRef};
use av_vault::vault::Index;
use serde_yaml_ng::Value;

use crate::texts::Text;

// ----------------------------------------------------------------------------
/// How much of an entity a model gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reach {
    Whole,
    /// Its frontmatter with placeholders for its values, no body.
    Placeholders,
    Nothing,
}

// ----------------------------------------------------------------------------
/// How much of an entity of `class` a model gets, `local` if it runs on
/// this PC: `open` all of it; `masked` all of it on this PC, else its
/// values as placeholders; `local` all of it on this PC only;
/// `sealed` (and a value the app doesn't know) nothing.
pub fn reach(class: &Classification, local: bool) -> Reach {
    match class.rank() {
        0 => Reach::Whole,
        3 => Reach::Nothing,
        _ if local => Reach::Whole,
        1 => Reach::Placeholders,
        _ => Reach::Nothing,
    }
}

// ----------------------------------------------------------------------------
/// The classification of `doc`: its own, else the stricter of its kind's
/// and the vault's `default` (`Envelope::classification`,
/// `vault.md#metadata`).
pub fn class_of(doc: &Document, default: &Classification) -> Classification {
    doc.envelope().map_or_else(
        || default.clone(),
        |envelope| envelope.classification(default),
    )
}

// ----------------------------------------------------------------------------
/// Whether a model, `local` or not, may read all of `doc` (what has no
/// placeholders: an analysis, a reading).
pub fn reads_whole(doc: &Document, default: &Classification, local: bool) -> bool {
    reach(&class_of(doc, default), local) == Reach::Whole
}

// ----------------------------------------------------------------------------
/// The classification `class` in words.
pub fn class_text(class: &Classification) -> Text {
    match class {
        Classification::Open => Text::new("class.open"),
        Classification::Masked => Text::new("class.masked"),
        Classification::Local => Text::new("class.local"),
        Classification::Sealed => Text::new("class.sealed"),
        Classification::Other(other) => Text::new("class.other").arg("name", other.as_str()),
    }
}

// ----------------------------------------------------------------------------
/// What a job tells of the entities its model wasn't given.
pub fn kept_from(n: usize) -> Text {
    Text::new("ai.kept_from").arg("n", n)
}

// ----------------------------------------------------------------------------
/// Whether the `model` of an account of `provider` at `address` runs on
/// this PC: an Ollama at a loopback address, but not one of its cloud tags
/// (`gpt-oss:120b-cloud`), which ollama.com runs.
pub fn is_local(provider: Provider, address: &str, model: &str) -> bool {
    provider == Provider::Ollama && is_loopback(address) && !is_cloud_tag(model)
}

// ----------------------------------------------------------------------------
/// Whether ollama.com runs the `model` of an Ollama account at `address`:
/// one of its cloud tags, or any model at its own address.
pub fn on_ollama_com(address: &str, model: &str) -> bool {
    is_cloud_tag(model) || host_of(address).eq_ignore_ascii_case("ollama.com")
}

// ----------------------------------------------------------------------------
fn host_of(address: &str) -> &str {
    let rest = address.split_once("://").map_or(address, |(_, rest)| rest);
    let authority = rest.split('/').next().unwrap_or_default();
    match authority.strip_prefix('[') {
        Some(v6) => v6.split(']').next().unwrap_or_default(),
        None => authority.split(':').next().unwrap_or_default(),
    }
}

// ----------------------------------------------------------------------------
fn is_loopback(address: &str) -> bool {
    let host = host_of(address);
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

// ----------------------------------------------------------------------------
fn is_cloud_tag(model: &str) -> bool {
    let tag = model.rsplit_once(':').map_or(model, |(_, tag)| tag);
    tag == "cloud" || tag.ends_with("-cloud")
}

// ----------------------------------------------------------------------------
/// The keys of a frontmatter that stay as they are under placeholders:
/// what it is and when, not its personal values.
const KEPT: [&str; 6] = ["title", "date", "tags", "topics", "kind", "type"];

/// The most values one entity gives as placeholders; more, and it is left
/// out instead (a statement's transactions).
const MOST: usize = 60;

/// The placeholders given in one request, by name.
pub type Placeholders = BTreeMap<String, Placeholder>;

// ----------------------------------------------------------------------------
/// `frontmatter` (the entity `entity` named `title`, as a model sees it)
/// with its values as placeholders, each added to `given`; `None`, and
/// nothing added, if it has more than `MOST` of them or a value a
/// placeholder couldn't name back (`fill`): under a key that isn't text or
/// has a dot, tagged, or in a list item whose id another item has too.
pub fn with_placeholders(
    frontmatter: &mut Value,
    entity: Id,
    title: &str,
    given: &mut Placeholders,
) -> Option<()> {
    let mut walk = Walk {
        entity,
        stem: slug(title),
        given,
        named: Placeholders::new(),
        path: Vec::new(),
    };
    walk.value(frontmatter, false)?;
    given.extend(walk.named);
    Some(())
}

// ----------------------------------------------------------------------------
/// One walk of `with_placeholders`: the placeholders named so far, and the
/// path to the value at hand.
struct Walk<'a> {
    entity: Id,
    stem: String,
    given: &'a Placeholders,
    named: Placeholders,
    path: Vec<String>,
}

impl Walk<'_> {
    // ------------------------------------------------------------------------
    /// Each value under `value` a placeholder, but the kept keys at the top
    /// and the ids that name list items (`item_key`).
    fn value(&mut self, value: &mut Value, item: bool) -> Option<()> {
        match value {
            Value::Mapping(map) => {
                for (key, inner) in map.iter_mut() {
                    let key = key.as_str().filter(|key| !key.contains('.'))?;
                    let kept = if self.path.is_empty() {
                        KEPT.contains(&key)
                    } else {
                        item && key == "id" && inner.is_string()
                    };
                    if kept {
                        continue;
                    }
                    self.path.push(key.to_string());
                    self.value(inner, false)?;
                    self.path.pop();
                }
            }
            Value::Sequence(items) => {
                let mut keys = HashSet::new();
                for (i, inner) in items.iter_mut().enumerate() {
                    let key = item_key(inner, i);
                    if !keys.insert(key.clone()) {
                        return None;
                    }
                    self.path.push(key);
                    self.value(inner, true)?;
                    self.path.pop();
                }
            }
            Value::String(_) | Value::Number(_) => *value = self.placeholder()?,
            Value::Tagged(_) => return None,
            Value::Null | Value::Bool(_) => {}
        }
        Some(())
    }

    // ------------------------------------------------------------------------
    /// A placeholder for the value at the path, named by the title and its
    /// key; the name the entity's value at that path already has.
    fn placeholder(&mut self) -> Option<Value> {
        if self.named.len() == MOST {
            return None;
        }
        let path = self.path.join(".");
        let key = self.path.last().map_or("value", String::as_str);
        let base = format!("{}-{}", self.stem, slug(key));
        let taken = |name: &str| {
            let placeholder = self.given.get(name).or(self.named.get(name));
            placeholder.is_some_and(|p| p.entity != self.entity || p.path != path)
        };
        let mut name = base.clone();
        let mut n = 2;
        while taken(&name) {
            name = format!("{base}-{n}");
            n += 1;
        }
        let value = Value::String(format!("{{{name}}}"));
        let extra = Default::default();
        let entity = self.entity;
        self.named.insert(
            name,
            Placeholder {
                entity,
                path,
                extra,
            },
        );
        Some(value)
    }
}

// ----------------------------------------------------------------------------
/// The value at `path` in `value`.
fn value_mut<'a>(value: &'a mut Value, path: &[String]) -> Option<&'a mut Value> {
    let mut at = value;
    for key in path {
        at = match at {
            Value::Mapping(map) => map.get_mut(key.as_str())?,
            Value::Sequence(items) => {
                let i = item_position(items, key)?;
                &mut items[i]
            }
            _ => return None,
        };
    }
    Some(at)
}

// ----------------------------------------------------------------------------
/// Lowercase letters and digits, words joined by dashes.
fn slug(text: &str) -> String {
    let words: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect();
    if words.is_empty() {
        "value".to_string()
    } else {
        words.join("-")
    }
}

// ----------------------------------------------------------------------------
/// The ID documents' numbers in `frontmatter` (the entity `entity` named
/// `title`, a contact) as placeholders for a model off this PC, each named
/// by its holder and its type (`{maya-yahnek-passport-number}`) and added
/// to `given`; their type, country, dates and issuer stay.
pub fn with_id_numbers(frontmatter: &mut Value, entity: Id, title: &str, given: &mut Placeholders) {
    let Some(Value::Sequence(items)) = frontmatter.get_mut("id-documents") else {
        return;
    };
    for (i, item) in items.iter_mut().enumerate() {
        if !item
            .get("number")
            .is_some_and(|n| n.is_string() || n.is_number())
        {
            continue;
        }
        let id_type = item
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or("document");
        let base = format!("{}-{}-number", slug(title), slug(id_type));
        let path = format!("id-documents.{}.number", item_key(item, i));
        let mut name = base.clone();
        let mut n = 2;
        while given
            .get(&name)
            .is_some_and(|p| p.entity != entity || p.path != path)
        {
            name = format!("{base}-{n}");
            n += 1;
        }
        item["number"] = Value::String(format!("{{{name}}}"));
        let extra = Default::default();
        given.insert(
            name,
            Placeholder {
                entity,
                path,
                extra,
            },
        );
    }
}

// ----------------------------------------------------------------------------
/// `text` with each placeholder of `placeholders` it names in braces
/// replaced by the vault's value now; one whose value is gone stays.
pub fn fill(text: &str, placeholders: &Placeholders, index: &Index) -> String {
    if placeholders.is_empty() || !text.contains('{') {
        return text.to_string();
    }
    let mut out = text.to_string();
    for (name, placeholder) in placeholders {
        let token = format!("{{{name}}}");
        if !out.contains(&token) {
            continue;
        }
        if let Some(value) = value_of(index, placeholder) {
            out = out.replace(&token, &value);
        }
    }
    out
}

// ----------------------------------------------------------------------------
/// The value `placeholder` names, as text: a transaction's as the agent's
/// rows give it (`agent::money`), a contact's title, any other as it is.
fn value_of(index: &Index, placeholder: &Placeholder) -> Option<String> {
    let doc = index.entry(&placeholder.entity)?.doc();
    if let Some(path) = placeholder.path.strip_prefix("statement.transactions.")
        && let Some(text) = transaction_value(index, doc, path)
    {
        return Some(text);
    }
    let envelope = doc.envelope()?;
    let mut value = serde_yaml_ng::to_value(envelope).ok()?;
    let path: Vec<String> = placeholder.path.split('.').map(str::to_string).collect();
    match value_mut(&mut value, &path)? {
        Value::String(s) => match ContactRef::parse(s) {
            ContactRef::Id(id) => index.get(&id).map(|contact| contact.title().to_string()),
            ContactRef::Name(name) => Some(name),
        },
        Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

// ----------------------------------------------------------------------------
/// A transaction's amount with two decimals and its account's currency, its
/// date as its day; `path` is its id and the key.
fn transaction_value(index: &Index, doc: &Document, path: &str) -> Option<String> {
    let (id, key) = path.split_once('.')?;
    let statement = doc.roles().statement.as_ref()?;
    let mut transactions = statement.transactions.iter();
    let tx = transactions.find(|tx| tx.id.is_some_and(|tx| tx.to_string() == id))?;
    match key {
        "amount" => {
            let currency = crate::bank_accounts::currency_of(index, statement.account);
            Some(crate::bank_accounts::money_text(tx.cents()?, &currency))
        }
        "date" => Some(tx.day()?.as_iso8601()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    // ------------------------------------------------------------------------
    #[test]
    fn a_classification_reaches_as_far_as_it_says() {
        let all = [
            Classification::Open,
            Classification::Masked,
            Classification::Local,
            Classification::Sealed,
            Classification::Other("secret".into()),
        ];
        let local: Vec<Reach> = all.iter().map(|c| reach(c, true)).collect();
        let cloud: Vec<Reach> = all.iter().map(|c| reach(c, false)).collect();
        use Reach::*;
        assert_eq!(local, [Whole, Whole, Whole, Nothing, Nothing]);
        assert_eq!(cloud, [Whole, Placeholders, Nothing, Nothing, Nothing]);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_model_is_local_on_a_loopback_ollama_but_never_a_cloud_tag() {
        let ollama = Provider::Ollama;
        assert!(is_local(ollama, "http://localhost:11434", "qwen3:8b"));
        assert!(is_local(ollama, "http://127.0.0.1:11434/", "llama3"));
        assert!(is_local(ollama, "http://[::1]:11434", "llama3"));
        assert!(!is_local(
            ollama,
            "http://localhost:11434",
            "gpt-oss:120b-cloud"
        ));
        assert!(!is_local(ollama, "http://localhost:11434", "kimi-k2:cloud"));
        assert!(!is_local(ollama, "http://192.168.1.20:11434", "llama3"));
        assert!(!is_local(ollama, "https://ollama.com", "llama3"));
        assert!(!is_local(
            Provider::OpenAi,
            "http://localhost:8080",
            "gpt-5"
        ));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn ollama_com_runs_its_cloud_tags_and_what_is_at_its_address() {
        assert!(on_ollama_com(
            "http://localhost:11434",
            "gpt-oss:120b-cloud"
        ));
        assert!(on_ollama_com("https://ollama.com", "gpt-oss:120b"));
        assert!(!on_ollama_com("http://localhost:11434", "qwen3:8b"));
        assert!(!on_ollama_com("http://192.168.1.20:11434", "qwen3:8b"));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn values_become_placeholders_and_the_title_stays() {
        let entity = Id::generate();
        let mut fm: Value = serde_yaml_ng::from_str(
            "title: Checking\ndate: 2026-01-01\ntopics: [Flat]\nbank-account:\n  iban: DE89 3704\n  bank: Volksbank\n  open: true\n",
        )
        .unwrap();
        let mut given = Placeholders::new();
        with_placeholders(&mut fm, entity, "Checking", &mut given).unwrap();
        let text = serde_yaml_ng::to_string(&fm).unwrap();
        assert!(text.contains("title: Checking"), "{text}");
        assert!(text.contains("topics:\n- Flat"), "{text}");
        assert!(text.contains("iban: '{checking-iban}'"), "{text}");
        assert!(text.contains("bank: '{checking-bank}'"), "{text}");
        assert!(text.contains("open: true"), "{text}");
        assert_eq!(
            given["checking-iban"],
            Placeholder {
                entity,
                path: "bank-account.iban".into(),
                extra: Default::default(),
            }
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_id_documents_number_becomes_a_placeholder_named_by_holder_and_type() {
        let entity = Id::generate();
        let mut fm: Value = serde_yaml_ng::from_str(
            "title: Maya Yahnek\ncontact:\n  email: [maya@example.com]\nid-documents:\n- id: p1\n  type: passport\n  number: C4X9\n  expiry: 2027-07-12\n- type: passport\n  number: X1\n",
        )
        .unwrap();
        let mut given = Placeholders::new();
        with_id_numbers(&mut fm, entity, "Maya Yahnek", &mut given);
        let text = serde_yaml_ng::to_string(&fm).unwrap();
        assert!(
            text.contains("number: '{maya-yahnek-passport-number}'"),
            "{text}"
        );
        assert!(
            text.contains("expiry: 2027-07-12") && text.contains("maya@example.com"),
            "{text}"
        );
        assert_eq!(
            given["maya-yahnek-passport-number"].path,
            "id-documents.p1.number"
        );
        assert_eq!(
            given["maya-yahnek-passport-number-2"].path,
            "id-documents.1.number"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_list_item_is_named_by_its_id_and_too_many_values_are_none() {
        let entity = Id::generate();
        let mut fm: Value =
            serde_yaml_ng::from_str("items:\n- id: a1\n  number: '1'\n- number: '2'\n").unwrap();
        let mut given = Placeholders::new();
        with_placeholders(&mut fm, entity, "List", &mut given).unwrap();
        assert_eq!(given["list-number"].path, "items.a1.number");
        assert_eq!(given["list-number-2"].path, "items.1.number");
        let many = (0..=MOST)
            .map(|i| format!("k{i}: v"))
            .collect::<Vec<_>>()
            .join("\n");
        let mut fm: Value = serde_yaml_ng::from_str(&many).unwrap();
        assert!(with_placeholders(&mut fm, entity, "Many", &mut Placeholders::new()).is_none());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_entity_with_a_value_a_placeholder_cant_name_is_left_out() {
        let entity = Id::generate();
        let cases = [
            "k: v\nnotes:\n  2024: PIN 1234\n",
            "k: v\npassport: !number X123\n",
            "k: v\nbank.iban: DE89 3704\n",
            "k: v\nitems:\n- id: a\n  pin: '1'\n- id: a\n  pin: '2'\n",
            "k: v\nitems:\n- id: '1'\n  pin: '1'\n- pin: '2'\n",
        ];
        for yaml in cases {
            let mut fm: Value = serde_yaml_ng::from_str(yaml).unwrap();
            let mut given = Placeholders::new();
            let named = with_placeholders(&mut fm, entity, "Odd", &mut given);
            assert!(named.is_none() && given.is_empty(), "{yaml}");
        }
        let mut fm: Value = serde_yaml_ng::from_str("passport:\n  id: X123\n").unwrap();
        let mut given = Placeholders::new();
        with_placeholders(&mut fm, entity, "Maya", &mut given).unwrap();
        assert_eq!(given["maya-id"].path, "passport.id");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_contact_fills_in_by_its_title() {
        const MAYA: &str = "01a0e1cc-a24c-7490-82fe-e75669985b70";
        const LETTER: &str = "01a0e1cc-a24c-7490-82fe-e75669985b71";
        let files = [
            (
                "Contacts/maya.ct.yaml",
                format!("title: Maya Yahnek\ncontact: {{}}\navelor:\n  id: {MAYA}\n"),
            ),
            (
                "Documents/letter.md",
                format!(
                    "---\ntitle: Letter\ndocument:\n  sender: '@{MAYA}'\navelor:\n  id: {LETTER}\n---\n"
                ),
            ),
        ];
        let h = Harness::with_vault("fill-contact", &files);
        let index = h.app.vault.index();
        let entity = Id::parse(LETTER).unwrap();
        let envelope = index.get(&entity).unwrap().envelope().unwrap();
        let mut fm = serde_yaml_ng::to_value(envelope).unwrap();
        fm.as_mapping_mut().unwrap().remove("id");
        let mut given = Placeholders::new();
        with_placeholders(&mut fm, entity, "Letter", &mut given).unwrap();
        assert_eq!(
            fill("From {letter-sender}.", &given, index),
            "From Maya Yahnek."
        );
    }
}
