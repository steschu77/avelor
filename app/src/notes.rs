//! Importing the vault's files that aren't Avelor's yet (`import.md#notes`):
//! what the page is told about one, and `import_note`.

use av_utils::id::Id;
use av_vault::document::Document;
use serde::Serialize;

use crate::app::App;
use crate::edits::{answer, named};
use crate::protocol::Req;
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// What the import would make of a file not imported yet, for its card.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct ImportMeta {
    /// The keys it drops.
    drops: Vec<String>,
    /// Whether the file was Avelor's before, and lost its block.
    own: bool,
    /// Why it can't be imported.
    #[serde(skip_serializing_if = "Option::is_none")]
    refused: Option<String>,
}

impl ImportMeta {
    // ------------------------------------------------------------------------
    /// Of `doc`; `None` for an entity or a broken file.
    pub fn of(doc: &Document) -> Option<Self> {
        Some(match doc.adoption()? {
            Ok(adoption) => ImportMeta {
                drops: adoption.drops,
                own: adoption.own,
                refused: None,
            },
            Err(why) => ImportMeta {
                refused: Some(why),
                ..Default::default()
            },
        })
    }
}

// ----------------------------------------------------------------------------
/// `import_note {id}`: import the file where it is, as a step to undo.
pub fn import_note(app: &mut App, req: Req, id: Id) {
    let step = Text::new("undo.import_note").arg("title", named(app, &id));
    let result = app.step(&req, step, |index, changes| index.import_note(&id, changes));
    answer(app, req, result, Some(id));
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::testing::{Harness, parse};

    // ------------------------------------------------------------------------
    /// The last `entity` event of `sent`.
    fn entity(sent: &[Value]) -> &Value {
        let mut entities = sent.iter().filter(|m| m["ev"] == "entity");
        &entities.next_back().expect("an entity")["data"]
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_file_is_imported_on_its_card_and_undone() {
        let text = "---\nproject: Kitchen\nemail: me@x.com # mine\n---\nMilk\n";
        let files = [("Shopping.md".to_string(), text.to_string())];
        let mut h = Harness::with_vault("notes-import", &files);
        let opened = parse(&h.reopen());
        let meta = entity(&opened);
        assert_eq!(
            (&meta["title"], &meta["imported"]),
            (&json!("Shopping"), &json!(false))
        );
        assert_eq!(meta["import"], json!({ "drops": ["email"], "own": false }));

        let id = meta["id"].clone();
        let sent = h.call("import_note", json!({ "id": id }));
        assert_eq!(sent.last().unwrap()["ok"]["id"], id);
        let meta = entity(&sent);
        assert_eq!((&meta["id"], &meta["writable"]), (&id, &json!(true)));
        assert!(meta.get("imported").is_none() && meta.get("import").is_none());
        let path = h.vault().join("Shopping.md");
        let imported = std::fs::read_to_string(&path).unwrap();
        let front = "---\ntitle: Shopping\nproject: Kitchen\nvia: file\navelor:\n";
        assert!(imported.starts_with(front), "{imported}");

        let sent = h.call("undo", json!({}));
        assert_eq!(entity(&sent)["imported"], false);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_file_that_cant_be_read_says_why() {
        let files = [(
            "Bad.md".to_string(),
            "---\na: b: c\n---\nText\n".to_string(),
        )];
        let mut h = Harness::with_vault("notes-refused", &files);
        let opened = parse(&h.reopen());
        let meta = entity(&opened);
        assert!(meta["import"]["refused"].is_string(), "{meta}");
        let sent = h.call("import_note", json!({ "id": meta["id"] }));
        assert!(sent.last().unwrap()["err"].is_object(), "{sent:?}");
    }
}
