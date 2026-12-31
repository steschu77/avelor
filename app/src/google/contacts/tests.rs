use std::path::PathBuf;

use av_google::people::{
    Biography, Birthday, Date as GoogleDate, GroupMembership, Membership, Name, Organization,
    Photo, Text as Nickname,
};
use serde_json::{Value, json};

use super::*;
use crate::auto_sync::answered;
use crate::testing::{CONNECTED, DISCONNECTED, Harness, parse, reply, shape, shown, with_google};
use crate::vaults;

/// The accounts' access (`with_google`).
const READ: &str = "  scopes:\n    - contacts: read\n";
const INGRID: &str = "01a0e1cc-a24c-7490-82fe-e75669985c01";
const GUS: &str = "01a0e1cc-a24c-7490-82fe-e75669985c02";
const DOM: &str = "01a0e1cc-a24c-7490-82fe-e75669985c03";
const OTHER_ACCOUNT: &str = "01a0e1cc-a24c-7490-82fe-e75669985c09";

// ----------------------------------------------------------------------------
fn account() -> Id {
    Id::parse(CONNECTED).unwrap()
}

// ----------------------------------------------------------------------------
/// Ingrid, made in the app by Alex, with a text; Gus without one; Dom from
/// another account's import.
fn contacts() -> Vec<(&'static str, String)> {
    vec![
        (
            "Contacts/Ingrid.md",
            format!(
                "---\ntitle: Ingrid Brenner\ncontact:\n  type: person\n  circle: close\n\
                 \x20 email: [ingrid@example.net]\nvia:\n  created:\n    by: Alex\navelor:\n\
                 \x20 id: {INGRID}\n---\nLisa's grandmother.\n"
            ),
        ),
        (
            "Contacts/Gus.md",
            format!(
                "---\ntitle: Gus Pappas\ncontact:\n  type: person\n  phone: [+1-555-0111]\n\
                 via: created\navelor:\n  id: {GUS}\n---\n"
            ),
        ),
        (
            "Contacts/Dom.md",
            format!(
                "---\ntitle: Dom Castellano\ncontact:\n  type: person\nvia:\n  remote:\n\
                 \x20   account: {OTHER_ACCOUNT}\n    remote:\n    - resource-name: people/d1\n\
                 avelor:\n  id: {DOM}\n---\n"
            ),
        ),
    ]
}

// ----------------------------------------------------------------------------
fn typed(value: &str, kind: &str, formatted: &str) -> Typed {
    Typed {
        value: value.into(),
        kind: kind.into(),
        formatted_type: formatted.into(),
        ..Typed::default()
    }
}

// ----------------------------------------------------------------------------
fn person(name: &str) -> Person {
    Person {
        resource_name: "people/c1".into(),
        etag: "%Eg1".into(),
        names: vec![Name {
            display_name: name.into(),
            ..Name::default()
        }],
        ..Person::default()
    }
}

// ----------------------------------------------------------------------------
#[test]
fn a_person_reads_as_a_contact_with_labels_work_and_a_note() {
    let groups = HashMap::from([("contactGroups/fam", "Family")]);
    let p = Person {
        nicknames: vec![
            Nickname { value: " ".into() },
            Nickname {
                value: "Oma".into(),
            },
        ],
        email_addresses: vec![
            typed("ingrid@example.net", "home", "Home"),
            typed("INGRID@example.net", "work", "Work"),
            typed("old@example.net", "other", "Other"),
        ],
        phone_numbers: vec![
            Typed {
                canonical_form: "+49405550129".into(),
                ..typed("040 5550129", "workMobile", "Work mobile")
            },
            typed("+1-555-0100", "Bowling", "Bowling"),
        ],
        addresses: vec![
            Address {
                formatted_value: "Elbchaussee 1\n 22763 Hamburg \n".into(),
                kind: "home".into(),
                ..Address::default()
            },
            Address {
                street_address: "9 Elm Street".into(),
                postal_code: "12345".into(),
                city: "Springfield".into(),
                ..Address::default()
            },
        ],
        birthdays: vec![
            Birthday {
                date: Some(GoogleDate {
                    year: 0,
                    month: 2,
                    day: 29,
                }),
            },
            Birthday {
                date: Some(GoogleDate {
                    year: 1956,
                    month: 2,
                    day: 29,
                }),
            },
        ],
        organizations: vec![Organization {
            name: "Cogsworth".into(),
            title: "Owner".into(),
        }],
        biographies: vec![
            Biography {
                value: "<b>html</b>".into(),
                content_type: "TEXT_HTML".into(),
            },
            Biography {
                value: " Lisa's grandmother ".into(),
                content_type: "TEXT_PLAIN".into(),
            },
        ],
        memberships: vec![Membership {
            contact_group_membership: Some(GroupMembership {
                contact_group_resource_name: "contactGroups/fam".into(),
            }),
        }],
        ..person("Ingrid Brenner")
    };
    let found = found(&p, &groups);
    let yaml = serde_yaml_ng::to_string(&found.contact).unwrap();
    assert_eq!(
        yaml,
        "type: person\ncalled: Oma\norg: Cogsworth\nrole: Owner\n\
         email:\n- value: ingrid@example.net\n  label: home\n- old@example.net\n\
         phone:\n- value: 040 5550129\n  label: Work mobile\n\
         - value: +1-555-0100\n  label: Bowling\n\
         address:\n- value: Elbchaussee 1, 22763 Hamburg\n  label: home\n\
         - 9 Elm Street, 12345 Springfield\n\
         birthday: 1956-02-29\n"
    );
    assert_eq!(found.title, "Ingrid Brenner");
    assert_eq!(found.text, "Lisa's grandmother");
    assert_eq!(found.labels, ["Family"]);
    let e164 = BTreeMap::from([("040 5550129".to_string(), "+49405550129".to_string())]);
    assert_eq!(found.e164, e164);
    assert!(!found.birthday_without_year, "one has a year");
}

// ----------------------------------------------------------------------------
#[test]
fn an_organization_alone_is_one_and_a_birthday_needs_a_year() {
    let groups = HashMap::new();
    let firm = Person {
        names: Vec::new(),
        organizations: vec![Organization {
            name: "Critter Busters".into(),
            title: "ignored".into(),
        }],
        birthdays: vec![Birthday {
            date: Some(GoogleDate {
                year: 0,
                month: 5,
                day: 1,
            }),
        }],
        ..person("")
    };
    let found = super::found(&firm, &groups);
    assert_eq!(found.title, "Critter Busters");
    assert_eq!(found.contact.contact_type, Some(ContactType::Org));
    assert_eq!((found.contact.org, found.contact.role), (None, None));
    assert_eq!(found.contact.birthday, None);
    assert!(found.birthday_without_year);
    assert_eq!(found.photo, None);

    let given = Person {
        names: vec![Name {
            given_name: "Hilde".into(),
            family_name: "Wagner".into(),
            ..Name::default()
        }],
        ..person("")
    };
    assert_eq!(super::found(&given, &groups).title, "Hilde Wagner");
    let nameless = Person {
        email_addresses: vec![typed("x@example.com", "", "")],
        ..person(" ")
    };
    assert_eq!(
        super::found(&nameless, &groups).title,
        "",
        "left out by the page"
    );
    let photographed = Person {
        photos: vec![Photo {
            url: "https://lh3.googleusercontent.com/a".into(),
            ..Photo::default()
        }],
        ..person("Hilde")
    };
    let found = super::found(&photographed, &groups);
    assert_eq!(
        found.photo.as_deref(),
        Some("https://lh3.googleusercontent.com/a")
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_photo_that_cant_be_had_leaves_the_contact_without_one() {
    let mut h = with_google("contacts-import-photo", READ, &contacts());
    let mut args = import_args();
    args["create"][0]["photo"] = json!("https://example.com/hilde.jpg");
    args["create"][0]["contact"]["photo"] = json!("Ingrid.md");
    args["merge"][2]["photo"] = json!("https://example.com/dom.jpg");
    let sent = h.call_waiting("contacts_import", args);
    assert_eq!(reply(&sent)["ok"], made_and_merged());
    assert!(
        !file_of(&h, "Hilde Wagner").contains("photo:"),
        "never a name the page gave"
    );
    assert!(
        !h.files()
            .keys()
            .any(|path| path.extension().is_some_and(|e| e == "jpg"))
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_read_needs_a_connected_account_with_contacts_access() {
    let email_only = "  scopes:\n    - email: read\n";
    let mut h = with_google("contacts-no-access", email_only, &[]);
    let sent = h.call("contacts_read", json!({ "account": CONNECTED }));
    assert_eq!(
        shown(&reply(&sent)["err"]["text"]),
        "The account has no contacts access."
    );
    let sent = h.call("contacts_read", json!({ "account": DISCONNECTED }));
    assert_eq!(
        shown(&reply(&sent)["err"]["text"]),
        "The account isn't connected."
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_people_api_switched_off_says_where_to_turn_it_on() {
    let refused = |status: u16, reason: &str| Error::Http {
        status,
        reason: reason.into(),
        msg: "People API has not been used in project 1".into(),
    };
    let said = |error: Error| refusal(&error).map(|t| shown(&serde_json::to_value(t).unwrap()));
    let off = Some("Turn on the People API in your Google Cloud project.".to_string());
    assert_eq!(said(refused(403, "SERVICE_DISABLED")), off);
    assert_eq!(said(refused(403, "accessNotConfigured")), off);
    let scope = said(refused(403, "ACCESS_TOKEN_SCOPE_INSUFFICIENT"));
    assert_eq!(
        scope.as_deref(),
        Some("The account has no contacts access.")
    );
    assert_eq!(said(refused(500, "SERVICE_DISABLED")), None);
    assert_eq!(said(Error::Expired), None, "said as every expired sign-in");
}

// ----------------------------------------------------------------------------
fn import_args() -> Value {
    json!({
        "account": CONNECTED,
        "circles": { "Family": "close", "Work": "known" },
        "no_label": "known",
        "create": [
            {
                "resource": "people/c7",
                "etag": "%Eg7",
                "title": "Hilde Wagner",
                "contact": {
                    "type": "person",
                    "circle": "close",
                    "called": "Tante Hilde",
                    "email": [{ "value": "hilde@example.net", "label": "home" }]
                },
                "text": "Oma's sister"
            },
            {
                "resource": "people/c8",
                "title": "Springfield Vet Clinic",
                "contact": { "type": "org", "circle": "known", "phone": ["+1-555-0160"] }
            },
            { "resource": "people/c9", "title": " ", "contact": {} }
        ],
        "merge": [
            {
                "id": INGRID,
                "resource": "people/c1",
                "etag": "%Eg1",
                "add": {
                    "type": "org",
                    "circle": "other",
                    "phone": [{ "value": "+49 40 555 0129", "label": "mobile" }],
                    "email": ["Ingrid@Example.net"],
                    "called": "Oma"
                },
                "text": "Google's note"
            },
            {
                "id": GUS,
                "resource": "people/c2",
                "title": "Gus Pappas Jr.",
                "add": { "birthday": "1970-04-01" },
                "text": "Garage"
            },
            { "id": DOM, "resource": "people/c3", "add": { "role": "Plumber" } }
        ]
    })
}

// ----------------------------------------------------------------------------
/// What `import_args` makes and merges.
fn made_and_merged() -> Value {
    json!({ "created": 2, "merged": 3, "unlinked": 0, "trashed": 0, "failed": ["people/c9"] })
}

// ----------------------------------------------------------------------------
fn file_of(h: &Harness, title: &str) -> String {
    let files = h.files();
    let found = files.iter().find(|(path, text)| {
        path.starts_with("Contacts") && text.contains(&format!("title: {title}\n"))
    });
    found
        .map(|(_, text)| text.clone())
        .unwrap_or_else(|| panic!("no {title} in {files:?}"))
}

// ----------------------------------------------------------------------------
#[test]
fn an_import_makes_and_merges_contacts_as_one_step() {
    let mut h = with_google("contacts-import", READ, &contacts());
    h.call("set_me", json!({ "contact": INGRID }));
    let sent = h.call("contacts_import", import_args());
    assert_eq!(reply(&sent)["ok"], made_and_merged());
    let mut shown: Vec<&str> = sent
        .iter()
        .filter(|m| m["ev"] == "entity")
        .filter_map(|m| m["data"]["title"].as_str())
        .collect();
    shown.sort();
    assert_eq!(
        shown,
        [
            "Dom Castellano",
            "Gus Pappas Jr.",
            "Hilde Wagner",
            "Ingrid Brenner",
            "Springfield Vet Clinic"
        ],
        "the page learns of every contact made or merged"
    );

    let hilde = file_of(&h, "Hilde Wagner");
    let expected = format!(
        "via:\n  remote:\n    account: {CONNECTED}\n    remote:\n\
         \x20   - resource-name: people/c7\n    - etag: '%Eg7'\n    by: '@{INGRID}'\n"
    );
    assert!(hilde.contains(&expected), "{hilde}");
    assert!(hilde.contains("contact:\n  type: person\n  circle: close\n  called: Tante Hilde\n"));
    assert!(hilde.ends_with("---\nOma's sister"), "{hilde}");
    let vet = file_of(&h, "Springfield Vet Clinic");
    assert!(
        vet.contains("contact:\n  type: org\n  phone: +1-555-0160\n"),
        "known isn't written: {vet}"
    );

    let ingrid = file_of(&h, "Ingrid Brenner");
    assert!(
        ingrid.contains("  by: Alex\n"),
        "by whom it was stays: {ingrid}"
    );
    assert!(
        ingrid.contains(&format!("via:\n  remote:\n    account: {CONNECTED}\n")),
        "{ingrid}"
    );
    assert!(!ingrid.contains("created:"), "{ingrid}");
    assert!(
        ingrid.contains(
            "contact:\n  type: person\n  circle: close\n  called: Oma\n  \
             email: ingrid@example.net\n  phone:\n    value: +49 40 555 0129\n    label: mobile\n"
        ),
        "type and circle stay, the same email isn't added: {ingrid}"
    );
    assert!(
        ingrid.ends_with("Lisa's grandmother.\n"),
        "its text stays: {ingrid}"
    );

    let gus = file_of(&h, "Gus Pappas Jr.");
    assert!(gus.contains("birthday: 1970-04-01\n"), "{gus}");
    assert!(
        gus.ends_with("---\nGarage"),
        "an empty text takes the note: {gus}"
    );
    let dom = file_of(&h, "Dom Castellano");
    assert!(
        dom.contains(&format!("account: {OTHER_ACCOUNT}\n")),
        "keeps its source: {dom}"
    );
    assert!(dom.contains("role: Plumber\n"), "{dom}");

    let kept = h.app.google.get(account()).unwrap().contacts().cloned();
    let kept = kept.unwrap();
    assert_eq!(kept.circles.get("Family"), Some(&Circle::Close));
    assert_eq!(kept.no_label, Some(Circle::Known));
}

// ----------------------------------------------------------------------------
#[test]
fn one_undo_takes_the_import_back_the_link_to_google_staying() {
    let mut h = with_google("contacts-import-undo", READ, &contacts());
    let before = h.files();
    h.call("contacts_import", import_args());
    let after = h.files();
    h.call("undo", json!({}));
    let undone = h.files();
    assert_eq!(
        undone.keys().collect::<Vec<_>>(),
        before.keys().collect::<Vec<_>>()
    );
    let ingrid = file_of(&h, "Ingrid Brenner");
    assert!(
        !ingrid.contains("called") && !ingrid.contains("phone"),
        "{ingrid}"
    );
    assert!(
        ingrid.contains("- resource-name: people/c1\n"),
        "bookkeeping stays: {ingrid}"
    );
    let gus = file_of(&h, "Gus Pappas");
    assert!(!gus.contains("birthday") && gus.ends_with("---\n"), "{gus}");
    assert!(!file_of(&h, "Dom Castellano").contains("role"));
    h.call("redo", json!({}));
    assert_eq!(h.files(), after, "redone");
}

// ----------------------------------------------------------------------------
#[test]
fn a_contact_imported_before_is_found_and_not_made_twice() {
    let mut h = with_google("contacts-import-again", READ, &contacts());
    h.call("contacts_import", import_args());
    let sent = h.call("contacts_import", import_args());
    let nothing = json!({
        "created": 0, "merged": 0, "unlinked": 0, "trashed": 0, "failed": ["people/c9"]
    });
    assert_eq!(
        reply(&sent)["ok"],
        nothing,
        "a merge that adds nothing isn't counted"
    );
    let found = imported(&h.app, account());
    let hilde = found.get("people/c7").copied().unwrap();
    assert_eq!(
        found.get("people/c1").map(Id::to_string).as_deref(),
        Some(INGRID)
    );
    assert!(!found.contains_key("people/d1"), "another account's");

    let again = json!({ "account": CONNECTED, "create": import_args()["create"] });
    let sent = h.call("contacts_import", again);
    assert_eq!(reply(&sent)["ok"]["created"], 0, "{sent:?}");
    assert_eq!(imported(&h.app, account()).get("people/c7"), Some(&hilde));
}

// ----------------------------------------------------------------------------
#[test]
fn nothing_is_read_or_imported_until_the_vault_is_read() {
    let mut h = with_google("contacts-import-reading", READ, &contacts());
    h.call("contacts_import", import_args());
    let before = h.files();
    let root = h.vault();
    vaults::switch_to(&mut h.app, root);
    let read = json!({ "id": 7, "cmd": "contacts_read", "args": { "account": CONNECTED } });
    h.app.on_web_message(read.to_string());
    let import = json!({ "id": 8, "cmd": "contacts_import", "args": import_args() });
    h.app.on_web_message(import.to_string());
    h.wait_indexed();
    let sent = parse(&h.take());
    assert_eq!(h.files(), before, "made twice");
    for id in [7, 8] {
        let refused = sent.iter().find(|m| m["re"] == id).unwrap();
        assert_eq!(refused["err"]["text"]["key"], "vault.being_read");
    }
}

// ----------------------------------------------------------------------------
/// The vault opened again while the photos were downloaded, or another.
#[test]
fn an_import_whose_vault_is_no_longer_read_writes_nothing() {
    for other in [false, true] {
        let mut h = with_google("contacts-import-switched", READ, &contacts());
        let before = h.files();
        let mut root = h.vault();
        if other {
            root = h.dir().join("other");
            std::fs::create_dir_all(&root).unwrap();
        }
        vaults::switch_to(&mut h.app, root.clone());
        if other {
            h.wait_indexed();
        }
        h.take();
        let req = h.app.req(8);
        let request = serde_json::from_value(import_args()).unwrap();
        write_import(&mut h.app, req, request, HashMap::new());
        h.wait_indexed();
        let sent = parse(&h.take());
        let reply = sent.iter().find(|m| m["re"] == 8).unwrap();
        let code = if other {
            "not_found"
        } else {
            "not_initialized"
        };
        assert_eq!(reply["err"]["code"], code, "{reply}");
        assert_eq!(h.files(), before);
        assert!(!root.join("Contacts/Hilde Wagner.md").exists());
    }
}

// ----------------------------------------------------------------------------
#[test]
fn a_merged_contact_is_found_by_each_link_the_one_it_came_from_first() {
    let links = |links: &str| {
        format!(
            "via:\n  remote:\n    account: {CONNECTED}\n    remote:\n{links}contact:\n  type: person\n"
        )
    };
    let files = [
        (
            "Contacts/Gus.md",
            format!(
                "---\ntitle: Gus Pappas\n{}avelor:\n  id: {GUS}\n---\n",
                links(
                    "    - resource-name: people/g1\n    - etag: e1\n    - resource-name: people/g2\n"
                )
            ),
        ),
        (
            "Contacts/Gus P.md",
            format!(
                "---\ntitle: Gus P\n{}avelor:\n  id: {DOM}\n---\n",
                links("    - resource-name: people/g2\n")
            ),
        ),
    ];
    let h = with_google("contacts-import-links", READ, &files);
    let found = imported(&h.app, account());
    assert_eq!(found.get("people/g1"), Some(&Id::parse(GUS).unwrap()));
    assert_eq!(
        found.get("people/g2"),
        Some(&Id::parse(DOM).unwrap()),
        "an undone merge: the contact it came from"
    );

    let mut remote = Remote::default();
    set_ids(&mut remote, "people/g1", Some("e1"));
    set_ids(&mut remote, "people/g2", Some("e2"));
    set_ids(&mut remote, "people/g1", Some("e3"));
    let ids = remote.groups(RESOURCE_NAME, ETAG);
    assert_eq!(ids, [("people/g1", Some("e3")), ("people/g2", Some("e2"))]);
}

// ----------------------------------------------------------------------------
/// The front matter after a contact's title: its links to the account.
fn linked_contact(links: &str) -> String {
    format!(
        "via:\n  remote:\n    account: {CONNECTED}\n    remote:\n{links}    by: Alex\ncontact:\n  type: person\n"
    )
}

// ----------------------------------------------------------------------------
/// Gus, linked to `people/g1` in the version `e1`; Dom to `people/d1`;
/// Ingrid, merged, to `people/i1` and `people/i2`.
fn linked_contacts() -> Vec<(&'static str, String)> {
    let contact = |id: &str, title: &str, links: &str| {
        format!(
            "---\ntitle: {title}\n{}avelor:\n  id: {id}\n---\n",
            linked_contact(links)
        )
    };
    vec![
        (
            "Contacts/Gus.md",
            contact(
                GUS,
                "Gus Pappas",
                "    - resource-name: people/g1\n    - etag: e1\n",
            ),
        ),
        (
            "Contacts/Dom.md",
            contact(DOM, "Dom Castellano", "    - resource-name: people/d1\n"),
        ),
        (
            "Contacts/Ingrid.md",
            contact(
                INGRID,
                "Ingrid Brenner",
                "    - resource-name: people/i1\n    - resource-name: people/i2\n",
            ),
        ),
    ]
}

// ----------------------------------------------------------------------------
#[test]
fn a_contact_waits_until_its_version_is_reviewed_and_one_deleted_in_google_is_gone() {
    let h = with_google("contacts-seen-gone", READ, &linked_contacts());
    let listed = |resource: &str, etag: &str| Found {
        resource: resource.into(),
        etag: etag.into(),
        ..found(&person("Someone"), &HashMap::new())
    };
    let mut people = vec![
        listed("people/g1", "e1"),
        listed("people/i2", "i2"),
        listed("people/n1", "n1"),
        listed("people/n2", "n2"),
    ];
    let seen = BTreeMap::from([
        ("people/n1".to_string(), "n1".to_string()),
        ("people/n2".to_string(), "before".to_string()),
    ]);
    let gone = compare(&mut people, &linked(&h.app, account()), &seen);
    let id = |id: &str| Some(Id::parse(id).unwrap());
    let marks: Vec<(&str, bool, Option<Id>)> = people
        .iter()
        .map(|f| (f.resource.as_str(), f.seen, f.in_vault))
        .collect();
    assert_eq!(
        marks,
        [
            ("people/g1", true, id(GUS)),
            ("people/i2", false, id(INGRID)),
            ("people/n1", true, None),
            ("people/n2", false, None),
        ],
        "the link's version or the one reviewed"
    );
    let dom = Gone {
        id: Id::parse(DOM).unwrap(),
        title: "Dom Castellano".into(),
    };
    assert_eq!(gone, [dom], "Ingrid keeps a link Google lists");
}

// ----------------------------------------------------------------------------
#[test]
fn an_import_unlinks_or_trashes_what_google_deleted_and_keeps_what_was_reviewed() {
    let mut h = with_google("contacts-import-gone", READ, &linked_contacts());
    let args = json!({
        "account": CONNECTED,
        "seen": { "people/i2": "i2", "people/n1": "n1" },
        "unlink": [GUS, OTHER_ACCOUNT],
        "trash": [DOM]
    });
    let sent = h.call("contacts_import", args);
    let done = json!({
        "created": 0, "merged": 0, "unlinked": 1, "trashed": 1, "failed": [OTHER_ACCOUNT]
    });
    assert_eq!(reply(&sent)["ok"], done);
    let gus = file_of(&h, "Gus Pappas");
    assert!(
        !gus.contains("resource-name") && !gus.contains("etag"),
        "{gus}"
    );
    let source = format!("account: {CONNECTED}\n");
    assert!(gus.contains(&source) && gus.contains("by: Alex"), "{gus}");
    assert!(!h.files().contains_key(Path::new("Contacts/Dom.md")));
    let kept = h.app.google.get(account()).unwrap().contacts().cloned();
    let seen = kept.unwrap().seen;
    assert_eq!(seen.get("people/n1").map(String::as_str), Some("n1"));
    assert_eq!(seen.len(), 2);

    h.call("undo", json!({}));
    let dom = file_of(&h, "Dom Castellano");
    assert!(dom.contains("- resource-name: people/d1\n"), "{dom}");
    assert!(
        !file_of(&h, "Gus Pappas").contains("resource-name"),
        "the link is bookkeeping, not undone"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn auto_sync_is_kept_in_the_accounts_file_and_due_once_switched_on() {
    let mut h = with_google("contacts-sync", READ, &[]);
    let set = |h: &mut Harness, enabled: bool| {
        h.call(
            "set_contacts_sync",
            json!({ "account": CONNECTED, "enabled": enabled }),
        )
    };
    let now = DateTime::now();
    h.app.contacts_sync.ran(account(), now);
    let sent = set(&mut h, true);
    assert_eq!(reply(&sent)["ok"], json!(null));
    let posted = sent.iter().find(|m| m["ev"] == "account").unwrap();
    assert_eq!(posted["data"]["contacts_auto_sync"], true);
    assert_eq!(
        h.app.contacts_sync.first_due([account()], now),
        Some(account())
    );
    let file = h
        .app
        .vault
        .root()
        .unwrap()
        .join(".avelor/accounts/google_a.yaml");
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(text.contains("contacts:\n    auto-sync: true\n"), "{text}");

    set(&mut h, false);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("auto-sync"), "{text}");
    let sent = h.call(
        "set_contacts_sync",
        json!({ "account": OTHER_ACCOUNT, "enabled": true }),
    );
    assert!(reply(&sent).get("err").is_some(), "{sent:?}");
}

// ----------------------------------------------------------------------------
#[test]
fn an_auto_syncs_read_goes_to_the_page_and_a_failure_is_said_once() {
    let mut h = with_google("contacts-sync-read", READ, &[]);
    let on = json!({ "account": CONNECTED, "enabled": true });
    h.call("set_contacts_sync", on);
    let root = h.app.vault.root().map(Path::to_path_buf);
    let read = || Ok((Vec::new(), vec![person("Ada")]));
    let offline = || {
        Err(Error::Network {
            msg: "offline".into(),
        })
    };
    let answered = |h: &mut Harness, root: Option<PathBuf>, result| {
        answered::<ContactsAutoSync>(&mut h.app, account(), root, result);
        parse(&h.take())
    };

    let sent = answered(&mut h, root.clone(), read());
    assert_eq!(shape(&sent), ["contacts_waiting"]);
    assert_eq!(sent[0]["data"]["account"], CONNECTED);
    let other = Some(h.vault().with_file_name("other"));
    let sent = answered(&mut h, other, read());
    assert!(sent.is_empty(), "another vault: dropped");

    let sent = answered(&mut h, root.clone(), offline());
    assert_eq!(shape(&sent), ["notice"]);
    let sent = answered(&mut h, root.clone(), offline());
    assert!(sent.is_empty(), "failing already");
    answered(&mut h, root.clone(), read());
    let sent = answered(&mut h, root.clone(), offline());
    assert_eq!(shape(&sent), ["notice"], "failing again");

    let vault = h.vault();
    crate::vaults::switch_to(&mut h.app, vault);
    assert!(h.app.indexing());
    h.take();
    let sent = answered(&mut h, root.clone(), read());
    assert!(!shape(&sent).contains(&"contacts_waiting"), "{sent:?}");
    let now = DateTime::now();
    let due = h.app.contacts_sync.first_due([account()], now);
    assert_eq!(due, Some(account()), "again at the next tick");
    // Not due when the indexing ends, so no read goes out in this test.
    h.app.contacts_sync.ran(account(), now);
    h.wait_indexed();

    let off = json!({ "account": CONNECTED, "enabled": false });
    h.call("set_contacts_sync", off);
    let sent = answered(&mut h, root, read());
    assert!(sent.is_empty(), "switched off: dropped");
}
