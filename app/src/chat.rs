//! The assistant's conversations (assistant.md, vault.md#conversation): each is
//! an entity in the vault's `Conversations/`, linked to the document or thread
//! the panel showed when it started. The reply being written and the failed
//! replies live here only; a reply is written once it is complete or stopped.
//! The tree's rules are av-vault's (`conversation`).

use std::borrow::Cow;
use std::collections::{HashMap, HashSet, VecDeque};
use std::path::Path;

use av_llm::{ChatRequest, ChatResponse, Message, Role, ToolCall, ToolChoice};
use av_utils::cancel::Cancel;
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::conversation::{Show, Whose};
use av_vault::document::{Document, FileFormat};
use av_vault::envelope::{Bare, Conversation, ConversationMessage, Proposal, Roles, Source};
use av_vault::markdown;
use av_vault::markdown::plain_title;
use av_vault::schema::layout;
use av_vault::shared::ContactRef;
use av_vault::vault::Index;
use serde::{Deserialize, Serialize};

use crate::agent::handles::Handles;
use crate::agent::run::{self, Action, Event, Run};
use crate::agent::tools::{self, Ctx, Work};
use crate::agent::{self, Skill};
use crate::ai::accounts::Resolved;
use crate::ai::calls::{Caller, ReplyCalls};
use crate::ai::context::Gate;
use crate::ai::policy::Placeholders;
use crate::ai::related::Own;
use crate::app::App;
use crate::protocol::Req;
use crate::texts::Text;
use crate::{ai, me, search};

/// Titles are cut to this many characters, at a word boundary.
const TITLE_LEN: usize = 60;

const SYSTEM: &str = "You are the assistant in Avelor, the user's \
personal document manager. Answer in Markdown and keep it short unless asked \
for more.";

/// The user's turn before a conversation that starts with a reply (the email
/// analysis's chat): providers want a request to start with the user, and
/// what it is about is in the system text.
const OPENING: &str = "Have a look at it.";

/// What leads the rows of the items related to the one a conversation is
/// about, in the system text.
const RELATED: &str = "Items related to it in the vault, a row each: its handle, kind, \
date, title, why it is related, and the start of its text.";

/// As [`RELATED`], when it is about several.
const RELATED_TO_THEM: &str = "Items related to them in the vault, a row each: its handle, kind, \
date, title, why it is related, and the start of its text.";

/// What leads the items a conversation is about, when there are several, in
/// the system text.
const SEVERAL: &str = "The user is asking about several items from their vault together, each \
given below.";

/// What leads the rows of a topic's items, when a conversation is about
/// one, in the system text.
const MEMBERS: &str = "The project's items, the newest first, a row each: its handle, kind, \
date and title.";

// ----------------------------------------------------------------------------
/// A reply being written: a run of the chat's skill (`agent`).
struct Writing {
    id: Id,
    /// The user message it answers.
    parent: Id,
    /// The account and model that write it.
    ai: Resolved,
    date: DateTime,
    /// The text of the model's answer so far, with the ids in its links.
    text: String,
    /// What its model wasn't told of the item (`ai::context::Described`)
    /// and of the items related to it.
    left_out: Vec<String>,
    /// The items related to the item, as its system text names them
    /// (`ai::related`).
    related: Vec<Id>,
    cancel: Cancel,
    /// What its call to the model waits for (`ai::calls`).
    waiting: Option<Text>,
    /// What the system text tells of the item, until the run begins.
    context: Option<String>,
    /// The handles `context` gives, the item's first; the run's once it
    /// begins.
    handles: Handles,
    /// Whether its model takes tools, once known.
    tools: Option<bool>,
    /// The run once begun; out of here while a tool reads the app.
    run: Option<Run>,
    /// The calls to the model so far: an answer or a piece of text of an
    /// earlier one is dropped.
    calls: usize,
    /// The step line: what the run looked up last.
    doing: Option<Text>,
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
/// at a time) and the failed replies; the replies that were stopped, and
/// those whose run reached its steps; whether a model takes tools.
#[derive(Default)]
pub struct ChatState {
    writing: HashMap<Id, Writing>,
    failed: HashMap<Id, Vec<Failed>>,
    stopped: HashSet<Id>,
    limited: HashSet<Id>,
    /// By the model's address and name, asked once a session.
    takes_tools: HashMap<(String, String), bool>,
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
    title: Cow<'a, str>,
    linked_to: Vec<Id>,
    active: Option<Id>,
    messages: Vec<MessageView<'a>>,
}

// ----------------------------------------------------------------------------
/// Whether a message is written, or how its writing ended.
#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "lowercase")]
enum MessageStatus {
    Done,
    Writing,
    Stopped,
    Failed,
}

// ----------------------------------------------------------------------------
#[derive(Serialize)]
struct MessageView<'a> {
    id: Id,
    parent: Option<Id>,
    role: Role,
    /// Who asked, if the message names them.
    #[serde(skip_serializing_if = "Option::is_none")]
    sender: Option<ContactRef>,
    model: Option<String>,
    date: Option<DateTime>,
    content: String,
    html: String,
    status: MessageStatus,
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
    /// The items related to its item, those its run read, and what it
    /// searched.
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    related: &'a [Id],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    read: &'a [Id],
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    searched: &'a [String],
    /// Its model takes no tools: it answered from the conversation alone.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    without_tools: bool,
    /// The step line of one being written.
    #[serde(skip_serializing_if = "Option::is_none")]
    doing: Option<&'a Text>,
    /// Its run reached its steps and answered with what it had.
    #[serde(skip_serializing_if = "Option::is_none")]
    limited: Option<Text>,
    /// It shows personal values in place of placeholders: what is made of
    /// it is `masked`.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    personal: bool,
}

impl<'a> MessageView<'a> {
    // ------------------------------------------------------------------------
    /// The message `m` of the file, its text as `shown` fills it; `None`
    /// without an id.
    fn written(
        chat: &ChatState,
        m: &'a ConversationMessage,
        shown: impl Fn(&str) -> String,
    ) -> Option<Self> {
        let id = m.id?;
        let raw = m.content.as_deref().unwrap_or_default();
        let content = shown(raw);
        let stopped = chat.stopped.contains(&id);
        Some(MessageView {
            id,
            parent: m.parent,
            role: if m.is_reply() {
                Role::Assistant
            } else {
                Role::User
            },
            sender: m.sender.clone(),
            model: m.model.clone(),
            date: m.date,
            html: markdown::to_html(&content),
            personal: content != raw,
            content,
            status: if stopped {
                MessageStatus::Stopped
            } else {
                MessageStatus::Done
            },
            waiting: None,
            error: None,
            suggestions: m.suggestions.clone(),
            left_out: m.left_out.clone(),
            proposals: &m.proposals,
            related: &m.related,
            read: &m.read,
            searched: &m.searched,
            without_tools: m.without_tools,
            doing: None,
            limited: chat.limited.contains(&id).then(limit_note),
        })
    }

    // ------------------------------------------------------------------------
    /// A reply that failed: nothing of it but why.
    fn failed(failed: &Failed) -> Self {
        MessageView {
            id: failed.id,
            parent: Some(failed.parent),
            role: Role::Assistant,
            sender: None,
            model: Some(failed.model.clone()),
            date: Some(failed.date),
            content: String::new(),
            html: String::new(),
            status: MessageStatus::Failed,
            waiting: None,
            error: Some(failed.error.clone()),
            suggestions: Vec::new(),
            left_out: Vec::new(),
            proposals: &[],
            related: &[],
            read: &[],
            searched: &[],
            without_tools: false,
            doing: None,
            limited: None,
            personal: false,
        }
    }

    // ------------------------------------------------------------------------
    /// The reply being written, as far as it is.
    fn writing(writing: &'a Writing, shown: impl Fn(&str) -> String) -> Self {
        let content = shown(&writing.text);
        let run = writing.run.as_ref();
        MessageView {
            id: writing.id,
            parent: Some(writing.parent),
            role: Role::Assistant,
            sender: None,
            model: Some(writing.ai.model.clone()),
            date: Some(writing.date),
            html: markdown::to_html(&content),
            personal: content != writing.text,
            content,
            status: MessageStatus::Writing,
            waiting: writing.waiting.as_ref(),
            error: None,
            suggestions: Vec::new(),
            left_out: writing.left_out.clone(),
            proposals: &[],
            related: &writing.related,
            read: run.map_or(&[], |run| &run.read),
            searched: run.map_or(&[], |run| &run.searched),
            without_tools: writing.tools == Some(false),
            doing: writing.doing.as_ref(),
            limited: None,
        }
    }
}

// ----------------------------------------------------------------------------
/// `chat_open`'s answer.
#[derive(Serialize)]
struct Opened<'a> {
    conversation: ConversationView<'a>,
}

// ----------------------------------------------------------------------------
/// `chat_send`'s answer.
#[derive(Serialize)]
struct Sent<'a> {
    id: Id,
    conversation: ConversationView<'a>,
}

// ----------------------------------------------------------------------------
/// The `ai_delta` event: the reply `message` so far, rendered.
#[derive(Serialize)]
struct Delta {
    conversation: Id,
    message: Id,
    html: String,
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
    let picked = (agent::CHAT.model)(&app.settings);
    let what = Text::new("feature.conversations");
    let resolved = match app.ai.choose(picked, what, DateTime::now()) {
        Ok(resolved) => resolved,
        Err(refusal) => return refuse(req, refusal.error, refusal.text),
    };

    let question = match request.retry {
        Some(retry) => reopen_question(app, existing, retry),
        None => write_question(app, existing, request),
    };
    let (id, question) = match question {
        Ok(asked) => asked,
        Err(NotAsked::Refused(e, text)) => return refuse(req, e, text),
        Err(NotAsked::Unsaved(e)) => return req.save_failed(e, Text::new("save.conversation")),
    };
    log::info!("Chat {id}: answering {question} with {}", resolved.model);
    let prepared = prepare_reply(app, id, question, resolved);
    match view(app, id) {
        Ok(conversation) => req.ok(Sent { id, conversation }),
        Err(e) => req.err(e),
    }
    if let Some(reply) = prepared {
        start_reply(app, id, reply);
    }
}

// ----------------------------------------------------------------------------
/// Why there is no question to answer (`write_question`,
/// `reopen_question`).
enum NotAsked {
    Refused(Error, Text),
    Unsaved(Error),
}

// ----------------------------------------------------------------------------
/// The question `retry` of the conversation `id` is to be answered again: it
/// becomes the shown path's end. The conversation and the question.
fn reopen_question(
    app: &mut App,
    id: Option<Id>,
    retry: Id,
) -> std::result::Result<(Id, Id), NotAsked> {
    let Some(id) = id else {
        let arg = "conversation".to_string();
        let text = Text::new("chat.no_conversation");
        return Err(NotAsked::Refused(Error::InvalidArgument { arg }, text));
    };
    match set_active(app, id, retry, Whose::Person) {
        Ok(()) => Ok((id, retry)),
        // Gone, or a reply rather than the user's own message.
        Err(e @ (Error::NotFound | Error::WrongKind)) => {
            Err(NotAsked::Refused(e, Text::new("chat.message_gone")))
        }
        Err(e) => Err(NotAsked::Unsaved(e)),
    }
}

// ----------------------------------------------------------------------------
/// Write the user's message of `request` into the conversation `existing`, or
/// into a new one. The conversation and the message.
fn write_question(
    app: &mut App,
    existing: Option<Id>,
    request: SendRequest,
) -> std::result::Result<(Id, Id), NotAsked> {
    let text = request.text.as_deref().unwrap_or_default().trim();
    if text.is_empty() {
        let arg = "text".to_string();
        let empty = Text::new("chat.empty");
        return Err(NotAsked::Refused(Error::InvalidArgument { arg }, empty));
    }
    let index = app.vault.index();
    let linked_to = request.linked_to.filter(|id| index.entry(id).is_some());
    if let Some(to) = &linked_to {
        let refused = |e| NotAsked::Refused(e, Text::new("chat.not_imported"));
        index.check_named(to, "linked_to").map_err(refused)?;
    }
    let question = Id::generate();
    let message = ConversationMessage {
        id: Some(question),
        parent: request.parent,
        sender: me::by(app),
        date: Some(app.now()),
        content: Some(text.to_string()),
        ..Default::default()
    };
    let written = match existing {
        Some(id) => add_message(app, id, message, Show::Always).map(|()| id),
        None => create(app, title_for(text), vec![message], linked_to, None),
    };
    match written {
        Ok(id) => Ok((id, question)),
        Err(e @ (Error::NotFound | Error::InvalidArgument { .. })) => {
            Err(NotAsked::Refused(e, Text::new("chat.parent_gone")))
        }
        Err(e) => Err(NotAsked::Unsaved(e)),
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
        if let Err(e) = add_message(app, id, message, Show::IfFollowed) {
            let error = Text::new("chat.reply_save_failed").arg("error", e.to_string());
            record_failed(app, id, &writing, error);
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
    if let Err(e) = set_active(app, id, leaf, Whose::Anyone) {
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
    let doc = app.vault.index().entry(id).ok_or(Error::NotFound)?.doc();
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
/// `linked_to`, and in it if that is a topic: the first starts it (no
/// parent), each later one follows a message before it (`Conversation::add`),
/// and the last is `active`. `Error::InvalidArgument` if there is none or the
/// first has a parent, `Error::NotFound` if a later one's parent is missing.
/// A chat's first message, and the email analysis's chat (`analysis`), which
/// comes with its `id`.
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
        conversation.add(message, Show::Always)?;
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
        app.now(),
    );
    if let Some(to) = linked_to {
        doc.add_link(to);
        let entry = app.vault.index().entry(&to);
        if entry.is_some_and(|entry| entry.doc().roles().topic.is_some()) {
            doc.join_topic(to);
        }
    }
    if let Some(id) = id {
        doc.set_id(id);
    }
    app.edit(|index, changes| index.create(doc, Path::new(layout::CONVERSATIONS), changes))
}

// ----------------------------------------------------------------------------
/// Add `message` to the conversation `id` and write it
/// (`Conversation::add`). `Error::NotFound` if the conversation or the
/// message's parent is gone.
fn add_message(app: &mut App, id: Id, message: ConversationMessage, show: Show) -> Result<()> {
    let mut conversation = conversation_of(app, &id)?.1.clone();
    conversation.add(message, show)?;
    save(app, id, conversation)
}

// ----------------------------------------------------------------------------
/// Make `message` the conversation's `active` and write it, unless it
/// already is (`Conversation::activate`).
fn set_active(app: &mut App, id: Id, message: Id, whose: Whose) -> Result<()> {
    let mut conversation = conversation_of(app, &id)?.1.clone();
    if conversation.activate(message, whose)? {
        save(app, id, conversation)?;
    }
    Ok(())
}

// ----------------------------------------------------------------------------
/// What the conversation `doc` is about: the items it is linked to that the
/// vault has.
fn items_of(index: &Index, doc: &Document) -> Vec<Id> {
    let linked = doc.linked_to().iter().copied();
    linked.filter(|id| index.entry(id).is_some()).collect()
}

// ----------------------------------------------------------------------------
/// Add `part` to `text` as a paragraph of its own.
fn add_part(text: &mut String, part: &str) {
    if !text.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(part);
}

// ----------------------------------------------------------------------------
/// Get the reply to `question` ready, with the account and model `resolved`:
/// shown as being written from now on. Its model is told about each item the
/// conversation is linked to, as it is now and as much of it as its
/// classification lets the model read (`ai::context`), a topic's items, and
/// the items related to them (`ai::related`); the placeholders it gave are kept
/// with the conversation. The reply's id; `None` if the conversation is gone.
fn prepare_reply(app: &mut App, id: Id, question: Id, resolved: Resolved) -> Option<Id> {
    let index = app.vault.index();
    let entry = index.entry(&id)?;
    let conversation = entry.doc().roles().conversation.as_ref()?;
    let items = items_of(index, entry.doc());
    let default = app.settings.classification();
    let gate = Gate {
        local: ai::policy::is_local(resolved.provider, &resolved.address, &resolved.model),
        default: &default,
    };
    let mut handles = Handles::default();
    for item in &items {
        handles.of(*item);
    }
    let own = Own::of(app);
    let mut placeholders = conversation.placeholders.clone();
    let (mut text, mut left_out, mut related) = (String::new(), Vec::new(), Vec::new());
    let (mut left, mut told) = (ai::context::BUDGET, false);
    if items.len() > 1 {
        text.push_str(SEVERAL);
    }
    for item in &items {
        let described = ai::context::describe(index, *item, &gate, &placeholders, &mut left)?;
        placeholders = described.placeholders;
        left_out.extend(described.left_out);
        add_part(&mut text, &described.text);
        if !told && !placeholders.is_empty() {
            add_part(&mut text, ai::context::PLACEHOLDERS);
            told = true;
        }
        let mut ctx = Ctx {
            index,
            gate: &gate,
            handles: &mut handles,
            given: &mut placeholders,
            own: &own,
        };
        let mut kept = run::Outcome::default();
        let members = agent::vault::member_rows(&mut ctx, *item, &mut kept);
        if !members.is_empty() {
            add_part(&mut text, &format!("{MEMBERS}\n{members}"));
        }
        left_out.extend(kept.left_out);
    }
    let mut ctx = Ctx {
        index,
        gate: &gate,
        handles: &mut handles,
        given: &mut placeholders,
        own: &own,
    };
    let mut kept = run::Outcome::default();
    if let Some(rows) = agent::vault::related_rows(&mut ctx, &items, &mut kept)
        && !rows.text.is_empty()
    {
        let head = if items.len() > 1 {
            RELATED_TO_THEM
        } else {
            RELATED
        };
        add_part(&mut text, &format!("{head}\n{}", rows.text));
        related = rows.ids;
    }
    left_out.extend(kept.left_out);
    let mut seen = HashSet::new();
    left_out.retain(|left: &String| seen.insert(left.clone()));
    let context = (!items.is_empty()).then_some(text);
    keep_placeholders(app, id, placeholders);
    let reply = Id::generate();
    let writing = Writing {
        id: reply,
        parent: question,
        ai: resolved,
        date: app.now(),
        text: String::new(),
        left_out,
        related,
        cancel: Cancel::new(),
        waiting: None,
        context,
        handles,
        tools: None,
        run: None,
        calls: 0,
        doing: None,
    };
    app.chat.writing.insert(id, writing);
    Some(reply)
}

// ----------------------------------------------------------------------------
/// Keep the `placeholders` a model was given with the conversation `id`,
/// those it doesn't have yet. One kept already stays as it is, with the
/// keys the app doesn't know.
fn keep_placeholders(app: &mut App, id: Id, placeholders: Placeholders) {
    let Ok((_, conversation)) = conversation_of(app, &id) else {
        return;
    };
    let fresh: Placeholders = placeholders
        .into_iter()
        .filter(|(name, p)| {
            let kept = conversation.placeholders.get(name);
            kept.is_none_or(|kept| (kept.entity, &kept.path) != (p.entity, &p.path))
        })
        .collect();
    if fresh.is_empty() {
        return;
    }
    let mut conversation = conversation.clone();
    conversation.placeholders.extend(fresh);
    if let Err(e) = save(app, id, conversation) {
        log::warn!("Chat {id}: its placeholders not kept: {e}");
    }
}

// ----------------------------------------------------------------------------
/// What a call to the model does with the reply it is for.
static REPLY: ReplyCalls = ReplyCalls {
    cancel: cancel_of,
    set_waiting,
    failed: call_failed,
};

// ----------------------------------------------------------------------------
/// The `Cancel` of the reply being written in the conversation `id`; a
/// cancelled one if there is none.
fn cancel_of(app: &App, id: Id) -> Cancel {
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
fn set_waiting(app: &mut App, id: Id, waiting: Option<Text>) {
    let Some(writing) = app.chat.writing.get_mut(&id) else {
        return;
    };
    if writing.waiting != waiting {
        writing.waiting = waiting;
        post_conversation(app, id);
    }
}

// ----------------------------------------------------------------------------
/// The reply `reply` being written in the conversation `id`, if it still is.
fn writing_mut(app: &mut App, id: Id, reply: Id) -> Option<&mut Writing> {
    app.chat.writing.get_mut(&id).filter(|w| w.id == reply)
}

// ----------------------------------------------------------------------------
/// Have the model write the reply `reply` in the conversation `id`: with
/// the chat's tools if it takes them, which a model on Ollama is asked
/// once a session.
fn start_reply(app: &mut App, id: Id, reply: Id) {
    let Some(writing) = writing_mut(app, id, reply) else {
        return;
    };
    let ai = writing.ai.clone();
    let cancel = writing.cancel.clone();
    let key = (ai.address.clone(), ai.model.clone());
    if let Some(&takes) = app.chat.takes_tools.get(&key) {
        return begin_run(app, id, reply, takes);
    }
    let client = ai.client.clone();
    let started = app.spawn(
        cancel,
        false,
        move |cancel| client.takes_tools(cancel, &key.1).map(|takes| (key, takes)),
        move |app, asked| match asked {
            Ok((key, takes)) => {
                app.chat.takes_tools.insert(key, takes);
                begin_run(app, id, reply, takes);
            }
            Err(e) => {
                let error = ai::chat_error(ai.provider, &ai.address, &e);
                finish(app, id, reply, Err(error));
            }
        },
    );
    if let Err(e) = started {
        call_failed(app, id, &e.into());
    }
}

// ----------------------------------------------------------------------------
/// The model of the reply being written in the conversation `id` couldn't be
/// asked, for `error`: the reply failed.
fn call_failed(app: &mut App, id: Id, error: &Error) {
    let Some(writing) = app.chat.writing.get(&id) else {
        return;
    };
    let why = ai::chat_error(writing.ai.provider, &writing.ai.address, error);
    finish(app, id, writing.id, Err(why));
}

// ----------------------------------------------------------------------------
/// Begin the run of the reply `reply`, with the chat's tools if its model
/// `takes` them.
fn begin_run(app: &mut App, id: Id, reply: Id, takes: bool) {
    let Some(writing) = writing_mut(app, id, reply) else {
        return;
    };
    let context = writing.context.take();
    let mut handles = std::mem::take(&mut writing.handles);
    let (question, model) = (writing.parent, writing.ai.model.clone());
    let skill = takes.then_some(&agent::CHAT);
    let request = match conversation_of(app, &id) {
        Ok((doc, conversation)) => {
            let items = items_of(app.vault.index(), doc);
            let today = app.today();
            let about = context.as_deref().map(|context| (context, &items[..]));
            request_for(
                conversation,
                question,
                &model,
                today,
                about,
                skill,
                &mut handles,
            )
        }
        Err(_) => return finish(app, id, reply, Err(Text::new("chat.gone"))),
    };
    match skill {
        Some(skill) => log::info!("Chat {id}: {} skill {}", skill.name, skill.version()),
        None => log::info!("Chat {id}: {model} takes no tools"),
    }
    let run = Run::new(request, agent::CHAT.steps, handles);
    let first = run.start();
    let Some(writing) = writing_mut(app, id, reply) else {
        return;
    };
    writing.tools = Some(takes);
    writing.run = Some(run);
    carry_out(app, id, reply, vec![first]);
}

// ----------------------------------------------------------------------------
/// Carry out the run's `actions`, and those they lead to, while the reply
/// `reply` is being written.
fn carry_out(app: &mut App, id: Id, reply: Id, actions: Vec<Action>) {
    let mut actions = VecDeque::from(actions);
    while let Some(action) = actions.pop_front() {
        if writing_mut(app, id, reply).is_none() {
            return;
        }
        match action {
            Action::Call(request) => ask(app, id, reply, request),
            Action::Tool(call) => actions.extend(run_tool(app, id, reply, call)),
            Action::Write(text) => {
                let text = for_vault(app, id, reply, &text);
                finish(app, id, reply, text.ok_or_else(|| Text::new("chat.gone")));
            }
            Action::Fail(error) => finish(app, id, reply, Err(error)),
        }
    }
}

// ----------------------------------------------------------------------------
/// The model's `text` for the reply `reply` as the vault keeps it: its
/// links with the ids, and a name where a label is only a handle. `None` if
/// the reply or the conversation is gone.
fn for_vault(app: &mut App, id: Id, reply: Id, text: &str) -> Option<String> {
    with_ctx(app, id, reply, |ctx| {
        let ctx = &*ctx;
        ctx.handles
            .for_vault(text, |item| tools::name_of(ctx, item))
    })
}

// ----------------------------------------------------------------------------
/// Ask the reply's model `request`. It sends the text so far as it streams
/// in, coalesced (`Progress::send_latest`): at most one `ai_delta` per run
/// of the UI queue. A call after the first counts what the ones before
/// spent, and the spend limit stops the run.
fn ask(app: &mut App, id: Id, reply: Id, request: ChatRequest) {
    let Some(writing) = writing_mut(app, id, reply) else {
        return;
    };
    writing.calls += 1;
    writing.text.clear();
    let (call, ai) = (writing.calls, writing.ai.clone());
    if call > 1 {
        ai::account_used(app, ai.account);
        if let Err(refusal) = app.ai.check_limit(&ai.choice(), DateTime::now()) {
            return finish(app, id, reply, Err(refusal.text));
        }
    }
    let client = ai.client.clone();
    let progress = app.progress(move |app, text: String| on_delta(app, id, reply, call, text));
    app.call_model(
        Caller::Reply(id, &REPLY),
        &ai,
        move |cancel| {
            let mut text = String::new();
            client.chat_stream(cancel, &request, |delta| {
                text.push_str(delta);
                progress.send_latest(text.clone());
            })
        },
        move |app, result| on_answer(app, id, reply, call, result),
    );
}

// ----------------------------------------------------------------------------
/// The text of the reply's call `call` so far: send it, rendered.
fn on_delta(app: &mut App, id: Id, reply: Id, call: usize, text: String) {
    if writing_mut(app, id, reply).is_none_or(|w| w.calls != call) {
        return; // stopped meanwhile, or an earlier call's
    }
    let Some(text) = for_vault(app, id, reply, &text) else {
        return;
    };
    if let Some(writing) = writing_mut(app, id, reply) {
        writing.text.clone_from(&text);
    }
    let html = match conversation_of(app, &id) {
        Ok((_, conversation)) => {
            let shown = ai::policy::fill(&text, &conversation.placeholders, app.vault.index());
            markdown::to_html(&shown)
        }
        Err(_) => markdown::to_html(&text),
    };
    let delta = Delta {
        conversation: id,
        message: reply,
        html,
    };
    app.post_event("ai_delta", delta);
}

// ----------------------------------------------------------------------------
/// The model answered the reply's call `call`, or failed: on with the run.
fn on_answer(app: &mut App, id: Id, reply: Id, call: usize, result: Result<ChatResponse>) {
    let Some(writing) = writing_mut(app, id, reply).filter(|w| w.calls == call) else {
        return;
    };
    let resp = match result {
        Ok(resp) => resp,
        Err(e) => {
            let error = ai::chat_error(writing.ai.provider, &writing.ai.address, &e);
            return finish(app, id, reply, Err(error));
        }
    };
    // What it wrote before calling tools isn't shown (assistant.md#tools).
    writing.text.clear();
    let Some(run) = writing.run.as_mut() else {
        return;
    };
    let actions = run::advance(run, Event::Answered(resp));
    carry_out(app, id, reply, actions);
}

// ----------------------------------------------------------------------------
/// Run the tool `call` for the reply `reply`: the actions its result leads
/// to, none yet while a search reads the catalog on its thread.
fn run_tool(app: &mut App, id: Id, reply: Id, call: ToolCall) -> Vec<Action> {
    if let Some(writing) = writing_mut(app, id, reply)
        && let Some(run) = &writing.run
    {
        let step = run.step;
        writing.doing = tools::spec(&call.name).map(|spec| {
            let doing = (spec.doing)();
            Text::new("chat.step").arg("doing", doing).arg("step", step)
        });
        post_conversation(app, id);
    }
    let Some(work) = with_ctx(app, id, reply, |ctx| tools::start(ctx, &call)) else {
        finish(app, id, reply, Err(Text::new("chat.gone")));
        return Vec::new();
    };
    let search = match work {
        Work::Now(outcome) => return tool_done(app, id, reply, call, outcome),
        Work::Search(search) => search,
    };
    let terms = search.terms.clone();
    app.run_on_catalog(
        move |state, cancel| search::rows_holding(state, &terms, search::By::Filter, cancel),
        move |app, rows| {
            let found = |ctx: &mut Ctx| agent::vault::found(ctx, search, rows);
            let actions = match with_ctx(app, id, reply, found) {
                Some(outcome) => tool_done(app, id, reply, call, outcome),
                None => vec![Action::Fail(Text::new("chat.gone"))],
            };
            carry_out(app, id, reply, actions);
        },
    );
    Vec::new()
}

// ----------------------------------------------------------------------------
/// `f` with a `Ctx` on the vault as it is now, through the gate of the
/// reply's model, with its run's handles; the placeholders it gives are
/// kept with the conversation. `None` if the reply or the conversation is
/// gone.
fn with_ctx<T>(app: &mut App, id: Id, reply: Id, f: impl FnOnce(&mut Ctx) -> T) -> Option<T> {
    let writing = writing_mut(app, id, reply)?;
    let mut run = writing.run.take()?;
    let ai = &writing.ai;
    let local = ai::policy::is_local(ai.provider, &ai.address, &ai.model);
    let own = Own::of(app);
    let out = conversation_of(app, &id).ok().map(|(_, conversation)| {
        let mut given = conversation.placeholders.clone();
        let default = app.settings.classification();
        let gate = Gate {
            local,
            default: &default,
        };
        let mut ctx = Ctx {
            index: app.vault.index(),
            gate: &gate,
            handles: &mut run.handles,
            given: &mut given,
            own: &own,
        };
        (f(&mut ctx), given)
    });
    if let Some(writing) = writing_mut(app, id, reply) {
        writing.run = Some(run);
    }
    let (out, given) = out?;
    keep_placeholders(app, id, given);
    Some(out)
}

// ----------------------------------------------------------------------------
/// The tool call `call` gave `outcome`: the actions that follow.
fn tool_done(
    app: &mut App,
    id: Id,
    reply: Id,
    call: ToolCall,
    mut outcome: run::Outcome,
) -> Vec<Action> {
    if let Ok((_, conversation)) = conversation_of(app, &id) {
        let named = |name: &String| outcome.text.contains(&format!("{{{name}}}"));
        outcome.placeholders = conversation.placeholders.keys().any(named);
    }
    let Some(run) = writing_mut(app, id, reply).and_then(|w| w.run.as_mut()) else {
        return Vec::new();
    };
    let call = call.id;
    run::advance(run, Event::Done { call, outcome })
}

// ----------------------------------------------------------------------------
/// The reply `reply` is complete with `text`, or failed: write it, or
/// record the failure; then send the conversation and the account's
/// spending.
fn finish(app: &mut App, id: Id, reply: Id, text: std::result::Result<String, Text>) {
    if writing_mut(app, id, reply).is_none() {
        return;
    }
    let Some(writing) = app.chat.writing.remove(&id) else {
        return;
    };
    let written = text.and_then(|text| {
        add_message(app, id, reply_message(&writing, text), Show::IfFollowed)
            .map_err(|e| Text::new("chat.reply_save_failed").arg("error", e.to_string()))
    });
    match written {
        Ok(()) => {
            log::info!("Chat {id}: reply {reply} written");
            if writing.run.as_ref().is_some_and(|run| run.limited) {
                app.chat.limited.insert(reply);
            }
        }
        Err(error) => {
            log::info!("Chat {id}: reply {reply} failed: {error}");
            record_failed(app, id, &writing, error);
        }
    }
    post_conversation(app, id);
    ai::account_used(app, writing.ai.account);
}

// ----------------------------------------------------------------------------
/// The reply of `writing`, with `text`, as it is written to the file: the
/// items related to its item, what its run read and searched, what its
/// model wasn't given.
fn reply_message(writing: &Writing, text: String) -> ConversationMessage {
    let mut left_out = writing.left_out.clone();
    let (mut read, mut searched) = (Vec::new(), Vec::new());
    if let Some(run) = &writing.run {
        read.clone_from(&run.read);
        searched.clone_from(&run.searched);
        for kept in &run.left_out {
            if !left_out.contains(kept) {
                left_out.push(kept.clone());
            }
        }
    }
    ConversationMessage {
        id: Some(writing.id),
        parent: Some(writing.parent),
        model: Some(writing.ai.model.clone()),
        account: Some(writing.ai.account),
        date: Some(writing.date),
        content: Some(text),
        left_out,
        related: writing.related.clone(),
        read,
        searched,
        skill: Some(agent::CHAT.name.to_string()),
        without_tools: writing.tools == Some(false),
        ..Default::default()
    }
}

// ----------------------------------------------------------------------------
/// Keep the failed reply of `writing` with the conversation `id`, to be
/// shown.
fn record_failed(app: &mut App, id: Id, writing: &Writing, error: Text) {
    let failed = Failed {
        id: writing.id,
        parent: writing.parent,
        model: writing.ai.model.clone(),
        date: writing.date,
        error,
    };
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
    let written = conversation.messages.iter();
    let mut messages: Vec<MessageView> = written
        .filter_map(|m| MessageView::written(chat, m, shown))
        .collect();
    let failed = chat.failed.get(&id).into_iter().flatten();
    messages.extend(failed.map(MessageView::failed));
    let writing = chat.writing.get(&id);
    messages.extend(writing.map(|writing| MessageView::writing(writing, shown)));
    ConversationView {
        id,
        title: doc.shown_title(),
        linked_to: doc.linked_to().to_vec(),
        active: conversation.active,
        messages,
    }
}

// ----------------------------------------------------------------------------
/// What a reply whose run reached its steps says of it.
fn limit_note() -> Text {
    Text::new("chat.limited").arg("steps", agent::CHAT.steps)
}

// ----------------------------------------------------------------------------
/// The request answering `question`: the path down to it, as alternating
/// turns (consecutive turns of one side merged, empty ones left out; a
/// leading reply follows `OPENING`); `about`, what the conversation is
/// about and those items' ids, follows the system text. With `skill`, its
/// instructions and tools. The ids in the turns go as `handles`: the items
/// first, then those each reply on the path read.
fn request_for(
    conversation: &Conversation,
    question: Id,
    model: &str,
    today: DateTime,
    about: Option<(&str, &[Id])>,
    skill: Option<&Skill>,
    handles: &mut Handles,
) -> ChatRequest {
    let path = conversation.path_to(question);
    let items = about.map_or(&[][..], |(_, items)| items);
    let items: Vec<String> = items.iter().map(|id| handles.of(*id)).collect();
    for message in &path {
        for id in &message.read {
            handles.of(*id);
        }
    }
    let mut turns: Vec<(Role, String)> = Vec::new();
    for message in path {
        let text = handles.for_model(message.content.as_deref().unwrap_or_default());
        let text = text.trim();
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
    if let Some(skill) = skill {
        system.push_str("\n\n");
        system.push_str(skill.instructions);
    }
    if let Some((context, _)) = about {
        system.push_str("\n\n");
        system.push_str(&handles.for_model(context));
    }
    if skill.is_some() && !items.is_empty() {
        let are = match &items[..] {
            [item] => format!("item the user is asking about is {item}"),
            items => format!("items the user is asking about are {}", items.join(", ")),
        };
        system.push_str(&format!("\n\nIn your tools, the {are}."));
    }
    let mut request = ChatRequest::new(model).system(system);
    for (role, text) in turns {
        request = request.message(match role {
            Role::User => Message::user(text),
            Role::Assistant => Message::assistant(text),
        });
    }
    if let Some(skill) = skill {
        request = request.tools(tools::offered(skill.tools), ToolChoice::Auto);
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
    use std::sync::{Arc, Mutex};

    use av_utils::datetime::Date;
    use serde_json::{Value, json};

    use super::*;
    use crate::testing::{self, FakeOllama, Harness, parse, shape};

    // ------------------------------------------------------------------------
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

    // ------------------------------------------------------------------------
    /// Ids in creation order.
    fn ids<const N: usize>() -> [Id; N] {
        let mut ids = [(); N].map(|()| Id::generate());
        ids.sort();
        ids
    }

    // ------------------------------------------------------------------------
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
        let mut handles = Handles::default();
        let today = DateTime::today();
        let request = request_for(
            &conversation,
            q3,
            "gpt-5-mini",
            today,
            None,
            None,
            &mut handles,
        );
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
        let item = [Id::generate()];
        let about = Some(("About X.", &item[..]));
        let mut handles = Handles::default();
        let today = DateTime::today();
        let request = request_for(&conversation, q2, "m", today, about, None, &mut handles);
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
            "---\ntitle: Telekom invoice\ndocument: {{}}\navelor:\n  id: {NOTE_ID}\n---\nPay 40 EUR.\n"
        );
        let chat = format!(
            "title: What is due?\nlinked-to: {NOTE_ID}\nconversation:\n  messages:\n  - id: {Q1}\n    content: What is due?\n  - id: {A1}\n    parent: {Q1}\n    model: m\n    content: 40 EUR.\n  - id: {A1B}\n    parent: {Q1}\n    model: m\n    content: Forty euros.\n  active: {A1B}\nvia: ai\navelor:\n  id: {CHAT_ID}\n"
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
        entry.doc().roles().conversation.clone().unwrap()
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
        assert_eq!(sent[0]["data"]["linked_to"], json!([NOTE_ID]));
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
        assert!(
            written.messages[1].without_tools,
            "the fake's model takes none"
        );
        assert_eq!(messages[1]["without_tools"], true);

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
        assert!(requests[0].get("tools").is_none(), "{}", requests[0]);
        // As the analysis and the reading of scans run it, so Ollama keeps
        // the model loaded between them.
        assert_eq!(requests[0]["options"]["num_ctx"], ai::CONTEXT_TOKENS);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_question_names_who_asked_and_no_model_is_told() {
        const MAYA: &str = "01a0e1cc-a24c-7490-82fe-e75669985b49";
        let maya = format!("---\ntitle: Maya Yahnek\ncontact: {{}}\navelor:\n  id: {MAYA}\n---\n");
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
    #[test]
    fn a_reply_whose_model_can_t_be_asked_fails() {
        let address = FakeOllama::new(&["m"]).start();
        let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
        let files = [(".avelor/accounts/ollama.yaml", account), picked()];
        let mut h = with_accounts("chat-not-asked", &files);
        let args = json!({ "conversation": CHAT_ID, "text": "And then?", "parent": A1B });
        let request = json!({ "id": 1, "cmd": "chat_send", "args": args });
        h.app.on_web_message(request.to_string());
        let id = Id::parse(CHAT_ID).unwrap();
        assert!(h.app.chat.writing.contains_key(&id));

        let error = std::io::Error::other("no more threads");
        call_failed(&mut h.app, id, &error.into());
        assert!(h.app.chat.writing.is_empty());
        let why = h.app.chat.failed[&id][0].error.to_string();
        assert!(why.contains("no more threads"), "{why}");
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
        let args = json!({ "text": "What is it?", "linked_to": linked });
        chat_sent(name, model, reply, args, files)
    }

    // ------------------------------------------------------------------------
    /// As [`chat_about`], with the `args` of its `chat_send`.
    fn chat_sent(
        name: &str,
        model: &str,
        reply: &str,
        args: Value,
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
            "title: Checking\nrecord: {{}}\niban: DE89 3704 0044\navelor:\n  id: {RECORD}\n  classification: masked\n"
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
    fn a_model_is_told_the_related_items_and_the_reply_keeps_them() {
        const MAIL: &str = "01a0e1cc-a24c-7490-82fe-e75669985b49";
        let mail = |id: &str, title: &str, day: &str, extra: &str| {
            format!(
                "---\ntitle: {title}\ndate: {day}T09:00:00Z\nemail:\n  from: Notices <notices@example.com>\navelor:\n  id: {id}\n{extra}---\nYour warranty   ends.\n"
            )
        };
        let (first, second, sealed) = (Id::generate(), Id::generate(), Id::generate());
        let files = [
            (
                "Mail/third.md",
                mail(MAIL, "Third notice", "2026-11-11", ""),
            ),
            (
                "Mail/first.md",
                mail(&first.to_string(), "First notice", "2026-09-18", ""),
            ),
            (
                "Mail/second.md",
                mail(
                    &second.to_string(),
                    "Second notice",
                    "2026-10-09",
                    "  classification: masked\n",
                ),
            ),
            (
                "Mail/sealed.md",
                mail(
                    &sealed.to_string(),
                    "Sealed notice",
                    "2026-08-01",
                    "  classification: sealed\n",
                ),
            ),
        ];
        let (h, id, sent, requests) = chat_about("chat-related", "m:cloud", "Twice.", MAIL, &files);
        let system = requests[0]["messages"][0]["content"].as_str().unwrap();
        let rows = format!(
            "{RELATED}\n\
             e2 · email · 2026-10-09 · Second notice (same sender) (personal: its values stay on the user's PC)\n\
             e3 · email · 2026-09-18 · First notice (same sender)\n  \u{201C}Your warranty ends.\u{201D}\n\
             1 item left out: its classification keeps it from you."
        );
        assert!(system.contains(&rows), "{system}");
        assert!(!system.contains("Sealed notice"), "{system}");

        let written = conversation(&h, id);
        let reply = &written.messages[1];
        assert_eq!(reply.related, [second, first]);
        assert_eq!(reply.left_out, ["\u{201C}Sealed notice\u{201D} (sealed)"]);
        assert!(reply.without_tools);
        let done = events(&sent, "conversation");
        let shown = &done.last().unwrap()["messages"][1];
        assert_eq!(shown["related"], json!([second, first]));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_model_is_told_all_a_conversation_is_about_and_what_relates_to_any_once() {
        let ids: Vec<String> = (0..5).map(|_| Id::generate().to_string()).collect();
        let [bill, lease, old, topic, chat] = &ids[..] else {
            unreachable!()
        };
        let note = |id: &str, title: &str, more: &str, body: &str| {
            format!(
                "---\ntitle: {title}\ntopics: {topic}\n{more}document: {{}}\navelor:\n  id: {id}\n---\n{body}\n"
            )
        };
        let long = "x".repeat(ai::context::BUDGET - 5);
        let files = [
            ("Notes/bill.md", note(bill, "Bill", "", &long)),
            ("Notes/lease.md", note(lease, "Lease", "", "Twelve months.")),
            (
                "Notes/old.md",
                note(old, "Old lease", &format!("linked-to: {lease}\n"), "Ten."),
            ),
            (
                "Topics/flat.md",
                format!("---\ntitle: Flat\ntopic: {{}}\navelor:\n  id: {topic}\n---\n"),
            ),
            (
                "Conversations/chat.cvn.yaml",
                format!(
                    "title: Both\nlinked-to:\n- {bill}\n- {lease}\nconversation: {{}}\nvia: ai\navelor:\n  id: {chat}\n"
                ),
            ),
        ];
        let args = json!({ "conversation": chat, "text": "Which is due?" });
        let (h, id, _, requests) = chat_sent("chat-several", "m:cloud", "Both.", args, &files);
        let system = requests[0]["messages"][0]["content"].as_str().unwrap();
        assert!(system.contains(SEVERAL), "several");
        let at = |text: &str| system.find(text).unwrap_or_else(|| panic!("no {text}"));
        assert!(at("title: Bill") < at("title: Lease"));
        assert!(
            system.contains("\n\nTwelv\n\n[\u{2026} the rest is left out]"),
            "the second has what the first leaves"
        );
        let rows = system.split(RELATED_TO_THEM).nth(1).unwrap();
        assert_eq!(rows.matches("Old lease").count(), 1, "{rows}");
        assert_eq!(rows.matches("Flat").count(), 1, "{rows}");
        assert!(!rows.contains(" \u{b7} Bill") && !rows.contains(" \u{b7} Lease"));
        let related = &conversation(&h, id).messages[1].related;
        assert_eq!(related.len(), 2, "each once, none it is about");
    }

    // ------------------------------------------------------------------------
    /// The day of `a_topic`'s note `n`.
    fn day_of(n: usize) -> String {
        let date = Date::new(20_000 + n as i32);
        DateTime { date, time: None }.as_iso8601()
    }

    // ------------------------------------------------------------------------
    /// The topic `TOPIC` of `count` notes, "Note 1" the oldest, one of
    /// them sealed and one without a date; `extra` in the topic's
    /// frontmatter.
    fn a_topic(count: usize, extra: &str) -> Vec<(String, String)> {
        let note = |n: usize, date: &str, extra: &str| {
            let id = Id::generate();
            (
                format!("Notes/{n}.md"),
                format!(
                    "---\ntitle: Note {n}\n{date}topics: [{TOPIC}]\ndocument: {{}}\navelor:\n  id: {id}\n{extra}---\nText {n}.\n"
                ),
            )
        };
        let mut files: Vec<(String, String)> = (1..=count)
            .map(|n| {
                let date = day_of(n);
                note(n, &format!("date: {date}\n"), "")
            })
            .collect();
        files.push(note(count + 1, "", ""));
        files.push(note(
            count + 2,
            "date: 2026-12-01\n",
            "  classification: sealed\n",
        ));
        files.push((
            "Topics/house.tpc.md".to_string(),
            format!("---\ntitle: House\ntopic: {{}}\navelor:\n  id: {TOPIC}\n{extra}---\nThe roof first.\n"),
        ));
        files
    }

    const TOPIC: &str = "01a0e1cc-a24c-7490-82fe-e75669985b50";

    // ------------------------------------------------------------------------
    /// The system text of a first question about `TOPIC` in a vault of
    /// `files`, the vault then, and the conversation's id.
    fn asked_about_topic(name: &str, files: &[(String, String)]) -> (String, Harness, Id) {
        let files: Vec<(&str, String)> = files
            .iter()
            .map(|(path, text)| (path.as_str(), text.clone()))
            .collect();
        let (h, id, _, requests) = chat_about(name, "m:cloud", "Two.", TOPIC, &files);
        let system = requests[0]["messages"][0]["content"].as_str().unwrap();
        (system.to_string(), h, id)
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_topics_model_is_told_its_items_and_the_conversation_is_in_it() {
        let (system, h, id) = asked_about_topic("chat-topic", &a_topic(2, ""));
        let rows = format!(
            "{MEMBERS}\n\
             e2 · document · {} · Note 2\n\
             e3 · document · {} · Note 1\n\
             e4 · document · Note 3\n\
             1 item left out: its classification keeps it from you.",
            day_of(2),
            day_of(1)
        );
        assert!(system.contains("about this project"), "{system}");
        assert!(system.contains("The roof first."), "{system}");
        assert!(system.contains(&rows), "{system}");
        assert!(
            !system.contains("Note 4") && !system.contains("Text 1"),
            "{system}"
        );

        let topic = Id::parse(TOPIC).unwrap();
        let doc = h.app.vault.index().get(&id).unwrap();
        assert_eq!(doc.linked_to(), [topic]);
        assert_eq!(doc.topics(), [topic]);
        let reply = &doc.roles().conversation.as_ref().unwrap().messages[1];
        assert_eq!(reply.left_out, ["\u{201C}Note 4\u{201D} (sealed)"]);
        assert!(reply.related.is_empty());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_large_topics_oldest_items_are_counted_and_a_sealed_ones_not_told() {
        let (system, ..) = asked_about_topic("chat-topic-large", &a_topic(500, ""));
        let rows = system.split(MEMBERS).nth(1).unwrap();
        assert!(rows.contains(" · Note 500\n") && !rows.contains(" · Note 1\n"));
        let shown = rows.matches(" · Note ").count();
        assert!(
            rows.contains(&format!("\n{} more, cut to fit\n", 501 - shown)),
            "{rows}"
        );
        assert!(rows.len() < 12_200, "{}", rows.len());

        let sealed = a_topic(2, "  classification: sealed\n");
        let (system, ..) = asked_about_topic("chat-topic-sealed", &sealed);
        assert!(system.contains("its classification keeps"), "{system}");
        assert!(
            !system.contains("Note ") && !system.contains(MEMBERS),
            "{system}"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_placeholders_own_keys_stay_with_the_next_message() {
        const RECORD: &str = "01a0e1cc-a24c-7490-82fe-e75669985b46";
        let record = format!(
            "title: Checking\nrecord: {{}}\niban: DE89 3704 0044\navelor:\n  id: {RECORD}\n  classification: masked\n"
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
        // the worker may have saved its reply already
        assert_eq!(written.messages[2].content.as_deref(), Some("And now?"));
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
            "---\ntitle: Diary\ndocument: {{}}\navelor:\n  id: {NOTE}\n  classification: sealed\n---\nDear diary.\n"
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
            "title: Checking\nrecord: {{}}\niban: DE89 3704 0044\navelor:\n  id: {RECORD}\n  classification: masked\n"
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
        assert_eq!(view["linked_to"], json!([NOTE_ID]));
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
        let plain = h.vault().join("Notes/plain.md");
        std::fs::create_dir_all(plain.parent().unwrap()).unwrap();
        std::fs::write(plain, "Milk\n").unwrap();
        let opened = testing::parse(&h.reopen());
        let foreign = |m: &&Value| m["ev"] == "entity" && m["data"]["imported"] == false;
        let foreign: Vec<&Value> = opened.iter().filter(foreign).collect();
        assert_eq!(foreign.len(), 1, "only the file without the block");
        assert_eq!(foreign[0]["data"]["writable"], false);
        let about = &foreign[0]["data"]["id"];
        let sent = send(&mut h, json!({ "text": "Hi", "linked_to": about }));
        assert_eq!(sent[0]["err"]["code"], "unsupported");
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
            "For conversations, add an AI provider under AI models."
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
            "Ollama has reached its spend limit of $1.00 this month; raise it under AI models."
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
        let job = h.app.start_job(&crate::analysis::ANALYSIS, label, 2);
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
        let request = json!({ "id": 1, "cmd": "chat_send", "args": args });
        h.app.on_web_message(request.to_string());
        // Once Ollama has said whether the model takes tools.
        let sent = parse(&h.wait_for(|sent| sent.iter().any(|t| t.contains(r#""waiting""#))));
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

    // ------------------------------------------------------------------------
    #[test]
    fn a_reply_begun_while_a_switch_waits_is_stopped_before_the_vault_opens() {
        let address = FakeOllama::new(&["m"])
            .replying(&["Twenty", " more"])
            .holding()
            .start();
        let mut h = with_chat("chat-switch", &address);
        let other = h.vault().parent().unwrap().join("other");
        std::fs::create_dir_all(&other).unwrap();
        let sync = h
            .app
            .start_job(&crate::calendar::SYNC, Text::new("email.fetching"), 1);
        crate::vaults::switch_to(&mut h.app, other.clone());
        h.run_queue();

        let args = json!({ "conversation": CHAT_ID, "retry": Q1 });
        let request = json!({ "id": 1, "cmd": "chat_send", "args": args });
        h.app.on_web_message(request.to_string());
        h.wait_for(|sent| sent.iter().any(|t| t.contains("ai_delta")));

        h.app.end_job(sync, vec![Text::new("job.stopped")]);
        h.wait_indexed();
        assert_eq!(h.app.vault.root(), Some(other.as_path()));
        assert!(h.app.chat.writing.is_empty());
        let file = h.vault().join("Conversations/due.cvn.yaml");
        let text = std::fs::read_to_string(file).unwrap();
        assert!(text.contains("Twenty"), "{text}");
    }

    // ------------------------------------------------------------------------
    /// A tool call of the fake model: `name` with `arguments`.
    fn calling(name: &str, arguments: Value) -> Value {
        json!({ "tool_calls": [{ "function": { "name": name, "arguments": arguments } }] })
    }

    // ------------------------------------------------------------------------
    /// `with_chat`'s vault with a model that takes tools and answers in turn
    /// with `turns`: `Q1` answered again, what was sent until the reply is
    /// written or failed, and the requests the model got.
    fn run_chat(name: &str, turns: &[Value]) -> (Harness, Vec<Value>, Vec<Value>) {
        let requests = Arc::new(Mutex::new(Vec::new()));
        let address = FakeOllama::new(&["m"])
            .with_tools(turns)
            .recording(&requests)
            .start();
        let mut h = with_chat(name, &address);
        let args = json!({ "conversation": CHAT_ID, "retry": Q1 });
        let request = json!({ "id": 1, "cmd": "chat_send", "args": args });
        h.app.on_web_message(request.to_string());
        let written = |sent: &[String]| {
            events(&parse(sent), "conversation").iter().any(|c| {
                let messages = c["messages"].as_array().unwrap();
                messages.iter().all(|m| m["status"] != "writing")
            })
        };
        let sent = parse(&h.wait_for(written));
        let requests = requests.lock().unwrap().clone();
        (h, sent, requests)
    }

    // ------------------------------------------------------------------------
    /// The text of the message of the role `role` in `request` that holds
    /// `text`.
    fn holding<'a>(request: &'a Value, role: &str, text: &str) -> Option<&'a str> {
        let messages = request["messages"].as_array().unwrap();
        messages
            .iter()
            .filter(|m| m["role"] == role)
            .filter_map(|m| m["content"].as_str())
            .find(|content| content.contains(text))
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_cloud_model_is_told_once_what_the_placeholders_in_its_results_are() {
        use crate::ai::context::PLACEHOLDERS;
        const BANK: &str = "01955b3b-ca80-7fef-afbe-46d15556d9a1";
        const RENT: &str = "01a05bdf-f8c0-72e2-9833-76b178de839f";
        let model = "m:cloud";
        let bank = format!(
            "title: Checking\nbank-account:\n  type: checking\n  currency: EUR\navelor:\n  id: {BANK}\n"
        );
        let statement = format!(
            "title: October\nstatement:\n  account: {BANK}\n  transactions:\n  - id: {RENT}\n    date: 2026-10-01\n    amount: -1150.0\n    receiver: Shady Pines\n    title: Rent October\navelor:\n  id: {}\n",
            Id::generate()
        );
        let turns = [
            calling("money_transactions", json!({ "party": "Shady Pines" })),
            calling("money_transactions", json!({ "words": "Rent" })),
            json!({ "content": "You paid {october-amount} on {october-date} ([transaction e1](id:e1))." }),
        ];
        let requests = Arc::new(Mutex::new(Vec::new()));
        let address = FakeOllama::new(&[model])
            .with_tools(&turns)
            .recording(&requests)
            .start();
        let account =
            format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: ['{model}']\n");
        let settings = format!("chat-model:\n  account: {OLLAMA_ID}\n  model: '{model}'\n");
        let files = [
            ("Accounts/checking.bnk.yaml", bank),
            ("Accounts/oct.txs.yaml", statement),
            (".avelor/accounts/ollama.yaml", account),
            (".avelor/vault.yaml", settings),
        ];
        let mut h = Harness::with_vault("chat-told", &files);
        let args = json!({ "text": "What was the rent?" });
        let request = json!({ "id": 1, "cmd": "chat_send", "args": args });
        h.app.on_web_message(request.to_string());
        let written = |sent: &[String]| {
            events(&parse(sent), "conversation").iter().any(|c| {
                let messages = c["messages"].as_array().unwrap();
                messages.len() == 2 && messages.iter().all(|m| m["status"] != "writing")
            })
        };
        let sent = parse(&h.wait_for(written));
        let requests = requests.lock().unwrap().clone();

        assert_eq!(requests.len(), 3);
        let first = holding(&requests[1], "tool", "{october-amount}").unwrap();
        assert!(first.ends_with(PLACEHOLDERS), "{first}");
        assert!(!first.contains("1150"), "{first}");
        let told = |request: &Value| {
            let messages = request["messages"].as_array().unwrap();
            let telling = |m: &&Value| {
                m["content"]
                    .as_str()
                    .is_some_and(|c| c.contains(PLACEHOLDERS))
            };
            messages.iter().filter(telling).count()
        };
        assert_eq!(told(&requests[2]), 1, "told once");
        let done = events(&sent, "conversation");
        let reply = &done.last().unwrap()["messages"][1];
        assert_eq!(
            reply["content"],
            format!("You paid -1150.00 EUR on 2026-10-01 ([Shady Pines](id:{RENT})).")
        );

        // The file, which the next question sends again, has no value.
        let id = Id::parse(done.last().unwrap()["id"].as_str().unwrap()).unwrap();
        let written = conversation(&h, id);
        assert_eq!(
            written.messages[1].content.as_deref(),
            Some(
                format!("You paid {{october-amount}} on {{october-date}} ([{{october-receiver}}](id:{RENT})).")
                    .as_str()
            )
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_reply_looks_things_up_and_links_what_it_read() {
        let turns = [
            calling("vault_get", json!({ "item": "e1" })),
            calling("vault_search", json!({ "words": "Telekom" })),
            json!({ "content": "Pay [the invoice](id:e1) by Friday, as [the bill](id:e9) says ([e1](id:e1))." }),
        ];
        let (h, sent, requests) = run_chat("chat-tools", &turns);

        assert_eq!(requests.len(), 3);
        let offered: Vec<&str> = requests[0]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| tool["function"]["name"].as_str().unwrap())
            .collect();
        assert_eq!(offered, agent::CHAT.tools);
        let system = requests[0]["messages"][0]["content"].as_str().unwrap();
        assert!(
            system.contains(agent::CHAT.instructions)
                && system.contains("title: Telekom invoice")
                && system.ends_with("the item the user is asking about is e1."),
            "{system}"
        );
        let file = holding(
            &requests[1],
            "tool",
            "e1, a document of the user's, as its file",
        );
        assert!(file.unwrap().contains("Pay 40 EUR."), "{}", requests[1]);
        let rows = holding(&requests[2], "tool", "e1 · document");
        assert!(rows.unwrap().contains("Telekom invoice"), "{}", requests[2]);

        // The step line says what the run looks up.
        let lines: Vec<String> = events(&sent, "conversation")
            .iter()
            .filter_map(|c| {
                let messages = c["messages"].as_array().unwrap();
                messages.iter().find_map(|m| m.get("doing"))
            })
            .map(testing::shown)
            .collect();
        assert_eq!(
            lines,
            ["Reading an item · step 1", "Searching the vault · step 2"]
        );

        // Written with the ids; a handle it was never shown keeps its label,
        // a label that is only a handle becomes the title.
        let written = conversation(&h, Id::parse(CHAT_ID).unwrap());
        let reply = written.messages.last().unwrap();
        assert_eq!(
            reply.content.as_deref(),
            Some(
                format!(
                    "Pay [the invoice](id:{NOTE_ID}) by Friday, as the bill says ([Telekom invoice](id:{NOTE_ID}))."
                )
                .as_str()
            )
        );
        assert_eq!(reply.read, [Id::parse(NOTE_ID).unwrap()]);
        assert_eq!(reply.searched, ["telekom"]);
        assert_eq!(reply.skill.as_deref(), Some("chat"));
        assert!(!reply.without_tools);
        let shown = events(&sent, "conversation").last().unwrap()["messages"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        assert_eq!(
            (&shown["read"], &shown["searched"]),
            (&json!([NOTE_ID]), &json!(["telekom"]))
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn at_its_steps_a_run_answers_with_what_it_found() {
        let steps = agent::CHAT.steps;
        let mut turns = vec![calling("vault_get", json!({ "item": "e1" })); steps];
        turns.push(json!({ "content": "It is 40 EUR." }));
        let (_, sent, requests) = run_chat("chat-steps", &turns);

        assert_eq!(requests.len(), steps + 1);
        assert!(
            holding(&requests[2], "tool", "You have this result (step 1).").is_some(),
            "{}",
            requests[2]
        );
        let last = &requests[steps];
        assert!(last.get("tools").is_none(), "no tool may be called: {last}");
        let told = "That was the last of your 8 steps: no more tool calls.";
        assert!(holding(last, "user", told).is_some(), "{last}");

        let done = events(&sent, "conversation");
        let messages = done.last().unwrap()["messages"].as_array().unwrap();
        let reply = messages.iter().find(|m| m["content"] == "It is 40 EUR.");
        assert_eq!(
            testing::shown(&reply.unwrap()["limited"]),
            "Stopped looking things up after 8 steps."
        );
    }
}
