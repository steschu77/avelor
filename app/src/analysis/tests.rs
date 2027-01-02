use std::fs;
use std::sync::{Arc, Mutex};

use av_utils::datetime::DateTime;
use av_vault::document::{Document, FileFormat};
use av_vault::envelope::{DocumentType, Email, Roles, Source};
use av_vault::shared::{DocType, OneOrMany};
use av_vault::vault::SaveOutcome;
use serde_json::{Value, json};

use super::answer::{
    CHECKS_PER_EMAIL, FoundTask, Lite, Medium, POINT_CHARS, TITLE_CHARS, parse, parse_document,
};
use super::apply::{apply_document, apply_lite, medium_messages};
use super::context::{BODY_CHARS, Context, DocText, EmailText, attachment_texts, context};
use super::request::{
    DOCUMENT_MEDIUM_SHAPE, DOCUMENT_SHAPE, LITE_SHAPE, LITE_TOKENS, MEDIUM_SHAPE, MEDIUM_TOKENS,
    again, document_request, request_for,
};
use super::*;
use crate::ai;
use crate::app::App;
use crate::feature_settings::{Analysis, AnalysisLevel, ModelChoice, WatchKind};
use crate::testing::{FakeOllama, Harness, parse as parse_sent, shown};
use crate::texts::Text;

const OLLAMA_ID: &str = "01a0e1cc-a24c-7490-82fe-e75669985b60";
const EMAIL_ID: &str = "01a0e1cc-a24c-7490-82fe-e75669985b61";
const EMAIL_2: &str = "01a0e1cc-a24c-7490-82fe-e75669985b62";
const FLAT: &str = "01a0e1cc-a24c-7490-82fe-e75669985b63";
const OLD: &str = "01a0e1cc-a24c-7490-82fe-e75669985b64";

// ----------------------------------------------------------------------------
fn ctx() -> Context {
    Context {
        labels: vec![
            "Rechnungen".into(),
            "Umzug".into(),
            "Steuer".into(),
            "Bank".into(),
        ],
        topics: vec![
            (Id::parse(FLAT).unwrap(), "Wohnung Köln".into()),
            (Id::parse(OLD).unwrap(), "Auto".into()),
        ],
        types: vec![
            "bill".into(),
            "letter".into(),
            "Steuerbescheid".into(),
            "newsletter".into(),
            "notification".into(),
        ],
    }
}

// ----------------------------------------------------------------------------
fn typed_file(doc_type: &str) -> String {
    let id = Id::generate();
    format!("---\ntitle: T\ndocument:\n  type: {doc_type}\navelor:\n  id: {id}\n---\n")
}

// ----------------------------------------------------------------------------
fn email_file(id: &str, subject: &str, more: &str) -> String {
    format!(
        "---\nemail:\n  subject: '{subject}'\n  from: Stadtwerke <info@stadtwerke.example>\navelor:\n  id: {id}\n{more}---\nIhre Abschlagszahlung ist fällig.\n"
    )
}

// ----------------------------------------------------------------------------
#[test]
fn the_context_holds_the_labels_in_use_and_the_active_topics() {
    let files = [
        (
            "Email/a.md",
            email_file(EMAIL_ID, "A", "tags: [Umzug, Rechnungen]\n"),
        ),
        (
            "Email/b.md",
            email_file(EMAIL_2, "B", "tags: [rechnungen]\n"),
        ),
        (
            "Topics/f.md",
            format!("---\ntitle: Wohnung\ntopic: {{}}\navelor:\n  id: {FLAT}\n---\n"),
        ),
        (
            "Topics/o.md",
            format!(
                "---\ntitle: Altes Auto\ntopic: {{}}\navelor:\n  id: {OLD}\n  archived: true\n---\n"
            ),
        ),
        ("Documents/s.md", typed_file("Steuerbescheid")),
        ("Documents/b.md", typed_file("BILL")),
    ];
    let h = Harness::with_vault("analysis-context", &files);
    let ctx = context(h.app.vault.index());
    assert_eq!(
        ctx.labels,
        ["Rechnungen", "Umzug"],
        "most used first, spelled as first seen"
    );
    assert_eq!(
        ctx.topics,
        [(Id::parse(FLAT).unwrap(), "Wohnung".to_string())]
    );
    assert!(ctx.types.starts_with(&["bill".to_string()]));
    assert!(!ctx.types.iter().any(|g| g == "note"), "never a note");
    assert_eq!(ctx.types.last().map(String::as_str), Some("Steuerbescheid"));
}

// ----------------------------------------------------------------------------
#[test]
fn the_request_lists_the_choices_and_cuts_the_body() {
    let email = EmailText {
        id: Id::generate(),
        title: "Abschlag".into(),
        subject: "AW: [#4711] Abschlag".into(),
        from: "info@stadtwerke.example".into(),
        to: "jan@example.com".into(),
        date: None,
        body: "Body".into(),
        attachments: Vec::new(),
        fill: false,
    };
    let request = request_for(AnalysisLevel::Lite, "m", &ctx(), &email);
    assert_eq!(request.model, "m");
    let asked = again(request.clone(), "Sorry.", LITE_SHAPE);
    assert_eq!(asked.messages.len(), 3);
    assert_eq!(asked.messages[1].role, av_llm::Role::Assistant);
    let Some(av_llm::Part::Text(reminder)) = asked.messages[2].parts.first() else {
        panic!("{:?}", asked.messages);
    };
    assert!(reminder.starts_with("That wasn't the JSON object"));
    assert!(reminder.contains(LITE_SHAPE), "{reminder}");
    assert_eq!(request.think, Some(false));
    let system = request.system.as_deref().unwrap();
    assert!(
        !system.contains("- kind:") && system.contains("- type:") && !system.contains("- check:"),
        "{system}"
    );
    let medium = request_for(AnalysisLevel::Medium, "m", &ctx(), &email);
    let system = medium.system.as_deref().unwrap();
    assert!(system.contains(MEDIUM_SHAPE), "{system}");
    assert!(
        system.contains("- check:")
            && system.contains("- reply:")
            && system.contains("- questions:")
            && system.contains("- tasks:")
    );
    let asked = again(medium.clone(), "Sorry.", MEDIUM_SHAPE);
    let Some(av_llm::Part::Text(reminder)) = asked.messages[2].parts.first() else {
        panic!("{:?}", asked.messages);
    };
    assert!(reminder.contains(MEDIUM_SHAPE), "{reminder}");
    let empty = again(request.clone(), "  ", LITE_SHAPE);
    assert_eq!(
        empty.messages.len(),
        1,
        "an empty answer is just asked again"
    );
    assert!(
        request
            .system
            .as_deref()
            .unwrap()
            .contains("one JSON object")
    );
    let Some(av_llm::Part::Text(text)) = request.messages[0].parts.first() else {
        panic!("{:?}", request.messages);
    };
    assert!(
        text.starts_with("Types:\n- bill\n- letter\n- Steuerbescheid\n"),
        "{text}"
    );
    assert!(text.contains("Labels:\n- Rechnungen\n- Umzug\n"), "{text}");
    assert!(
        text.contains("Projects:\n- Wohnung Köln\n- Auto\n"),
        "{text}"
    );
    assert!(
        text.contains(
            "Subject: AW: [#4711] Abschlag\nFrom: info@stadtwerke.example\nTo: jan@example.com\n"
        ),
        "{text}"
    );
    let empty = request_for(AnalysisLevel::Lite, "m", &Context::default(), &email);
    let Some(av_llm::Part::Text(text)) = empty.messages[0].parts.first() else {
        panic!();
    };
    assert!(
        text.starts_with("Types:\n(none)\n\nLabels:\n(none)\n\nProjects:\n(none)\n"),
        "{text}"
    );

    let long = "ä".repeat(BODY_CHARS + 5);
    let mut doc = Document::create(
        Roles::default(),
        Source::Created(Default::default()),
        "T".into(),
        Vec::new(),
        FileFormat::Markdown,
        DateTime::now(),
    );
    doc.set_content(long);
    let text = EmailText::of(&doc);
    assert_eq!(text.body.chars().count(), BODY_CHARS + 4, "cut, marked");
    assert!(text.body.ends_with("\n[\u{2026}]"));
    assert_eq!((text.subject.as_str(), text.to.as_str()), ("T", ""));

    doc.set_email(Some(Email {
        subject: Some("AW: T".into()),
        to: OneOrMany::from_vec(vec!["a@example.com".into(), "b@example.com".into()]),
        ..Default::default()
    }));
    let text = EmailText::of(&doc);
    assert_eq!(
        (text.title.as_str(), text.subject.as_str(), text.to.as_str()),
        ("T", "AW: T", "a@example.com, b@example.com"),
        "the subject as the email came"
    );
}

// ----------------------------------------------------------------------------
/// The attachment `Rechnung.pdf` of the email "Abschlag", read to `body`,
/// dated `date`.
fn doc_text(body: &str, date: Option<DateTime>) -> DocText {
    DocText {
        id: Id::generate(),
        title: "Rechnung".into(),
        name: "Rechnung.pdf".into(),
        date,
        email: Some(("Abschlag".into(), "info@stadtwerke.example".into())),
        body: body.into(),
        asked: false,
    }
}

// ----------------------------------------------------------------------------
#[test]
fn an_attachment_is_asked_for_as_a_document() {
    let request = document_request(
        AnalysisLevel::Medium,
        "m",
        &ctx(),
        &doc_text("Betrag 42 EUR", None),
    );
    let system = request.system.as_deref().unwrap();
    assert!(system.starts_with("You sort documents.") && system.contains(DOCUMENT_SHAPE));
    assert!(
        system.contains("- type:") && !system.contains("- kind:"),
        "{system}"
    );
    assert_eq!(request.think, Some(false));
    let Some(av_llm::Part::Text(text)) = request.messages[0].parts.first() else {
        panic!("{:?}", request.messages);
    };
    assert!(
        text.starts_with(
            "Types:\n- bill\n- letter\n- Steuerbescheid\n- newsletter\n- notification\n\nLabels:\n"
        ),
        "{text}"
    );
    assert!(
        text.contains(
            "The document:\nFile: Rechnung.pdf\nAttached to the email: Abschlag (from info@stadtwerke.example)\n\nBetrag 42 EUR"
        ),
        "{text}"
    );
    let asked = again(request, "Sorry.", DOCUMENT_SHAPE);
    let Some(av_llm::Part::Text(reminder)) = asked.messages[2].parts.first() else {
        panic!("{:?}", asked.messages);
    };
    assert!(reminder.contains(DOCUMENT_SHAPE), "{reminder}");
}

// ----------------------------------------------------------------------------
#[test]
fn an_attachments_answer_takes_a_listed_type_and_its_own_date() {
    let email_date = DateTime::from_ymd_hms(2026, 10, 12, 9, 30, 0).unwrap();
    let doc = doc_text("", Some(email_date));
    let read = |answer: &str| {
        parse_document(answer, AnalysisLevel::Lite, &ctx(), &doc, DateTime::now())
            .unwrap()
            .0
    };
    let lite = read(
        r#"{"title": "Stadtwerke Abschlag Oktober", "date": "2026-10-01", "type": "BILL", "labels": ["rechnungen"], "projects": ["Auto"]}"#,
    );
    assert_eq!(lite.title.as_deref(), Some("Stadtwerke Abschlag Oktober"));
    assert_eq!(
        lite.doc_type.as_deref(),
        Some("bill"),
        "as the list spells it"
    );
    assert_eq!(
        lite.date,
        Some(DateTime::from_ymd_hms(2026, 10, 1, 12, 0, 0).unwrap()),
        "that day at noon UTC"
    );
    assert_eq!(lite.labels, ["Rechnungen"]);
    assert_eq!(lite.topics, [Id::parse(OLD).unwrap()]);

    assert_eq!(
        read(r#"{"type": "Mahnung"}"#).doc_type,
        None,
        "only from the list"
    );
    assert_eq!(read(r#"{"type": null, "date": null}"#), Lite::default());
    let date = |date: &str| read(&format!(r#"{{"date": "{date}"}}"#)).date;
    assert!(
        date("2026-10-13T08:00:00Z").is_some(),
        "a day after the email"
    );
    assert_eq!(date("2026-10-14"), None, "later than the email");
    assert_eq!(date("1899-12-31"), None);
    assert_eq!(date("2026-13-01"), None);
    assert_eq!(date("1.10.2026"), None);
    assert_eq!(
        read(r#"{"title": "Rechnung"}"#).title,
        None,
        "its own title"
    );
    assert!(parse_document("Sorry.", AnalysisLevel::Lite, &ctx(), &doc, DateTime::now()).is_err());
}

// ----------------------------------------------------------------------------
#[test]
fn applying_to_an_attachment_keeps_a_type_it_has() {
    let roles = Roles {
        document: Some(Default::default()),
        ..Default::default()
    };
    let mut doc = Document::create(
        roles,
        Source::Remote(Default::default()),
        String::new(),
        Vec::new(),
        FileFormat::Markdown,
        DateTime::now(),
    );
    let date = DateTime::from_ymd_hms(2026, 10, 1, 12, 0, 0).unwrap();
    let lite = Lite {
        title: Some("Stadtwerke Abschlag".into()),
        doc_type: Some("bill".into()),
        date: Some(date),
        labels: vec!["Rechnungen".into()],
        ..Lite::default()
    };
    apply_document(&mut doc, &lite);
    assert_eq!(
        (doc.title(), doc.date()),
        ("Stadtwerke Abschlag", Some(date))
    );
    let doc_type = |doc: &Document| doc.roles().document.clone().unwrap().doc_type;
    assert_eq!(doc_type(&doc), Some(DocType::Bill));
    assert_eq!(doc.labels(), ["Rechnungen"]);
    let letter = Lite {
        doc_type: Some("letter".into()),
        ..Lite::default()
    };
    apply_document(&mut doc, &letter);
    assert_eq!(doc_type(&doc), Some(DocType::Bill), "a type it has stays");
}

// ----------------------------------------------------------------------------
#[test]
fn applying_to_an_email_gives_it_a_type_unless_it_has_one() {
    let roles = Roles {
        email: Some(Email::default()),
        ..Default::default()
    };
    let mut doc = Document::create(
        roles,
        Source::Created(Default::default()),
        "Rechnung".into(),
        Vec::new(),
        FileFormat::Markdown,
        DateTime::now(),
    );
    let lite = Lite {
        doc_type: Some("bill".into()),
        ..Lite::default()
    };
    apply_lite(&mut doc, &lite);
    let doc_type = |doc: &Document| doc.roles().document.clone().and_then(|d| d.doc_type);
    assert_eq!(
        doc_type(&doc),
        Some(DocType::Bill),
        "beside the email block"
    );
    assert_eq!(doc.kind(), DocumentType::Email, "still a mail");

    let again = Lite {
        doc_type: Some("letter".into()),
        ..Lite::default()
    };
    apply_lite(&mut doc, &again);
    assert_eq!(doc_type(&doc), Some(DocType::Bill), "a type it has stays");
}

// ----------------------------------------------------------------------------
#[test]
fn the_answer_is_read_against_the_lists() {
    let answer = "Sure! ```json\n{\"title\": \"  Abschlag Oktober \", \"labels\": [\"rechnungen\", \"Unbekannt\", \"Rechnungen\", \"Umzug\", \"Steuer\", \"Bank\"], \"projects\": [\"wohnung köln\", \"Garten\", \"Auto\", \"Wohnung Köln\"]}\n``` Done.";
    let (lite, medium) = parse(answer, AnalysisLevel::Lite, &ctx(), "AW: Abschlag", None).unwrap();
    assert_eq!(lite.title.as_deref(), Some("Abschlag Oktober"));
    assert_eq!((lite.doc_type, medium), (None, None));
    assert_eq!(
        lite.labels,
        ["Rechnungen", "Umzug", "Steuer"],
        "known, once, three"
    );
    let topics = [Id::parse(FLAT).unwrap(), Id::parse(OLD).unwrap()];
    assert_eq!(lite.topics, topics);

    let lite = |answer: &str, title: &str| parse(answer, AnalysisLevel::Lite, &ctx(), title, None);
    let same = lite(r#"{"title": " Abschlag ", "labels": "Bank"}"#, "Abschlag");
    assert_eq!(
        same.unwrap().0,
        Lite {
            title: None,
            labels: vec!["Bank".into()],
            topics: vec![],
            ..Lite::default()
        },
        "the email's own title is no change; one label as a string"
    );
    let doc_type = |answer: &str| lite(answer, "t").unwrap().0.doc_type;
    assert_eq!(
        doc_type(r#"{"type": "BILL"}"#).as_deref(),
        Some("bill"),
        "as the list spells it"
    );
    assert_eq!(
        doc_type(r#"{"type": "Mahnung"}"#),
        None,
        "only the listed types"
    );
    let long = format!(r#"{{"title": "{}"}}"#, "x".repeat(200));
    let cut = lite(&long, "t").unwrap().0.title.unwrap();
    assert_eq!(cut.chars().count(), TITLE_CHARS);
    assert_eq!(lite(r#"{"title": "  "}"#, "t").unwrap().0.title, None);
    let copied = lite(LITE_SHAPE, "t").unwrap().0;
    assert_eq!(copied, Lite::default(), "the request's own object");
    let dots = lite(r#"{"title": "And then..."}"#, "t").unwrap().0.title;
    assert_eq!(dots.as_deref(), Some("And then..."));

    for bad in ["Sorry, I can't.", "{not json}", "[1, 2]", "} {"] {
        let refused = lite(bad, "t");
        assert_eq!(
            refused.err().map(|e| e.render()).as_deref(),
            Some("The answer wasn't the JSON object asked for."),
            "{bad}"
        );
    }
}

// ----------------------------------------------------------------------------
#[test]
fn medium_reads_the_points_the_reply_and_the_questions() {
    let medium = |answer: &str| {
        parse(answer, AnalysisLevel::Medium, &ctx(), "t", None)
            .unwrap()
            .1
    };
    let long = "x".repeat(POINT_CHARS + 10);
    let answer = format!(
        r#"{{"check": [" Der Betrag ", "", "{long}", "Die Frist", "Zu viel"], "reply": " Danke! ", "questions": "Warum?"}}"#
    );
    let found = medium(&answer).unwrap();
    assert_eq!(found.check.len(), CHECKS_PER_EMAIL, "{found:?}");
    assert_eq!(found.check[0], "Der Betrag");
    assert_eq!(found.check[1].chars().count(), POINT_CHARS, "cut");
    assert_eq!(found.reply.as_deref(), Some("Danke!"));
    assert_eq!(found.questions, ["Warum?"]);

    let notification =
        medium(r#"{"type": "notification", "check": ["Der Betrag"], "reply": "Danke!"}"#);
    assert_eq!(
        notification,
        Some(Medium {
            check: vec!["Der Betrag".into()],
            ..Medium::default()
        }),
        "no reply to a notification"
    );
    let newsletter =
        r#"{"type": "newsletter", "check": ["Rabatt"], "reply": "Nein", "questions": ["Was?"]}"#;
    assert_eq!(medium(newsletter), None, "nothing for a newsletter");
    let nothing = r#"{"reply": null, "check": [], "questions": ["Was?"]}"#;
    assert_eq!(
        medium(nothing),
        None,
        "questions alone make no conversation"
    );
    assert_eq!(medium(MEDIUM_SHAPE), None, "the request's own object");
}

// ----------------------------------------------------------------------------
#[test]
fn medium_messages_follow_each_other() {
    let account = Id::parse(OLLAMA_ID).unwrap();
    let now = DateTime::now();
    let medium = Medium {
        check: vec!["Der Betrag".into(), "Die Frist".into()],
        reply: Some("Danke!".into()),
        questions: vec!["Warum?".into()],
        tasks: vec![],
    };
    let messages = medium_messages(&medium, "m", account, now);
    let [points, reply] = &messages[..] else {
        panic!("{messages:?}");
    };
    assert_eq!(points.content.as_deref(), Some("- Der Betrag\n- Die Frist"));
    assert_eq!((points.parent, reply.parent), (None, points.id));
    assert_eq!(reply.content.as_deref(), Some("Danke!"));
    assert!(points.suggestions.is_empty());
    assert_eq!(reply.suggestions, ["Warum?"]);
    assert_eq!(
        (reply.model.as_deref(), reply.account),
        (Some("m"), Some(account))
    );
    assert!(reply.is_reply());

    let only_reply = Medium {
        check: vec![],
        ..medium
    };
    let messages = medium_messages(&only_reply, "m", account, now);
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].parent, None);
    assert_eq!(messages[0].suggestions, ["Warum?"]);
}

// ----------------------------------------------------------------------------
#[test]
fn medium_reads_the_tasks_with_a_day_the_email_can_mean() {
    let sent = DateTime::from_ymd_hms(2026, 11, 13, 1, 30, 0).unwrap();
    let tasks = |tasks: &str, doc_type: &str| {
        let answer = format!(r#"{{"type": "{doc_type}", "tasks": {tasks}}}"#);
        parse(&answer, AnalysisLevel::Medium, &ctx(), "t", Some(sent))
            .unwrap()
            .1
            .map(|medium| medium.tasks)
    };
    let bill =
        r#"[{"title": " Pay the bill ", "due": "2026-11-20", "why": "Please pay by Friday."}]"#;
    let found = tasks(bill, "bill").expect("a task alone makes a conversation");
    assert_eq!(found[0].title, "Pay the bill");
    assert_eq!(
        found[0].due.unwrap().as_iso8601(),
        "2026-11-20",
        "the day alone"
    );
    assert_eq!(found[0].why.as_deref(), Some("Please pay by Friday."));
    assert!(tasks(bill, "notification").is_some());
    assert_eq!(tasks(bill, "newsletter"), None);

    let due = |due: &str| {
        let answer = format!(r#"[{{"title": "Pay", "due": {due}}}]"#);
        let day = tasks(&answer, "bill").unwrap()[0].due;
        day.map(|day| day.as_iso8601())
    };
    assert_eq!(
        due(r#""2026-11-12""#).as_deref(),
        Some("2026-11-12"),
        "still the 12th in America"
    );
    for none in [
        "null",
        r#""YYYY-MM-DD""#,
        r#""Friday""#,
        r#""2026-11-11""#,
        "20261120",
    ] {
        assert_eq!(due(none), None, "{none}: the task stays, without a day");
    }

    let many = r#"[{"title": "..."}, "Call", {"title": "call", "why": "Again"}, {"title": "Pay", "why": "Pay"}, {"due": "2026-11-20"}, {"title": "Sign"}, {"title": "Send"}]"#;
    let found = tasks(many, "bill").unwrap();
    let titles: Vec<&str> = found.iter().map(|task| task.title.as_str()).collect();
    assert_eq!(titles, ["Call", "Pay", "Sign"], "named, once, three");
    assert_eq!(found[1].why, None, "the title again says nothing");
    assert_eq!(
        tasks(r#"{"title": "Pay"}"#, "bill").unwrap().len(),
        1,
        "one without a list"
    );
    assert_eq!(tasks("[]", "bill"), None);
}

// ----------------------------------------------------------------------------
#[test]
fn the_tasks_are_proposed_under_the_points() {
    let account = Id::parse(OLLAMA_ID).unwrap();
    let due = DateTime::from_iso8601("2026-11-20").unwrap();
    let mut medium = Medium {
        check: vec!["Der Betrag".into()],
        reply: Some("Danke!".into()),
        tasks: vec![FoundTask {
            title: "Bezahlen".into(),
            due: Some(due),
            why: Some("Bitte bis Freitag.".into()),
        }],
        ..Medium::default()
    };
    let messages = medium_messages(&medium, "m", account, DateTime::now());
    let [points, reply] = &messages[..] else {
        panic!("{messages:?}");
    };
    let [proposal] = &points.proposals[..] else {
        panic!("{points:?}");
    };
    assert_eq!(proposal.title, "Bezahlen");
    assert_eq!(proposal.why.as_deref(), Some("Bitte bis Freitag."));
    assert_eq!(
        (proposal.task.status.as_deref(), proposal.task.due),
        (Some("todo"), Some(due))
    );
    assert!(reply.proposals.is_empty());

    medium.check.clear();
    let messages = medium_messages(&medium, "m", account, DateTime::now());
    let [tasks, reply] = &messages[..] else {
        panic!("{messages:?}");
    };
    assert_eq!((&tasks.content, tasks.proposals.len()), (&None, 1));
    assert_eq!(reply.parent, tasks.id);
}

// ----------------------------------------------------------------------------
#[test]
fn applying_keeps_the_subject_and_adds_to_what_the_email_has() {
    let roles = Roles {
        email: Some(Email {
            subject: Some("AW: Abschlag".into()),
            ..Email::default()
        }),
        ..Default::default()
    };
    let source = Source::Created(Default::default());
    let mut doc = Document::create(
        roles,
        source,
        String::new(),
        Vec::new(),
        FileFormat::Markdown,
        DateTime::now(),
    );
    doc.set_labels(vec!["umzug".into()]);
    let flat = Id::parse(FLAT).unwrap();
    doc.join_topic(flat);
    let lite = Lite {
        title: Some("Abschlag Oktober".into()),
        labels: vec!["Umzug".into(), "Rechnungen".into()],
        topics: vec![flat, Id::parse(OLD).unwrap()],
        ..Lite::default()
    };
    apply_lite(&mut doc, &lite);
    assert_eq!(doc.title(), "Abschlag Oktober");
    let email = doc.roles().email.clone().unwrap();
    assert_eq!(email.subject.as_deref(), Some("AW: Abschlag"));
    assert_eq!(doc.labels(), ["umzug", "Rechnungen"]);
    assert_eq!(doc.topics(), [flat, Id::parse(OLD).unwrap()]);

    let again = Lite {
        title: Some("Abschlag".into()),
        ..Lite::default()
    };
    apply_lite(&mut doc, &again);
    assert_eq!(doc.title(), "Abschlag Oktober", "the first title stays");
}

// ----------------------------------------------------------------------------
/// A vault with an Ollama account at `address` offering `m` (with
/// `extra` lines in its block), two emails, an email with labels and a
/// topic.
fn with_emails(name: &str, address: &str, extra: &str) -> Harness {
    let account =
        format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n{extra}");
    let files = [
        (".avelor/accounts/ollama.yaml", account),
        (
            "Email/a.md",
            email_file(EMAIL_ID, "AW: [#4711] Abschlag", ""),
        ),
        ("Email/b.md", email_file(EMAIL_2, "Abschlag", "")),
        (
            "Email/c.md",
            email_file(&Id::generate().to_string(), "C", "tags: [Rechnungen]\n"),
        ),
        (
            "Topics/f.md",
            format!("---\ntitle: Wohnung\ntopic: {{}}\navelor:\n  id: {FLAT}\n---\n"),
        ),
    ];
    Harness::with_vault(name, &files)
}

// ----------------------------------------------------------------------------
/// The analysis at `level`, run by itself, with `m` of the Ollama account.
fn at(level: AnalysisLevel) -> Analysis {
    let model = ModelChoice {
        account: Id::parse(OLLAMA_ID).unwrap(),
        model: "m".into(),
    };
    Analysis {
        level,
        auto: true,
        model: Some(model),
    }
}

// ----------------------------------------------------------------------------
/// The emails `emails` and the documents `documents` of Fetch email.
fn emails(emails: Vec<Id>, documents: Vec<Id>) -> Batch {
    Batch::email("jan@example.com".to_string(), emails, documents)
}

// ----------------------------------------------------------------------------
/// `batch` analysed with the vault set to `analysis`.
fn analyse(app: &mut App, batch: Batch, analysis: &Analysis) {
    app.settings.set_analysis(analysis.clone());
    super::analyse(app, batch);
}

// ----------------------------------------------------------------------------
/// What the page got until the job ended, parsed.
fn until_done(h: &mut Harness) -> Vec<Value> {
    let ended = |sent: &[String]| sent.iter().any(|m| m.contains(r#""state":"done""#));
    parse_sent(&h.wait_for(ended))
}

// ----------------------------------------------------------------------------
fn of<'a>(sent: &'a [Value], ev: &str) -> Vec<&'a Value> {
    sent.iter()
        .filter(|m| m["ev"] == ev)
        .map(|m| &m["data"])
        .collect()
}

// ----------------------------------------------------------------------------
#[test]
fn an_analysis_writes_the_title_labels_and_topics() {
    let answer = r#"{"title": "Abschlag Oktober", "labels": ["rechnungen"], "projects": ["Wohnung"], "reply": "Danke!"}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let mut h = with_emails("analysis-run", &address, "");
    let ids = vec![Id::parse(EMAIL_ID).unwrap()];
    analyse(
        &mut h.app,
        emails(ids, Vec::new()),
        &at(AnalysisLevel::Lite),
    );
    let sent = until_done(&mut h);

    let jobs = of(&sent, "job");
    assert_eq!(
        shown(&jobs[0]["label"]),
        "Analysing email · jan@example.com"
    );
    assert_eq!(shown(&jobs.last().unwrap()["summary"]), "1 analysed");
    assert!(of(&sent, "notice").is_empty(), "{sent:?}");
    assert_eq!(of(&sent, "entity")[0]["title"], "Abschlag Oktober");
    let text = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
    assert!(text.contains("title: Abschlag Oktober"), "{text}");
    assert!(text.contains("subject: 'AW: [#4711] Abschlag'"), "{text}");
    assert!(
        text.contains("- Rechnungen") && text.contains(FLAT),
        "{text}"
    );
    assert!(
        !h.vault().join("Conversations").exists(),
        "Lite writes no conversation"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_replaced_email_is_asked_only_for_the_type_it_lacks() {
    let answer = r#"{"type": "bill", "title": "Abschlag Oktober", "labels": ["Rechnungen"], "projects": ["Wohnung"], "check": ["Den Betrag prüfen"], "reply": "Danke!"}"#;
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m"])
        .replying(&[answer])
        .recording(&requests)
        .start();
    let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
    let sorted = format!(
        "---\ntitle: Abschlag\nemail:\n  from: Stadtwerke <info@stadtwerke.example>\ndocument:\n  type: bill\navelor:\n  id: {EMAIL_2}\n---\nIhre Abschlagszahlung ist fällig.\n"
    );
    let files = [
        (".avelor/accounts/ollama.yaml", account),
        (
            "Email/a.md",
            email_file(EMAIL_ID, "AW: [#4711] Abschlag", "tags: [Umzug]\n"),
        ),
        ("Email/b.md", sorted),
        (
            "Topics/f.md",
            format!("---\ntitle: Wohnung\ntopic: {{}}\navelor:\n  id: {FLAT}\n---\n"),
        ),
    ];
    let mut h = Harness::with_vault("analysis-refill", &files);
    let replaced = vec![Id::parse(EMAIL_ID).unwrap(), Id::parse(EMAIL_2).unwrap()];
    analyse(
        &mut h.app,
        emails(Vec::new(), Vec::new()).replaced(replaced),
        &at(AnalysisLevel::Medium),
    );
    let sent = until_done(&mut h);

    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1, "the email with a type isn't asked");
    let system = requests[0]["messages"][0]["content"].as_str().unwrap();
    assert!(
        system.contains(LITE_SHAPE) && !system.contains("- check:"),
        "asked at Lite: {system}"
    );
    let jobs = of(&sent, "job");
    assert_eq!(shown(&jobs.last().unwrap()["summary"]), "1 analysed");
    let text = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
    assert!(text.contains("type: bill"), "{text}");
    assert!(!text.contains("title:"), "asked for the type alone: {text}");
    assert!(
        text.contains("- Umzug") && !text.contains("Rechnungen") && !text.contains(FLAT),
        "its labels and topics stay: {text}"
    );
    assert!(
        !h.vault().join("Conversations").exists(),
        "no conversation for a replaced email"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_email_its_classification_keeps_from_the_model_is_left_out_and_told() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
    let secret = Id::generate().to_string();
    let files = [
        (".avelor/accounts/ollama.yaml", account),
        ("Email/a.md", email_file(EMAIL_ID, "Abschlag", "")),
        (
            "Email/s.md",
            email_file(&secret, "Befund", "  classification: sealed\n"),
        ),
    ];
    let mut h = Harness::with_vault("analysis-sealed", &files);
    let ids = vec![Id::parse(EMAIL_ID).unwrap(), Id::parse(&secret).unwrap()];
    analyse(
        &mut h.app,
        emails(ids, Vec::new()),
        &at(AnalysisLevel::Lite),
    );
    let sent = until_done(&mut h);
    assert_eq!(
        shown(&of(&sent, "job").last().unwrap()["summary"]),
        "1 analysed"
    );
    let notices = of(&sent, "notice");
    assert!(
        shown(&notices[0]["text"])
            .ends_with("1 entry left for a model on this PC, by their classification"),
        "{notices:?}"
    );
    let text = fs::read_to_string(h.vault().join("Email/s.md")).unwrap();
    assert!(!text.contains("Abschlag Oktober"), "untouched: {text}");
}

// ----------------------------------------------------------------------------
#[test]
fn medium_writes_a_chat_linked_to_the_email() {
    let answer = r#"{"title": "Abschlag Oktober", "check": ["Der Betrag ist neu."], "reply": "Danke, ist bezahlt.", "questions": ["Warum ist er hoeher?"], "tasks": [{"title": "Dauerauftrag anpassen", "due": null, "why": "Ihre Abschlagszahlung ist fällig."}]}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let mut h = with_emails("analysis-medium", &address, "");
    let email = Id::parse(EMAIL_ID).unwrap();
    analyse(
        &mut h.app,
        emails(vec![email], Vec::new()),
        &at(AnalysisLevel::Medium),
    );
    let sent = until_done(&mut h);

    assert_eq!(
        shown(&of(&sent, "job").last().unwrap()["summary"]),
        "1 analysed · 1 conversation · 1 task proposed"
    );
    assert!(of(&sent, "notice").is_empty(), "{sent:?}");
    let conversations: Vec<_> = fs::read_dir(h.vault().join("Conversations"))
        .unwrap()
        .collect();
    assert_eq!(conversations.len(), 1);

    let chat = h
        .app
        .vault
        .index()
        .all()
        .iter()
        .find(|e| e.doc().linked_to() == [email])
        .unwrap();
    let id = chat.doc().id();
    assert_eq!(chat.doc().title(), "Email analysis · Abschlag Oktober");
    assert_eq!(chat.doc().kind(), DocumentType::Conversation);
    let conversation = chat.doc().roles().conversation.clone().unwrap();
    let [points, reply] = &conversation.messages[..] else {
        panic!("{conversation:?}");
    };
    assert_eq!(points.content.as_deref(), Some("- Der Betrag ist neu."));
    assert_eq!(reply.parent, points.id);
    assert_eq!(reply.content.as_deref(), Some("Danke, ist bezahlt."));
    assert_eq!(conversation.active, reply.id);
    assert_eq!(reply.account, Some(Id::parse(OLLAMA_ID).unwrap()));

    // As the page opens it: the questions under the reply.
    let opened = h.call("chat_open", json!({ "id": id }));
    let messages = &opened[0]["ok"]["conversation"]["messages"];
    assert_eq!(messages[0]["role"], "assistant");
    assert!(messages[0].get("suggestions").is_none());
    let proposed = &messages[0]["proposals"][0];
    assert_eq!(proposed["title"], "Dauerauftrag anpassen");
    assert_eq!(proposed["task"], json!({ "status": "todo" }));
    assert_eq!(messages[1]["suggestions"], json!(["Warum ist er hoeher?"]));
}

// ----------------------------------------------------------------------------
#[test]
fn a_email_and_its_attachment_are_analysed_in_one_job() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let answers = [
        r#"{"type": "notification", "title": "Abschlag Oktober"}"#,
        r#"{"title": "Stadtwerke Rechnung", "date": "2026-10-01", "type": "bill"}"#,
    ];
    let address = FakeOllama::new(&["m"])
        .answering_in_turn(&answers)
        .recording(&requests)
        .start();
    let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
    let bill = Id::generate();
    let attachment = format!(
        "---\ndate: 2026-10-12T09:30:00Z\ndocument:\n  attached-to: {EMAIL_ID}\n  original:\n    file: r.pdf\n    name: Rechnung.pdf\nvia:\n  remote:\n    message-id: <m1@x>\navelor:\n  id: {bill}\n---\nBetrag: 42,00 EUR\n"
    );
    let files = [
        (".avelor/accounts/ollama.yaml", account),
        ("Email/a.md", email_file(EMAIL_ID, "Abschlag", "")),
        ("Attachments/r.md", attachment),
    ];
    let mut h = Harness::with_vault("analysis-attachment", &files);
    let email = vec![Id::parse(EMAIL_ID).unwrap()];
    analyse(
        &mut h.app,
        emails(email, vec![bill]),
        &at(AnalysisLevel::Medium),
    );
    let sent = until_done(&mut h);

    let jobs = of(&sent, "job");
    assert_eq!(jobs[0]["total"], 2);
    assert_eq!(shown(&jobs.last().unwrap()["summary"]), "2 analysed");
    assert!(of(&sent, "notice").is_empty(), "{sent:?}");
    let requests = requests.lock().unwrap();
    let user = |i: usize| {
        requests[i]["messages"][1]["content"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert!(
        user(0)
            .ends_with("Its attached files, as read:\n\n--- Rechnung.pdf ---\nBetrag: 42,00 EUR"),
        "{}",
        user(0)
    );
    assert!(user(1).contains("File: Rechnung.pdf\nAttached to the email: Abschlag"));
    let limit = |i: usize| &requests[i]["options"]["num_predict"];
    assert_eq!(limit(0), MEDIUM_TOKENS);
    assert_eq!(limit(1), LITE_TOKENS, "an attachment is Lite's");
    let text = fs::read_to_string(h.vault().join("Attachments/r.md")).unwrap();
    assert!(text.contains("title: Stadtwerke Rechnung"), "{text}");
    assert!(text.contains("date: 2026-10-01T12:00:00Z"), "{text}");
    assert!(text.contains("type: bill"), "{text}");
    assert!(
        !h.vault().join("Conversations").exists(),
        "Medium writes no conversation for an attachment, nor for this email"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn only_an_attachment_is_analysed_with_its_email() {
    let (bill, scan) = (Id::generate(), Id::generate());
    let file = |id: Id, link: &str, attached: &str| {
        format!(
            "---\n{link}document:\n{attached}  original:\n    file: {id}.pdf\navelor:\n  id: {id}\n---\nText\n"
        )
    };
    let (link, attached) = (
        format!("linked-to: {EMAIL_ID}\n"),
        format!("  attached-to: {EMAIL_ID}\n"),
    );
    let files = [
        ("Email/a.md", email_file(EMAIL_ID, "Abschlag", "")),
        ("Attachments/r.md", file(bill, "", &attached)),
        ("Scans/s.md", file(scan, &link, "")),
    ];
    let h = Harness::with_vault("analysis-attached", &files);
    let index = h.app.vault.index();
    let of = |id: Id| DocText::of(index, index.get(&id).unwrap()).email;
    assert_eq!(of(bill).unwrap().0, "Abschlag");
    assert_eq!(of(scan), None, "a scan linked to an email is no attachment");
    let email = Id::parse(EMAIL_ID).unwrap();
    assert_eq!(attachment_texts(index, email, |_| true).len(), 1);
}

// ----------------------------------------------------------------------------
#[test]
fn a_scan_at_medium_gets_points_to_check_in_a_chat_of_its_own() {
    let doc = DocText {
        email: None,
        ..doc_text("Betrag 42 EUR", None)
    };
    let request = document_request(AnalysisLevel::Medium, "m", &ctx(), &doc);
    assert_eq!(request.max_output, Some(MEDIUM_TOKENS));
    let system = request.system.as_deref().unwrap();
    assert!(
        system.contains(DOCUMENT_MEDIUM_SHAPE) && system.contains("- check:"),
        "{system}"
    );
    assert!(!system.contains("- reply:"), "{system}");
    let answer = r#"{"title": "Rechnung", "check": ["Der Betrag"], "reply": "Danke", "questions": ["Wann?"]}"#;
    let (_, medium) =
        parse_document(answer, AnalysisLevel::Medium, &ctx(), &doc, DateTime::now()).unwrap();
    let medium = medium.unwrap();
    assert_eq!(
        (medium.check, medium.reply, medium.questions),
        (
            vec!["Der Betrag".to_string()],
            None,
            vec!["Wann?".to_string()]
        )
    );
    let questions = r#"{"questions": ["Wann?"]}"#;
    let (_, none) = parse_document(
        questions,
        AnalysisLevel::Medium,
        &ctx(),
        &doc,
        DateTime::now(),
    )
    .unwrap();
    assert_eq!(none, None, "questions alone make no conversation");
    let (_, lite) =
        parse_document(answer, AnalysisLevel::Lite, &ctx(), &doc, DateTime::now()).unwrap();
    assert_eq!(lite, None);

    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
    let scan = Id::generate();
    let files = [
        (".avelor/accounts/ollama.yaml", account),
        (
            "Scans/s.md",
            format!(
                "---\ntitle: Seite 1\ndocument: {{}}\navelor:\n  id: {scan}\n---\nBetrag 42 EUR\n"
            ),
        ),
    ];
    let mut h = Harness::with_vault("analysis-scan", &files);
    let name = "Scanner".to_string();
    let batch = Batch::scans(WatchKind::Images, name, vec![scan]);
    analyse(&mut h.app, batch, &at(AnalysisLevel::Medium));
    let sent = until_done(&mut h);

    let jobs = of(&sent, "job");
    assert_eq!(shown(&jobs[0]["label"]), "Analysing scans \u{b7} Scanner");
    assert_eq!(
        shown(&jobs.last().unwrap()["summary"]),
        "1 analysed \u{b7} 1 conversation"
    );
    let text = fs::read_to_string(h.vault().join("Scans/s.md")).unwrap();
    assert!(
        text.contains("title: Seite 1"),
        "a title given stays: {text}"
    );
    let chat = h
        .app
        .vault
        .index()
        .all()
        .iter()
        .find(|e| e.doc().linked_to() == [scan])
        .unwrap();
    assert_eq!(chat.doc().title(), "Document analysis \u{b7} Seite 1");
    let conversation = chat.doc().roles().conversation.clone().unwrap();
    let [points] = &conversation.messages[..] else {
        panic!("{conversation:?}");
    };
    assert_eq!(points.content.as_deref(), Some("- Der Betrag"));
    assert_eq!(points.suggestions, ["Wann?"]);
}

// ----------------------------------------------------------------------------
#[test]
fn a_refused_scan_pick_is_told_in_the_watchs_words() {
    let mut h = with_emails("analysis-scan-no-pick", "http://127.0.0.1:9", "");
    let unpicked = Analysis {
        auto: true,
        ..Analysis::default()
    };
    let documents = || vec![Id::parse(EMAIL_ID).unwrap()];
    let name = "Scanner".to_string();
    let batch = Batch::scans(WatchKind::Images, name, documents());
    analyse(&mut h.app, batch, &unpicked);
    let sent = parse_sent(&h.take());
    assert_eq!(
        shown(&sent[0]["data"]["text"]),
        "Scan analysis \u{b7} Scanner: For the analysis, pick a model."
    );
    let name = "Bills".to_string();
    let batch = Batch::scans(WatchKind::Pdf, name, documents());
    assert_eq!(batch.label().render(), "Analysing PDFs \u{b7} Bills");
    analyse(&mut h.app, batch, &unpicked);
    let sent = parse_sent(&h.take());
    assert_eq!(
        shown(&sent[0]["data"]["text"]),
        "PDF analysis \u{b7} Bills: For the analysis, pick a model."
    );
}

// ----------------------------------------------------------------------------
#[test]
fn nothing_to_analyse_starts_nothing() {
    let mut h = with_emails("analysis-nothing", "http://127.0.0.1:9", "");
    let unpicked = Analysis {
        auto: true,
        ..Analysis::default()
    };
    analyse(&mut h.app, emails(Vec::new(), Vec::new()), &unpicked);
    assert!(h.take().is_empty(), "not even the refused pick");
}

// ----------------------------------------------------------------------------
#[test]
fn a_newsletter_gets_no_chat() {
    let answer = r#"{"type": "newsletter", "title": "Angebote", "check": ["Rabatt"], "reply": "Nein", "questions": ["Was?"]}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let mut h = with_emails("analysis-newsletter", &address, "");
    let ids = vec![Id::parse(EMAIL_ID).unwrap()];
    analyse(
        &mut h.app,
        emails(ids, Vec::new()),
        &at(AnalysisLevel::Medium),
    );
    let sent = until_done(&mut h);

    assert_eq!(
        shown(&of(&sent, "job").last().unwrap()["summary"]),
        "1 analysed"
    );
    let text = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
    assert!(text.contains("type: newsletter"), "{text}");
    assert!(!h.vault().join("Conversations").exists());
}

// ----------------------------------------------------------------------------
#[test]
fn an_unreadable_answer_is_asked_again() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let answers = ["Sorry.", r#"{"title": "Abschlag Oktober"}"#];
    let address = FakeOllama::new(&["m"])
        .answering_in_turn(&answers)
        .recording(&requests)
        .start();
    let mut h = with_emails("analysis-again", &address, "");
    analyse(
        &mut h.app,
        emails(vec![Id::parse(EMAIL_ID).unwrap()], Vec::new()),
        &at(AnalysisLevel::Lite),
    );
    let sent = until_done(&mut h);

    assert_eq!(
        shown(&of(&sent, "job").last().unwrap()["summary"]),
        "1 analysed"
    );
    assert!(of(&sent, "notice").is_empty(), "{sent:?}");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2);
    let messages = requests[1]["messages"].as_array().unwrap();
    let roles: Vec<_> = messages
        .iter()
        .map(|m| m["role"].as_str().unwrap())
        .collect();
    assert_eq!(roles, ["system", "user", "assistant", "user"]);
    assert_eq!(messages[2]["content"], "Sorry.");
    let reminder = messages[3]["content"].as_str().unwrap();
    assert!(
        reminder.starts_with("That wasn't the JSON object"),
        "{reminder}"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_cut_off_answer_is_not_asked_again() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m"])
        .replying(&[""])
        .cut_off()
        .recording(&requests)
        .start();
    let mut h = with_emails("analysis-cut", &address, "");
    let ids = vec![Id::parse(EMAIL_ID).unwrap()];
    analyse(
        &mut h.app,
        emails(ids, Vec::new()),
        &at(AnalysisLevel::Lite),
    );
    let sent = until_done(&mut h);

    assert_eq!(
        shown(&of(&sent, "job").last().unwrap()["summary"]),
        "1 failed"
    );
    let message = shown(&of(&sent, "notice")[0]["text"]);
    let cut_off = Text::new("analysis.cut_off").render();
    assert!(message.ends_with(&cut_off), "{message}");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1, "not asked again");
    assert_eq!(requests[0]["think"], false);
    assert_eq!(requests[0]["options"]["num_ctx"], ai::CONTEXT_TOKENS);
    assert_eq!(requests[0]["options"]["num_predict"], LITE_TOKENS);
}

// ----------------------------------------------------------------------------
#[test]
fn unreadable_answers_leave_the_mails_and_are_told_once() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m"])
        .replying(&["Sorry, I can't."])
        .recording(&requests)
        .start();
    let mut h = with_emails("analysis-bad", &address, "");
    let before = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
    let ids = vec![Id::parse(EMAIL_ID).unwrap(), Id::parse(EMAIL_2).unwrap()];
    analyse(
        &mut h.app,
        emails(ids, Vec::new()),
        &at(AnalysisLevel::Lite),
    );
    let sent = until_done(&mut h);

    assert_eq!(
        shown(&of(&sent, "job").last().unwrap()["summary"]),
        "2 failed"
    );
    let notices = of(&sent, "notice");
    assert_eq!(notices.len(), 1, "{sent:?}");
    let message = shown(&notices[0]["text"]);
    assert!(
        message
            .starts_with("Email analysis · jan@example.com: 2 of 2 emails couldn't be analysed;"),
        "{message}"
    );
    assert!(
        message.contains("wasn't the JSON object asked for. (asked 3 times)"),
        "{message}"
    );
    assert_eq!(
        requests.lock().unwrap().len(),
        6,
        "each email asked three times"
    );
    assert_eq!(
        fs::read_to_string(h.vault().join("Email/a.md")).unwrap(),
        before
    );
}

// ----------------------------------------------------------------------------
/// Both emails analysed as Lite with `m` at `address`, until the job is
/// paused: its id, and what was sent.
fn until_paused(h: &mut Harness) -> (Id, Vec<Value>) {
    let paused = |sent: &[String]| sent.iter().any(|m| m.contains(r#""state":"paused""#));
    let sent = parse_sent(&h.wait_for(paused));
    let job = of(&sent, "job").last().unwrap()["id"].clone();
    (serde_json::from_value(job).unwrap(), sent)
}

// ----------------------------------------------------------------------------
fn two_emails() -> Batch {
    let ids = vec![Id::parse(EMAIL_ID).unwrap(), Id::parse(EMAIL_2).unwrap()];
    emails(ids, Vec::new())
}

// ----------------------------------------------------------------------------
/// `job` resumed and run to its end: its summary.
fn resumed(h: &mut Harness, job: Id) -> String {
    let ended = |sent: &[String]| sent.iter().any(|m| m.contains(r#""state":"done""#));
    let sent = parse_sent(&h.call_until("resume_job", json!({ "id": job }), ended));
    shown(&of(&sent, "job").last().unwrap()["summary"])
}

// ----------------------------------------------------------------------------
#[test]
fn the_spend_limit_pauses_it_between_emails() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let mut h = with_emails("analysis-limit", &address, "");
    analyse(&mut h.app, two_emails(), &at(AnalysisLevel::Lite));
    // The first email is on its way; then the limit is reached.
    let account = Id::parse(OLLAMA_ID).unwrap();
    let limit = |h: &mut Harness, usd| {
        let set = h.app.ai.update(account, |s| s.spend_limit = usd);
        set.unwrap();
    };
    limit(&mut h, Some(0.0));
    let (job, sent) = until_paused(&mut h);
    let paused = *of(&sent, "job").last().unwrap();
    assert_eq!((&paused["done"], &paused["total"]), (&json!(1), &json!(2)));
    let why = shown(&paused["why"]);
    assert!(why.starts_with("Ollama has reached its spend"), "{why}");
    assert_eq!(
        shown(&of(&sent, "notice")[0]["text"]),
        format!("Analysing email \u{b7} jan@example.com is paused: {why}")
    );
    let text = fs::read_to_string(h.vault().join("Email/b.md")).unwrap();
    assert!(!text.contains("title:"), "the second email waits: {text}");

    let sent = h.call("resume_job", json!({ "id": job }));
    let still = of(&sent, "job");
    assert_eq!(still.last().unwrap()["state"], "paused", "{sent:?}");
    limit(&mut h, None);
    assert_eq!(resumed(&mut h, job), "2 analysed");
}

// ----------------------------------------------------------------------------
#[test]
fn a_model_out_of_reach_pauses_it_and_its_new_address_counts() {
    let mut h = with_emails("analysis-unreachable", "http://127.0.0.1:9", "");
    analyse(&mut h.app, two_emails(), &at(AnalysisLevel::Lite));
    let (job, sent) = until_paused(&mut h);
    let paused = *of(&sent, "job").last().unwrap();
    assert_eq!(paused["done"], 0, "no email failed");
    assert_eq!(paused["pausable"], true);
    let why = shown(&paused["why"]);
    assert!(why.contains("127.0.0.1:9"), "{why}");

    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let account = Id::parse(OLLAMA_ID).unwrap();
    let set = h.app.ai.update(account, |s| s.address = Some(address));
    set.unwrap();
    assert_eq!(resumed(&mut h, job), "2 analysed");
}

// ----------------------------------------------------------------------------
#[test]
fn a_pause_lets_the_email_under_way_finish() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let mut h = with_emails("analysis-pause", &address, "");
    analyse(&mut h.app, two_emails(), &at(AnalysisLevel::Lite));
    let job = *h.app.analysis.runs.keys().next().unwrap();
    let sent = h.call("pause_job", json!({ "id": job }));
    let states = |sent: &[Value]| -> Vec<Value> {
        let jobs = of(sent, "job");
        jobs.iter().map(|job| job["state"].clone()).collect()
    };
    assert_eq!(states(&sent)[..2], ["running", "pausing"]);
    let done = |sent: &[Value]| of(sent, "job").last().unwrap()["done"].clone();
    let sent = match states(&sent).last() {
        Some(state) if state == "paused" => sent,
        _ => until_paused(&mut h).1,
    };
    assert_eq!(done(&sent), 1);
    std::thread::sleep(std::time::Duration::from_millis(20));
    h.run_queue();
    assert!(h.take().is_empty(), "the second isn't asked about");
    assert_eq!(resumed(&mut h, job), "2 analysed");
}

// ----------------------------------------------------------------------------
#[test]
fn a_paused_one_can_be_stopped() {
    let mut h = with_emails("analysis-pause-stop", "http://127.0.0.1:9", "");
    analyse(&mut h.app, two_emails(), &at(AnalysisLevel::Lite));
    let (job, _) = until_paused(&mut h);
    let sent = h.call("cancel_job", json!({ "id": job }));
    let last = *of(&sent, "job").last().unwrap();
    assert_eq!(last["state"], "done");
    assert_eq!(shown(&last["summary"]), "stopped \u{b7} 2 left");
    let sent = h.call("resume_job", json!({ "id": job }));
    assert_eq!(sent[0]["err"]["code"], "not_found");
}

// ----------------------------------------------------------------------------
/// The page's close, answered: the window closes (`close.rs`).
fn close(h: &mut Harness) {
    crate::close::on_close(&mut h.app);
    h.run_queue();
    let asked = parse_sent(&h.take());
    let id = asked[0]["data"]["id"].clone();
    h.call("close_ready", json!({ "id": id, "ready": true }));
    assert!(h.ui.window_closed());
}

// ----------------------------------------------------------------------------
#[test]
fn an_analysis_left_at_a_close_goes_on_when_its_vault_opens() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let mut h = with_emails("analysis-journal-close", &address, "");
    analyse(&mut h.app, two_emails(), &at(AnalysisLevel::Lite));
    let job = *h.app.analysis.runs.keys().next().unwrap();
    let paused = |sent: &[String]| sent.iter().any(|m| m.contains(r#""state":"paused""#));
    h.call_until("pause_job", json!({ "id": job }), paused);
    close(&mut h);

    let journals = h.journals();
    assert_eq!(journals.len(), 1);
    let lines = &journals[0];
    let head: Value = serde_json::from_str(&lines[0]).unwrap();
    assert!(head["work"]["analysis"]["of"]["email"].is_string());
    let begun_a = format!(r#"{{"begun":{{"item":"{EMAIL_ID}"}}}}"#);
    let done_a = format!(r#"{{"done":{{"item":"{EMAIL_ID}"}}}}"#);
    for line in [&begun_a, &done_a, r#""paused""#] {
        assert!(lines.iter().any(|l| l == line), "{line} in {lines:?}");
    }
    assert!(!lines[1..].iter().any(|l| l.contains(EMAIL_2)), "{lines:?}");
    assert_eq!(lines.last().unwrap(), r#""closed""#);

    let sent = parse_sent(&h.reopen());
    let going_on = *of(&sent, "job").last().unwrap();
    assert_eq!(going_on["state"], "paused", "as the user left it");
    assert_eq!(
        (&going_on["done"], &going_on["total"]),
        (&json!(0), &json!(1))
    );
    let job: Id = serde_json::from_value(going_on["id"].clone()).unwrap();
    assert_eq!(resumed(&mut h, job), "1 analysed");
    let text = fs::read_to_string(h.vault().join("Email/b.md")).unwrap();
    assert!(text.contains("title: Abschlag Oktober"), "{text}");
    assert!(h.journals().is_empty(), "its work is done");
}

// ----------------------------------------------------------------------------
#[test]
fn an_analysis_cut_off_goes_on_without_what_ended_the_app_twice() {
    const EMAIL_3: &str = "01a0e1cc-a24c-7490-82fe-e75669985b65";
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m"])
        .replying(&[answer])
        .recording(&requests)
        .start();
    let mut h = with_emails("analysis-journal-crash", &address, "");
    let chat = Id::generate();
    let conversation = format!(
        "title: Email analysis\nlinked-to: {EMAIL_2}\nconversation:\n  messages:\n  - id: {}\n    model: m\n    content: Check it.\nvia: ai\navelor:\n  id: {chat}\n",
        Id::generate()
    );
    let vault = h.vault();
    fs::create_dir_all(vault.join("Conversations")).unwrap();
    fs::write(vault.join("Conversations/b.cvn.yaml"), conversation).unwrap();
    fs::write(vault.join("Email/d.md"), email_file(EMAIL_3, "Mahnung", "")).unwrap();

    let ids = [EMAIL_ID, EMAIL_2, EMAIL_3].map(|id| Id::parse(id).unwrap());
    h.app.settings.set_analysis(at(AnalysisLevel::Lite));
    let work = emails(ids.to_vec(), Vec::new());
    let head = crate::journal::Head {
        work: crate::journal::Work::Analysis(serde_json::to_value(work).unwrap()),
        after: None,
    };
    let lines = [
        serde_json::to_string(&head).unwrap(),
        format!(r#"{{"begun":{{"item":"{EMAIL_ID}"}}}}"#),
        format!(r#"{{"crashed":"{EMAIL_ID}"}}"#),
        format!(r#"{{"begun":{{"item":"{EMAIL_ID}"}}}}"#),
        format!(r#"{{"begun":{{"item":"{EMAIL_2}","chat":"{chat}"}}}}"#),
    ];
    h.write_journal(Id::generate(), &lines);
    let sent = parse_sent(&h.reopen_until(Harness::analysed));

    assert_eq!(
        requests.lock().unwrap().len(),
        1,
        "the third email alone: {sent:?}"
    );
    let summary = shown(&of(&sent, "job").last().unwrap()["summary"]);
    assert_eq!(summary, "1 analysed \u{b7} 1 failed");
    let notice = shown(&of(&sent, "notice").last().unwrap()["text"]);
    assert!(
        notice.contains("left out: Avelor ended twice while working on it"),
        "{notice}"
    );
    let title = |file: &str| {
        let text = fs::read_to_string(h.vault().join(file)).unwrap();
        text.contains("title: Abschlag Oktober")
    };
    assert_eq!(
        [
            title("Email/a.md"),
            title("Email/b.md"),
            title("Email/d.md")
        ],
        [false, false, true]
    );
    assert!(h.journals().is_empty());
}

// ----------------------------------------------------------------------------
#[test]
fn a_refused_pick_is_told_and_starts_nothing() {
    let mut h = with_emails("analysis-no-pick", "http://127.0.0.1:9", "");
    let unpicked = Analysis {
        auto: true,
        ..Analysis::default()
    };
    analyse(
        &mut h.app,
        emails(vec![Id::parse(EMAIL_ID).unwrap()], Vec::new()),
        &unpicked,
    );
    let sent = parse_sent(&h.take());
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert_eq!(sent[0]["data"]["level"], "error");
    assert_eq!(
        shown(&sent[0]["data"]["text"]),
        "Email analysis · jan@example.com: For the analysis, pick a model."
    );
    assert!(h.app.analysis.runs.is_empty());
}

// ----------------------------------------------------------------------------
#[test]
fn stop_ends_it_and_a_late_answer_is_dropped() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let mut h = with_emails("analysis-stop", &address, "");
    let ids = vec![Id::parse(EMAIL_ID).unwrap(), Id::parse(EMAIL_2).unwrap()];
    analyse(
        &mut h.app,
        emails(ids, Vec::new()),
        &at(AnalysisLevel::Lite),
    );
    let job = *h.app.analysis.runs.keys().next().unwrap();
    crate::jobs::stop(&mut h.app, job);
    let sent = parse_sent(&h.take());
    let last = shown(&of(&sent, "job").last().unwrap()["summary"]);
    assert_eq!(last, "stopped · 2 left");
    assert!(h.app.analysis.runs.is_empty());
    // Whatever the cancelled request brings back finds no run.
    h.run_queue();
    let text = fs::read_to_string(h.vault().join("Email/a.md")).unwrap();
    assert!(!text.contains("title:"), "{text}");
}

// ----------------------------------------------------------------------------
/// Both emails analysed with a server out of reach, so paused: the vault, the
/// job, and the account's server at `address` from now on, which offers `m`
/// and `n`.
fn paused_then_at(name: &str, address: String) -> (Harness, Id) {
    let mut h = with_emails(name, "http://127.0.0.1:9", "");
    analyse(&mut h.app, two_emails(), &at(AnalysisLevel::Lite));
    let (job, _) = until_paused(&mut h);
    let set = h.app.ai.update(Id::parse(OLLAMA_ID).unwrap(), |s| {
        s.address = Some(address);
        s.offered = vec!["m".to_string(), "n".to_string()];
    });
    set.unwrap();
    (h, job)
}

// ----------------------------------------------------------------------------
/// The questions among `requests`: before another model is asked, the last
/// one is unloaded by a request without messages.
fn asked(requests: &Mutex<Vec<Value>>) -> Vec<Value> {
    let requests = requests.lock().unwrap();
    let asks = |r: &&Value| r["messages"].as_array().is_some_and(|m| !m.is_empty());
    requests.iter().filter(asks).cloned().collect()
}

// ----------------------------------------------------------------------------
/// `at(level)`, by the model `model`.
fn by(level: AnalysisLevel, model: &str) -> Analysis {
    let mut analysis = at(level);
    analysis.model.as_mut().unwrap().model = model.to_string();
    analysis
}

// ----------------------------------------------------------------------------
#[test]
fn a_model_switched_while_paused_takes_the_rest_after_resume_or_a_restart() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    for restart in [false, true] {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let address = FakeOllama::new(&["m", "n"])
            .replying(&[answer])
            .recording(&requests)
            .start();
        let (mut h, job) = paused_then_at(&format!("analysis-switched-{restart}"), address);
        h.app.settings.set_analysis(by(AnalysisLevel::Medium, "n"));
        let summary = if restart {
            let sent = parse_sent(&h.reopen_until(|sent| {
                // Not the end of the one the vault's closing stopped.
                sent.iter().any(|m| m.contains("count.analysed"))
            }));
            let jobs = of(&sent, "job");
            let ended = jobs.iter().rfind(|job| {
                job["label"]["key"] == "analysis.label.email" && job["state"] == "done"
            });
            shown(&ended.unwrap()["summary"])
        } else {
            resumed(&mut h, job)
        };
        assert_eq!(summary, "2 analysed", "restart: {restart}");
        let requests = asked(&requests);
        assert_eq!(requests.len(), 2);
        for request in requests.iter() {
            assert_eq!(request["model"], "n");
            assert_eq!(request["options"]["num_predict"], MEDIUM_TOKENS);
        }
    }
}

// ----------------------------------------------------------------------------
#[test]
fn a_model_switched_while_it_runs_takes_the_next_email() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m", "n"])
        .replying(&[answer])
        .recording(&requests)
        .start();
    let mut h = with_emails("analysis-switched-running", &address, "");
    let account = Id::parse(OLLAMA_ID).unwrap();
    let offered = vec!["m".to_string(), "n".to_string()];
    let set = h.app.ai.update(account, |s| s.offered = offered);
    set.unwrap();
    analyse(&mut h.app, two_emails(), &at(AnalysisLevel::Lite));
    h.app.settings.set_analysis(by(AnalysisLevel::Lite, "n"));
    until_done(&mut h);
    let requests = asked(&requests);
    let models: Vec<&str> = requests
        .iter()
        .filter_map(|r| r["model"].as_str())
        .collect();
    assert_eq!(models, ["m", "n"]);
}

// ----------------------------------------------------------------------------
#[test]
fn one_switched_off_while_paused_ends_with_the_rest_left() {
    let (mut h, job) = paused_then_at("analysis-off", "http://127.0.0.1:9".to_string());
    let off = Analysis {
        auto: false,
        ..at(AnalysisLevel::Lite)
    };
    h.app.settings.set_analysis(off);
    assert_eq!(resumed(&mut h, job), "2 left");
    assert!(h.journals().is_empty());
}

// ----------------------------------------------------------------------------
#[test]
fn a_pick_refused_after_a_restart_pauses_it_until_another_is_picked() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let address = FakeOllama::new(&["m", "n"]).replying(&[answer]).start();
    let (mut h, _) = paused_then_at("analysis-refused-restart", address);
    h.app.settings.set_analysis(by(AnalysisLevel::Lite, "gone"));
    let sent = parse_sent(&h.reopen());
    let held = *of(&sent, "job").last().unwrap();
    assert_eq!(held["state"], "paused", "{sent:?}");
    let why = shown(&held["why"]);
    assert!(why.contains("gone"), "{why}");
    let job: Id = serde_json::from_value(held["id"].clone()).unwrap();
    h.app.settings.set_analysis(by(AnalysisLevel::Lite, "n"));
    assert_eq!(resumed(&mut h, job), "2 analysed");
}

// ----------------------------------------------------------------------------
#[test]
fn a_cloud_model_switched_to_gets_nothing_kept_for_this_pc() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m"])
        .replying(&[answer])
        .recording(&requests)
        .start();
    let account = format!(
        "id: {OLLAMA_ID}\nollama:\n  address: http://127.0.0.1:9\n  offered: [m, 'big:cloud']\n"
    );
    let bill = format!(
        "---\ntitle: Rechnung\ndocument:\n  attached-to: {EMAIL_ID}\n  original:\n    file: r.pdf\n    name: Rechnung.pdf\navelor:\n  id: {}\n  classification: local\n---\nBetrag: 42,00 EUR\n",
        Id::generate()
    );
    let files = [
        (".avelor/accounts/ollama.yaml", account),
        ("Email/a.md", email_file(EMAIL_ID, "Abschlag", "")),
        (
            "Email/b.md",
            email_file(EMAIL_2, "Befund", "  classification: local\n"),
        ),
        ("Attachments/r.md", bill),
    ];
    let mut h = Harness::with_vault("analysis-to-cloud", &files);
    analyse(&mut h.app, two_emails(), &at(AnalysisLevel::Lite));
    let (job, _) = until_paused(&mut h);
    let id = Id::parse(OLLAMA_ID).unwrap();
    let set = h.app.ai.update(id, |s| s.address = Some(address));
    set.unwrap();
    h.app
        .settings
        .set_analysis(by(AnalysisLevel::Lite, "big:cloud"));
    let ended = |sent: &[String]| sent.iter().any(|m| m.contains("ai.kept_from"));
    let sent = parse_sent(&h.call_until("resume_job", json!({ "id": job }), ended));
    let summary = shown(&of(&sent, "job").last().unwrap()["summary"]);
    assert_eq!(summary, "1 analysed");
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 1, "the local email isn't sent");
    let request = requests[0].to_string();
    assert!(!request.contains("Befund"), "{request}");
    assert!(!request.contains("42,00"), "nor the attachment: {request}");
}

// ----------------------------------------------------------------------------
#[test]
fn a_title_changed_while_its_email_waits_stays() {
    let answer = r#"{"title": "Abschlag Oktober"}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let (mut h, job) = paused_then_at("analysis-title-kept", address);
    let id = Id::parse(EMAIL_2).unwrap();
    let edited = h.app.edit(|index, changes| {
        index.edit(&id, changes, |doc| doc.set_title("Mein Titel".to_string()))
    });
    assert_eq!(edited.unwrap(), SaveOutcome::Saved);
    resumed(&mut h, job);
    let text = fs::read_to_string(h.vault().join("Email/b.md")).unwrap();
    assert!(text.contains("title: Mein Titel"), "{text}");
}

// ----------------------------------------------------------------------------
/// A document of the source `source`, with the type `doc_type`, if any.
fn written(source: Source, doc_type: Option<&str>) -> Document {
    let roles = Roles {
        document: Some(Default::default()),
        ..Default::default()
    };
    let title = String::new();
    let mut doc = Document::create(
        roles,
        source,
        title,
        Vec::new(),
        FileFormat::Markdown,
        DateTime::now(),
    );
    doc.set_date(DateTime::from_ymd_hms(2026, 1, 1, 8, 0, 0).unwrap());
    doc.set_doc_type(doc_type.map(DocType::parse));
    doc
}

// ----------------------------------------------------------------------------
#[test]
fn a_date_is_replaced_only_for_what_came_in_and_has_no_type() {
    let scan = || Source::Scan(Default::default());
    let created = || Source::Created(Default::default());
    let found = DateTime::from_ymd_hms(2020, 3, 1, 12, 0, 0).unwrap();
    let lite = Lite {
        title: Some("Bill".into()),
        date: Some(found),
        doc_type: Some("bill".into()),
        ..Lite::default()
    };
    for (source, doc_type, replaced) in [
        (scan(), None, true),
        (scan(), Some("letter"), false),
        (created(), None, false),
    ] {
        let mut doc = written(source, doc_type);
        apply_document(&mut doc, &lite);
        assert_eq!(doc.date() == Some(found), replaced, "{:?}", doc.source());
        assert_eq!(doc.title(), "Bill", "an empty title is filled");
        let kept = doc.roles().document.as_ref().unwrap().doc_type.clone();
        assert_eq!(kept, Some(DocType::parse(doc_type.unwrap_or("bill"))));
    }
}

// ----------------------------------------------------------------------------
#[test]
fn analyse_asks_at_the_level_set_and_adds_a_conversation_each_time() {
    let answer = r#"{"title": "Abschlag Oktober", "type": "Bill", "check": ["Pay by Friday."]}"#;
    let address = FakeOllama::new(&["m"]).answering_in_turn(&[answer]).start();
    let mut h = with_emails("analysis-asked", &address, "");
    let off = Analysis {
        auto: false,
        ..at(AnalysisLevel::Medium)
    };
    h.app.settings.set_analysis(off);
    for n in 1..=2 {
        let mut sent = h.call("analyse", json!({ "id": EMAIL_ID }));
        sent.extend(until_done(&mut h));
        let jobs = of(&sent, "job");
        assert!(
            shown(&jobs[0]["label"]).starts_with("Analysing "),
            "{jobs:?}"
        );
        let chats = fs::read_dir(h.vault().join("Conversations")).unwrap();
        assert_eq!(chats.count(), n, "one more, the older one left");
    }
}
