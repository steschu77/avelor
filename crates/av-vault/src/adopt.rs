//! A file not imported yet made an entity (import.md#notes): what becomes of
//! its frontmatter ([`Document::adoption`]), and writing it
//! ([`Index::import_note`]).

use av_utils::error::{Error, Result};
use av_utils::id::Id;
use serde_yaml_ng::{Mapping, Value};

use crate::document::{Document, FileFormat, split_markdown};
use crate::envelope::{Bare, Envelope, Source};
use crate::vault::{Changes, Index, Refresh, SaveOutcome};

// ----------------------------------------------------------------------------
/// What the import makes of a file.
#[derive(Debug)]
pub struct Adoption {
    envelope: Envelope,
    /// The keys that stay, or whose values do.
    pub keeps: Vec<String>,
    /// The keys it drops: Avelor uses them, and their values don't fit or
    /// may mean something else.
    pub drops: Vec<String>,
    /// Whether the file was Avelor's before: it has a source (`via`), so its
    /// keys mean what they do there.
    pub own: bool,
}

// ----------------------------------------------------------------------------
/// Whether `value` says nothing, so that leaving it out loses nothing.
fn is_empty(value: &Value) -> bool {
    match value {
        Value::Null => true,
        Value::String(text) => text.trim().is_empty(),
        Value::Sequence(items) => items.is_empty(),
        Value::Mapping(map) => map.is_empty(),
        _ => false,
    }
}

// ----------------------------------------------------------------------------
/// A key as text; `None` for a list or a map.
fn key_text(key: &Value) -> Option<String> {
    match key {
        Value::Null => Some("null".to_string()),
        Value::Bool(key) => Some(key.to_string()),
        Value::Number(key) => Some(key.to_string()),
        Value::String(key) => Some(key.clone()),
        _ => None,
    }
}

// ----------------------------------------------------------------------------
/// An envelope of `key` alone.
fn read_alone(key: &str, value: &Value) -> Option<Envelope> {
    let map = Mapping::from_iter([(key.into(), value.clone())]);
    serde_yaml_ng::from_value(Value::Mapping(map)).ok()
}

impl Document {
    // ------------------------------------------------------------------------
    /// What the import makes of the file (import.md#notes), or why it can't
    /// import it; `None` for a file that isn't to be imported.
    pub fn adoption(&self) -> Option<std::result::Result<Adoption, String>> {
        let head = self.envelope()?.foreign.as_deref()?;
        let text = format!("{head}{}", self.content());
        let yaml = match self.format() {
            FileFormat::Markdown => split_markdown(&text).0.unwrap_or_default(),
            FileFormat::YAML => &text,
        };
        Some(self.adopted_from(yaml))
    }

    // ------------------------------------------------------------------------
    fn adopted_from(&self, yaml: &str) -> std::result::Result<Adoption, String> {
        let map = match serde_yaml_ng::from_str(yaml).map_err(|e| e.to_string())? {
            Value::Mapping(map) => map,
            Value::Null => Mapping::new(),
            // Lines between two rules, a part of the text.
            _ if self.format() == FileFormat::Markdown => Mapping::new(),
            _ => return Err("not a map of keys".to_string()),
        };
        let fits = Envelope::foreign(yaml).unwrap_or_default();
        let via = map.get("via").and_then(|via| read_alone("via", via));
        let own = via.is_some_and(|envelope| envelope.source.is_some());

        let mut kept = Mapping::new();
        let (mut keeps, mut drops) = (Vec::new(), Vec::new());
        for (key, value) in &map {
            let key = key_text(key).ok_or("a key that is a list or a map")?;
            let read = read_alone(&key, value);
            let unknown = |envelope: &Envelope| envelope.extra.contains_key(&key);
            let stays = match key.as_str() {
                // As the file is shown already.
                "title" if fits.title.is_some() => {
                    keeps.push(key);
                    continue;
                }
                "tags" if !fits.labels.is_empty() => {
                    let all = value.as_sequence().map_or(1, Vec::len);
                    let list = if fits.labels.len() < all {
                        &mut drops
                    } else {
                        &mut keeps
                    };
                    list.push(key);
                    continue;
                }
                "title" | "tags" | "avelor" => false,
                "date" => read.is_some(),
                _ => read.is_some_and(|envelope| own || unknown(&envelope)),
            };
            if stays {
                kept.insert(key.as_str().into(), value.clone());
                keeps.push(key);
            } else if !is_empty(value) {
                drops.push(key);
            }
        }

        let read = serde_yaml_ng::from_value(Value::Mapping(kept));
        let mut envelope: Envelope = read.map_err(|e| e.to_string())?;
        envelope.id = Some(self.id());
        envelope.title = Some(self.title().to_string()).filter(|title| !title.is_empty());
        envelope.labels = fits.labels;
        if !own {
            envelope.source = Some(Source::File(Bare::default()));
            envelope.rename = Some(false);
        }
        Ok(Adoption {
            envelope,
            keeps,
            drops,
            own,
        })
    }

    // ------------------------------------------------------------------------
    /// Make the file what its import makes of it.
    fn adopt(&mut self, adoption: Adoption) {
        let content = match self.format() {
            FileFormat::Markdown => self.content().to_string(),
            // Its text, shown whole until now, is the frontmatter.
            FileFormat::YAML => String::new(),
        };
        self.restore((Some(adoption.envelope), content));
    }
}

impl Index {
    // ------------------------------------------------------------------------
    /// Import the file `id` where it is (import.md#notes). One that changed
    /// on disk since it was read isn't written but taken in, as what was
    /// said of its keys may not hold any more: `Unchanged`.
    pub fn import_note(&mut self, id: &Id, changes: &mut Changes) -> Result<SaveOutcome> {
        let entry = self.exact(id).ok_or(Error::NotFound)?;
        if !entry.is_importable() {
            return Err(Error::NotWritable {
                path: entry.local().to_path_buf(),
            });
        }
        match self.refresh(id, changes)? {
            Refresh::Unchanged => {}
            Refresh::TakenIn(_) => return Ok(SaveOutcome::Unchanged),
            Refresh::Conflict => return Ok(SaveOutcome::Conflict(*id)),
        }
        let adoption = self.exact(id).and_then(|entry| entry.doc().adoption());
        let adoption = adoption
            .ok_or(Error::NotFound)?
            .map_err(|msg| Error::InvalidData { msg })?;
        self.update(id, changes, |doc| doc.adopt(adoption))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "01a06d07-2b70-708c-9c71-7ddfaa46c0f5";

    // ------------------------------------------------------------------------
    fn note(yaml: &str) -> Document {
        let text = format!("---\n{yaml}---\n# Head\n");
        Document::load(text, FileFormat::Markdown).named_by_file("Note")
    }

    // ------------------------------------------------------------------------
    /// The file `doc` once it is imported, without its `avelor` block, and
    /// the keys that are dropped.
    fn imported(mut doc: Document) -> (String, String) {
        let adoption = doc.adoption().unwrap().unwrap();
        let drops = adoption.drops.join(" ");
        doc.adopt(adoption);
        let text = doc.save().unwrap();
        let again = Document::load(text.clone(), doc.format());
        assert!(!again.is_foreign() && again.error().is_none(), "{text}");
        assert_eq!(again.id(), doc.id());
        let (front, _) = text.split_once("avelor:\n").unwrap();
        (front.trim_start_matches("---\n").to_string(), drops)
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_key_stays_or_is_dropped() {
        for (yaml, front, drops) in [
            // What says the same everywhere.
            ("title: Own\n", "title: Own\nvia: file\n", ""),
            (
                "date: 2024-05-01\n",
                "title: Note\ndate: 2024-05-01\nvia: file\n",
                "",
            ),
            (
                "tags: travel\n",
                "title: Note\ntags:\n- travel\nvia: file\n",
                "",
            ),
            // What Avelor doesn't know.
            (
                "project: Kitchen\n",
                "title: Note\nproject: Kitchen\nvia: file\n",
                "",
            ),
            (
                "created: 2024-05-01\n",
                "title: Note\ncreated: 2024-05-01\nvia: file\n",
                "",
            ),
            (
                "id: 42\naliases:\n",
                "title: Note\naliases: null\nid: 42\nvia: file\n",
                "",
            ),
            ("2024: a\n", "title: Note\n'2024': a\nvia: file\n", ""),
            // What it uses for something else, whether it would fit or not.
            ("topic: Kitchen\n", "title: Note\nvia: file\n", "topic"),
            ("task: {status: open}\n", "title: Note\nvia: file\n", "task"),
            (
                "via: Berlin\nemail: me@x.com\n",
                "title: Note\nvia: file\n",
                "via email",
            ),
            ("date: May 2024\n", "title: Note\nvia: file\n", "date"),
            (
                "title: [a]\ntags: [a, [b]]\n",
                "title: Note\ntags:\n- a\nvia: file\n",
                "title tags",
            ),
            // Nothing is lost.
            (
                "task:\ntags: []\ndate: ''\n",
                "title: Note\nvia: file\n",
                "",
            ),
        ] {
            let (got, dropped) = imported(note(yaml));
            assert_eq!((got.as_str(), dropped.as_str()), (front, drops), "{yaml}");
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn with_a_source_the_keys_are_avelors() {
        let yaml = format!("topics: {ID}\nevent: soon\ntask:\n  status: open\nvia: created\n");
        let doc = note(&yaml);
        assert!(doc.adoption().unwrap().unwrap().own);
        let (front, drops) = imported(doc);
        let want = format!("title: Note\ntopics: {ID}\ntask:\n  status: open\nvia: created\n");
        assert_eq!((front, drops.as_str()), (want, "event"));
        assert!(!note("via: Berlin\n").adoption().unwrap().unwrap().own);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_name_the_app_gave_is_no_title() {
        let text = "Text\n".to_string();
        let doc = Document::load(text, FileFormat::Markdown);
        let doc = doc.named_by_file("20260806T0000.receipt.c0f5.doc");
        assert_eq!((doc.title(), &*doc.shown_title()), ("", "Text"));
        assert_eq!(imported(doc).0, "via: file\n");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_text_stays_and_a_records_becomes_its_keys() {
        for text in ["Text\n", "", "---\nA line\n---\nText\n", "---\n\nText\n"] {
            let mut doc = Document::load(text.into(), FileFormat::Markdown);
            let adoption = doc.adoption().unwrap().unwrap();
            doc.adopt(adoption);
            let again = Document::load(doc.save().unwrap(), FileFormat::Markdown);
            assert_eq!(again.content(), text);
        }
        let doc = Document::load("bar: 3\n".into(), FileFormat::YAML);
        assert_eq!(imported(doc).0, "bar: 3\nvia: file\n");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn what_cant_be_read_isnt_imported() {
        let refused = |doc: Document| doc.adoption().unwrap().unwrap_err();
        assert!(refused(note("title: a: b\n")).contains("line 1"));
        assert!(refused(note("a: 1\na: 2\n")).contains("duplicate"));
        let list = Document::load("- a\n".into(), FileFormat::YAML);
        assert_eq!(refused(list), "not a map of keys");
        let entity = format!("avelor:\n  id: {ID}\n");
        assert!(note(&entity).adoption().is_none());
    }
}
