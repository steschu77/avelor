//! The assistant's conversations (assistant.md, vault.md#conversation): each is
//! an entity in the vault's `Conversations/`, linked to the document or thread
//! the panel showed when it started. The reply being written and the failed
//! replies live here only; a reply is written once it is complete or stopped.
//! The tree's rules are av-vault's (`conversation`).

use std::collections::{HashMap, HashSet};
use std::path::Path;

use av_llm::{ChatRequest, ChatResponse, Message, Provider, Role, StopReason};
use av_utils::cancel::Cancel;
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::document::{Document, FileFormat};
use av_vault::envelope::{Bare, Conversation, ConversationMessage, Proposal, Roles, Source};
use av_vault::markdown;
use av_vault::schema::layout;
use av_vault::shared::ContactRef;
use av_vault::vault::Index;
use serde::{Deserialize, Serialize};

use crate::ai;
use crate::ai::accounts::Resolved;
use crate::ai::calls::Caller;
use crate::ai::context::Gate;
use crate::ai::policy::Placeholders;
use crate::app::App;
use crate::me;
use crate::protocol::Req;
use crate::texts::Text;
use av_vault::markdown::plain_title;

/// Titles are cut to this many characters, at a word boundary.
const TITLE_LEN: usize = 60;

const SYSTEM: &str = "You are the assistant in Avelor, the user's \
personal document manager. Answer in Markdown and keep it short unless asked \
for more.";

/// The user's turn before a conversation that starts with a reply (the email
/// analysis's chat): providers want a request to start with the user, and
/// what it is about is in the system text.
const OPENING: &str = "Have a look at it.";

// ----------------------------------------------------------------------------
/// A reply being written.
struct Writing {
    id: Id,
    /// The user message it answers.
    parent: Id,
    account: Id,
    model: String,
    date: DateTime,
    /// The text so far.
    text: String,
    /// What its model wasn't given (`ai::context::Described`).
    left_out: Vec<String>,
    cancel: Cancel,
    /// What its call to the model waits for (`ai::calls`).
    waiting: Option<Text>,
}

// ----------------------------------------------------------------------------
/// A reply that failed: shown until the app closes, never written.
struct Failed {
    id: Id,
    parent: Id,
    model: String,
    date: DateTime,
    error: Text,
}

// ----------------------------------------------------------------------------
/// What isn't in the vault: per conversation, the reply being written (one
/// at a time) and the failed replies; and the replies that were stopped.
#[derive(Default)]
pub struct ChatState {
    writing: HashMap<Id, Writing>,
    failed: HashMap<Id, Vec<Failed>>,
    stopped: HashSet<Id>,
}

// ----------------------------------------------------------------------------
/// `chat_send`'s args: a new or edited turn (`text`, after `parent`), or a
/// new reply to the user message `retry`, in `conversation` -- none starts
/// one, linked to `linked_to`. The host picks the account and model
/// (`AiAccounts::choose`).
#[derive(Deserialize)]
pub(crate) struct SendRequest {
    #[serde(default)]
    conversation: Option<Id>,
    #[serde(default)]
    text: Option<String>,
    #[serde(default)]
    parent: Option<Id>,
    #[serde(default)]
    linked_to: Option<Id>,
    #[serde(default)]
    retry: Option<Id>,
}

// ----------------------------------------------------------------------------
/// `chat_select`'s args.
#[derive(Deserialize)]
pub(crate) struct SelectRequest {
    conversation: Id,
    message: Id,
}

// ----------------------------------------------------------------------------
/// A conversation as the page shows it: the `conversation` event, and in
/// the answers of `chat_open` and `chat_send`.
#[derive(Serialize)]
struct ConversationView<'a> {
    id: Id,
    title: &'a str,
    linked_to: Option<Id>,
    active: Option<Id>,
    messages: Vec<MessageView<'a>>,
}

#[derive(Serialize)]
struct MessageView<'a> {
    id: Id,
    parent: Option<Id>,
    /// `user` or `assistant`.
    role: &'static str,
    /// Who asked, if the message names them.
    #[serde(skip_serializing_if = "Option::is_none")]
    sender: Option<ContactRef>,
    model: Option<String>,
    date: Option<DateTime>,
    content: String,
    html: String,
    /// `done`, `writing`, `stopped`, or `failed`.
    status: &'static str,
    /// What one being written waits for (`ai::calls`).
    #[serde(skip_serializing_if = "Option::is_none")]
    waiting: Option<&'a Text>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<Text>,
    /// Questions offered to ask next (vault.md#conversation).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    suggestions: Vec<String>,
    /// What its model wasn't given, by their classification.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    left_out: Vec<String>,
    /// What it proposes to write (`proposals`).
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    proposals: &'a [Proposal],
    /// It shows personal values in place of placeholders: what is made of
    /// it is `masked`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    personal: bool,
}

/// `chat_open`'s answer.
#[derive(Serialize)]
struct Opened<'a> {
    conversation: ConversationView<'a>,
}

/// `chat_send`'s answer.
#[derive(Serialize)]
struct Sent<'a> {
    id: Id,
    conversation: ConversationView<'a>,
}

/// The `ai_delta` event: the reply `message` so far, rendered.
#[derive(Serialize)]
struct Delta {
    conversation: Id,
    message: Id,
    html: String,
}

// ----------------------------------------------------------------------------
/// A reply ready to be written: what its worker needs.
struct Start {
    reply: Id,
    request: ChatRequest,
    ai: Resolved,
}

// ----------------------------------------------------------------------------
/// Refuse a request that does nothing, with `text` for the page.
fn refuse(req: Req, error: Error, text: Text) {
    log::info!("Chat request refused: {text}");
    req.fail(error, text);
}

// ----------------------------------------------------------------------------
/// `chat_open {id}`: the conversation `id` as the page shows it
/// (`ok {conversation}`); `not_found` if there is none, `wrong_kind` if
/// `id` is no conversation.
pub fn chat_open(app: &mut App, req: Req, id: Id) {
    match view(app, id) {
        Ok(conversation) => req.ok(Opened { conversation }),
        Err(e) => req.err(e),
    }
}

// ----------------------------------------------------------------------------
/// `chat_send {conversation?, text?, parent?, linked_to?, retry?}`: write the
/// user's message (creating the conversation if there is none), then start the
/// reply with the model picked for conversations (the vault's settings,
/// accounts.md#model-choice). Answers `ok {id, conversation}`, the reply being
/// written, before the reply's worker starts, so the page knows the
/// conversation before its first `ai_delta`. Refused in the host's words if
/// nothing could be done -- also when the picked model can't answer (none
/// picked, its account gone or without its key, no longer offered, the spend
/// limit), before anything is written.
pub fn chat_send(app: &mut App, req: Req, request: SendRequest) {
    let existing = match request.conversation {
        None => None,
        Some(id) => match conversation_of(app, &id) {
            Ok(_) => Some(id),
            Err(e) => return refuse(req, e, Text::new("chat.gone")),
        },
    };
    if existing.is_some_and(|id| app.chat.writing.contains_key(&id)) {
        let what = "a second reply at once".to_string();
        return refuse(req, Error::Unsupported { what }, Text::new("chat.writing"));
    }
    let picked = app.settings.chat_model();
    let what = Text::new("feature.conversations");
    let resolved = match app.ai.choose(picked, what, DateTime::now()) {
        Ok(resolved) => resolved,
        Err(refusal) => return refuse(req, refusal.error, refusal.text),
    };

    let (id, question) = match request.retry {
        // Answering again: the question becomes the shown path's end.
        Some(retry) => {
            let Some(id) = existing else {
                let arg = "conversation".to_string();
                let text = Text::new("chat.no_conversation");
                return refuse(req, Error::InvalidArgument { arg }, text);
            };
            match set_active(app, id, retry, true) {
                Ok(()) => (id, retry),
                // Gone, or a reply rather than the user's own message.
                Err(e @ (Error::NotFound | Error::WrongKind)) => {
                    return refuse(req, e, Text::new("chat.message_gone"));
                }
                Err(e) => return req.save_failed(e, Text::new("save.conversation")),
            }
        }
        None => {
            let text = request.text.as_deref().unwrap_or_default().trim();
            if text.is_empty() {
                let arg = "text".to_string();
                return refuse(req, Error::InvalidArgument { arg }, Text::new("chat.empty"));
            }
            let question = Id::generate();
            let message = ConversationMessage {
                id: Some(question),
                parent: request.parent,
                sender: me::by(app),
                date: Some(DateTime::now()),
                content: Some(text.to_string()),
                ..Default::default()
            };
            let linked_to = request
                .linked_to
                .filter(|id| app.vault.index().entry(id).is_some());
            let written = match existing {
                Some(id) => add_message(app, id, message, true).map(|()| id),
                None => create(app, title_for(text), vec![message], linked_to, None),
            };
            match written {
                Ok(id) => (id, question),
                Err(e @ (Error::NotFound | Error::InvalidArgument { .. })) => {
                    return refuse(req, e, Text::new("chat.parent_gone"));
                }
                Err(e) => return req.save_failed(e, Text::new("save.conversation")),
            }
        }
    };
    log::info!("Chat {id}: answering {question} with {}", resolved.model);
    let start = prepare_reply(app, id, question, resolved);
    match view(app, id) {
        Ok(conversation) => req.ok(Sent { id, conversation }),
        Err(e) => req.err(e),
    }
    if let Some(start) = start {
        start_reply(app, id, start);
    }
}

// ----------------------------------------------------------------------------
/// `chat_stop {conversation}`: stop the reply being written; what it wrote
/// so far is kept as the reply. Answered after the `conversation` event,
/// and also when no reply is being written.
pub fn chat_stop(app: &mut App, req: Req, id: Id) {
    stop_reply(app, id);
    req.ok(());
}

// ----------------------------------------------------------------------------
/// Stop every reply being written, as `chat_stop` does: before another
/// vault opens, so they are written to the vault they belong to.
pub fn stop_all(app: &mut App) {
    let ids: Vec<Id> = app.chat.writing.keys().copied().collect();
    for id in ids {
        stop_reply(app, id);
    }
}

// ----------------------------------------------------------------------------
/// Stop the reply being written in the conversation `id`; what it wrote so
/// far is kept as the reply.
fn stop_reply(app: &mut App, id: Id) {
    let Some(writing) = app.chat.writing.remove(&id) else {
        return;
    };
    writing.cancel.cancel();
    log::info!("Chat {id}: reply {} stopped", writing.id);
    if !writing.text.trim().is_empty() {
        app.chat.stopped.insert(writing.id);
        let message = reply_message(&writing, writing.text.clone());
        if let Err(e) = add_message(app, id, message, false) {
            let failed = Failed {
                id: writing.id,
                parent: writing.parent,
                model: writing.model,
                date: writing.date,
                error: Text::new("chat.reply_save_failed").arg("error", e.to_string()),
            };
            record_failed(app, id, failed);
        }
    }
    post_conversation(app, id);
}

// ----------------------------------------------------------------------------
/// `chat_select {conversation, message}`: show the path through `message`,
/// down to its newest leaf, and write that leaf as `active`. Answered after
/// the `conversation` event; `not_found`, `wrong_kind`, or the failed
/// write.
pub fn chat_select(app: &mut App, req: Req, request: SelectRequest) {
    let id = request.conversation;
    let conversation = match conversation_of(app, &id) {
        Ok((_, conversation)) => conversation,
        Err(e) => return req.err(e),
    };
    // A failed reply isn't in the file: its question stands in for it.
    let failed_parent = app
        .chat
        .failed
        .get(&id)
        .and_then(|failed| failed.iter().find(|f| f.id == request.message))
        .map(|f| f.parent);
    let Some(leaf) = conversation.leaf_from(failed_parent.unwrap_or(request.message)) else {
        return req.err(Error::NotFound);
    };
    if let Err(e) = set_active(app, id, leaf, false) {
        log::warn!("Chat {id}: could not save the branch: {e}");
        return req.fail(e, Text::new("chat.branch_failed"));
    }
    post_conversation(app, id);
    req.ok(());
}

// ----------------------------------------------------------------------------
/// `id`'s document and its `conversation` block: `NotFound` if there is no
/// `id`, `WrongKind` if it is no conversation.
pub(crate) fn conversation_of<'a>(
    app: &'a App,
    id: &Id,
) -> Result<(&'a Document, &'a Conversation)> {
    let doc = &app.vault.index().entry(id).ok_or(Error::NotFound)?.doc;
    let conversation = doc.roles().conversation.as_ref().ok_or(Error::WrongKind)?;
    Ok((doc, conversation))
}

// ----------------------------------------------------------------------------
/// Write `conversation` as `id`'s block, sending what changed.
pub(crate) fn save(app: &mut App, id: Id, conversation: Conversation) -> Result<()> {
    app.edit_written(|index, changes| index.set_conversation(&id, Some(conversation), changes))
        .map(|_| ())
}

// ----------------------------------------------------------------------------
/// Write a new AI conversation titled `title`, of `messages`, `linked-to`
/// `linked_to`: the first starts it (no parent), each later one follows a
/// message before it (`Conversation::add`), and the last is `active`.
/// `Error::InvalidArgument` if there is none or the first has a parent,
/// `Error::NotFound` if a later one's parent is missing. A chat's first
/// message, and the email analysis's chat (`analysis`), which comes with its
/// `id`.
pub fn create(
    app: &mut App,
    title: String,
    messages: Vec<ConversationMessage>,
    linked_to: Option<Id>,
    id: Option<Id>,
) -> Result<Id> {
    if messages.first().is_none_or(|m| m.parent.is_some()) {
        let arg = "parent".to_string();
        return Err(Error::InvalidArgument { arg });
    }
    let mut conversation = Conversation::default();
    for message in messages {
        conversation.add(message, true)?;
    }
    let roles = Roles {
        conversation: Some(conversation),
        ..Default::default()
    };
    let mut doc = Document::create(
        roles,
        Source::Ai(Bare::default()),
        title,
        Vec::new(),
        FileFormat::YAML,
    );
    doc.set_link(linked_to);
    if let Some(id) = id {
        doc.set_id(id);
    }
    app.edit(|index, changes| index.create(doc, Path::new(layout::CONVERSATIONS), changes))
}

// ----------------------------------------------------------------------------
/// Add `message` to the conversation `id` and write it
/// (`Conversation::add`). `Error::NotFound` if the conversation or the
/// message's parent is gone.
fn add_message(app: &mut App, id: Id, message: ConversationMessage, activate: bool) -> Result<()> {
    let mut conversation = conversation_of(app, &id)?.1.clone();
    conversation.add(message, activate)?;
    save(app, id, conversation)
}

// ----------------------------------------------------------------------------
/// Make `message` the conversation's `active` and write it, unless it
/// already is (`Conversation::activate`).
fn set_active(app: &mut App, id: Id, message: Id, user_only: bool) -> Result<()> {
    let mut conversation = conversation_of(app, &id)?.1.clone();
    if conversation.activate(message, user_only)? {
        save(app, id, conversation)?;
    }
    Ok(())
}

// ----------------------------------------------------------------------------
/// Get the reply to `question` ready, with the account and model
/// `resolved`: shown as being written from now on, and what its worker
/// needs. The request tells the model about the item the conversation is
/// linked to, as it is now and as much of it as its classification lets
/// the model read (`ai::context`); the placeholders it gave are kept with the
/// conversation. `None` if the conversation is gone.
fn prepare_reply(app: &mut App, id: Id, question: Id, resolved: Resolved) -> Option<Start> {
    let entry = app.vault.index().entry(&id)?;
    let mut conversation = entry.doc.roles().conversation.clone()?;
    let item = entry.doc.linked_to();
    let default = app.settings.classification();
    let gate = Gate {
        local: ai::policy::is_local(resolved.provider, &resolved.address, &resolved.model),
        default: &default,
    };
    let described = item.and_then(|item| ai::context::describe(app.vault.index(), item, &gate));
    let (context, placeholders, left_out) = match described {
        Some(d) => (Some(d.text), d.placeholders, d.left_out),
        None => (None, Placeholders::new(), Vec::new()),
    };
    // One kept already stays as it is, with the keys the app doesn't know.
    let fresh: Placeholders = placeholders
        .into_iter()
        .filter(|(name, p)| {
            let kept = conversation.placeholders.get(name);
            kept.is_none_or(|kept| (kept.entity, &kept.path) != (p.entity, &p.path))
        })
        .collect();
    if !fresh.is_empty() {
        conversation.placeholders.extend(fresh);
        if let Err(e) = save(app, id, conversation.clone()) {
            log::warn!("Chat {id}: its placeholders not kept: {e}");
        }
    }
    let today = DateTime::today();
    let request = request_for(
        &conversation,
        question,
        &resolved.model,
        today,
        context.as_deref(),
    );
    let reply = Id::generate();
    let writing = Writing {
        id: reply,
        parent: question,
        account: resolved.account,
        model: resolved.model.clone(),
        date: DateTime::now(),
        text: String::new(),
        left_out,
        cancel: Cancel::new(),
        waiting: None,
    };
    app.chat.writing.insert(id, writing);
    Some(Start {
        reply,
        request,
        ai: resolved,
    })
}

// ----------------------------------------------------------------------------
/// The `Cancel` of the reply being written in the conversation `id`; a
/// cancelled one if there is none.
pub fn cancel_of(app: &App, id: Id) -> Cancel {
    if let Some(writing) = app.chat.writing.get(&id) {
        return writing.cancel.clone();
    }
    let cancel = Cancel::new();
    cancel.cancel();
    cancel
}

// ----------------------------------------------------------------------------
/// What the reply being written in the conversation `id` waits for before
/// its model is asked; `None`: it is asked now.
pub fn set_waiting(app: &mut App, id: Id, waiting: Option<Text>) {
    let Some(writing) = app.chat.writing.get_mut(&id) else {
        return;
    };
    if writing.waiting != waiting {
        writing.waiting = waiting;
        post_conversation(app, id);
    }
}

// ----------------------------------------------------------------------------
/// Have the model write the reply of `start` in the conversation `id`.
/// It sends the text so far as it streams in, coalesced
/// (`Progress::send_latest`): at most one `ai_delta` per run of the UI
/// queue.
fn start_reply(app: &mut App, id: Id, start: Start) {
    let Start { reply, request, ai } = start;
    let (client, provider, address) = (ai.client.clone(), ai.provider, ai.address.clone());
    let progress = app.progress(move |app, text: String| on_delta(app, id, reply, text));
    app.call_model(
        Caller::Chat(id),
        &ai,
        move |cancel| {
            let mut text = String::new();
            client.chat_stream(cancel, &request, |delta| {
                text.push_str(delta);
                progress.send_latest(text.clone());
            })
        },
        move |app, result| on_done(app, id, reply, provider, &address, result),
    );
}

// ----------------------------------------------------------------------------
/// The reply `reply` so far: send it, rendered.
fn on_delta(app: &mut App, id: Id, reply: Id, text: String) {
    let html = match conversation_of(app, &id) {
        Ok((_, conversation)) => {
            let shown = ai::policy::fill(&text, &conversation.placeholders, app.vault.index());
            markdown::to_html(&shown)
        }
        Err(_) => markdown::to_html(&text),
    };
    let Some(writing) = app.chat.writing.get_mut(&id).filter(|w| w.id == reply) else {
        return; // stopped meanwhile
    };
    writing.text = text;
    let delta = Delta {
        conversation: id,
        message: reply,
        html,
    };
    app.post_event("ai_delta", delta);
}

// ----------------------------------------------------------------------------
/// The reply `reply` is complete or failed: write it, or record the
/// failure; then send the conversation and the account's spending.
fn on_done(
    app: &mut App,
    id: Id,
    reply: Id,
    provider: Provider,
    address: &str,
    result: Result<ChatResponse>,
) {
    if app.chat.writing.get(&id).is_none_or(|w| w.id != reply) {
        return;
    }
    let Some(writing) = app.chat.writing.remove(&id) else {
        return;
    };
    let text = result.map(|resp| {
        let empty = resp.text.trim().is_empty();
        match resp.stop {
            _ if !empty => Ok(resp.text),
            StopReason::Refused => Err(Text::new("chat.refused")),
            _ => Err(Text::new("chat.empty_answer")),
        }
    });
    let outcome = match text {
        Ok(Ok(text)) => add_message(app, id, reply_message(&writing, text), false)
            .map_err(|e| Text::new("chat.reply_save_failed").arg("error", e.to_string())),
        Ok(Err(problem)) => Err(problem),
        Err(e) => Err(ai::chat_error(provider, address, &e)),
    };
    match outcome {
        Ok(()) => log::info!("Chat {id}: reply {reply} written"),
        Err(error) => {
            log::info!("Chat {id}: reply {reply} failed: {error}");
            let failed = Failed {
                id: reply,
                parent: writing.parent,
                model: writing.model.clone(),
                date: writing.date,
                error,
            };
            record_failed(app, id, failed);
        }
    }
    post_conversation(app, id);
    ai::account_used(app, writing.account);
}

// ----------------------------------------------------------------------------
/// The reply of `writing`, with `text`, as it is written to the file.
fn reply_message(writing: &Writing, text: String) -> ConversationMessage {
    ConversationMessage {
        id: Some(writing.id),
        parent: Some(writing.parent),
        model: Some(writing.model.clone()),
        account: Some(writing.account),
        date: Some(writing.date),
        content: Some(text),
        left_out: writing.left_out.clone(),
        ..Default::default()
    }
}

// ----------------------------------------------------------------------------
/// Keep `failed` with the conversation `id`, to be shown.
fn record_failed(app: &mut App, id: Id, failed: Failed) {
    app.chat.failed.entry(id).or_default().push(failed);
}

// ----------------------------------------------------------------------------
/// Send the conversation `id` as the `conversation` event: a change the
/// page didn't ask for. Nothing if it is gone.
pub(crate) fn post_conversation(app: &App, id: Id) {
    if let Ok(view) = view(app, id) {
        app.post_event("conversation", view);
    }
}

// ----------------------------------------------------------------------------
/// The conversation `id` as the page shows it: its messages, the reply
/// being written, and the failed ones; as `conversation_of` if there is no
/// such conversation.
fn view(app: &App, id: Id) -> Result<ConversationView<'_>> {
    let (doc, conversation) = conversation_of(app, &id)?;
    Ok(view_of(&app.chat, id, doc, conversation, app.vault.index()))
}

// ----------------------------------------------------------------------------
fn view_of<'a>(
    chat: &'a ChatState,
    id: Id,
    doc: &'a Document,
    conversation: &'a Conversation,
    index: &Index,
) -> ConversationView<'a> {
    let shown = |text: &str| ai::policy::fill(text, &conversation.placeholders, index);
    let mut messages: Vec<MessageView> = conversation
        .messages
        .iter()
        .filter_map(|m| {
            let message_id = m.id?;
            let raw = m.content.as_deref().unwrap_or_default();
            let content = shown(raw);
            let personal = content != raw;
            let stopped = chat.stopped.contains(&message_id);
            Some(MessageView {
                id: message_id,
                parent: m.parent,
                role: if m.is_reply() { "assistant" } else { "user" },
                sender: m.sender.clone(),
                model: m.model.clone(),
                date: m.date,
                html: markdown::to_html(&content),
                content,
                status: if stopped { "stopped" } else { "done" },
                waiting: None,
                error: None,
                suggestions: m.suggestions.clone(),
                left_out: m.left_out.clone(),
                proposals: &m.proposals,
                personal,
            })
        })
        .collect();
    for failed in chat.failed.get(&id).into_iter().flatten() {
        messages.push(MessageView {
            id: failed.id,
            parent: Some(failed.parent),
            role: "assistant",
            sender: None,
            model: Some(failed.model.clone()),
            date: Some(failed.date),
            content: String::new(),
            html: String::new(),
            status: "failed",
            waiting: None,
            error: Some(failed.error.clone()),
            suggestions: Vec::new(),
            left_out: Vec::new(),
            proposals: &[],
            personal: false,
        });
    }
    if let Some(writing) = chat.writing.get(&id) {
        let content = shown(&writing.text);
        let personal = content != writing.text;
        messages.push(MessageView {
            id: writing.id,
            parent: Some(writing.parent),
            role: "assistant",
            sender: None,
            model: Some(writing.model.clone()),
            date: Some(writing.date),
            html: markdown::to_html(&content),
            content,
            status: "writing",
            waiting: writing.waiting.as_ref(),
            error: None,
            suggestions: Vec::new(),
            left_out: writing.left_out.clone(),
            proposals: &[],
            personal,
        });
    }
    ConversationView {
        id,
        title: doc.title(),
        linked_to: doc.linked_to(),
        active: conversation.active,
        messages,
    }
}

// ----------------------------------------------------------------------------
/// The request answering `question`: the path down to it, as alternating
/// turns (consecutive turns of one side merged, empty ones left out; a
/// leading reply follows `OPENING`); `context`, what the conversation is
/// about, follows the system text.
fn request_for(
    conversation: &Conversation,
    question: Id,
    model: &str,
    today: DateTime,
    context: Option<&str>,
) -> ChatRequest {
    let mut turns: Vec<(Role, String)> = Vec::new();
    for message in conversation.path_to(question) {
        let text = message.content.as_deref().unwrap_or_default().trim();
        let role = if message.is_reply() {
            Role::Assistant
        } else {
            Role::User
        };
        if text.is_empty() {
            continue;
        }
        if turns.is_empty() && role == Role::Assistant {
            turns.push((Role::User, OPENING.to_string()));
        }
        match turns.last_mut() {
            Some((last, joined)) if *last == role => {
                joined.push_str("\n\n");
                joined.push_str(text);
            }
            _ => turns.push((role, text.to_string())),
        }
    }
    let mut system = format!("{SYSTEM} Today is {}.", today.as_iso8601());
    if let Some(context) = context {
        system.push_str("\n\n");
        system.push_str(context);
    }
    let mut request = ChatRequest::new(model).system(system);
    for (role, text) in turns {
        request = request.message(match role {
            Role::User => Message::user(text),
            Role::Assistant => Message::assistant(text),
        });
    }
    request
}

// ----------------------------------------------------------------------------
/// A conversation's title: the first line of its first message, without
/// markdown markers, cut at a word boundary.
fn title_for(text: &str) -> String {
    let line = text
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty())
        .unwrap_or_default();
    plain_title(line, TITLE_LEN)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::jobs::JobKind;
    use crate::testing::{self, FakeOllama, Harness, parse, shape};
    use serde_json::{Value, json};
    use std::sync::{Arc, Mutex};

    fn message(
        id: Id,
        parent: Option<Id>,
        model: Option<&str>,
        content: &str,
    ) -> ConversationMessage {
        ConversationMessage {
            id: Some(id),
            parent,
            model: model.map(str::to_string),
            content: Some(content.to_string()),
            ..Default::default()
        }
    }

    /// Ids in creation order.
    fn ids<const N: usize>() -> [Id; N] {
        let mut ids = [(); N].map(|()| Id::generate());
        ids.sort();
        ids
    }

    fn turns(request: &ChatRequest) -> Vec<(Role, String)> {
        request
            .messages
            .iter()
            .map(|m| {
                let text = match &m.parts[0] {
                    av_llm::Part::Text(text) => text.clone(),
                    _ => panic!("text only"),
                };
                (m.role, text)
            })
            .collect()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_request_follows_the_path_and_alternates() {
        let [q1, a1, a1b, q2, q3] = ids();
        let conversation = Conversation {
            messages: vec![
                message(q1, None, None, "What is due?"),
                message(a1, Some(q1), Some("m"), "Nothing."),
                message(a1b, Some(q1), Some("m"), "Other branch."),
                // A question after a failed reply follows the question.
                message(q2, Some(a1), None, "And next month?"),
                message(q3, Some(q2), None, " Also the gas bill. "),
            ],
            active: Some(q3),
            ..Default::default()
        };
        let request = request_for(&conversation, q3, "gpt-5-mini", DateTime::today(), None);
        assert_eq!(request.model, "gpt-5-mini");
        assert!(request.system.as_deref().unwrap().contains("Today is"));
        assert_eq!(
            turns(&request),
            [
                (Role::User, "What is due?".to_string()),
                (Role::Assistant, "Nothing.".to_string()),
                (
                    Role::User,
                    "And next month?\n\nAlso the gas bill.".to_string()
                ),
            ]
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_leading_reply_follows_the_opening_and_empty_turns_are_left_out() {
        let [a0, a1, q1, a2, q2] = ids();
        let conversation = Conversation {
            messages: vec![
                message(a0, None, Some("m"), "- The amount is new."),
                message(a1, Some(a0), Some("m"), "Thanks, paid."),
                message(q1, Some(a1), None, "Hi"),
                message(a2, Some(q1), Some("m"), "  "),
                message(q2, Some(a2), None, "Still there?"),
            ],
            active: Some(q2),
            ..Default::default()
        };
        let request = request_for(&conversation, q2, "m", DateTime::today(), Some("About X."));
        assert!(
            request
                .system
                .as_deref()
                .unwrap()
                .ends_with(".\n\nAbout X.")
        );
        assert_eq!(
            turns(&request),
            [
                (Role::User, OPENING.to_string()),
                (
                    Role::Assistant,
                    "- The amount is new.\n\nThanks, paid.".to_string()
                ),
                (Role::User, "Hi\n\nStill there?".to_string()),
            ]
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn titles_come_from_the_first_line() {
        assert_eq!(
            title_for("\n  What do I still owe Telekom?\nMore"),
            "What do I still owe Telekom?"
        );
        assert_eq!(title_for("## **Draft** a `reply`"), "Draft a reply");
        assert_eq!(title_for("1. First point"), "First point");
        assert_eq!(title_for("- item"), "item");
        let long =
            "Please summarize every letter from the tax office that arrived since the spring";
        let title = title_for(long);
        assert_eq!(
            title,
            "Please summarize every letter from the tax office that\u{2026}"
        );
        assert!(title.chars().count() <= TITLE_LEN + 1);
        assert_eq!(title_for(""), "");
    }

    // ------------------------------------------------------------------------
    // Dispatch tests, against a fake Ollama.

    const OLLAMA_ID: &str = "01a0e1cc-a24c-7490-82fe-e75669985b40";
    const NOTE_ID: &str = "01a0e1cc-a24c-7490-82fe-e75669985b41";
    const CHAT_ID: &str = "01a0e1cc-a24c-7490-82fe-e75669985b42";
    const Q1: &str = "01a0e1cc-a24c-7490-82fe-e75669985b43";
    const A1: &str = "01a0e1cc-a24c-7490-82fe-e75669985b44";
    const A1B: &str = "01a0e1cc-a24c-7490-82fe-e75669985b45";

    // ------------------------------------------------------------------------
    /// A vault with an Ollama account at `address`, its model `m` picked for
    /// conversations, a note, and a conversation about it: a question with two
    /// answers, the second shown.
    fn with_chat(name: &str, address: &str) -> Harness {
        let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
        with_accounts(name, &[(".avelor/accounts/ollama.yaml", account), picked()])
    }

    // ------------------------------------------------------------------------
    /// The vault's settings with the model `m` of `OLLAMA_ID` picked for
    /// conversations.
    fn picked() -> (&'static str, String) {
        let settings = format!("chat-model:\n  account: {OLLAMA_ID}\n  model: m\n");
        (".avelor/vault.yaml", settings)
    }

    // ------------------------------------------------------------------------
    /// The vault of `with_chat` with the account files `accounts`.
    fn with_accounts(name: &str, accounts: &[(&str, String)]) -> Harness {
        let note = format!(
            "---\nid: {NOTE_ID}\ntitle: Telekom invoice\ndocument: {{}}\n---\nPay 40 EUR.\n"
        );
        let chat = format!(
            "id: {CHAT_ID}\ntitle: What is due?\nlinked-to: {NOTE_ID}\nai: {{}}\nconversation:\n  messages:\n  - id: {Q1}\n    content: What is due?\n  - id: {A1}\n    parent: {Q1}\n    model: m\n    content: 40 EUR.\n  - id: {A1B}\n    parent: {Q1}\n    model: m\n    content: Forty euros.\n  active: {A1B}\n"
        );
        let mut files = vec![
            ("Notes/telekom.md", note),
            ("Conversations/due.cvn.yaml", chat),
        ];
        files.extend(accounts.iter().cloned());
        Harness::with_vault(name, &files)
    }

    // ------------------------------------------------------------------------
    /// The data of every `ev` event among `sent`.
    fn events<'a>(sent: &'a [Value], ev: &str) -> Vec<&'a Value> {
        sent.iter()
            .filter(|m| m["ev"] == ev)
            .map(|m| &m["data"])
            .collect()
    }

    // ------------------------------------------------------------------------
    /// The conversation `id` as it is in the vault.
    fn conversation(h: &Harness, id: Id) -> Conversation {
        let entry = h.app.vault.index().entry(&id).unwrap();
        entry.doc.roles().conversation.clone().unwrap()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_first_message_starts_a_conversation_and_its_reply_streams_in() {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let address = FakeOllama::new(&["m"])
            .replying(&["Pay ", "40 EUR ", "by Friday."])
            .recording(&requests)
            .start();
        let mut h = with_chat("chat-send", &address);
        let args = json!({ "text": " What do I owe? ", "linked_to": NOTE_ID });
        let request = json!({ "id": 1, "cmd": "chat_send", "args": args });
        h.app.on_web_message(request.to_string());
        let is_done = |t: &String| t.contains(r#""ev":"account""#);
        let sent = parse(&h.wait_for(|sent| sent.iter().any(is_done)));

        // The question is written, then the answer shows the reply writing.
        assert_eq!(shape(&sent)[..2], ["entity", "reply"]);
        assert_eq!(sent[0]["data"]["kind"], "conversation");
        assert_eq!(sent[0]["data"]["linked_to"], NOTE_ID);
        let ok = &sent[1]["ok"];
        let id: Id = serde_json::from_value(ok["id"].clone()).unwrap();
        assert_eq!(ok["conversation"]["id"], ok["id"]);
        assert_eq!(ok["conversation"]["title"], "What do I owe?");
        let messages = ok["conversation"]["messages"].as_array().unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(
            (&messages[0]["role"], &messages[0]["content"]),
            (&json!("user"), &json!("What do I owe?"))
        );
        assert_eq!(messages[1]["status"], "writing");
        let reply = messages[1]["id"].clone();

        // The reply streams in, is written, and ends the conversation's
        // change; the account's spending follows.
        let deltas = events(&sent, "ai_delta");
        let last = deltas.last().expect("at least one delta");
        assert_eq!(
            (&last["conversation"], &last["message"]),
            (&ok["id"], &reply)
        );
        assert!(
            last["html"]
                .as_str()
                .unwrap()
                .contains("Pay 40 EUR by Friday."),
            "{last}"
        );
        let done = events(&sent, "conversation");
        assert_eq!(done.len(), 1);
        let messages = done[0]["messages"].as_array().unwrap();
        assert_eq!(
            (&messages[1]["status"], &messages[1]["content"]),
            (&json!("done"), &json!("Pay 40 EUR by Friday."))
        );
        assert_eq!(shape(&sent).last(), Some(&"account"));

        let written = conversation(&h, id);
        assert_eq!(written.messages.len(), 2);
        assert_eq!(written.active, written.messages[1].id);
        assert_eq!(
            written.messages[1]
                .account
                .map(|a| a.to_string())
                .as_deref(),
            Some(OLLAMA_ID)
        );
        assert_eq!(written.messages[1].model.as_deref(), Some("m"));

        // The model was told about the note the chat is linked to.
        let requests = requests.lock().unwrap();
        assert_eq!(requests[0]["model"], "m");
        let system = requests[0]["messages"][0]["content"].as_str().unwrap();
        assert!(
            system.contains("asking about this document")
                && system.contains("title: Telekom invoice")
                && system.contains("Pay 40 EUR."),
            "{system}"
        );
        assert_eq!(requests[0]["messages"][1]["content"], "What do I owe?");
        // As the analysis and the reading of scans run it, so Ollama keeps
        // the model loaded between them.
        assert_eq!(requests[0]["options"]["num_ctx"], ai::CONTEXT_TOKENS);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_question_names_who_asked_and_no_model_is_told() {
        const MAYA: &str = "01a0e1cc-a24c-7490-82fe-e75669985b49";
        let maya = format!("---\nid: {MAYA}\ntitle: Maya Yahnek\ncontact: {{}}\n---\n");
        for user in [None, Some(MAYA)] {
            let requests = Arc::new(Mutex::new(Vec::new()));
            let address = FakeOllama::new(&["m"])
                .replying(&["Yes."])
                .recording(&requests)
                .start();
            let account =
                format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
            let files = [
                (".avelor/accounts/ollama.yaml", account),
                picked(),
                ("Contacts/Maya.md", maya.clone()),
            ];
            let mut h = with_accounts(&format!("chat-sender-{}", user.is_some()), &files);
            h.call("set_me", json!({ "contact": user }));
            let args = json!({ "conversation": CHAT_ID, "text": "And then?", "parent": A1B });
            let request = json!({ "id": 1, "cmd": "chat_send", "args": args });
            h.app.on_web_message(request.to_string());
            let is_done = |t: &String| t.contains(r#""ev":"account""#);
            let sent = parse(&h.wait_for(|sent| sent.iter().any(is_done)));

            let written = conversation(&h, Id::parse(CHAT_ID).unwrap());
            let senders: Vec<_> = written
                .messages
                .iter()
                .map(|m| (m.is_reply(), m.sender.clone()))
                .collect();
            let by = user.map(|id| ContactRef::Id(Id::parse(id).unwrap()));
            assert_eq!(senders[0], (false, None), "the old question has none");
            assert_eq!(senders[3], (false, by), "{senders:?}");
            assert!(senders.iter().all(|(reply, by)| !reply || by.is_none()));

            let shown = &events(&sent, "conversation")[0]["messages"][3];
            let expected = user.map_or(json!(null), |id| json!(format!("@{id}")));
            assert_eq!(shown["sender"], expected);
            assert_eq!(shown.get("sender").is_some(), user.is_some());

            let requests = requests.lock().unwrap();
            let request = requests[0].to_string();
            assert!(request.contains("And then?"), "{request}");
            for told in [MAYA, "Maya", "sender"] {
                assert!(!request.contains(told), "{told} in {request}");
            }
        }
    }

    // ------------------------------------------------------------------------
    /// A chat sent about `linked` in a vault of `files` with a model of the
    /// fake Ollama named `model`, picked for conversations, replying `reply`:
    /// the conversation's id, what was sent, and the requests the model got.
    fn chat_about(
        name: &str,
        model: &str,
        reply: &str,
        linked: &str,
        files: &[(&str, String)],
    ) -> (Harness, Id, Vec<Value>, Vec<Value>) {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let address = FakeOllama::new(&[model])
            .replying(&[reply])
            .recording(&requests)
            .start();
        let account =
            format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: ['{model}']\n");
        let settings = format!("chat-model:\n  account: {OLLAMA_ID}\n  model: '{model}'\n");
        let mut files: Vec<(&str, String)> = files.to_vec();
        files.push((".avelor/accounts/ollama.yaml", account));
        files.push((".avelor/vault.yaml", settings));
        let mut h = Harness::with_vault(name, &files);
        let args = json!({ "text": "What is it?", "linked_to": linked });
        let request = json!({ "id": 1, "cmd": "chat_send", "args": args });
        h.app.on_web_message(request.to_string());
        let is_done = |t: &String| t.contains(r#""ev":"account""#);
        let sent = parse(&h.wait_for(|sent| sent.iter().any(is_done)));
        let answer = sent.iter().find(|m| m["re"] == 1).expect("the answer");
        let id: Id = serde_json::from_value(answer["ok"]["id"].clone()).unwrap();
        let requests = requests.lock().unwrap().clone();
        (h, id, sent, requests)
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_cloud_model_gets_personal_values_as_placeholders_the_reply_shows_filled() {
        const RECORD: &str = "01a0e1cc-a24c-7490-82fe-e75669985b46";
        let record = format!(
            "id: {RECORD}\ntitle: Checking\nclassification: masked\nrecord: {{}}\niban: DE89 3704 0044\n"
        );
        let (h, id, sent, requests) = chat_about(
            "chat-placeholders",
            "gpt-oss:120b-cloud",
            "Your IBAN is {checking-iban}.",
            RECORD,
            &[("Records/checking.rec.yaml", record)],
        );
        let system = requests[0]["messages"][0]["content"].as_str().unwrap();
        assert!(
            system.contains("iban: '{checking-iban}'") && system.contains("Values in braces"),
            "{system}"
        );
        assert!(!system.contains("DE89"), "{system}");

        let written = conversation(&h, id);
        assert_eq!(written.placeholders["checking-iban"].path, "iban");
        assert_eq!(
            written.messages[1].content.as_deref(),
            Some("Your IBAN is {checking-iban}.")
        );
        assert_eq!(
            written.messages[1].left_out,
            ["\u{201C}Checking\u{201D}: its personal values as placeholders"]
        );
        let done = events(&sent, "conversation");
        let reply = &done[0]["messages"][1];
        assert_eq!(reply["content"], "Your IBAN is DE89 3704 0044.");
        assert_eq!(reply["personal"], true);
        assert!(reply["html"].as_str().unwrap().contains("DE89 3704 0044"));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_placeholders_own_keys_stay_with_the_next_message() {
        const RECORD: &str = "01a0e1cc-a24c-7490-82fe-e75669985b46";
        let record = format!(
            "id: {RECORD}\ntitle: Checking\nclassification: masked\nrecord: {{}}\niban: DE89 3704 0044\n"
        );
        let files = [("Records/checking.rec.yaml", record)];
        let model = "gpt-oss:120b-cloud";
        let (mut h, id, ..) = chat_about("chat-own-keys", model, "Yes.", RECORD, &files);
        let mut written = conversation(&h, id);
        let iban = written.placeholders.get_mut("checking-iban").unwrap();
        iban.extra = [("my-note".into(), "kept".into())].into();
        let parent = written.messages[1].id;
        save(&mut h.app, id, written).unwrap();

        let args = json!({ "conversation": id, "parent": parent, "text": "And now?" });
        h.call("chat_send", args);
        let written = conversation(&h, id);
        assert_eq!(written.messages.len(), 3, "the question is asked");
        assert_eq!(
            written.placeholders["checking-iban"].extra["my-note"],
            "kept"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_sealed_entity_reaches_no_model_and_a_local_one_reads_a_masked_one() {
        const NOTE: &str = "01a0e1cc-a24c-7490-82fe-e75669985b47";
        let note = format!(
            "---\nid: {NOTE}\ntitle: Diary\nclassification: sealed\ndocument: {{}}\n---\nDear diary.\n"
        );
        let (h, id, _, requests) = chat_about(
            "chat-sealed",
            "m",
            "I can't see it.",
            NOTE,
            &[("Notes/diary.md", note)],
        );
        let system = requests[0]["messages"][0]["content"].as_str().unwrap();
        assert!(
            system.contains("its classification keeps from you") && !system.contains("Dear diary"),
            "{system}"
        );
        assert_eq!(
            conversation(&h, id).messages[1].left_out,
            ["\u{201C}Diary\u{201D} (sealed)"]
        );

        const RECORD: &str = "01a0e1cc-a24c-7490-82fe-e75669985b48";
        let record = format!(
            "id: {RECORD}\ntitle: Checking\nclassification: masked\nrecord: {{}}\niban: DE89 3704 0044\n"
        );
        let (_, _, _, requests) = chat_about(
            "chat-local-masked",
            "m",
            "DE89.",
            RECORD,
            &[("Records/checking.rec.yaml", record)],
        );
        let system = requests[0]["messages"][0]["content"].as_str().unwrap();
        assert!(
            system.contains("iban: DE89 3704 0044"),
            "on this PC: {system}"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_conversation_opens_and_shows_another_branch() {
        let mut h = with_chat("chat-select", "http://127.0.0.1:9");
        let sent = h.call("chat_open", json!({ "id": CHAT_ID }));
        let view = &sent[0]["ok"]["conversation"];
        assert_eq!(
            (&view["id"], &view["active"]),
            (&json!(CHAT_ID), &json!(A1B))
        );
        assert_eq!(view["linked_to"], NOTE_ID);
        assert_eq!(view["messages"].as_array().unwrap().len(), 3);

        let sent = h.call(
            "chat_select",
            json!({ "conversation": CHAT_ID, "message": A1 }),
        );
        assert_eq!(shape(&sent), ["entity", "conversation", "reply"]);
        assert_eq!(sent[1]["data"]["active"], A1);
        assert_eq!(sent[2]["ok"], Value::Null);
        let id = Id::parse(CHAT_ID).unwrap();
        assert_eq!(conversation(&h, id).active, Id::parse(A1).ok());

        let unknown = Id::generate();
        let sent = h.call(
            "chat_select",
            json!({ "conversation": CHAT_ID, "message": unknown }),
        );
        assert_eq!(sent[0]["err"]["code"], "not_found");
        let sent = h.call("chat_open", json!({ "id": unknown }));
        assert_eq!(sent[0]["err"]["code"], "not_found");
        let sent = h.call("chat_open", json!({ "id": NOTE_ID }));
        assert_eq!(sent[0]["err"]["code"], "wrong_kind", "not a conversation");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn sends_that_can_do_nothing_are_refused_in_words() {
        let mut h = with_chat("chat-refused", "http://127.0.0.1:9");
        let send = |h: &mut Harness, args: Value| h.call("chat_send", args);
        let sent = send(
            &mut h,
            json!({ "conversation": CHAT_ID, "text": "  ", "parent": A1B }),
        );
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
        assert_eq!(
            testing::shown(&sent[0]["err"]["text"]),
            "The message is empty."
        );
        let gone = Id::generate();
        let sent = send(&mut h, json!({ "conversation": gone, "text": "Hi" }));
        assert_eq!(
            testing::shown(&sent[0]["err"]["text"]),
            "The conversation is gone."
        );
        let sent = send(
            &mut h,
            json!({ "conversation": CHAT_ID, "text": "Hi", "parent": gone }),
        );
        assert_eq!(
            testing::shown(&sent[0]["err"]["text"]),
            "The message it follows is gone."
        );
        let sent = send(&mut h, json!({ "conversation": CHAT_ID, "retry": A1 }));
        assert_eq!(
            testing::shown(&sent[0]["err"]["text"]),
            "The message is gone.",
            "a reply"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn without_an_account_to_answer_nothing_is_written() {
        let args = json!({ "conversation": CHAT_ID, "text": "And then?", "parent": A1B });
        let id = Id::parse(CHAT_ID).unwrap();

        let mut h = with_accounts("chat-no-account", &[]);
        let sent = h.call("chat_send", args.clone());
        assert_eq!(shape(&sent), ["reply"], "nothing written");
        assert_eq!(sent[0]["err"]["code"], "not_connected");
        assert_eq!(
            testing::shown(&sent[0]["err"]["text"]),
            "For conversations, add an AI provider under Accounts."
        );
        assert_eq!(conversation(&h, id).messages.len(), 3);

        // An account, but no model picked: not the account's first one.
        let account = format!("id: {OLLAMA_ID}\nollama:\n  offered: [m]\n");
        let mut h = with_accounts("chat-no-pick", &[(".avelor/accounts/ollama.yaml", account)]);
        let sent = h.call("chat_send", args.clone());
        assert_eq!(shape(&sent), ["reply"], "nothing written");
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
        assert_eq!(
            testing::shown(&sent[0]["err"]["text"]),
            "For conversations, pick a model."
        );

        // The picked account at its spend limit this month: no other is
        // tried.
        let (year, month, _) = DateTime::now().date.to_ymd();
        let limited = format!(
            "id: {OLLAMA_ID}\nollama:\n  address: http://127.0.0.1:9\n  offered: [m]\n  spend-limit: 1\n"
        );
        let spend = format!(
            "account: {OLLAMA_ID}\nmonths:\n  {year:04}-{month:02}:\n    m:\n      calls: 3\n      cost: 1.5\n"
        );
        let other = format!(
            "id: {}\nollama:\n  address: http://127.0.0.1:9\n  offered: [m]\n",
            Id::generate()
        );
        let accounts = [
            (".avelor/accounts/ollama.yaml", limited),
            (".avelor/accounts/ollama.spend.yaml", spend),
            (".avelor/accounts/ollama_2.yaml", other),
            picked(),
        ];
        let mut h = with_accounts("chat-limit", &accounts);
        let sent = h.call("chat_send", args);
        assert_eq!(shape(&sent), ["reply"], "nothing written");
        assert_eq!(sent[0]["err"]["code"], "spend_limit");
        assert_eq!(
            testing::shown(&sent[0]["err"]["text"]),
            "Ollama has reached its spend limit of $1.00 this month; raise it under Accounts."
        );
        assert_eq!(conversation(&h, id).messages.len(), 3);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_reply_waits_for_a_job_s_call_and_goes_before_the_next() {
        let address = FakeOllama::new(&["m"])
            .replying(&["Yes."])
            .holding()
            .start();
        let mut h = with_chat("chat-waits", &address);
        let picked = h.app.settings.chat_model();
        let what = Text::new("feature.conversations");
        let ai = h.app.ai.choose(picked, what, DateTime::now()).unwrap();
        let label = Text::new("email.fetching").arg("email", "jan@example.com");
        let job = h.app.start_job(JobKind::EmailAnalysis, label, 2);
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let order = Arc::new(Mutex::new(Vec::new()));
        let asked = Arc::clone(&order);
        let next = ai.clone();
        h.app.call_model(
            Caller::Job(job),
            &ai,
            move |_| wait.recv(),
            move |app, _| {
                let work = move |_: &Cancel| asked.lock().unwrap().push("the job's next");
                app.call_model(Caller::Job(job), &next, work, |_, ()| {});
            },
        );
        let args = json!({ "conversation": CHAT_ID, "retry": Q1 });
        let sent = h.call("chat_send", args);
        let shown = events(&sent, "conversation");
        let waiting = shown[0]["messages"].as_array().unwrap().last().unwrap();
        assert_eq!(waiting["status"], "writing");
        assert_eq!(
            testing::shown(&waiting["waiting"]),
            "waiting for \u{201c}Fetching email \u{b7} jan@example.com\u{201d}"
        );

        go.send(()).unwrap();
        let sent = parse(&h.wait_for(|sent| sent.iter().any(|t| t.contains("ai_delta"))));
        let shown = events(&sent, "conversation");
        let asked = shown[0]["messages"].as_array().unwrap().last().unwrap();
        assert!(asked.get("waiting").is_none(), "{asked}");
        assert!(order.lock().unwrap().is_empty(), "the reply first");
        h.call("chat_stop", json!({ "conversation": CHAT_ID }));
        h.wait_for(|_| !order.lock().unwrap().is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_stopped_reply_keeps_what_it_wrote() {
        let address = FakeOllama::new(&["m"])
            .replying(&["Forty", " euros"])
            .holding()
            .start();
        let mut h = with_chat("chat-stop", &address);
        let args = json!({ "conversation": CHAT_ID, "retry": Q1 });
        let request = json!({ "id": 1, "cmd": "chat_send", "args": args });
        h.app.on_web_message(request.to_string());
        let sent = parse(&h.wait_for(|sent| sent.iter().any(|t| t.contains("ai_delta"))));
        let reply = sent.iter().find(|m| m["re"] == 1).unwrap()["ok"].clone();
        let messages = reply["conversation"]["messages"].as_array().unwrap();
        assert_eq!(reply["conversation"]["active"], Q1, "answering again");
        let writing = messages.last().unwrap()["id"].clone();

        let args = json!({ "conversation": CHAT_ID, "text": "More?", "parent": writing });
        let sent = h.call("chat_send", args);
        assert_eq!(sent[0]["err"]["code"], "unsupported");
        assert_eq!(
            testing::shown(&sent[0]["err"]["text"]),
            "A reply is still being written."
        );

        let sent = h.call("chat_stop", json!({ "conversation": CHAT_ID }));
        assert_eq!(shape(&sent), ["entity", "conversation", "reply"]);
        let messages = sent[1]["data"]["messages"].as_array().unwrap();
        let stopped = messages.iter().find(|m| m["id"] == writing).unwrap();
        assert_eq!(
            (&stopped["status"], &stopped["content"]),
            (&json!("stopped"), &json!("Forty"))
        );
        let id = Id::parse(CHAT_ID).unwrap();
        assert_eq!(conversation(&h, id).messages.len(), 4);

        let sent = h.call("chat_stop", json!({ "conversation": CHAT_ID }));
        assert_eq!(shape(&sent), ["reply"], "nothing is being written");
    }
}
