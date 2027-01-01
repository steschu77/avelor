use av_vault::document::FileFormat;
use av_vault::shared::ContactRef;
use serde_json::{Value, json};

use super::*;
use crate::config::load_config;
use crate::testing::{Harness, reply, shape, trashed, undoes};

const GUS: &str = "01a0e1cc-a24c-7490-82fe-e75669985d01";
const GUS_P: &str = "01a0e1cc-a24c-7490-82fe-e75669985d02";
const VET: &str = "01a0e1cc-a24c-7490-82fe-e75669985d03";
/// A contact merged into Gus P before, gone from the vault.
const GUSTAV: &str = "01a0e1cc-a24c-7490-82fe-e75669985d04";
const GOOGLE: &str = "01a0e1cc-a24c-7490-82fe-e75669985d09";
const OTHER_GOOGLE: &str = "01a0e1cc-a24c-7490-82fe-e75669985d08";
const TOPIC: &str = "01a0e1cc-a24c-7490-82fe-e75669985d07";

// ----------------------------------------------------------------------------
fn id(text: &str) -> Id {
    Id::parse(text).unwrap()
}

// ----------------------------------------------------------------------------
/// Gus with `gus_source`; Gus P from a Google import, with a label, a
/// topic, a text and an earlier merge; the vet an organization.
fn vault(gus_source: &str) -> Vec<(&'static str, String)> {
    vec![
        (
            "Contacts/Gus.md",
            format!(
                "---\ntitle: Gus Pappas\ncontact:\n  type: person\n  phone: +1-555-0111\n\
                 {gus_source}avelor:\n  id: {GUS}\n---\nNeighbour.\n"
            ),
        ),
        (
            "Contacts/Gus P.md",
            format!(
                "---\ntitle: Gus P\ntags: [pets]\ntopics: {TOPIC}\ncontact:\n  type: person\n\
                 \x20 circle: close\n  email: [gus@example.net]\n  phone: [+1-555-0111]\n\
                 \x20 merged: [{GUSTAV}]\nvia:\n  remote:\n    account: {GOOGLE}\n    remote:\n\
                 \x20   - resource-name: people/g2\n    - etag: e2\navelor:\n  id: {GUS_P}\n\
                 ---\nHas a dog.\n"
            ),
        ),
        (
            "Contacts/Vet.md",
            format!(
                "---\ntitle: Springfield Vet Clinic\ncontact:\n  type: org\navelor:\n\
                 \x20 id: {VET}\n---\n"
            ),
        ),
        (
            "Topics/Garden.md",
            format!("---\ntitle: Garden\ntopic: {{}}\navelor:\n  id: {TOPIC}\n---\n"),
        ),
    ]
}

const CREATED: &str = "via:\n  created:\n    by: Alex\n";

// ----------------------------------------------------------------------------
fn file(h: &Harness, path: &str) -> String {
    std::fs::read_to_string(h.vault().join(path)).unwrap()
}

// ----------------------------------------------------------------------------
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
        &format!("topics: {TOPIC}\n"),
        "tags:\n- pets\n",
        "  circle: close\n",
        "  email: gus@example.net\n",
        "  phone: +1-555-0111\n",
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
        "---\ntitle: Gus P\ntags: [pets]\ncontact:\n  type: person\n\
         \x20 email: [gus@example.net]\navelor:\n  id: {GUS_P}\n---\nHas a dog.\n"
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
        "via:\n  remote:\n    account: {GOOGLE}\n    remote:\n    - resource-name: people/g1\n    - etag: e1\n"
    );
    let mut h = Harness::with_vault("contacts-merge-links", &vault(&source));
    h.call("contacts_merge", args(json!({})));
    let gus = file(&h, "Contacts/Gus.md");
    let links = "    remote:\n    - resource-name: people/g1\n    - etag: e1\n    \
                 - resource-name: people/g2\n    - etag: e2\n";
    assert!(gus.contains(links), "{gus}");
}

// ----------------------------------------------------------------------------
#[test]
fn a_contact_made_in_the_app_becomes_the_google_accounts_by_staying() {
    let mut h = Harness::with_vault("contacts-merge-created", &vault(CREATED));
    h.call("contacts_merge", args(json!({})));
    let gus = file(&h, "Contacts/Gus.md");
    let remote = format!(
        "via:\n  remote:\n    account: {GOOGLE}\n    remote:\n\
         \x20   - resource-name: people/g2\n    - etag: e2\n    by: Alex\n"
    );
    assert!(gus.contains(&remote), "{gus}");
}

// ----------------------------------------------------------------------------
#[test]
fn a_link_of_another_account_is_dropped() {
    let source = format!(
        "via:\n  remote:\n    account: {OTHER_GOOGLE}\n    remote:\n    - resource-name: people/x\n"
    );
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
    let sent = h.call("contacts_merge", json!({ "keep": GUS, "other": TOPIC }));
    assert_eq!(sent[0]["err"]["code"], "wrong_kind", "{sent:?}");
    assert_eq!(h.files(), before);
    h.call("contacts_merge", args(json!({})));
    let sent = h.call("contacts_merge", json!({ "keep": VET, "other": GUS_P }));
    assert_eq!(sent[0]["err"]["code"], "not_found", "an alias: {sent:?}");
}

// ----------------------------------------------------------------------------
/// A PNG of two by two pixels, in base64.
const PIXEL: &str = "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAIAAAD91JpzAAAAEElEQVR4nGM44OAARAwQCgAlDgUBrqS64gAAAABJRU5ErkJggg==";

// ----------------------------------------------------------------------------
#[test]
fn a_photo_from_the_page_is_a_jpeg_beside_the_contact_with_an_undo() {
    let mut h = Harness::with_vault("contact-photo", &vault(CREATED));
    let before = h.files();
    let sent = h.call_waiting("contact_photo_set", json!({ "id": GUS, "data": PIXEL }));
    assert_eq!(reply(&sent)["ok"]["id"], GUS, "{sent:?}");
    assert!(shape(&sent).contains(&"contact_photo"), "{sent:?}");
    let jpeg = std::fs::read(h.vault().join("Contacts/Gus.jpg")).unwrap();
    assert_eq!(jpeg[..2], [0xFF, 0xD8], "a JPEG");
    assert!(file(&h, "Contacts/Gus.md").contains("  photo: Gus.jpg\n"));
    let after = h.files();
    h.call("undo", json!({}));
    assert_eq!(h.files(), before, "undone");
    h.call("redo", json!({}));
    assert_eq!(h.files(), after, "redone");

    let sent = h.call("contact_photos", json!({ "ids": [GUS, GUS_P] }));
    let photos = reply(&sent)["ok"].as_object().unwrap();
    assert_eq!(photos.keys().collect::<Vec<_>>(), [GUS]);
    let url = photos[GUS].as_str().unwrap();
    assert!(url.starts_with("data:image/jpeg;base64,/9j/"), "{url}");

    let sent = undoes(&mut h, "contact_photo_remove", json!({ "id": GUS }));
    assert_eq!(reply(&sent)["ok"]["id"], GUS, "{sent:?}");
    assert!(!h.vault().join("Contacts/Gus.jpg").exists());
    assert!(!file(&h, "Contacts/Gus.md").contains("photo:"));
}

// ----------------------------------------------------------------------------
#[test]
fn a_photo_is_an_image_of_a_contact() {
    let mut h = Harness::with_vault("contact-photo-refused", &vault(CREATED));
    let before = h.files();
    let sent = h.call_waiting(
        "contact_photo_set",
        json!({ "id": GUS, "data": "bm8gaW1hZ2U=" }),
    );
    assert_eq!(
        reply(&sent)["err"]["text"]["key"],
        "contact_photo.unreadable",
        "{sent:?}"
    );
    let sent = h.call("contact_photo_set", json!({ "id": TOPIC, "data": PIXEL }));
    assert_eq!(reply(&sent)["err"]["code"], "wrong_kind", "{sent:?}");
    assert_eq!(h.files(), before, "nothing written");
}

// ----------------------------------------------------------------------------
#[test]
fn the_others_photo_goes_to_the_trash_with_it_and_comes_back_with_undo() {
    // Without Google's links: an undo keeps the source block they are in.
    let mut files = vault("");
    files[1].1 = format!(
        "---\ntitle: Gus P\ncontact:\n  type: person\n  photo: Gus P.jpg\navelor:\n  id: {GUS_P}\n---\n"
    );
    files.push(("Contacts/Gus P.jpg", "jpeg".into()));
    let mut h = Harness::with_vault("contacts-merge-photo", &files);
    let sent = undoes(&mut h, "contacts_merge", args(json!({})));
    assert_eq!(reply(&sent)["ok"]["id"], GUS, "{sent:?}");
    assert!(!h.vault().join("Contacts/Gus P.jpg").exists());
    assert!(
        !file(&h, "Contacts/Gus.md").contains("photo:"),
        "Gus keeps having none"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn the_kept_contact_takes_the_others_photo_when_picked_in_the_same_step() {
    let mut files = vault("");
    files[0].1 = files[0].1.replace("0111\n", "0111\n  photo: Gus.jpg\n");
    files[1].1 = format!(
        "---\ntitle: Gus P\ncontact:\n  type: person\n  photo: Gus P.jpg\navelor:\n  id: {GUS_P}\n---\n"
    );
    files.push(("Contacts/Gus.jpg", "mine".into()));
    files.push(("Contacts/Gus P.jpg", "theirs".into()));
    let mut h = Harness::with_vault("contacts-merge-take-photo", &files);
    let mut request = args(json!({}));
    request["photo"] = json!(true);
    let sent = undoes(&mut h, "contacts_merge", request);
    assert_eq!(reply(&sent)["ok"]["id"], GUS, "{sent:?}");
    assert_eq!(file(&h, "Contacts/Gus.jpg"), "theirs");
    assert!(file(&h, "Contacts/Gus.md").contains("  photo: Gus.jpg\n"));
    assert!(!h.vault().join("Contacts/Gus P.jpg").exists());
    assert!(shape(&sent).contains(&"contact_photo"), "{sent:?}");
}

// ----------------------------------------------------------------------------
const TASK: &str = "01a0e1cc-a24c-7490-82fe-e75669985d10";
const BBQ: &str = "01a0e1cc-a24c-7490-82fe-e75669985d12";
const DECEMBER: &str = "01a0e1cc-a24c-7490-82fe-e75669985d13";
const ASK: &str = "01a0e1cc-a24c-7490-82fe-e75669985d14";

// ----------------------------------------------------------------------------
/// The vault with entries naming Gustav, merged into Gus P before, in each
/// way an entry names a contact.
fn naming_gustav() -> Vec<(&'static str, String)> {
    let mut files = vault(CREATED);
    files.extend([
        (
            "Tasks/Call.md",
            format!(
                "---\ntitle: Call\nlinked-to: [{GUSTAV}, {GUS_P}]\ntask:\n  assignee: '@{GUSTAV}'\n\
                 via:\n  created:\n    by: '@{GUSTAV}'\navelor:\n  id: {TASK}\n---\n\
                 Ask [Gustav](id:{GUSTAV}) or @{GUSTAV}.\n"
            ),
        ),
        (
            "Events/BBQ.md",
            format!("---\ntitle: BBQ\nevent:\n  guests: ['@{GUSTAV}', Ana]\navelor:\n  id: {BBQ}\n---\n"),
        ),
        (
            "Bank/December.md",
            format!(
                "---\ntitle: December\nstatement:\n  transactions:\n  - amount: -20\n    \
                 sender: '@{GUSTAV}'\n    linked-to: {GUSTAV}\navelor:\n  id: {DECEMBER}\n---\n"
            ),
        ),
        (
            "Chats/Ask.md",
            format!(
                "---\ntitle: Ask\nconversation:\n  messages:\n  - sender: '@{GUSTAV}'\n    \
                 content: About [Gustav](id:{GUSTAV})\n    read: [{GUSTAV}]\navelor:\n  id: {ASK}\n---\n"
            ),
        ),
    ]);
    files
}

// ----------------------------------------------------------------------------
#[test]
fn tidying_names_the_kept_contact_wherever_a_merged_one_was_named() {
    let mut h = Harness::with_vault("contacts-tidy", &naming_gustav());
    h.call("set_me", json!({ "contact": GUSTAV }));
    let sent = h.call("contacts_tidy", json!({}));
    assert_eq!(
        reply(&sent)["ok"],
        json!({ "rewritten": 4, "dropped": 1, "kept": 0 }),
        "{sent:?}"
    );
    for (path, text) in h.files() {
        assert!(!text.contains(GUSTAV), "{path:?}: {text}");
    }
    let call = file(&h, "Tasks/Call.md");
    assert!(call.contains(&format!("linked-to: {GUS_P}\n")), "{call}");
    assert!(call.contains(&format!("by: '@{GUS_P}'\n")), "{call}");
    assert!(call.contains(&format!("assignee: '@{GUS_P}'\n")), "{call}");
    assert!(
        call.ends_with(&format!("Ask [Gustav](id:{GUS_P}) or @{GUS_P}.\n")),
        "{call}"
    );
    let chat = file(&h, "Chats/Ask.md");
    assert!(
        chat.contains(&format!("content: About [Gustav](id:{GUS_P})")),
        "{chat}"
    );
    assert!(!file(&h, "Contacts/Gus P.md").contains("merged"));
    assert!(h.app.vault.index().aliases().is_empty());
    assert_eq!(load_config(h.dir()).unwrap().me(), [GUS_P]);

    let sent = h.call("contacts_tidy", json!({}));
    assert_eq!(
        reply(&sent)["ok"],
        json!({ "rewritten": 0, "dropped": 0, "kept": 0 })
    );
}

// ----------------------------------------------------------------------------
#[test]
fn one_undo_puts_every_file_back_the_alias_too() {
    let mut h = Harness::with_vault("contacts-tidy-undo", &naming_gustav());
    // The first round leaves the files in the app's format, as an undo
    // writes them, and the task's source naming Gus P, which no step
    // covers (saving.md#undo); the second is undone to the byte.
    h.call("contacts_tidy", json!({}));
    h.call("undo", json!({}));
    assert!(file(&h, "Tasks/Call.md").contains(&format!("by: '@{GUS_P}'")));
    undoes(&mut h, "contacts_tidy", json!({}));
    assert!(h.app.vault.index().aliases().is_empty(), "redone");
    h.call("undo", json!({}));
    let index = h.app.vault.index();
    assert_eq!(index.aliases().get(&id(GUSTAV)), Some(&id(GUS_P)));
}

// ----------------------------------------------------------------------------
#[test]
fn an_alias_named_by_an_entry_it_cant_write_is_kept() {
    let mut files = vault(CREATED);
    files.push((
        "Tasks/Call.md",
        format!("---\ntitle: Call\ntask:\n  assignee: '@{GUSTAV}'\navelor:\n  id: {TASK}\n---\n"),
    ));
    files.push(("Notes/Old.md", format!("See [Gustav](id:{GUSTAV}).\n")));
    let mut h = Harness::with_vault("contacts-tidy-kept", &files);
    let old = h.vault().join("Notes/Old.md");
    let mut permissions = std::fs::metadata(&old).unwrap().permissions();
    permissions.set_readonly(true);
    std::fs::set_permissions(&old, permissions).unwrap();
    h.reopen();
    let sent = h.call("contacts_tidy", json!({}));
    assert_eq!(
        reply(&sent)["ok"],
        json!({ "rewritten": 1, "dropped": 0, "kept": 1 }),
        "{sent:?}"
    );
    assert!(file(&h, "Tasks/Call.md").contains(&format!("assignee: '@{GUS_P}'")));
    assert!(file(&h, "Contacts/Gus P.md").contains(&format!("merged: [{GUSTAV}]")));
}

// ----------------------------------------------------------------------------
const TRIP: &str = "01a0e1cc-a24c-7490-82fe-e75669985d11";

// ----------------------------------------------------------------------------
#[test]
fn a_fact_and_a_key_the_app_keeps_unread_name_the_kept_contact_too() {
    let mut files = vault(CREATED);
    let trip = format!(
        "---\ntitle: Trip\ntopic:\n  blueprint: travel\n  owner: ['@{GUSTAV}']\n  facts:\n\
         \x20   home: Springfield\n    travelers: ['@{GUSTAV}', '@{GUS}']\n\
         \x20   note: With @{GUSTAV}, {GUSTAV}-ish\nholders: ['@{GUSTAV}']\n\
         checked-by: {GUSTAV}\navelor:\n  id: {TRIP}\n---\n"
    );
    files.push(("Topics/Trip.md", trip.clone()));
    let mut h = Harness::with_vault("contacts-tidy-facts", &files);
    let sent = h.call("contacts_tidy", json!({}));
    assert_eq!(
        reply(&sent)["ok"],
        json!({ "rewritten": 1, "dropped": 1, "kept": 0 }),
        "{sent:?}"
    );
    let expected = trip
        .replace(&format!("@{GUSTAV}"), &format!("@{GUS_P}"))
        .replace(&format!(": {GUSTAV}\n"), &format!(": {GUS_P}\n"));
    assert!(expected.contains(&format!("{GUSTAV}-ish")));
    let rewritten = file(&h, "Topics/Trip.md");
    let read = |text: &str| {
        Document::load(text.to_string(), FileFormat::Markdown)
            .envelope()
            .cloned()
    };
    assert_eq!(read(&rewritten), read(&expected), "{rewritten}");
}

// ----------------------------------------------------------------------------
#[test]
fn an_alias_that_is_an_entitys_id_again_is_only_dropped() {
    let mut files = vault(CREATED);
    files.push((
        "Contacts/Gustav.md",
        format!("---\ntitle: Gustav\ncontact:\n  type: person\navelor:\n  id: {GUSTAV}\n---\n"),
    ));
    files.push((
        "Tasks/Call.md",
        format!("---\ntitle: Call\ntask:\n  assignee: '@{GUSTAV}'\navelor:\n  id: {TASK}\n---\n"),
    ));
    let mut h = Harness::with_vault("contacts-tidy-own", &files);
    let sent = h.call("contacts_tidy", json!({}));
    assert_eq!(
        reply(&sent)["ok"],
        json!({ "rewritten": 0, "dropped": 1, "kept": 0 }),
        "{sent:?}"
    );
    assert!(file(&h, "Tasks/Call.md").contains(&format!("assignee: '@{GUSTAV}'")));
    assert!(!file(&h, "Contacts/Gus P.md").contains("merged"));
}

// ----------------------------------------------------------------------------
#[test]
fn a_dry_run_says_what_it_would_do_and_writes_nothing() {
    let mut h = Harness::with_vault("contacts-tidy-dry", &naming_gustav());
    let before = h.files();
    let sent = h.call("contacts_tidy", json!({ "dry": true }));
    assert_eq!(
        reply(&sent)["ok"],
        json!({ "rewritten": 4, "dropped": 1, "kept": 0 }),
        "{sent:?}"
    );
    assert_eq!(h.files(), before);
    assert_eq!(h.app.vault.index().aliases().len(), 1);
}
