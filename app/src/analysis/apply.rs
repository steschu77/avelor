//! The answers applied to an entity: its type, title, date, labels
//! and projects, Medium's messages.

use av_utils::datetime::DateTime;
use av_utils::id::Id;
use av_vault::document::Document;
use av_vault::envelope::{ConversationMessage, Proposal, Source, Task};
use av_vault::shared::DocType;

use super::answer::{FoundTask, Lite, Medium};
use super::same;

// ----------------------------------------------------------------------------
/// Write `lite` into the email `doc`: a title, unless it has one; its type
/// (`document: {type}` beside `email:`), unless it has one; the labels added
/// to its own (in any case once); the projects joined.
pub fn apply_lite(doc: &mut Document, lite: &Lite) {
    add_title(doc, lite);
    add_doc_type(doc, lite);
    add_labels_and_projects(doc, lite);
}

// ----------------------------------------------------------------------------
/// Write `lite` into the document `doc`: a new date, if it came in (it has its
/// file's or its email's) and has no type yet; the title, type, labels and
/// projects as for an email.
pub fn apply_document(doc: &mut Document, lite: &Lite) {
    add_title(doc, lite);
    if let Some(date) = lite.date.filter(|_| came_in(doc) && !has_type(doc)) {
        doc.set_date(date);
    }
    add_doc_type(doc, lite);
    add_labels_and_projects(doc, lite);
}

// ----------------------------------------------------------------------------
/// `lite`'s title given to `doc`, unless it has one of its own: the user's, or
/// an earlier analysis's.
fn add_title(doc: &mut Document, lite: &Lite) {
    if let Some(title) = lite.title.as_ref().filter(|_| doc.title().is_empty()) {
        doc.set_title(title.clone());
    }
}

// ----------------------------------------------------------------------------
/// Whether `doc` came from somewhere, unlike one written in the app, whose
/// date says when.
fn came_in(doc: &Document) -> bool {
    match doc.source() {
        Some(Source::Created(_) | Source::Ai(_)) | None => false,
        Some(_) => true,
    }
}

// ----------------------------------------------------------------------------
fn has_type(doc: &Document) -> bool {
    let role = doc.roles().document.as_ref();
    role.is_some_and(|role| role.doc_type.is_some())
}

// ----------------------------------------------------------------------------
/// `lite`'s type given to `doc`, unless it has one.
fn add_doc_type(doc: &mut Document, lite: &Lite) {
    if let Some(doc_type) = lite.doc_type.as_deref().filter(|_| !has_type(doc)) {
        doc.set_doc_type(Some(DocType::parse(doc_type)));
    }
}

// ----------------------------------------------------------------------------
/// `lite`'s labels added to `doc`'s own (in any case once), its projects
/// joined.
fn add_labels_and_projects(doc: &mut Document, lite: &Lite) {
    let mut labels = doc.labels().to_vec();
    let before = labels.len();
    for label in &lite.labels {
        if !labels.iter().any(|t| same(t, label)) {
            labels.push(label.clone());
        }
    }
    if labels.len() > before {
        doc.set_labels(labels);
    }
    for project in &lite.projects {
        doc.join_project(*project);
    }
}

// ----------------------------------------------------------------------------
/// The messages of Medium's conversation about an email: the points to check as
/// a list with the tasks proposed under them (without points, a message of the
/// tasks alone), then the quick reply as a message of its own, each following
/// the one before; the questions are offered under the last. Written by `model`
/// through `account` at `now`.
pub fn medium_messages(
    medium: &Medium,
    model: &str,
    account: Id,
    now: DateTime,
) -> Vec<ConversationMessage> {
    let points = medium.check.iter().map(|p| format!("- {p}"));
    let points = Some(points.collect::<Vec<_>>().join("\n")).filter(|p| !p.is_empty());
    let proposals: Vec<Proposal> = medium.tasks.iter().map(proposal).collect();
    let first = (points.is_some() || !proposals.is_empty()).then_some((points, proposals));
    let reply = medium.reply.clone().map(|reply| (Some(reply), Vec::new()));
    let mut messages: Vec<ConversationMessage> = Vec::new();
    for (content, proposals) in [first, reply].into_iter().flatten() {
        messages.push(ConversationMessage {
            id: Some(Id::generate()),
            parent: messages.last().and_then(|m| m.id),
            model: Some(model.to_string()),
            account: Some(account),
            date: Some(now),
            content,
            proposals,
            ..Default::default()
        });
    }
    if let Some(last) = messages.last_mut() {
        last.suggestions = medium.questions.clone();
    }
    messages
}

// ----------------------------------------------------------------------------
/// `found` as the proposal of a task to do, with the id the task gets.
fn proposal(found: &FoundTask) -> Proposal {
    Proposal {
        id: Id::generate(),
        title: found.title.clone(),
        why: found.why.clone(),
        task: Task {
            status: Some("todo".to_string()),
            due: found.due,
            ..Default::default()
        },
        extra: Default::default(),
    }
}
