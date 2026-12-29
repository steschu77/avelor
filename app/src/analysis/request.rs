//! The requests to the model: each level's rules and its answer's shape.

use av_llm::{ChatRequest, Message};

use super::context::{Context, DocText, EmailText};
use crate::feature_settings::AnalysisLevel;

/// The JSON object each level asks for.
pub(super) const LITE_SHAPE: &str = "{\"type\": \"...\", \"title\": \"...\", \
\"labels\": [\"...\"], \"projects\": [\"...\"]}";
pub(super) const MEDIUM_SHAPE: &str = "{\"type\": \"...\", \"title\": \"...\", \
\"labels\": [\"...\"], \"projects\": [\"...\"], \"check\": [\"...\"], \"reply\": \"...\", \
\"questions\": [\"...\"], \"tasks\": [{\"title\": \"...\", \"due\": \"YYYY-MM-DD\", \"why\": \"...\"}]}";

/// The most tokens an answer may take: a small model now and then writes on
/// without an end. Lite's takes about 100; Medium's has a reply to write.
pub(super) const LITE_TOKENS: u32 = 1024;
pub(super) const MEDIUM_TOKENS: u32 = 4096;

const LITE_RULES: &str = "
- type: the one type from the list of types that fits the email itself: a bill or a booking \
confirmation written in the email, a \"newsletter\" (news, offers or marketing sent to many), a \
\"notification\" (sent automatically: receipts, shipping, account and security alerts, \
reminders); null if none fits or if unsure, and for a reply. Its attached files get their own.
- title: a clean title for the email, in the email's language, at most 80 characters: what it is \
about, without \"Re:\", \"Fwd:\", ticket or reference numbers, tags in brackets or the sender's \
name.
- labels: up to 3 labels from the list of labels that clearly fit the email; none if unsure.
- projects: up to 2 projects from the list of projects the email clearly belongs to; none if \
unsure.";

const MEDIUM_RULES: &str = "
- check: up to 3 points a closer look at the email should check, one sentence each: an amount, a \
deadline, a claim, a condition; none if there is nothing to check, and none for a newsletter.
- reply: a short reply to the email in its language, ready to send, without a signature or \
placeholders; only if the email expects an answer from its recipient, else null; never for a \
notification or a newsletter.
- questions: 1 to 3 short questions the recipient might ask about this email; none for a \
newsletter.
- tasks: up to 3 things the recipient has to do because of this email, an appointment to keep \
among them; none if there is nothing to do, and none for a newsletter. Each has a title: what to \
do, starting with a verb, at most 80 characters, with an appointment's time; due: the day it has \
to be done by or the appointment is on, as YYYY-MM-DD, null if the email names none; why: the \
sentence of the email that says so, word for word.
Write the points, the questions and the tasks' titles in the email's language too.";

const LISTS_ONLY: &str = "\nUse only types, labels and projects from the lists, spelled as given.";

/// What an attachment is asked for, at either level.
pub(super) const DOCUMENT_SHAPE: &str = "{\"title\": \"...\", \"date\": \"YYYY-MM-DD\", \"type\": \"...\", \
\"labels\": [\"...\"], \"projects\": [\"...\"]}";

const DOCUMENT_RULES: &str = "
- title: a clean title for the document, in its language, at most 80 characters: what it is \
and who it is from, without file names or reference numbers.
- date: the date the document itself carries (a letter's, a bill's), as YYYY-MM-DD; null if it \
has none.
- type: the one type from the list of types that fits the document; null if none fits.
- labels: up to 3 labels from the list of labels that clearly fit the document; none if unsure.
- projects: up to 2 projects from the list of projects the document clearly belongs to; none \
if unsure.
Use only types, labels and projects from the lists, spelled as given.";

/// What a document without an email (a scan) is asked for at Medium: its
/// points to check and its tasks, which no email's conversation carries.
pub(super) const DOCUMENT_MEDIUM_SHAPE: &str = "{\"title\": \"...\", \"date\": \"YYYY-MM-DD\", \
\"type\": \"...\", \"labels\": [\"...\"], \"projects\": [\"...\"], \"check\": [\"...\"], \
\"questions\": [\"...\"], \"tasks\": [{\"title\": \"...\", \"due\": \"YYYY-MM-DD\", \"why\": \"...\"}]}";

const DOCUMENT_MEDIUM_RULES: &str = "
- check: up to 3 points a closer look at the document should check, one sentence each: an \
amount, a deadline, a claim, a condition; none if there is nothing to check.
- questions: 1 to 3 short questions its reader might ask about the document.
- tasks: up to 3 things its reader has to do because of the document, an appointment to keep \
among them; none if there is nothing to do. Each has a title: what to do, starting with a verb, \
at most 80 characters, with an appointment's time; due: the day it has to be done by or the \
appointment is on, as YYYY-MM-DD, null if the document names none; why: the sentence of the \
document that says so, word for word.
Write the points, the questions and the tasks' titles in the document's language.";

// ----------------------------------------------------------------------------
/// `names` as the request lists them: a line each, or "(none)".
fn listed(names: Vec<&str>) -> String {
    match names.is_empty() {
        true => "(none)\n".to_string(),
        false => names.iter().map(|n| format!("- {n}\n")).collect(),
    }
}

// ----------------------------------------------------------------------------
/// The request of the analysis at `level` for `email` to `model`: the
/// instructions, then the lists of `ctx`, the email, and the text of its
/// attachments read.
pub fn request_for(
    level: AnalysisLevel,
    model: &str,
    ctx: &Context,
    email: &EmailText,
) -> ChatRequest {
    let types = listed(ctx.types.iter().map(String::as_str).collect());
    let labels = listed(ctx.labels.iter().map(String::as_str).collect());
    let projects = listed(ctx.projects.iter().map(|(_, t)| t.as_str()).collect());
    let date = email.date.map(|d| d.as_iso8601()).unwrap_or_default();
    let mut text = format!(
        "Types:\n{types}\nLabels:\n{labels}\nProjects:\n{projects}\nThe email:\nSubject: {}\nFrom: {}\nTo: {}\nDate: {date}\n\n{}",
        email.subject, email.from, email.to, email.body
    );
    if !email.attachments.is_empty() {
        text.push_str("\n\nIts attached files, as read:");
        for (name, read) in &email.attachments {
            text.push_str(&format!("\n\n--- {name} ---\n{read}"));
        }
    }
    let medium = level == AnalysisLevel::Medium;
    let task = match medium {
        true => "You sort incoming email and prepare it for its recipient.",
        false => "You sort incoming email.",
    };
    let shape = shape(level);
    let mut system =
        format!("{task} Answer with one JSON object and nothing else: {shape}.{LITE_RULES}");
    if medium {
        system.push_str(MEDIUM_RULES);
    }
    system.push_str(LISTS_ONLY);
    ChatRequest::new(model)
        .system(system)
        .message(Message::user(text))
        // Sorting an email needs no reasoning, and on a small context window
        // the reasoning leaves no room for the answer.
        .think(false)
        .max_output(max_output(medium))
}

// ----------------------------------------------------------------------------
/// The request of the analysis at `level` for the document `doc` to
/// `model` -- an attachment as Lite at either level (`DocText::medium`):
/// the instructions, then the lists of `ctx` and the document.
pub fn document_request(
    level: AnalysisLevel,
    model: &str,
    ctx: &Context,
    doc: &DocText,
) -> ChatRequest {
    let types = listed(ctx.types.iter().map(String::as_str).collect());
    let labels = listed(ctx.labels.iter().map(String::as_str).collect());
    let projects = listed(ctx.projects.iter().map(|(_, t)| t.as_str()).collect());
    let email = match &doc.email {
        Some((subject, from)) if !from.is_empty() => {
            format!("Attached to the email: {subject} (from {from})\n")
        }
        Some((subject, _)) => format!("Attached to the email: {subject}\n"),
        None => String::new(),
    };
    let text = format!(
        "Types:\n{types}\nLabels:\n{labels}\nProjects:\n{projects}\nThe document:\nFile: {}\n{email}\n{}",
        doc.name, doc.body
    );
    let medium = doc.medium(level);
    let system = match medium {
        true => format!(
            "You sort documents and prepare them for their reader. Answer with one JSON object \
and nothing else: {DOCUMENT_MEDIUM_SHAPE}.{DOCUMENT_RULES}{DOCUMENT_MEDIUM_RULES}"
        ),
        false => format!(
            "You sort documents. Answer with one JSON object and nothing else: {DOCUMENT_SHAPE}.{DOCUMENT_RULES}"
        ),
    };
    ChatRequest::new(model)
        .system(system)
        .message(Message::user(text))
        .think(false)
        .max_output(max_output(medium))
}

// ----------------------------------------------------------------------------
fn max_output(medium: bool) -> u32 {
    match medium {
        true => MEDIUM_TOKENS,
        false => LITE_TOKENS,
    }
}

// ----------------------------------------------------------------------------
/// The JSON object the analysis at `level` asks for.
pub(super) fn shape(level: AnalysisLevel) -> &'static str {
    match level {
        AnalysisLevel::Medium => MEDIUM_SHAPE,
        _ => LITE_SHAPE,
    }
}

// ----------------------------------------------------------------------------
/// `request` asked again after `answer`, which wasn't the JSON object: the
/// answer and a reminder of the object `shape` follow it. An empty answer
/// is just asked again (providers refuse an empty turn).
pub fn again(request: ChatRequest, answer: &str, shape: &str) -> ChatRequest {
    if answer.trim().is_empty() {
        return request;
    }
    let reminder = format!(
        "That wasn't the JSON object asked for. Answer again with only the JSON object {shape}, \
nothing before or after it."
    );
    request
        .message(Message::assistant(answer))
        .message(Message::user(reminder))
}
