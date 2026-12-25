use super::*;
use av_vault::shared::ContactRef;
use serde_json::{Value, json};

use crate::testing::{Harness, reply, shape, trashed, undoes};

const GUS: &str = "01a0e1cc-a24c-7490-82fe-e75669985d01";
const GUS_P: &str = "01a0e1cc-a24c-7490-82fe-e75669985d02";
const VET: &str = "01a0e1cc-a24c-7490-82fe-e75669985d03";
/// A contact merged into Gus P before, gone from the vault.
const GUSTAV: &str = "01a0e1cc-a24c-7490-82fe-e75669985d04";
const GOOGLE: &str = "01a0e1cc-a24c-7490-82fe-e75669985d09";
const OTHER_GOOGLE: &str = "01a0e1cc-a24c-7490-82fe-e75669985d08";
const PROJECT: &str = "01a0e1cc-a24c-7490-82fe-e75669985d07";

fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

// ----------------------------------------------------------------------------
/// Gus with `gus_source`; Gus P from a Google import, with a label, a
/// project, a text and an earlier merge; the vet an organization.
fn vault(gus_source: &str) -> Vec<(&'static str, String)> {
    vec![
        (
            "Contacts/Gus.md",
            format!(
                "---\nid: {GUS}\ntitle: Gus Pappas\n{gus_source}contact:\n  type: person\n  \
                 phone:\n  - +1-555-0111\n---\nNeighbour.\n"
            ),
        ),
        (
            "Contacts/Gus P.md",
            format!(
                "---\nid: {GUS_P}\ntitle: Gus P\nprojects: [{PROJECT}]\ntags: [pets]\n\
                 remote:\n  account: {GOOGLE}\n  remote:\n  - resource-name: people/g2\n  \
                 - etag: e2\ncontact:\n  type: person\n  circle: close\n  \
                 email: [gus@example.net]\n  phone: [+1-555-0111]\n  merged: [{GUSTAV}]\n---\n\
                 Has a dog.\n"
            ),
        ),
        (
            "Contacts/Vet.md",
            format!(
                "---\nid: {VET}\ntitle: Springfield Vet Clinic\ncontact:\n  \
                 type: org\n---\n"
            ),
        ),
        (
            "Projects/Garden.md",
            format!("---\nid: {PROJECT}\ntitle: Garden\nproject: {{}}\n---\n"),
        ),
    ]
}

const CREATED: &str = "created:\n  by: Alex\n";

fn file(h: &Harness, path: &str) -> String {
    std::fs::read_to_string(h.vault().join(path)).unwrap()
}

fn args(take: Value) -> Value {
    json!({ "keep": GUS, "other": GUS_P, "take": take })
}

// ----------------------------------------------------------------------------
#[test]
fn a_merge_joins_the_other_into_the_kept_contact_and_trashes_it() {
    let mut h = Harness::with_vault("contacts-merge", &vault(CREATED));
    let sent = h.call(
        "contacts_merge",
        args(json!({ "email": ["gus@example.net"], "circle": "close" })),
    );
    assert_eq!(reply(&sent)["ok"]["id"], GUS, "{sent:?}");
    assert_eq!(
        shape(&sent),
        ["entity", "content", "entity_deleted", "reply"]
    );
    let gus = file(&h, "Contacts/Gus.md");
    for part in [
        "title: Gus Pappas\n",
        &format!("projects:\n- {PROJECT}\n"),
        "tags:\n- pets\n",
        "  circle: close\n",
        "  email:\n  - gus@example.net\n",
        "  phone:\n  - +1-555-0111\n",
        &format!("  merged:\n  - {GUS_P}\n  - {GUSTAV}\n"),
        "---\nNeighbour.\n\nHas a dog.\n",
    ] {
        assert!(gus.contains(part), "{part:?} in {gus}");
    }
    assert!(trashed(&h.vault(), "Contacts/Gus P.md"));
    assert!(!h.vault().join("Contacts/Gus P.md").exists());
}

// ----------------------------------------------------------------------------
#[test]
fn the_merged_contacts_ids_find_the_kept_one_while_they_are_gone() {
    let mut h = Harness::with_vault("contacts-merge-alias", &vault(CREATED));
    h.call("contacts_merge", args(json!({})));
    let index = h.app.vault.index();
    for alias in [GUS_P, GUSTAV] {
        let found = index.get(&id(alias)).map(Document::id);
        assert_eq!(found, Some(id(GUS)), "{alias}");
    }
    h.call("undo", json!({}));
    let index = h.app.vault.index();
    assert_eq!(index.get(&id(GUS_P)).unwrap().title(), "Gus P");
    assert_eq!(index.get(&id(GUSTAV)).unwrap().title(), "Gus P");
    assert_eq!(index.get(&id(GUS)).unwrap().title(), "Gus Pappas");
}

// ----------------------------------------------------------------------------
#[test]
fn an_entity_of_its_own_wins_over_an_alias_of_its_id() {
    let mut files = vault(CREATED);
    files[0].1 = files[0].1.replace(
        "type: person\n",
        &format!("type: person\n  merged: [{VET}]\n"),
    );
    let h = Harness::with_vault("contacts-merge-real", &files);
    let index = h.app.vault.index();
    assert_eq!(
        index.get(&id(VET)).unwrap().title(),
        "Springfield Vet Clinic"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn the_user_merged_into_another_contact_is_that_one() {
    let mut h = Harness::with_vault("contacts-merge-me", &vault(CREATED));
    h.call("set_me", json!({ "contact": GUS_P }));
    h.call("contacts_merge", args(json!({})));
    assert_eq!(crate::me::by(&h.app), Some(ContactRef::Id(id(GUS))));
}

// ----------------------------------------------------------------------------
#[test]
fn one_undo_brings_the_other_back_as_it_was() {
    // Without Google's links: an undo keeps the source block they are in.
    let mut files = vault("");
    files[1].1 = format!(
        "---\nid: {GUS_P}\ntitle: Gus P\ntags: [pets]\ncontact:\n  type: person\n  \
         email: [gus@example.net]\n---\nHas a dog.\n"
    );
    let mut h = Harness::with_vault("contacts-merge-undo", &files);
    let sent = undoes(
        &mut h,
        "contacts_merge",
        json!({ "keep": GUS, "other": GUS_P, "title": "Gus P", "take": {} }),
    );
    assert_eq!(reply(&sent)["ok"]["id"], GUS);
    assert!(file(&h, "Contacts/Gus.md").contains("title: Gus P\n"));
}

// ----------------------------------------------------------------------------
#[test]
fn the_kept_contact_takes_the_others_google_links_of_its_account() {
    let source = format!(
        "remote:\n  account: {GOOGLE}\n  remote:\n  - resource-name: people/g1\n  - etag: e1\n"
    );
    let mut h = Harness::with_vault("contacts-merge-links", &vault(&source));
    h.call("contacts_merge", args(json!({})));
    let gus = file(&h, "Contacts/Gus.md");
    let links = "  remote:\n  - resource-name: people/g1\n  - etag: e1\n  \
                 - resource-name: people/g2\n  - etag: e2\n";
    assert!(gus.contains(links), "{gus}");
}

// ----------------------------------------------------------------------------
#[test]
fn a_contact_made_in_the_app_becomes_the_google_accounts_by_staying() {
    let mut h = Harness::with_vault("contacts-merge-created", &vault(CREATED));
    h.call("contacts_merge", args(json!({})));
    let gus = file(&h, "Contacts/Gus.md");
    let remote = format!(
        "remote:\n  account: {GOOGLE}\n  remote:\n  - resource-name: people/g2\n  - etag: e2\n  \
         by: Alex\n"
    );
    assert!(gus.contains(&remote), "{gus}");
}

// ----------------------------------------------------------------------------
#[test]
fn a_link_of_another_account_is_dropped() {
    let source =
        format!("remote:\n  account: {OTHER_GOOGLE}\n  remote:\n  - resource-name: people/x\n");
    let mut h = Harness::with_vault("contacts-merge-other-account", &vault(&source));
    h.call("contacts_merge", args(json!({})));
    let gus = file(&h, "Contacts/Gus.md");
    assert!(
        gus.contains(OTHER_GOOGLE) && !gus.contains("people/g2"),
        "{gus}"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_merge_of_a_contact_with_itself_or_with_another_entity_is_refused() {
    let mut h = Harness::with_vault("contacts-merge-refused", &vault(CREATED));
    let before = h.files();
    let sent = h.call("contacts_merge", json!({ "keep": GUS, "other": GUS }));
    assert_eq!(sent[0]["err"]["code"], "invalid_argument", "{sent:?}");
    let sent = h.call("contacts_merge", json!({ "keep": GUS, "other": PROJECT }));
    assert_eq!(sent[0]["err"]["code"], "wrong_kind", "{sent:?}");
    assert_eq!(h.files(), before);
    h.call("contacts_merge", args(json!({})));
    let sent = h.call("contacts_merge", json!({ "keep": VET, "other": GUS_P }));
    assert_eq!(sent[0]["err"]["code"], "not_found", "an alias: {sent:?}");
}
