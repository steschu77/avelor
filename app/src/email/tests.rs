use std::collections::{HashSet, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};

use av_google::auth::OAuth;
use av_google::gmail::EmailFilter;
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_vault::envelope::{DocumentType, Source};
use av_vault::schema::remote::{GMAIL_ID, MESSAGE_ID};
use av_vault::shared::OneOrMany;
use serde_json::{Value, json};

use super::apply::{Action, Saved, Stored, apply_email, existing_email, fetch_action};
use super::auto_sync::{Searched, sync_query};
use super::entities::{
    AttachedTo, Downloaded, Keep, attachment_entity, email_entity, email_remote,
};
use super::fetch::{
    FetchPlan, LIMIT_WAITS, Origin, finish, new_email_notice, on_downloaded, on_limit_waited,
    plan_fetch, pump, start_fetch,
};
use super::preview::KnownEmails;
use super::*;
use crate::app::App;
use crate::auto_sync::{answered, tick};
use crate::feature_settings::{Analysis, Reading};
use crate::testing::{CONNECTED, DISCONNECTED, Harness, parse, reply, shape, shown, with_google};
use crate::texts::Text;

/// The accounts' access (`with_google`).
const EMAIL: &str = "  scopes:\n    - email: read\n";
const OTHER: &str = "01a0e1cc-a24c-7490-82fe-e75669985b26";

const RAW: &str = "From: \"Hausverwaltung Krause\" <info@krause.example>\r\n\
To: Jan <jan@example.com>, maya@example.org\r\n\
Cc: lisa@example.org\r\n\
Subject: Nebenkosten 2026\r\n\
Message-ID: <abc.123@krause.example>\r\n\
MIME-Version: 1.0\r\n\
Content-Type: multipart/alternative; boundary=\"b1\"\r\n\
\r\n\
--b1\r\n\
Content-Type: text/plain; charset=utf-8\r\n\
\r\n\
Hello Jan, the bill is here.\r\n\
--b1\r\n\
Content-Type: text/html; charset=utf-8\r\n\
\r\n\
<p>Hello Jan, the bill is <a href=\"https://krause.example/bill\">here</a>.</p>\r\n\
--b1--\r\n";

// ----------------------------------------------------------------------------
fn downloaded(message_id: &str, body: &str) -> Downloaded {
    let date = DateTime::from_unix_millis(1_790_000_000_000);
    let mut email = Downloaded::parse(RAW.as_bytes(), date, &Keep::Nothing);
    email.message_id = message_id.to_string();
    email.body = body.to_string();
    email
}

// ----------------------------------------------------------------------------
#[test]
fn a_raw_email_parses_into_its_parts() {
    let date = DateTime::from_unix_millis(1_790_000_000_000);
    let email = Downloaded::parse(RAW.as_bytes(), date, &Keep::Nothing);
    assert_eq!(email.subject, "Nebenkosten 2026");
    assert_eq!(
        email.from,
        "\"Hausverwaltung Krause\" <info@krause.example>"
    );
    assert_eq!(email.to, ["Jan <jan@example.com>", "maya@example.org"]);
    assert_eq!(email.cc, ["lisa@example.org"]);
    assert_eq!(email.message_id, "<abc.123@krause.example>");
    assert_eq!(email.date, date);
    assert!(
        email.body.contains("](https://krause.example/bill)"),
        "the HTML part, its link kept: {}",
        email.body
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_email_becomes_an_email_entity() {
    let account = Id::parse(CONNECTED).unwrap();
    let doc = email_entity(
        email_remote(account, "g1", "<m1@x>"),
        Vec::new(),
        downloaded("<m1@x>", "Body"),
    );
    assert_eq!(
        (doc.title(), doc.shown_title().as_ref()),
        ("", "Nebenkosten 2026")
    );
    assert_eq!(
        doc.date(),
        Some(DateTime::from_unix_millis(1_790_000_000_000))
    );
    assert_eq!(doc.content(), "Body");
    let email = doc.roles().email.as_ref().unwrap();
    assert_eq!(email.to.as_slice().len(), 2);
    assert_eq!(email.cc.as_slice(), ["lisa@example.org"]);
    assert_eq!(email.bcc, OneOrMany::None);
    let Some(Source::Remote(remote)) = doc.source() else {
        panic!("{:?}", doc.source());
    };
    assert_eq!(remote.account, Some(account));
    assert_eq!(remote.get(MESSAGE_ID), Some("<m1@x>"));
    assert_eq!(remote.get(GMAIL_ID), Some("g1"));

    let mut untitled = downloaded("", "Body");
    untitled.subject = "  ".to_string();
    untitled.cc.clear();
    let doc = email_entity(email_remote(account, "g2", ""), Vec::new(), untitled);
    assert_eq!((doc.title(), doc.shown_title().as_ref()), ("", "Body"));
    assert_eq!(doc.roles().email.as_ref().unwrap().cc, OneOrMany::None);
    let Some(Source::Remote(remote)) = doc.source() else {
        panic!("{:?}", doc.source());
    };
    assert_eq!(remote.get(MESSAGE_ID), None, "no Message-ID: none kept");
}

// ----------------------------------------------------------------------------
#[test]
fn the_plan_skips_known_mails_unless_replaced_and_actions_follow() {
    let set = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect::<HashSet<_>>();
    let ids = ["a", "b", "c", "d"].map(String::from).to_vec();
    let (queue, skipped) = plan_fetch(ids, &set(&["c"]), &set(&["b", "c"]));
    assert_eq!(queue, ["a", "c", "d"]);
    assert_eq!(skipped, 1, "b is in the vault and not replaced");

    let id = Id::generate();
    assert_eq!(fetch_action(None, false), Action::Create);
    assert_eq!(fetch_action(None, true), Action::Create);
    assert_eq!(fetch_action(Some(id), true), Action::Replace(id));
    assert_eq!(fetch_action(Some(id), false), Action::Skip);
}

// ----------------------------------------------------------------------------
#[test]
fn applying_creates_skips_replaces_and_matches_by_message_id() {
    let known = format!(
        "---\ntitle: Known\nemail: {{}}\nvia:\n  remote:\n    account: {OTHER}\n    remote:\n    - message-id: <known@x>\navelor:\n  id: 01a0e1cc-a24c-7490-82fe-e75669985b30\n---\nOld body\n"
    );
    let mut h = with_google("email-apply", EMAIL, &[("Email/known.md", known)]);
    let account = Id::parse(CONNECTED).unwrap();

    let stored = apply_email(
        &mut h.app,
        account,
        "g1",
        downloaded("<m1@x>", "First"),
        false,
    );
    assert!(matches!(stored.unwrap(), (Stored::Created(_), _)));
    let sent = parse(&h.take());
    assert_eq!(shape(&sent), ["entity"]);
    let path = h.vault().join(sent[0]["data"]["path"].as_str().unwrap());
    let text = fs::read_to_string(&path).unwrap();
    assert!(
        text.contains("gmail-id: g1") && text.contains("message-id: <m1@x>"),
        "{text}"
    );

    let again = apply_email(
        &mut h.app,
        account,
        "g1",
        downloaded("<m1@x>", "Second"),
        false,
    );
    assert_eq!(again.unwrap().0, Stored::Skipped);
    assert!(h.take().is_empty());

    let replaced = apply_email(
        &mut h.app,
        account,
        "g1",
        downloaded("<m1@x>", "Second"),
        true,
    );
    assert!(matches!(replaced.unwrap().0, Stored::Replaced(_)));
    let sent = parse(&h.take());
    assert!(shape(&sent).contains(&"content"), "{sent:?}");
    let text = fs::read_to_string(&path).unwrap();
    assert!(text.trim_end().ends_with("Second"), "{text}");

    let by_message_id = apply_email(
        &mut h.app,
        account,
        "g9",
        downloaded("<known@x>", "x"),
        false,
    );
    assert_eq!(
        by_message_id.unwrap().0,
        Stored::Skipped,
        "known from another account"
    );
}

/// An email with a PDF, a logo the HTML shows, and a zip.
const RAW_ATTACHED: &str = "From: info@krause.example\r\n\
Subject: Nebenkosten 2026\r\n\
Message-ID: <att.1@krause.example>\r\n\
Content-Type: multipart/mixed; boundary=\"m\"\r\n\
\r\n\
--m\r\n\
Content-Type: text/html; charset=utf-8\r\n\
\r\n\
<p>The bill is attached.</p><img src=\"cid:logo\">\r\n\
--m\r\n\
Content-Type: image/png; name=\"logo.png\"\r\n\
Content-ID: <logo>\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
iVBORw0KGgo=\r\n\
--m\r\n\
Content-Type: application/pdf; name=\"Abrechnung 2026.pdf\"\r\n\
Content-Disposition: attachment; filename=\"Abrechnung 2026.pdf\"\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
JVBERi0xLjcK\r\n\
--m\r\n\
Content-Type: application/zip; name=\"belege.zip\"\r\n\
Content-Transfer-Encoding: base64\r\n\
\r\n\
UEsDBA==\r\n\
--m--\r\n";

// ----------------------------------------------------------------------------
/// Attachment settings as the page sends them.
fn keep(patterns: &[&str], max_size: u32) -> Keep {
    let settings = json!({ "enabled": true, "patterns": patterns, "max-size": max_size });
    Keep::Matching(serde_json::from_value(settings).unwrap())
}

// ----------------------------------------------------------------------------
#[test]
fn the_wanted_attachments_are_kept_by_pattern_size_and_kind() {
    let date = DateTime::from_unix_millis(1_790_000_000_000);
    let names = |keep: Keep| {
        let email = Downloaded::parse(RAW_ATTACHED.as_bytes(), date, &keep);
        let names: Vec<String> = email
            .attachments
            .iter()
            .map(|a| a.filename.clone())
            .collect();
        names
    };
    assert!(names(Keep::Nothing).is_empty(), "off: none kept");
    assert_eq!(
        names(Keep::All),
        ["Abrechnung 2026.pdf", "belege.zip"],
        "never the logo the HTML shows"
    );
    assert_eq!(names(keep(&["*.PDF"], 10)), ["Abrechnung 2026.pdf"]);
    assert_eq!(
        names(keep(&["*.pdf", "*.zip", "*.png"], 10)),
        ["Abrechnung 2026.pdf", "belege.zip"],
        "never the logo the HTML shows"
    );
    assert!(names(keep(&["*.pdf"], 0)).is_empty(), "over the size");

    let email = Downloaded::parse(RAW_ATTACHED.as_bytes(), date, &keep(&["*"], 10));
    assert_eq!(email.attachments[0].bytes, b"%PDF-1.7\n");
    assert!(email.body.contains("Attachments: "), "{}", email.body);
}

// ----------------------------------------------------------------------------
#[test]
fn an_email_from_a_file_and_from_an_account_comes_once() {
    let mut h = with_google("email-both-ways", EMAIL, &[]);
    let account = connected_id();
    let date = DateTime::from_unix_millis(1_790_000_000_000);
    let file = |raw: &str| EmailFile::parse(raw.as_bytes(), date, &Keep::All).unwrap();

    let (id, saved) = write_email(&mut h.app, &[], file(RAW)).unwrap();
    assert_eq!(saved, Some(Saved::default()));
    let known = KnownEmails::of(&h.app, account);
    assert!(known.message.contains("<abc.123@krause.example>"));
    let fetched = Downloaded::parse(RAW.as_bytes(), date, &Keep::Nothing);
    let (stored, _) = apply_email(&mut h.app, account, "g1", fetched, false).unwrap();
    assert_eq!(stored, Stored::Skipped);

    let attached = Downloaded::parse(RAW_ATTACHED.as_bytes(), date, &Keep::Nothing);
    let (stored, _) = apply_email(&mut h.app, account, "g2", attached, false).unwrap();
    let Stored::Created(fetched) = stored else {
        panic!("{stored:?}");
    };
    let again = write_email(&mut h.app, &[], file(RAW_ATTACHED)).unwrap();
    assert_eq!(again, (fetched, None), "its attachments aren't added");
    assert_ne!(id, fetched);
}

// ----------------------------------------------------------------------------
#[test]
fn an_attachment_becomes_a_document_attached_to_its_email() {
    let (account, email) = (connected_id(), Id::generate());
    let date = DateTime::from_unix_millis(1_790_000_000_000);
    let to = AttachedTo {
        email,
        remote: &email_remote(account, "g1", "<m1@x>"),
        date,
    };
    let doc = attachment_entity(&to);
    assert_eq!(doc.title(), "", "its file names it");
    assert_eq!((doc.date(), doc.attached_to()), (Some(date), Some(email)));
    assert!(doc.linked_to().is_empty());
    assert_eq!(doc.kind(), DocumentType::Document);
    let Some(Source::Remote(remote)) = doc.source() else {
        panic!("{:?}", doc.source());
    };
    assert_eq!(remote.account, Some(account));
    assert_eq!(remote.get(MESSAGE_ID), Some("<m1@x>"));
    assert_eq!(remote.get(GMAIL_ID), Some("g1"));
}

// ----------------------------------------------------------------------------
#[test]
fn applying_saves_each_attachment_once_beside_its_document() {
    let mut h = with_google("email-attachments", EMAIL, &[]);
    let account = connected_id();
    let date = DateTime::from_unix_millis(1_790_000_000_000);
    let attached = || Downloaded::parse(RAW_ATTACHED.as_bytes(), date, &keep(&["*.pdf"], 10));

    let (stored, saved) = apply_email(&mut h.app, account, "g1", attached(), false).unwrap();
    let Stored::Created(email) = stored else {
        panic!("{stored:?}");
    };
    assert_eq!(saved.created.len(), 1);
    assert_eq!((saved.unread.len(), saved.failed), (0, 0));
    let sent = parse(&h.take());
    assert_eq!(shape(&sent), ["entity", "entity"], "{sent:?}");
    let doc = &sent[1]["data"];
    assert_eq!(doc["document"]["attached-to"], json!(email));
    assert_eq!(doc["linked_to"], json!([]));
    assert!(
        doc["path"].as_str().unwrap().starts_with("Attachments"),
        "{doc}"
    );
    let original = &doc["document"]["original"];
    assert_eq!(original["name"], "Abrechnung 2026.pdf");
    assert_eq!(original["size"], 9);
    let id = Id::parse(doc["id"].as_str().unwrap()).unwrap();
    let path = h.app.vault.index().original_path(&id).unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"%PDF-1.7\n");
    assert!(path.starts_with(h.vault().join("Attachments")));

    // A replaced email gets only what it doesn't have yet, and names
    // what it has without text, to be read; an attachment linked to
    // something else is still its own.
    let contract = json!({ "roles": { "document": {} }, "title": "Contract" });
    let made = h.call("create_entity", contract);
    let contract = &made.iter().find(|m| m["ev"] == "entity").unwrap()["data"]["id"];
    let sent = h.edit(id, json!({ "link": { "add": contract } }));
    assert_eq!(sent[0]["data"]["linked_to"], json!([contract]));
    let (stored, saved) = apply_email(&mut h.app, account, "g1", attached(), true).unwrap();
    let unread = Saved {
        unread: vec![id],
        ..Saved::default()
    };
    assert_eq!((stored, saved), (Stored::Replaced(email), unread));
    let both = &keep(&["*.pdf", "*.zip"], 10);
    let email = Downloaded::parse(RAW_ATTACHED.as_bytes(), date, both);
    let (_, saved) = apply_email(&mut h.app, account, "g1", email, true).unwrap();
    assert_eq!(
        (saved.created.len(), saved.unread, saved.failed),
        (1, vec![id], 0)
    );
    let text = "Read.\n".to_string();
    let written = h
        .app
        .edit(|index, changes| index.set_content(&id, text, changes));
    assert!(written.is_ok());
    let (_, saved) = apply_email(&mut h.app, account, "g1", attached(), true).unwrap();
    assert_eq!(saved.unread.len(), 1, "the zip's document only");

    // The attachments name the email's message, but aren't taken for it.
    let index = h.app.vault.index();
    assert_eq!(
        existing_email(index, account, "g1", ""),
        Some(index.all()[0].doc().id())
    );
    let known = KnownEmails::of(&h.app, account);
    assert_eq!(known.gmail.len(), 1);
}

// ----------------------------------------------------------------------------
#[test]
fn requests_need_a_connected_account() {
    let mut h = with_google("email-accounts", EMAIL, &[]);
    let unknown = Id::generate();
    for account in [unknown.to_string(), DISCONNECTED.to_string()] {
        let requests = [
            ("email_labels", json!({ "account": account })),
            ("email_search", json!({ "account": account, "filter": {} })),
            (
                "email_headers",
                json!({ "account": account, "ids": ["g1"] }),
            ),
            ("email_fetch", json!({ "account": account, "ids": [] })),
        ];
        for (cmd, args) in requests {
            let sent = h.call(cmd, args);
            let code = sent[0]["err"]["code"].as_str().unwrap();
            let expected = if account == DISCONNECTED {
                "not_connected"
            } else {
                "not_found"
            };
            assert_eq!(code, expected, "{cmd} {account}");
        }
    }
}

// ----------------------------------------------------------------------------
#[test]
fn a_fetch_answers_its_job_and_finishes_the_accounts_sync() {
    let mut h = with_google("email-fetch", EMAIL, &[]);
    let fetch = |id: u64| {
        let filter = json!({ "starred": true, "since": "week" });
        let args =
            json!({ "account": CONNECTED, "ids": [], "filter": filter, "auto_update": false });
        json!({ "id": id, "cmd": "email_fetch", "args": args }).to_string()
    };
    h.app.on_web_message(fetch(1));
    h.app.on_web_message(fetch(2));
    h.run_queue();
    let sent = parse(&h.take());
    // The second request is answered after the first fetch's end.
    let shapes = shape(&sent);
    assert_eq!(
        shapes,
        ["job", "reply", "account", "job", "notice", "reply"],
        "{sent:?}"
    );
    let job = &sent[0]["data"]["id"];
    assert_eq!(sent[1]["ok"]["job"], *job);
    assert_eq!(sent[3]["data"]["state"], "done");
    assert_eq!(shown(&sent[3]["data"]["summary"]), "nothing to fetch");
    let told = &sent[4]["data"];
    assert_eq!(
        (shown(&told["text"]), told.get("stays")),
        (
            format!("Fetched from {CONNECTED}@example.com · nothing to fetch"),
            None
        ),
        "nothing written goes on its own"
    );
    assert_eq!(sent[5]["err"]["code"], "unsupported", "one fetch at a time");
    assert_eq!(
        shown(&sent[5]["err"]["text"]),
        "Another fetch is still running."
    );

    let account = &sent[2]["data"];
    assert!(account["last_sync"].is_string(), "{account}");
    assert!(
        account["fetch_email"]["last_fetch"].is_string(),
        "{account}"
    );
    let file = h.vault().join(".avelor/accounts/google_a.yaml");
    let text = fs::read_to_string(file).unwrap();
    assert!(
        text.contains("last-sync:")
            && text.contains("last-fetch:")
            && text.contains("starred: true"),
        "{text}"
    );
    assert_eq!(account["fetch_email"]["auto_update"], Value::Bool(false));
}

// ----------------------------------------------------------------------------
fn connected_id() -> Id {
    Id::parse(CONNECTED).unwrap()
}

// ----------------------------------------------------------------------------
/// Switch the connected account's auto-sync on, with `filter`.
fn switch_on(h: &mut Harness, filter: Value) {
    let args = json!({ "account": CONNECTED, "enabled": true, "filter": filter });
    let sent = h.call("set_email_sync", args);
    assert_eq!(reply(&sent)["ok"], Value::Null, "{sent:?}");
}

// ----------------------------------------------------------------------------
#[test]
fn an_auto_sync_asks_for_the_email_since() {
    let since = DateTime::from_unix_millis(1_790_000_000_000);
    let filter = EmailFilter {
        labels: vec!["Umzug".into()],
        starred: true,
        after: Some(DateTime::from_unix_millis(1_700_000_000_000)),
        before: Some(DateTime::from_unix_millis(1_800_000_000_000)),
        ..EmailFilter::default()
    };
    let expected = EmailFilter {
        labels: vec!["Umzug".into()],
        starred: true,
        after: Some(since),
        ..EmailFilter::default()
    };
    assert_eq!(sync_query(&filter, since), expected.to_query());
}

// ----------------------------------------------------------------------------
#[test]
fn auto_sync_starts_from_now_and_switched_off_keeps_its_filter() {
    let mut h = with_google("email-sync-set", EMAIL, &[]);
    let before = DateTime::from_unix_millis(DateTime::now().as_unix() * 1000);
    let filter = json!({ "labels": ["Umzug"], "since": "week", "after": "2026-01-01T00:00:00Z" });
    let args = json!({ "account": CONNECTED, "enabled": true, "filter": filter });
    let sent = h.call("set_email_sync", args);
    assert_eq!(shape(&sent), ["account", "reply"]);
    let on = sent[0]["data"]["fetch_email"]["auto_sync"].clone();
    assert_eq!(on["enabled"], true);
    assert_eq!(on["filter"], json!({ "labels": ["Umzug"] }), "no dates");
    let since = DateTime::from_iso8601(on["since"].as_str().unwrap()).unwrap();
    assert!(since >= before, "from now: {since:?}");
    let file = h.vault().join(".avelor/accounts/google_a.yaml");
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("auto-sync:") && text.contains("enabled: true"),
        "{text}"
    );

    let args = json!({ "account": CONNECTED, "enabled": false });
    let sent = h.call("set_email_sync", args);
    let off = &sent[0]["data"]["fetch_email"]["auto_sync"];
    assert_eq!(off["enabled"], false);
    assert_eq!(
        (&off["filter"], &off["since"]),
        (&on["filter"], &on["since"])
    );

    let old = DateTime::from_unix_millis(1_700_000_000_000);
    h.app
        .google
        .update(connected_id(), |account| {
            let email = account.fetch_email_mut();
            email.auto_sync.as_mut().unwrap().since = old;
            true
        })
        .unwrap();
    let sent = h.call(
        "set_email_sync",
        json!({ "account": CONNECTED, "enabled": true }),
    );
    let again = &sent[0]["data"]["fetch_email"]["auto_sync"]["since"];
    let again = DateTime::from_iso8601(again.as_str().unwrap()).unwrap();
    assert!(again >= before, "switched on again: from now");

    let unknown = json!({ "account": Id::generate(), "enabled": true });
    assert_eq!(
        h.call("set_email_sync", unknown)[0]["err"]["code"],
        "not_found"
    );
}

// ----------------------------------------------------------------------------
/// An auto-sync's search answered, begun at `started` in the vault `root`.
fn on_sync_listed(
    app: &mut App,
    account: Id,
    root: Option<PathBuf>,
    started: DateTime,
    ids: Result<Vec<String>>,
) {
    let result = ids.map(|ids| Searched { ids, started });
    answered::<EmailAutoSync>(app, account, root, result);
}

// ----------------------------------------------------------------------------
#[test]
fn auto_sync_waits_for_its_time_a_fetch_and_the_vault_scan() {
    let mut h = with_google("email-sync-wait", EMAIL, &[]);
    let now = DateTime::now();
    tick::<EmailAutoSync>(&mut h.app, now);
    assert!(h.app.email.auto.listing.is_none(), "not switched on");

    switch_on(&mut h, json!({}));
    let account = connected_id();
    h.app.email.auto.next.insert(account, now.plus_seconds(60));
    tick::<EmailAutoSync>(&mut h.app, now);
    assert!(h.app.email.auto.listing.is_none(), "not due yet");

    h.app.email.auto.next.clear();
    let client = h.app.google.connected(account).unwrap();
    let plan = FetchPlan {
        account,
        client,
        queue: VecDeque::new(),
        skipped: 0,
        replace: HashSet::new(),
        origin: Origin::Manual,
        started: now,
    };
    start_fetch(&mut h.app, Text::new("email.fetching"), plan);
    tick::<EmailAutoSync>(&mut h.app, now);
    assert!(h.app.email.auto.listing.is_none(), "a fetch runs");
    finish(&mut h.app);

    // Opening the vault again: the indexing runs first.
    let root = h.vault();
    crate::vaults::switch_to(&mut h.app, root.clone());
    assert!(h.app.indexing());
    tick::<EmailAutoSync>(&mut h.app, now);
    assert!(h.app.email.auto.listing.is_none(), "the indexing runs");
    // Not due when the indexing ends, so no search goes out in this test.
    h.app.email.auto.next.insert(account, now.plus_seconds(60));
    h.wait_indexed();
    assert!(!h.app.indexing() && h.app.email.auto.listing.is_none());
}

// ----------------------------------------------------------------------------
#[test]
fn auto_sync_skips_an_account_without_a_client() {
    let mut h = with_google("email-sync-no-client", EMAIL, &[]);
    switch_on(&mut h, json!({}));
    h.app.sign_in.oauth = OAuth::default();
    let root = h.vault();
    crate::vaults::switch_to(&mut h.app, root);
    h.wait_indexed();
    h.take();
    tick::<EmailAutoSync>(&mut h.app, DateTime::now());
    assert!(h.app.email.auto.listing.is_none());
    h.run_queue();
    assert!(h.take().is_empty(), "nothing is told");
}

// ----------------------------------------------------------------------------
#[test]
fn a_listing_with_nothing_new_leaves_no_trace_and_a_failure_shows_once() {
    let known = format!(
        "---\ntitle: Known\nemail: {{}}\nvia:\n  remote:\n    account: {CONNECTED}\n    remote:\n    - gmail-id: g1\navelor:\n  id: 01a0e1cc-a24c-7490-82fe-e75669985b31\n---\nBody\n"
    );
    let mut h = with_google("email-sync-listed", EMAIL, &[("Email/known.md", known)]);
    switch_on(&mut h, json!({}));
    h.take();
    let account = connected_id();
    let root = Some(h.vault());
    let now = DateTime::now();

    on_sync_listed(
        &mut h.app,
        account,
        root.clone(),
        now,
        Ok(vec!["g1".into()]),
    );
    h.run_queue();
    assert!(h.take().is_empty(), "nothing new: no job, no write");
    assert!(h.app.email.fetch.is_none());

    let other = Some(h.vault().with_file_name("other"));
    on_sync_listed(&mut h.app, account, other, now, Ok(vec!["g2".into()]));
    assert!(h.app.email.fetch.is_none(), "another vault: dropped");

    let error = || {
        Err(Error::Network {
            msg: "offline".into(),
        })
    };
    on_sync_listed(&mut h.app, account, root.clone(), now, error());
    on_sync_listed(&mut h.app, account, root.clone(), now, error());
    let sent = parse(&h.take());
    assert_eq!(shape(&sent), ["notice"], "shown once: {sent:?}");

    let client = h.app.google.connected(account).unwrap();
    let plan = FetchPlan {
        account,
        client,
        queue: VecDeque::new(),
        skipped: 0,
        replace: HashSet::new(),
        origin: Origin::Manual,
        started: now,
    };
    let manual = start_fetch(&mut h.app, Text::new("email.fetching"), plan);
    on_sync_listed(&mut h.app, account, root, now, Ok(vec!["g2".into()]));
    let fetch = h.app.email.fetch.as_ref().unwrap();
    assert_eq!(fetch.job, manual, "the manual fetch goes on");
    let next = h.app.email.auto.next[&account];
    assert!(next <= DateTime::now(), "again at the next tick");
}

// ----------------------------------------------------------------------------
#[test]
fn an_auto_sync_answered_while_the_vault_is_indexed_comes_again() {
    let known = format!(
        "---\ntitle: Known\nemail: {{}}\nvia:\n  remote:\n    account: {CONNECTED}\n    remote:\n    - gmail-id: g1\navelor:\n  id: 01a0e1cc-a24c-7490-82fe-e75669985b31\n---\nBody\n"
    );
    let mut h = with_google("email-sync-indexing", EMAIL, &[("Email/known.md", known)]);
    switch_on(&mut h, json!({}));
    let account = connected_id();
    let root = h.vault();
    crate::vaults::switch_to(&mut h.app, root.clone());
    assert!(h.app.indexing());
    let ids = Ok(vec!["g1".into()]);
    on_sync_listed(&mut h.app, account, Some(root), DateTime::now(), ids);
    assert!(h.app.email.fetch.is_none(), "g1 is in the vault");
    let next = h.app.email.auto.next[&account];
    assert!(next <= DateTime::now(), "again at the next tick");
}

// ----------------------------------------------------------------------------
#[test]
fn an_email_that_keeps_failing_is_shown_once() {
    let known = format!(
        "---\ntitle: Known\nemail: {{}}\nvia:\n  remote:\n    account: {CONNECTED}\n    remote:\n    - gmail-id: g1\navelor:\n  id: 01a0e1cc-a24c-7490-82fe-e75669985b31\n---\nBody\n"
    );
    let mut h = with_google("email-sync-failing", EMAIL, &[("Email/known.md", known)]);
    switch_on(&mut h, json!({}));
    h.take();
    let account = connected_id();
    let root = Some(h.vault());
    let notices = |h: &mut Harness| {
        shape(&parse(&h.take()))
            .iter()
            .filter(|ev| **ev == "notice")
            .count()
    };

    g2_fails_in_an_auto_sync(&mut h, account);
    assert_eq!(notices(&mut h), 1, "the first failure is shown");

    // The next run's search answers while the page's fetch runs.
    let client = h.app.google.connected(account).unwrap();
    let plan = FetchPlan {
        account,
        client,
        queue: VecDeque::new(),
        skipped: 0,
        replace: HashSet::new(),
        origin: Origin::Manual,
        started: DateTime::now(),
    };
    start_fetch(&mut h.app, Text::new("email.fetching"), plan);
    on_sync_listed(
        &mut h.app,
        account,
        root.clone(),
        DateTime::now(),
        Ok(vec!["g2".into()]),
    );
    finish(&mut h.app);
    h.run_queue();
    h.take();
    g2_fails_in_an_auto_sync(&mut h, account);
    assert_eq!(notices(&mut h), 0, "failing still");

    on_sync_listed(
        &mut h.app,
        account,
        root,
        DateTime::now(),
        Ok(vec!["g1".into()]),
    );
    g2_fails_in_an_auto_sync(&mut h, account);
    assert_eq!(
        notices(&mut h),
        1,
        "after a run with nothing new, shown again"
    );
}

// ----------------------------------------------------------------------------
/// An auto-sync's fetch of the email `g2`, whose download fails.
fn g2_fails_in_an_auto_sync(h: &mut Harness, account: Id) {
    let client = h.app.google.connected(account).unwrap();
    let plan = FetchPlan {
        account,
        client,
        queue: VecDeque::new(),
        skipped: 0,
        replace: HashSet::new(),
        origin: Origin::AutoSync,
        started: DateTime::now(),
    };
    let job = start_fetch(&mut h.app, Text::new("email.syncing"), plan);
    // As `pump` started it.
    h.app.email.fetch.as_mut().unwrap().in_flight = 1;
    let offline = Error::Network {
        msg: "offline".into(),
    };
    on_downloaded(&mut h.app, job, "g2".into(), Err(offline));
    h.run_queue();
}

// ----------------------------------------------------------------------------
/// A fetch of `ids` whose downloads have started, under a cancelled `Cancel`:
/// they and the waits end at once, and nothing goes to Gmail. What they came
/// to waits in the queue.
fn fetching(h: &mut Harness, ids: &[&str]) -> Id {
    let account = connected_id();
    let plan = FetchPlan {
        account,
        client: h.app.google.connected(account).unwrap(),
        queue: ids.iter().map(|id| id.to_string()).collect(),
        skipped: 0,
        replace: HashSet::new(),
        origin: Origin::Manual,
        started: DateTime::now(),
    };
    let job = start_fetch(&mut h.app, Text::new("email.fetching"), plan);
    h.app.job_cancel(job).cancel();
    pump(&mut h.app);
    h.take();
    job
}

// ----------------------------------------------------------------------------
fn over_limit() -> Error {
    Error::Http {
        status: 403,
        reason: "RATE_LIMIT_EXCEEDED".into(),
        msg: "Quota exceeded".into(),
    }
}

// ----------------------------------------------------------------------------
#[test]
fn an_email_over_gmails_limit_waits_and_is_tried_again() {
    let mut h = with_google("email-limit", EMAIL, &[]);
    let job = fetching(&mut h, &["g1", "g2", "g3", "g4", "g5"]);
    on_downloaded(&mut h.app, job, "g1".into(), Err(over_limit()));
    on_downloaded(&mut h.app, job, "g2".into(), Err(over_limit()));
    let sent = parse(&h.take());
    assert_eq!(shape(&sent), ["job"], "one wait, no failure: {sent:?}");
    let waiting = &sent[0]["data"];
    assert_eq!(shown(&waiting["waiting"]), "waiting for Gmail’s limit");
    assert_eq!(
        (&waiting["done"], &waiting["total"]),
        (&json!(0), &json!(5))
    );

    // One in flight still comes; none starts while the fetch waits.
    let email = downloaded("<m3@example.com>", "Hello");
    on_downloaded(&mut h.app, job, "g3".into(), Ok(email));
    let fetch = h.app.email.fetch.as_ref().unwrap();
    assert_eq!(fetch.plan.queue, ["g2", "g1", "g5"]);
    assert_eq!((fetch.in_flight, fetch.waits), (1, 0), "an email came");
    assert_eq!((fetch.counts.created.len(), fetch.counts.failed), (1, 0));
    h.take();

    on_limit_waited(&mut h.app, job);
    let fetch = h.app.email.fetch.as_ref().unwrap();
    assert!(
        fetch.plan.queue.is_empty() && fetch.in_flight == 4,
        "it goes on"
    );
    let sent = parse(&h.take());
    assert_eq!(shape(&sent), ["job"], "{sent:?}");
    assert!(sent[0]["data"].get("waiting").is_none(), "{sent:?}");
}

// ----------------------------------------------------------------------------
#[test]
fn a_fetch_over_gmails_limit_gives_up_after_its_waits() {
    let mut h = with_google("email-limit-stays", EMAIL, &[]);
    let job = fetching(&mut h, &["g1", "g2"]);
    for wait in 1..=LIMIT_WAITS {
        on_downloaded(&mut h.app, job, "g1".into(), Err(over_limit()));
        on_downloaded(&mut h.app, job, "g2".into(), Err(over_limit()));
        let fetch = h.app.email.fetch.as_ref().unwrap();
        assert!(fetch.waiting && fetch.waits == wait);
        on_limit_waited(&mut h.app, job);
    }
    h.take();
    on_downloaded(&mut h.app, job, "g1".into(), Err(over_limit()));
    assert!(h.take().is_empty(), "the other may still come");
    on_downloaded(&mut h.app, job, "g2".into(), Err(over_limit()));
    assert!(h.app.email.fetch.is_none());
    let sent = parse(&h.take());
    let notices: Vec<String> = sent
        .iter()
        .filter(|ev| ev["ev"] == "notice")
        .map(|ev| shown(&ev["data"]["text"]))
        .collect();
    assert_eq!(
        notices[0], "Gmail’s limit was reached: 2 emails weren’t fetched.",
        "{sent:?}"
    );
    let ended = sent.iter().find(|ev| ev["data"]["state"] == "done");
    assert_eq!(shown(&ended.unwrap()["data"]["summary"]), "2 failed");
}

// ----------------------------------------------------------------------------
#[test]
fn a_fetch_stopped_while_it_waits_for_gmails_limit_ends_at_once() {
    let mut h = with_google("email-limit-stop", EMAIL, &[]);
    let job = fetching(&mut h, &["g1"]);
    on_downloaded(&mut h.app, job, "g1".into(), Err(over_limit()));
    h.take();
    let stop = json!({ "id": 1, "cmd": "cancel_job", "args": { "id": job } });
    h.app.on_web_message(stop.to_string());
    assert!(h.app.email.fetch.is_none());
    h.run_queue();
    let sent = parse(&h.take());
    assert!(
        sent.iter().any(|ev| ev["data"]["state"] == "done"),
        "{sent:?}"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_complete_auto_sync_moves_its_start_on() {
    let mut h = with_google("email-sync-finish", EMAIL, &[]);
    switch_on(&mut h, json!({ "starred": true }));
    h.take();
    let account = connected_id();
    let started = DateTime::from_unix_millis(1_790_000_000_000);
    let client = h.app.google.connected(account).unwrap();
    let plan = FetchPlan {
        account,
        client,
        queue: VecDeque::new(),
        skipped: 0,
        replace: HashSet::new(),
        origin: Origin::AutoSync,
        started,
    };
    start_fetch(&mut h.app, Text::new("email.fetching"), plan);
    finish(&mut h.app);
    h.run_queue();
    let sent = parse(&h.take());
    assert_eq!(shape(&sent), ["job", "account", "job"], "{sent:?}");
    let account = &sent[1]["data"];
    assert_eq!(
        account["fetch_email"]["auto_sync"]["since"],
        started.as_iso8601()
    );
    assert_eq!(
        account["fetch_email"]["last_fetch"],
        Value::Null,
        "the page's stays"
    );
    assert!(account["last_sync"].is_string());
}

// ----------------------------------------------------------------------------
#[test]
fn new_email_is_told_by_its_title_or_its_count() {
    let (a, b) = (Id::generate(), Id::generate());
    let title_of = |id: Id| (id == a).then(|| "Nebenkosten 2026".to_string());
    let told = |created: &[Id]| {
        let told = new_email_notice(created, title_of, "jan@example.com");
        told.map(|(text, entity)| (text.render(), entity))
    };
    assert_eq!(told(&[]), None);
    assert_eq!(
        told(&[a]),
        Some(("New email: Nebenkosten 2026".to_string(), Some(a)))
    );
    assert_eq!(
        told(&[b]),
        Some(("New email: No subject".to_string(), Some(b))),
        "gone meanwhile"
    );
    assert_eq!(
        told(&[a, b]),
        Some(("2 new emails · jan@example.com".to_string(), None))
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_fetch_that_wrote_email_tells_the_page_after_its_end() {
    for origin in [Origin::Manual, Origin::AutoSync] {
        a_fetch_wrote_one_email(origin);
    }
}

// ----------------------------------------------------------------------------
/// One email written by a fetch of `origin`: the user's fetch tells its end
/// until dismissed, with the email; an auto-sync's says "New email".
fn a_fetch_wrote_one_email(origin: Origin) {
    let known = format!(
        "---\ntitle: Nebenkosten 2026\nemail: {{}}\nvia:\n  remote:\n    account: {CONNECTED}\n    remote:\n    - gmail-id: g1\navelor:\n  id: 01a0e1cc-a24c-7490-82fe-e75669985b32\n---\nBody\n"
    );
    let mut h = with_google("email-new-notice", EMAIL, &[("Email/n.md", known)]);
    let account = connected_id();
    let email = Id::parse("01a0e1cc-a24c-7490-82fe-e75669985b32").unwrap();
    let client = h.app.google.connected(account).unwrap();
    let plan = FetchPlan {
        account,
        client,
        queue: VecDeque::new(),
        skipped: 0,
        replace: HashSet::new(),
        origin,
        started: DateTime::now(),
    };
    start_fetch(&mut h.app, Text::new("email.fetching"), plan);
    h.app
        .email
        .fetch
        .as_mut()
        .unwrap()
        .counts
        .created
        .push(email);
    finish(&mut h.app);
    let sent = parse(&h.take());
    assert_eq!(
        shape(&sent),
        ["job", "account", "job", "notice"],
        "{sent:?}"
    );
    assert_eq!(shown(&sent[2]["data"]["summary"]), "1 new");
    let told = &sent[3]["data"];
    assert_eq!(
        (&told["level"], &told["entity"]),
        (&json!("info"), &json!(email))
    );
    if origin == Origin::Manual {
        assert_eq!(told["stays"], true);
        let text = format!("Fetched from {CONNECTED}@example.com · 1 new");
        assert_eq!(shown(&told["text"]), text);
    } else {
        assert!(told.get("stays").is_none());
        assert_eq!(shown(&told["text"]), "New email: Nebenkosten 2026");
    }
}

// ----------------------------------------------------------------------------
#[test]
fn the_auto_syncs_attachments_are_stored_as_given() {
    let mut h = with_google("email-sync-attachments", EMAIL, &[]);
    h.call(
        "set_email_sync",
        json!({ "account": CONNECTED, "enabled": true }),
    );
    let file = h.vault().join(".avelor/accounts/google_a.yaml");
    let attachments = json!({ "enabled": true, "patterns": ["*.pdf"], "max-size": 5 });
    let args = json!({ "account": CONNECTED, "attachments": attachments });
    let sent = h.call("set_email_sync", args);
    assert_eq!(
        sent[0]["data"]["fetch_email"]["auto_sync"]["attachments"],
        attachments
    );
    let text = fs::read_to_string(&file).unwrap();
    assert!(
        text.contains("      attachments:\n        enabled: true\n"),
        "{text}"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_fetch_takes_the_attachments_set() {
    let mut h = with_google("email-fetch-attachments", EMAIL, &[]);
    let attachments = json!({ "enabled": false, "patterns": ["*.pdf"], "max-size": 10 });
    let args = json!({ "account": CONNECTED, "attachments": attachments });
    h.call("set_fetch_email", args);
    let fetch = json!({ "account": CONNECTED, "ids": [] });
    let mut sent = h.call("email_fetch", fetch.clone());
    assert!(sent.iter().any(|m| m["ok"]["job"].is_string()), "{sent:?}");
    h.run_queue();
    sent.extend(parse(&h.take()));
    let account = sent.iter().find(|m| m["ev"] == "account").unwrap();
    assert_eq!(
        account["data"]["fetch_email"]["attachments"], attachments,
        "kept while off"
    );
}

// ----------------------------------------------------------------------------
const MAIL: &str = "01a0e1cc-a24c-7490-82fe-e75669985b29";

// ----------------------------------------------------------------------------
fn a_mail() -> [(&'static str, String); 1] {
    let text = format!(
        "---\nemail:\n  subject: Abschlag\n  from: a@x\navelor:\n  id: {MAIL}\n---\nText\n"
    );
    [("Email/m.md", text)]
}

// ----------------------------------------------------------------------------
#[test]
fn a_finished_fetch_reads_its_attachments_before_the_analysis() {
    let scan = Id::generate();
    let document = format!(
        "---\ndocument:\n  original:\n    file: scan.jpg\n    name: scan.jpg\navelor:\n  id: {scan}\n---\n"
    );
    let [mail] = a_mail();
    let files = [
        mail,
        ("Attachments/scan.jpg.md", document),
        ("Attachments/scan.jpg", "scan".to_string()),
    ];
    let mut h = with_google("email-read-after", EMAIL, &files);
    let account = connected_id();
    h.app.settings.set_analysis(Analysis {
        auto: true,
        ..Analysis::default()
    });
    h.app.settings.set_reading(Reading {
        auto: true,
        model: None,
    });
    let client = h.app.google.connected(account).unwrap();
    let plan = FetchPlan {
        account,
        client,
        queue: VecDeque::new(),
        skipped: 0,
        replace: HashSet::new(),
        origin: Origin::Manual,
        started: DateTime::now(),
    };
    start_fetch(&mut h.app, Text::new("email.fetching"), plan);
    let email = Id::parse(MAIL).unwrap();
    let fetch = h.app.email.fetch.as_mut().unwrap();
    fetch.counts.created.push(email);
    fetch.counts.attachments.unread.push(scan);
    finish(&mut h.app);
    let sent = parse(&h.take());
    // No AI account in this vault: the reading says so, then the
    // analysis.
    let notices: Vec<String> = sent
        .iter()
        .filter(|m| m["ev"] == "notice" && m["data"]["level"] == "error")
        .map(|m| shown(&m["data"]["text"]))
        .collect();
    assert_eq!(notices.len(), 2, "{sent:?}");
    assert!(
        notices[0].starts_with("Reading attachments \u{b7} "),
        "{notices:?}"
    );
    assert!(
        notices[0]
            .ends_with("For reading scans and attachments, add an AI provider under AI models.")
    );
    assert!(notices[1].contains("For the analysis, add an AI provider"));
}

// ----------------------------------------------------------------------------
#[test]
fn a_finished_fetch_hands_its_new_mails_to_the_analysis() {
    let mut h = with_google("email-analyse-after", EMAIL, &a_mail());
    let account = connected_id();
    h.app.settings.set_analysis(Analysis {
        auto: true,
        ..Analysis::default()
    });
    for stopped in [false, true] {
        let client = h.app.google.connected(account).unwrap();
        let plan = FetchPlan {
            account,
            client,
            queue: VecDeque::new(),
            skipped: 0,
            replace: HashSet::new(),
            origin: Origin::Manual,
            started: DateTime::now(),
        };
        let job = start_fetch(&mut h.app, Text::new("email.fetching"), plan);
        let fetch = h.app.email.fetch.as_mut().unwrap();
        fetch.counts.created.push(Id::parse(MAIL).unwrap());
        if stopped {
            crate::jobs::stop(&mut h.app, job);
        } else {
            finish(&mut h.app);
        }
        let sent = parse(&h.take());
        // No AI account in this vault: the analysis says so.
        let refused = sent.iter().any(|m| {
            let message = shown(&m["data"]["text"]);
            message.contains("For the analysis, add an AI provider")
        });
        assert_eq!(refused, !stopped, "stopped: {stopped}, {sent:?}");
    }
}

// ----------------------------------------------------------------------------
#[test]
fn a_finished_fetch_hands_a_replaced_mail_lacking_a_type_to_the_analysis() {
    let bare = Id::generate();
    let sorted = Id::generate();
    let file = |id: Id, extra: &str| {
        format!(
            "---\nemail:\n  subject: Abschlag\n  from: a@example.com\n{extra}avelor:\n  id: {id}\n---\nText\n"
        )
    };
    let files = [
        ("Email/bare.md", file(bare, "")),
        ("Email/sorted.md", file(sorted, "document:\n  type: bill\n")),
    ];
    let mut h = with_google("email-analyse-replaced", EMAIL, &files);
    let account = connected_id();
    h.app.settings.set_analysis(Analysis {
        auto: true,
        ..Analysis::default()
    });
    for (replaced, asked) in [(sorted, false), (bare, true)] {
        let client = h.app.google.connected(account).unwrap();
        let plan = FetchPlan {
            account,
            client,
            queue: VecDeque::new(),
            skipped: 0,
            replace: HashSet::new(),
            origin: Origin::Manual,
            started: DateTime::now(),
        };
        start_fetch(&mut h.app, Text::new("email.fetching"), plan);
        let fetch = h.app.email.fetch.as_mut().unwrap();
        fetch.counts.replaced.push(replaced);
        finish(&mut h.app);
        let sent = parse(&h.take());
        // No AI account in this vault: an analysis that starts says so.
        let refused = sent.iter().any(|m| {
            let message = shown(&m["data"]["text"]);
            message.contains("For the analysis, add an AI provider")
        });
        assert_eq!(refused, asked, "{replaced}: {sent:?}");
    }
}

// ----------------------------------------------------------------------------
const OLLAMA: &str = "01a0e1cc-a24c-7490-82fe-e75669985b27";
const FETCHED: &str = "01a0e1cc-a24c-7490-82fe-e75669985b28";

// ----------------------------------------------------------------------------
/// A vault with the connected Google account, an Ollama account at
/// `address`, and the email `FETCHED` a fetch wrote before the app ended.
fn with_fetched(name: &str, address: &str) -> Harness {
    let ollama = format!("id: {OLLAMA}\nollama:\n  address: {address}\n  offered: [m]\n");
    let email = format!(
        "---\nemail:\n  subject: Abschlag\n  from: Stadtwerke <info@stadtwerke.example>\navelor:\n  id: {FETCHED}\n---\nIhre Abschlagszahlung ist fällig.\n"
    );
    let files = [
        (".avelor/accounts/ollama.yaml", ollama),
        ("Email/a.md", email),
    ];
    let mut h = with_google(name, EMAIL, &files);
    let model = json!({ "account": OLLAMA, "model": "m" });
    let analysis = json!({ "auto": true, "model": model });
    let analysis = serde_json::from_value(analysis).unwrap();
    h.app.settings.set_analysis(analysis);
    h
}

// ----------------------------------------------------------------------------
/// The journal of a fetch of two emails, one written (`FETCHED`), with Lite
/// to follow; its id.
fn fetch_journal(h: &Harness) -> Id {
    let head = json!({ "work": { "fetch": {
        "account": CONNECTED, "ids": ["g1", "g2"], "origin": "manual",
        "started": "2026-12-18T09:00:00Z",
    } } });
    let id = Id::generate();
    let lines = [
        head.to_string(),
        r#"{"begun":{"item":"g1"}}"#.to_string(),
        format!(r#"{{"done":{{"item":"g1","email":"{FETCHED}"}}}}"#),
        r#"{"begun":{"item":"g2"}}"#.to_string(),
        r#"{"done":{"item":"g2","failed":true}}"#.to_string(),
    ];
    h.write_journal(id, &lines);
    id
}

// ----------------------------------------------------------------------------
fn jobs_of(sent: &[Value]) -> Vec<(String, String)> {
    let jobs = sent.iter().filter(|m| m["ev"] == "job");
    let jobs = jobs.map(|m| {
        (
            m["data"]["label"]["key"].clone(),
            m["data"]["state"].clone(),
        )
    });
    let jobs =
        jobs.map(|(key, state)| (key.as_str().unwrap().into(), state.as_str().unwrap().into()));
    jobs.filter(|(key, _): &(String, String)| key != "indexing.label")
        .collect()
}

// ----------------------------------------------------------------------------
#[test]
fn a_fetch_cut_off_hands_on_what_it_wrote_when_its_vault_opens() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let address = crate::testing::FakeOllama::new(&["m"])
        .replying(&[answer])
        .start();
    let mut h = with_fetched("email-journal-fetch", &address);
    fetch_journal(&h);
    let sent = parse(&h.reopen_until(Harness::analysed));

    let jobs = jobs_of(&sent);
    let at = |key: &str, state: &str| jobs.iter().position(|(k, s)| k == key && s == state);
    let analysis = at("analysis.label.email", "running").unwrap();
    let fetched = at("email.fetching", "done").unwrap();
    assert!(analysis < fetched, "handed on before it ends: {jobs:?}");
    let ends = sent
        .iter()
        .filter(|m| m["ev"] == "job" && m["data"]["state"] == "done");
    let summaries: Vec<String> = ends.map(|m| shown(&m["data"]["summary"])).collect();
    let last = &summaries[summaries.len() - 2..];
    assert_eq!(
        last,
        ["1 new \u{b7} 1 failed", "1 analysed"],
        "{summaries:?}"
    );
    let text = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
    assert!(text.contains("title: Abschlag Oktober"), "{text}");
    assert!(h.journals().is_empty());
}

// ----------------------------------------------------------------------------
#[test]
fn a_fetch_that_handed_on_goes_and_the_next_job_goes_on() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let address = crate::testing::FakeOllama::new(&["m"])
        .replying(&[answer])
        .start();
    let mut h = with_fetched("email-journal-after", &address);
    let fetch = fetch_journal(&h);
    let of = json!({ "email": "a@example.com" });
    let head = json!({
        "work": { "analysis": { "of": of, "emails": [FETCHED] } },
        "after": fetch,
    });
    h.write_journal(Id::generate(), &[head.to_string()]);
    let sent = parse(&h.reopen_until(Harness::analysed));

    let jobs = jobs_of(&sent);
    let analyses = jobs.iter().all(|(key, _)| key == "analysis.label.email");
    assert!(analyses, "no fetch: {jobs:?}");
    let text = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
    assert!(text.contains("title: Abschlag Oktober"), "{text}");
    assert!(h.journals().is_empty());
}

// ----------------------------------------------------------------------------
/// An `.eml` of `headers` with the text `body`; `attached` names a file of it.
fn eml(headers: &str, body: &str, attached: Option<&str>) -> String {
    let file = attached.map_or_else(String::new, |name| {
        format!("--b\nContent-Type: application/pdf\nContent-Disposition: attachment; filename={name}\n\nfile\n")
    });
    format!(
        "{headers}\nContent-Type: multipart/mixed; boundary=b\n\n--b\nContent-Type: text/plain\n\n{body}\n{file}--b--\n"
    )
    .replace('\n', "\r\n")
}

// ----------------------------------------------------------------------------
/// A harness with a folder of `files` picked to import emails from, the folder
/// and its id.
fn with_email_folder(name: &str, files: &[(&str, String)]) -> (Harness, PathBuf, Value) {
    let mut h = Harness::with_vault(name, &[] as &[(&str, &str)]);
    h.take();
    let dir = h.vault().with_file_name("mail");
    for (file, text) in files {
        let path = dir.join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    let id = picked(&mut h, &dir);
    (h, dir, id)
}

// ----------------------------------------------------------------------------
/// The id `email_folder` answers for the folder `dir`.
fn picked(h: &mut Harness, dir: &Path) -> Value {
    let req = h.app.req(1);
    folder::take(&mut h.app, req, dir.to_path_buf());
    let answered = |sent: &[String]| sent.iter().any(|m| m.contains(r#""re":1"#));
    let sent = parse(&h.wait_for(answered));
    let folder = &reply(&sent)["ok"]["folder"];
    assert_eq!(folder["name"], "mail");
    folder["id"].clone()
}

// ----------------------------------------------------------------------------
/// What `email_folder_search` lists for `filter`, with `/` in the names on
/// Windows too: a `+` after an email that is in the vault.
fn found(h: &mut Harness, folder: &Value, filter: Value) -> Vec<String> {
    let args = json!({ "folder": folder, "filter": filter });
    let sent = h.call_waiting("email_folder_search", args);
    let ok = &reply(&sent)["ok"];
    let names = |list: &Value| -> Vec<String> {
        let list = list.as_array().unwrap_or_else(|| panic!("{sent:?}"));
        let name = |m: &Value| {
            let known = if m["in_vault"] == true { "+" } else { "" };
            let id = m["id"].as_str().unwrap().replace('\\', "/");
            format!("{id}{known}")
        };
        list.iter().map(name).collect()
    };
    assert_eq!(names(&ok["matches"]), names(&ok["headers"]));
    names(&ok["matches"])
}

// ----------------------------------------------------------------------------
#[test]
fn a_folders_emails_are_filtered_here() {
    let krause = "From: \"Hausverwaltung Krause\" <info@krause.example>\nTo: jan@example.com\nSubject: Nebenkosten 2026\nDate: Thu, 1 Oct 2026 10:00:00 +0200\nMessage-ID: <a@x>";
    let anna = "From: Anna <anna@mail.example>\nTo: maya@example.org\nCc: Jan <jan@example.com>\nSubject: Picnic\nDate: Tue, 1 Sep 2026 10:00:00 +0200\nMessage-ID: <b@x>";
    let files = [
        (
            "a.eml",
            eml(krause, "The heating got dearer.", Some("bill.pdf")),
        ),
        ("2025/b.EML", eml(anna, "Bring a blanket.", None)),
        ("noise.eml", "Just some text.".to_string()),
        ("notes.txt", eml(krause, "", None)),
    ];
    let (mut h, _, folder) = with_email_folder("email-folder-filter", &files);
    let (a, b) = ("a.eml", "2025/b.EML");
    for (filter, expected) in [
        (json!({}), &[a, b][..]),
        (json!({ "from": ["KRAUSE.example"] }), &[a]),
        (json!({ "from": ["hausverwaltung", "anna@"] }), &[a, b]),
        (json!({ "from": ["jan@"] }), &[]),
        (json!({ "to": ["jan@example.com"] }), &[a, b]),
        (json!({ "to": ["maya"] }), &[b]),
        (json!({ "from": ["anna"], "to": [" "] }), &[b]),
        (json!({ "words": "heating nebenkosten" }), &[a]),
        (json!({ "words": "heating picnic" }), &[]),
        (json!({ "words": "bill.pdf" }), &[a]),
        (json!({ "attachment": true }), &[a]),
        (json!({ "after": "2026-10-01T08:00:00Z" }), &[a]),
        (json!({ "before": "2026-10-01T08:00:00Z" }), &[b]),
        (json!({ "from": ["krause"], "words": "blanket" }), &[]),
    ] {
        assert_eq!(found(&mut h, &folder, filter.clone()), expected, "{filter}");
    }
}

// ----------------------------------------------------------------------------
#[test]
fn a_folders_emails_come_in_with_the_attachments_wanted_and_are_known() {
    let named = "From: a@x\nSubject: Bill\nDate: Thu, 1 Oct 2026 10:00:00 +0200\nMessage-ID: <a@x>";
    let bare = "From: a@x\nSubject: Bare\nDate: Thu, 1 Sep 2026 10:00:00 +0200";
    let files = [
        ("a.eml", eml(named, "One", Some("bill.pdf"))),
        ("sub/b.eml", eml(bare, "Two", Some("data.zip"))),
        ("c.eml", eml(&bare.replace("Bare", "Left"), "Three", None)),
    ];
    let (mut h, dir, folder) = with_email_folder("email-folder-import", &files);
    fs::write(dir.with_file_name("out.eml"), eml(named, "Out", None)).unwrap();
    let import = |h: &mut Harness, files: Value| {
        let args = json!({
            "folder": folder, "files": files, "topics": [OTHER],
            "attachments": { "enabled": true, "patterns": ["*.pdf"], "max-size": 10 },
        });
        let sent = h.call_waiting("email_folder_import", args);
        reply(&sent).clone()
    };
    let refused = import(&mut h, json!(["a.eml"]));
    assert_eq!(refused["err"]["code"], "not_found", "before a search");
    assert_eq!(found(&mut h, &folder, json!({})).len(), 3);
    let refused = import(&mut h, json!(["a.eml", "../out.eml"]));
    assert_eq!(refused["err"]["code"], "not_found");
    let index = h.app.vault.index();
    let written = index.remote_values(DocumentType::Email, None, MESSAGE_ID);
    assert!(written.is_empty(), "{written:?}");

    let in_sub = Path::new("sub").join("b.eml");
    let answer = import(&mut h, json!(["a.eml", in_sub]));
    let ids: Vec<Id> = serde_json::from_value(answer["ok"]["imported"].clone()).unwrap();
    let index = h.app.vault.index();
    let attached = ids.iter().map(|id| index.attachments_of(*id).count());
    assert_eq!(attached.collect::<Vec<_>>(), [1, 0]);
    let topic = Id::parse(OTHER).unwrap();
    assert!(
        ids.iter()
            .all(|id| index.get(id).unwrap().topics() == [topic])
    );
    assert_eq!(picked(&mut h, &dir), folder, "picked again, it is the same");
    let listed = found(&mut h, &folder, json!({}));
    assert_eq!(listed, ["a.eml+", "c.eml", "sub/b.eml+"]);
}

// ----------------------------------------------------------------------------
#[test]
fn a_folders_changed_file_is_read_again_and_one_gone_is_left_out() {
    let mail = |subject: &str| eml(&format!("From: a@x\nSubject: {subject}"), "Text", None);
    let files = [("a.eml", mail("First")), ("b.eml", mail("Second"))];
    let (mut h, dir, folder) = with_email_folder("email-folder-changed", &files);
    let first = json!({ "words": "first" });
    assert_eq!(found(&mut h, &folder, first.clone()), ["a.eml"]);
    fs::write(dir.join("a.eml"), mail("Another one")).unwrap();
    assert!(found(&mut h, &folder, first).is_empty());
    assert_eq!(
        found(&mut h, &folder, json!({ "words": "another" })),
        ["a.eml"]
    );
    fs::remove_file(dir.join("a.eml")).unwrap();
    assert_eq!(found(&mut h, &folder, json!({})), ["b.eml"]);

    fs::remove_dir_all(&dir).unwrap();
    let args = json!({ "folder": folder, "filter": {} });
    let sent = h.call_waiting("email_folder_search", args.clone());
    assert_eq!(reply(&sent)["err"]["text"]["key"], "watch.no_folder");
    let vault = h.vault();
    crate::vaults::switch_to(&mut h.app, vault);
    h.wait_indexed();
    h.take();
    let sent = h.call_waiting("email_folder_search", args);
    assert_eq!(reply(&sent)["err"]["code"], "not_found", "another vault");
}
