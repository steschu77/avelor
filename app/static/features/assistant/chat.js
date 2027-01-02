// A chat with the assistant (assistant.md): conversations with the model
// picked for them (the vault's settings, picked in the head:
// accounts.md#model-choice). `createChat` makes one in an element, with a
// state of its own: the context column's (features/assistant/assistant.js),
// the panel's (features/panel/chat-view.js) and the Assistant lens's
// (features/lenses/assistant.js). A conversation is an
// entity in the vault, linked to the entity or thread the chat was about when
// it started; the switcher lists the conversations linked to that. The host
// checks the picked model (`aiModelOf` mirrors it), sends the model what is
// typed and what the conversation is linked to, writes the conversation and
// streams the reply (`chat_open`, `chat_send`, `chat_stop`, `chat_select`;
// the events `conversation` and `ai_delta`); the page shows the path from the
// first message to `active`, and lets the user edit a message and send it
// again, which starts a branch. A written reply can be saved as a document,
// or start a task (`assistantSaveReply`; the `task.with` action,
// features/new.js). A reply that ends the path may offer questions to ask
// next, as chips (the email analysis's conversation,
// `renderAssistantSuggestions`); any may propose tasks
// (features/assistant/proposals.js). A reply whose model looks things up in
// the vault shows its step line while it is written, then what it read and
// searched; the items it cites are chips (assistant.md#tools).

import { timeNow } from '../../core/clock.js';
import { $, newEl, oncePerFrame, titled } from '../../core/dom.js';
import { DAY_SHORT_MONTH, TIME_FORMAT } from '../../core/format.js';
import { rpcCall, rpcOn } from '../../core/rpc.js';
import { runAction } from '../../core/actions.js';
import { t, textOf } from '../../core/text.js';
import { createEditor } from '../../editor/editor.js';
import { serializeMarkdown } from '../../editor/markdown.js';
import { showError, store } from '../../model/state.js';
import {
  assistantConversations, entities, me, parseContact, threads, topics, topicsFor, topicsInOrder, vaultSettings,
} from '../../model/entities.js';
import { kindIcon } from '../../model/blueprint.js';
import { linksOf } from '../../model/links.js';
import { addLink, removeLink } from '../../model/structure.js';
import { pairOf, recurringPaymentOf, transactionById, transactionName } from '../../model/bank.js';
import { iconEl, transactionIcon } from '../../ui/icons.js';
import { drawRows, penButton } from '../../ui/field.js';
import { showMenu } from '../../ui/menu.js';
import { linkChip, linkTarget } from '../chips.js';
import { linkMenuChip } from '../linked.js';
import { openLink, selectById, selectTransaction } from '../selection.js';
import { createdNote } from '../context.js';
import { aiAnyOffered, aiFix, aiModelOf, aiModelPicker, aiProvider, aiUsd } from '../workspace/models.js';
import { renderProposals } from './proposals.js';
import {
  childrenByParent, firstLeafFrom, pathToActive, siblingsOf,
} from './tree.js';

const ASSISTANT_EMPTY_HTML = '<p><br></p>';

// A link in what is asked: addresses only, as a title would reach the model
// whatever its classification.
const pickAddress = (link, actions) => runAction('linked.text', link, actions, { vault: false });

// a reply's message id -> the document it was saved as, { id, title }, or
// { busy: true } while it is saved; this session's
const assistantSaved = new Map();

function assistantItemTitle(item) {
  if (!item) return '';
  return threads.get(item)?.title ?? entities.get(item)?.title ?? topics.get(item)?.name ?? '';
}

// The messages shown: from the first one to `active`, then on down to the
// newest leaf (a reply being written, or one that failed, isn't `active`).
function assistantPath(conversation) {
  const byId = new Map(conversation.messages.map(m => [m.id, m]));
  const children = childrenByParent(conversation.messages);
  const roots = children.get(undefined) ?? [];
  const start = byId.get(conversation.active) ?? roots.reduce((a, b) => (b.id > a.id ? b : a), roots[0]);
  if (!start) return [];
  return pathToActive(byId, firstLeafFrom(start, children).id);
}

// The model conversations are answered with, or what keeps it from answering
// (`aiModelOf`).
function assistantSetup() {
  return aiModelOf(vaultSettings().chat_model);
}

// The title of a document made of `markdown`: its first line that gives
// one, by the host's rule for a conversation's title (`markdown::plain_title`) --
// without its block marker and inline marks, cut at a word to at most 80
// characters and an ellipsis (as long as a scanned document's). '' if no
// line gives one.
function assistantTitleOf(markdown, max = 80) {
  for (const raw of markdown.split('\n')) {
    const line = raw.trim().replace(/^[#>*+\- ]+/, '').replace(/^\d+\. /, '').replace(/[*_`]/g, '').trim();
    if (!line) continue;
    if (line.length <= max) return line;
    let cut = line.slice(0, max);
    const space = cut.lastIndexOf(' ');
    if (space > max / 2) cut = cut.slice(0, space);
    return `${cut.replace(/[ ,.;:]+$/, '')}\u2026`;
  }
  return '';
}

function assistantTime(iso, withDay) {
  if (!iso) return '';
  const date = new Date(iso);
  const time = TIME_FORMAT.format(date);
  if (!withDay) return time;
  if (date.toDateString() === timeNow().toDateString()) return t('chat.today_at', { time });
  return `${DAY_SHORT_MONTH.format(date)} ${time}`;
}

// Who asked, if it isn't the user: the sender's name, or null.
function otherSender({ sender }) {
  if (!sender || sender === `@${me()}`) return null;
  const { id, name } = parseContact(sender);
  return id || !name.startsWith('@') ? name : t('contact.unknown');
}

// The items a reply cites (`id:` links, assistant.md#tools) as chips within
// its lines, each with the icon of what it opens and its title on hover; a
// click opens it (`openLink`).
function renderCitations(body) {
  for (const link of body.querySelectorAll('a[href^="id:"]:not(.chat__cite)')) {
    link.classList.add('chip', 'chip--link', 'chat__cite');
    const target = citedTarget(link.getAttribute('href').slice(3));
    if (!target) continue;
    link.title = target.title;
    link.prepend(iconEl(target.icon));
  }
}

// What the id `id` names, as a link chip shows it: an entity, a thread or a
// topic (`linkTarget`), or a transaction; null if the vault has none.
function citedTarget(id) {
  const target = linkTarget(id);
  if (target) return target;
  const found = transactionById(id);
  if (!found) return null;
  const { transaction } = found;
  const pair = pairOf(transaction);
  return { title: transactionName(transaction, pair), icon: transactionIcon(pair, recurringPaymentOf(transaction)) };
}

// An item a reply's model was given or its run read, as a link chip; a
// transaction's selects it.
function readChip(id) {
  if (linkTarget(id)) return linkChip(id);
  const found = transactionById(id);
  if (!found) return null;
  const { title } = citedTarget(id);
  return linkChip(found.statement.id, { label: title, onSelect: () => selectTransaction(found.statement.id, id) });
}

// Under a reply: the related items its model was given and what its run
// looked up (assistant.md#tools), a line that opens to those items; what its
// model wasn't given, by their classification (assistant.md#context); a
// model that takes no tools; a run that reached its steps.
function renderAssistantNotes(node, message) {
  const related = message.related ?? [];
  const read = message.read ?? [];
  const searched = message.searched ?? [];
  node.looked.hidden = !related.length && !read.length && !searched.length;
  if (!node.looked.hidden) {
    const looked = [];
    if (related.length) looked.push(t('chat.related', { n: related.length }));
    if (read.length) looked.push(t('chat.read', { n: read.length }));
    if (searched.length) {
      looked.push(t('chat.searched', { what: searched.map(query => t('chat.query', { query })).join(', ') }));
    }
    const chips = newEl('div', 'chat__read');
    chips.append(...[...new Set([...related, ...read])].map(readChip).filter(Boolean));
    node.looked.replaceChildren(newEl('summary', '', looked.join(' \u00b7 ')), chips);
  }
  const notes = [];
  const left = message.left_out ?? [];
  if (left.length) {
    const kept = left.join(' \u00b7 ');
    const text = message.model ? t('chat.kept_from', { model: message.model, kept }) : t('chat.kept_from_model', { kept });
    notes.push(newEl('div', 'meta chat__left-out', text));
  }
  if (message.without_tools) {
    notes.push(newEl('div', 'meta chat__without-tools', t('chat.without_tools', { model: message.model ?? '' })));
  }
  if (message.limited) notes.push(newEl('div', 'meta chat__limited', textOf(message.limited)));
  node.notes.replaceChildren(...notes);
}

let chatsMade = 0;

// A chat in `el`, which gets the markup of index.html's template. `inLens`:
// it is about a topic or the whole vault (the lens's, the panel's), so a
// reply's task is in that topic, or in none; `headed`: a head over it has the
// title, and nothing else says what it is about, so its chips say all of it;
// `onSwitch(id)`: the user picked a conversation in the switcher, or a new
// one (null); `onBegun(id)`: a first message has made the conversation shown.
// Returns what its owner drives it with:
// `show` (what it is about), `openChat`, `begun` (whether it shows a
// conversation, or the first message of one is typed or being sent), `focus`
// (the input), `opened` (the conversation shown, or null), `scrollToEnd`,
// `shown` (it is on screen again) and `update` (the vault has changed).
export function createChat(el, { inLens = false, headed = false, onSwitch = null, onBegun = null } = {}) {
  const channel = `chat_open:${++chatsMade}`; // two chats may open one at once
  el.append($('chat-template').content.cloneNode(true));
  const assistantMessagesEl = el.querySelector('.chat__messages');
  const assistantModelEl = el.querySelector('.ai-pick');
  const assistantSwitchEl = el.querySelector('.chat__switch');
  const assistantTitleEl = el.querySelector('.chat__title');
  const assistantAboutEl = el.querySelector('.chat__about');
  const assistantInputEl = el.querySelector('.chat__input');
  const assistantSendEl = el.querySelector('.chat__send');

  let assistantItem = null; // the id of the entity, thread or topic it is about, or null
  let assistantOpen = null; // the id of the conversation shown, or null for a new one
  let assistantConversation = null; // what the host sent for `assistantOpen`
  let assistantSend = null; // { draft } of a chat_send not answered yet
  let assistantEditing = null; // { id, markdown } of the user message being edited
  let assistantNotice = null; // what went wrong with the last send, stop or switch
  let assistantOwesEnd = false; // drawn while hidden, where scrolling does nothing
  // the item's id ('' for none) -> the conversation last shown for it
  const assistantLastOpen = new Map();
  // message id -> { el, label, body, role, editor?, actions, html, ... }
  const assistantNodes = new Map();

  // --------------------------------------------------------------------------
  // what is shown

  // Make the chat about `item` (null: nothing), with the conversation `open`;
  // left out, the one last shown for the item, else its newest, else a new
  // one. What is shown already stays as it is.
  function show(item, open) {
    if (item === assistantItem && (open === undefined || open === assistantOpen)) return;
    assistantItem = item;
    if (open === undefined) {
      const conversations = assistantConversations(item);
      const last = assistantLastOpen.get(item ?? '');
      open = conversations.some(conversation => conversation.doc_id === last) ? last : conversations[0]?.doc_id ?? null;
    }
    assistantOpenChat(open);
  }

  // Show the conversation `id`, or a new one (null).
  function assistantOpenChat(id) {
    assistantEndEdit();
    assistantOpen = id;
    assistantConversation = null;
    assistantSend = null;
    assistantNotice = null;
    if (id) {
      assistantLastOpen.set(assistantItem ?? '', id);
      rpcCall('chat_open', { id }, { channel }).then(
        ({ conversation }) => onConversation(id, conversation),
        e => {
          if (id !== assistantOpen) return;
          if (e.code === 'not_found') onConversation(id, null);
          else assistantFailed(e);
        });
    }
    renderAssistant();
  }

  function assistantWriting() {
    return !!assistantOpen && !!assistantConversation?.messages.some(m => m.status === 'writing');
  }

  // --------------------------------------------------------------------------
  // what the host sends

  // The conversation `id` as it is now (null: gone): an answer, or the
  // `conversation` event. Ignored unless it is the one shown.
  function onConversation(id, conversation) {
    if (id !== assistantOpen) return;
    const first = !assistantConversation;
    assistantConversation = conversation;
    if (!conversation) assistantOpen = null; // gone
    renderAssistant(first);
  }

  function onAiDelta(conversation_id, message_id, html) {
    if (conversation_id !== assistantOpen || !assistantConversation) return;
    const message = assistantConversation.messages.find(m => m.id === message_id);
    if (message) message.html = html;
    const node = assistantNodes.get(message_id);
    if (!node) return;
    const stick = assistantAtBottom();
    node.body.innerHTML = html;
    node.html = html;
    renderCitations(node.body);
    // the step line gives way once the answer streams in
    if (node.doing && html.trim()) {
      node.doing = false;
      node.label.firstElementChild.textContent = t('chat.writing_label');
    }
    if (stick) assistantScrollDown();
  }

  // A call about the conversation shown failed: say why (`superseded` and
  // `cancelled` need no word).
  function assistantFailed(e) {
    if (e.code === 'superseded' || e.code === 'cancelled') return;
    assistantNotice = e.message;
    renderAssistant();
  }

  // --------------------------------------------------------------------------
  // actions

  // Pick the model for conversations; it is kept in the vault's settings, and the
  // `vault_settings` event shows it.
  function assistantPickModel(choice) {
    rpcCall('set_vault_settings', { chat_model: choice }).catch(assistantFailed);
  }

  // Send `payload` ({ text, parent?, linked_to? } or { retry }) with the chat
  // model; `draft` is the input's content, restored if the host refuses. The
  // answer shows the reply being written, in a new conversation if there was
  // none; an answer after the user moved on is dropped.
  function assistantPost(payload, draft) {
    const setup = assistantSetup();
    if (setup.problem) return;
    const send = { draft };
    assistantSend = send;
    assistantNotice = null;
    rpcCall('chat_send', { conversation: assistantOpen, ...payload }).then(({ id, conversation }) => {
      if (assistantSend !== send) return;
      assistantSend = null;
      const begun = id !== assistantOpen;
      if (begun) {
        assistantOpen = id;
        assistantLastOpen.set(assistantItem ?? '', id);
      }
      onConversation(id, conversation);
      if (begun) onBegun?.(id);
    }, e => {
      if (assistantSend !== send) return;
      assistantSend = null;
      // A message from the input goes back there.
      if (send.draft && !assistantDraftText()) assistantInput.setHTML(send.draft);
      assistantFailed(e);
    });
    renderAssistant();
  }

  // The input's message: after the shown path's last written message, or as a
  // new conversation linked to the shown item.
  function assistantSendInput() {
    const text = assistantDraftText();
    if (!text || assistantSend || assistantWriting() || assistantSetup().problem) return;
    if (assistantOpen && !assistantConversation) return; // still loading
    let payload;
    if (assistantConversation) {
      const written = assistantPath(assistantConversation).filter(m => m.status !== 'failed' && m.status !== 'writing');
      payload = { text, parent: written[written.length - 1]?.id ?? null };
    } else {
      payload = { text, linked_to: assistantItem };
    }
    const draft = assistantInput.getHTML();
    assistantInput.setHTML(ASSISTANT_EMPTY_HTML);
    assistantPost(payload, draft);
    assistantScrollDown();
  }

  function assistantStop() {
    if (assistantOpen) rpcCall('chat_stop', { conversation: assistantOpen }).catch(assistantFailed);
  }

  function assistantStartEdit(id) {
    if (assistantEditing?.id === id) return;
    assistantEndEdit();
    const node = assistantNodes.get(id);
    if (!node?.editor) return;
    assistantEditing = { id, markdown: serializeMarkdown(node.body).trim() };
    node.el.classList.add('chat__msg--editing');
    node.actions.hidden = false;
    node.editor.setEditable(true);
    updateAssistantButtons();
  }

  // Leave editing; the message shows its sent text again.
  function assistantEndEdit() {
    if (!assistantEditing) return;
    const node = assistantNodes.get(assistantEditing.id);
    assistantEditing = null;
    if (!node) return;
    node.editor.setEditable(false);
    node.editor.setHTML(node.html);
    node.el.classList.remove('chat__msg--editing');
    node.actions.hidden = true;
  }

  // Send the edited message: unchanged, it is answered again; changed, it
  // becomes a new message beside it (a branch).
  function assistantResend() {
    const editing = assistantEditing;
    const node = editing && assistantNodes.get(editing.id);
    const message = editing && assistantConversation?.messages.find(m => m.id === editing.id);
    if (!node || !message || assistantSend || assistantWriting() || assistantSetup().problem) return;
    const text = serializeMarkdown(node.body).trim();
    if (!text) return;
    const payload = text === editing.markdown ? { retry: message.id } : { text, parent: message.parent ?? null };
    assistantEndEdit();
    assistantPost(payload, null);
  }

  function assistantSelect(message) {
    if (!assistantOpen) return;
    rpcCall('chat_select', { conversation: assistantOpen, message }).catch(assistantFailed);
  }

  // The switcher: the conversations linked to the shown item, and a new one.
  function assistantSwitch() {
    const conversations = assistantConversations(assistantItem);
    const items = conversations.map(conversation => ({
      label: conversation.title || t('untitled'),
      hint: conversation.date ? DAY_SHORT_MONTH.format(conversation.date) : '',
      checked: conversation.doc_id === assistantOpen,
      run: () => {
        assistantOpenChat(conversation.doc_id);
        onSwitch?.(conversation.doc_id);
      },
    }));
    items.push({
      label: t('chat.new_conversation'),
      checked: !assistantOpen,
      separator: conversations.length > 0,
      run: () => {
        assistantOpenChat(null);
        onSwitch?.(null);
        assistantInput.focus();
      },
    });
    showMenu(assistantSwitchEl, items, { matchWidth: false });
  }

  // Save as document: the reply of `node` becomes a document -- its markdown
  // the body, titled by its first line, linked to what the conversation is
  // about and in its topics (`topicsFor`), or only in the topic it is
  // about, if any. The conversation stays; the reply notes the document.
  function assistantSaveReply(node) {
    const content = node.content.trim();
    const saved = assistantSaved.get(node.id);
    if (!content || saved?.busy || (saved && entities.has(saved.id))) return;
    const about = assistantConversation?.linked_to ?? [];
    const item = about.includes(assistantItem) ? assistantItem : about[0] ?? null;
    const linked = item && !topics.has(item) && linkTarget(item) ? item : null;
    const title = assistantTitleOf(content) || assistantConversation?.title || t('chat.assistant_reply');
    const inTopics = linked ? topicsFor(linked) : [item].filter(id => topics.has(id));
    const args = { roles: { document: { type: 'note' } }, title, content, topics: inTopics };
    if (linked) args.linked_to = linked;
    if (node.personal) args.classification = 'masked';
    assistantSaved.set(node.id, { busy: true });
    renderAssistantReplyActions(node);
    rpcCall('create_entity', args).then(({ id }) => {
      assistantSaved.set(node.id, { id, title });
      renderAssistantReplyActions(node);
    }, e => {
      assistantSaved.delete(node.id);
      renderAssistantReplyActions(node);
      const message = t('chat.save_reply_failed', { error: e.message });
      if (assistantNodes.get(node.id) !== node) return showError(message);
      assistantNotice = message;
      renderAssistant();
    });
  }

  // --------------------------------------------------------------------------
  // rendering

  function assistantAtBottom() {
    const el = assistantMessagesEl;
    return el.scrollHeight - el.scrollTop - el.clientHeight < 24;
  }

  function assistantScrollDown() {
    assistantMessagesEl.scrollTop = assistantMessagesEl.scrollHeight;
    assistantOwesEnd = !assistantMessagesEl.getClientRects().length;
  }

  // What was drawn while the chat was hidden shows its end now; else it
  // stays where it was read.
  function assistantShown() {
    if (assistantOwesEnd) assistantScrollDown();
  }

  function assistantDraftText() {
    return serializeMarkdown(assistantInputEl).trim();
  }

  // `scrollDown`: the conversation was just opened.
  function renderAssistant(scrollDown) {
    const setup = assistantSetup();
    renderAssistantHead();
    const stick = scrollDown || assistantAtBottom();
    renderAssistantMessages(setup);
    updateAssistantButtons(setup);
    if (stick) assistantScrollDown();
  }

  function renderAssistantHead() {
    aiModelPicker(vaultSettings().chat_model, assistantPickModel, { button: assistantModelEl });

    const conversations = assistantConversations(assistantItem);
    const index = conversations.findIndex(conversation => conversation.doc_id === assistantOpen);
    if (inLens) assistantSwitchEl.title = assistantItem ? t('assistant.switch_title_topic') : t('assistant.switch_title_vault');
    assistantSwitchEl.textContent = index >= 0
      ? `${t('count.of_total', { at: index + 1, n: conversations.length })} \u2304`
      : conversations.length ? `${t('chat.new_more', { n: conversations.length })} \u2304` : `${t('new.head')} \u2304`;

    const title = assistantConversation?.title ?? (assistantOpen ? entities.get(assistantOpen)?.title : '') ?? '';
    assistantTitleEl.textContent = title;
    assistantTitleEl.hidden = headed || !title;
    renderAssistantAbout();
  }

  // What else the conversation is about than the item it is shown with, or
  // all of it if `headed`: a chip each, which selects it, the conversation
  // staying open, with an x; then "+", which adds one. One about nothing in
  // particular opens where it belongs then: in the panel, or beside its entity
  // or thread. A new one names its topic if `headed`.
  function renderAssistantAbout() {
    const id = assistantOpen;
    const doc = id ? entities.get(id) : null;
    const rows = [];
    if (doc) {
      const linked = linksOf(id).to;
      for (const to of linked.filter(other => headed || other !== assistantItem)) {
        rows.push([to, linkChip(to, {
          key: `about:${to}`,
          onSelect: () => {
            assistantLastOpen.set(to, id);
            selectById(to);
          },
          onRemove: doc.writable ? () => removeLink(id, to) : null,
        })]);
      }
      if (doc.writable) {
        rows.push(['add', linkMenuChip(t('chat.about_more'), {
          target: id,
          skip: linked,
          before: aboutTopics(linked, id),
          onPick: to => aboutMore(id, to),
        })]);
      }
    } else if (headed && assistantItem) {
      rows.push([assistantItem, linkChip(assistantItem, { key: `about:${assistantItem}` })]);
    }
    drawRows(assistantAboutEl, rows, renderAssistantAbout);
    assistantAboutEl.hidden = !rows.length;
  }

  // The active topics a conversation can be about beside those `linked`.
  const aboutTopics = (linked, id) => () => {
    const items = topicsInOrder().filter(topic => !topic.archived && !linked.includes(topic.id))
      .map(topic => ({ label: topic.name, icon: kindIcon(topic.topic), run: () => aboutMore(id, topic.id) }));
    return items.length ? [{ head: t('sidebar.topics') }, ...items] : [];
  };

  async function aboutMore(id, to) {
    await addLink(id, to);
    if (!assistantItem) selectById(id);
  }

  const scheduleRenderAssistantHead = oncePerFrame(() => renderAssistantHead());
  const scheduleRenderAssistant = oncePerFrame(() => renderAssistant());

  function renderAssistantMessages(setup) {
    for (const el of assistantMessagesEl.querySelectorAll('.chat__hint, .chat__suggestions, :scope>.error-note')) el.remove();
    const conversation = assistantOpen ? assistantConversation : null;
    const path = conversation ? assistantPath(conversation) : [];

    const shown = new Set(path.map(m => m.id));
    if (assistantEditing && !shown.has(assistantEditing.id)) assistantEndEdit();
    for (const [id, node] of assistantNodes) {
      if (shown.has(id)) continue;
      node.editor?.destroy();
      node.el.remove();
      assistantNodes.delete(id);
    }

    const children = conversation ? childrenByParent(conversation.messages) : new Map();
    path.forEach((message, i) => {
      let node = assistantNodes.get(message.id);
      if (!node) {
        node = message.role === 'user' ? createAssistantUserNode(message) : createAssistantReplyNode(message);
        assistantNodes.set(message.id, node);
      }
      updateAssistantNode(node, message, children);
      // Only a node out of place moves: moving one would blur its editor.
      if (assistantMessagesEl.children[i] !== node.el) {
        assistantMessagesEl.insertBefore(node.el, assistantMessagesEl.children[i] ?? null);
      }
    });

    const last = path[path.length - 1];
    if (last?.role === 'assistant' && last.status === 'done' && last.suggestions?.length) {
      assistantMessagesEl.append(renderAssistantSuggestions(last, setup));
    }

    if (!assistantOpen) {
      if (!setup.problem) {
        const hint = newEl('div', 'chat__hint');
        const item = assistantItemTitle(assistantItem);
        hint.append(newEl('div', '', item
          ? topics.has(assistantItem) ? t('chat.sent_with_topic', { item, model: setup.model }) : t('chat.sent_with_item', { item, model: setup.model })
          : t('chat.sent_only', { model: setup.model })));
        hint.append(newEl('div', '', item
          ? t('chat.saved_linked', { item })
          : t('chat.saved')));
        assistantMessagesEl.append(hint);
      }
    }
    if (setup.problem) assistantMessagesEl.append(renderAssistantGuide(setup));
    if (assistantNotice) {
      assistantMessagesEl.append(newEl('div', 'error-note', assistantNotice));
    }
  }

  // The questions the last reply offers to ask next (the email analysis's
  // conversation), as chips: a click sends one as if it were typed. They are gone
  // once the conversation moves on.
  function renderAssistantSuggestions(message, setup) {
    const row = newEl('div', 'chat__suggestions');
    const busy = !!assistantSend || assistantWriting() || !!setup.problem;
    for (const text of message.suggestions) {
      const chip = newEl('button', 'chip chip--action', text);
      chip.type = 'button';
      chip.title = t('chat.ask_this');
      chip.disabled = busy;
      chip.addEventListener('click', () => {
        if (assistantSend || assistantWriting() || assistantSetup().problem) return;
        assistantPost({ text, parent: message.id }, null);
        assistantScrollDown();
      });
      row.append(chip);
    }
    return row;
  }

  // What keeps the picked model from answering, with the way out as its
  // button (`aiFix`): the menu of models, or Accounts.
  function renderAssistantGuide(setup) {
    const guide = newEl('div', 'chat__hint chat__guide');
    const name = setup.account ? aiProvider(setup.account.kind).name : '';
    let text;
    if (setup.problem === 'provider') text = t('chat.guide.provider');
    else if (setup.problem === 'key') text = t('chat.guide.key', { name, model: setup.model });
    else if (setup.problem === 'limit') text = t('chat.guide.limit', { name, limit: aiUsd(setup.account.spend_limit) });
    else if (setup.problem === 'gone') text = t('chat.guide.gone', { model: setup.model });
    else if (setup.problem === 'offered') text = t('chat.guide.offered', { name, model: setup.model });
    else if (setup.problem === 'unpriced') text = t('ai.unpriced_under_limit', { model: setup.model });
    else text = aiAnyOffered() ? t('chat.guide.pick') : t('chat.guide.tick');
    const fix = aiFix(setup, vaultSettings().chat_model, assistantPickModel);
    const button = newEl('button', 'btn', fix.label);
    button.type = 'button';
    button.addEventListener('click', ev => {
      if (fix.menu) ev.stopPropagation();
      fix.run(button);
    });
    guide.append(newEl('div', '', text), button);
    return guide;
  }

  // The label row: who and when, and the arrows through the siblings.
  function renderAssistantLabel(node, message, children) {
    node.label.replaceChildren();
    let who;
    node.doing = message.status === 'writing' && !message.waiting && !!message.doing && !message.html?.trim();
    if (message.role === 'user') {
      const time = assistantTime(message.date, true);
      const name = otherSender(message);
      who = name ? t('chat.name_at', { name, time }) : t('chat.you_at', { time });
    } else if (message.status === 'writing') {
      who = message.waiting ? t('chat.waiting_label', { what: textOf(message.waiting) })
        : node.doing ? textOf(message.doing) : t('chat.writing_label');
    } else if (message.status === 'failed') {
      who = t('chat.failed_label');
    } else {
      const time = assistantTime(message.date);
      who = message.status === 'stopped' ? t('chat.stopped_at', { time }) : t('chat.assistant_at', { time });
    }
    const whoEl = newEl('span', '', who);
    if (message.model) whoEl.title = message.model;
    node.label.append(whoEl);

    const siblings = [...siblingsOf(message, children).list].sort((a, b) => (a.id < b.id ? -1 : 1));
    if (siblings.length < 2) return;
    const index = siblings.findIndex(m => m.id === message.id);
    const nav = newEl('span', 'chat__nav');
    const step = (text, title, target) => {
      const button = newEl('button', 'tool', text);
      button.type = 'button';
      titled(button, title);
      button.disabled = !target;
      if (target) button.addEventListener('click', () => assistantSelect(target.id));
      return button;
    };
    nav.append(
      step('\u2039', t('chat.previous_version'), siblings[index - 1]),
      newEl('span', 'chat__nav-count', `${index + 1} / ${siblings.length}`),
      step('\u203A', t('chat.next_version'), siblings[index + 1]));
    node.label.append(nav);
  }

  function createAssistantUserNode(message) {
    const el = newEl('div', 'chat__msg chat__msg--user');
    const label = newEl('div', 'chat__label label');
    // the message, its pen at the end of its first line (ui.md#the-pen), as
    // a click on it does; the bubble is the editor's own, so the pen is
    // beside it
    const said = newEl('div', 'chat__said');
    const body = newEl('div', 'editor prose chat__bubble');
    body.title = t('chat.click_to_edit');
    said.append(body, penButton(t('panel.edit_message'), () => assistantStartEdit(message.id)));
    const actions = newEl('div', 'chat__actions');
    actions.hidden = true;
    const cancel = newEl('button', 'btn btn--ghost', t('field.cancel'));
    cancel.type = 'button';
    cancel.addEventListener('click', () => assistantEndEdit());
    const send = newEl('button', 'chat__send chat__send--small');
    send.type = 'button';
    send.append(iconEl('#i-send'));
    send.title = t('chat.send_again');
    send.addEventListener('click', () => assistantResend());
    actions.append(cancel, send);
    el.append(label, said, actions);

    const editor = createEditor(body, {
      name: t('panel.edit_message'),
      onEscape: () => assistantEndEdit(),
      onSubmit: () => assistantResend(),
      pickLink: pickAddress,
      onChange: () => updateAssistantButtons(),
    });
    body.addEventListener('click', () => {
      if (!editor.isEditable()) assistantStartEdit(message.id);
    });
    return { el, label, body, role: 'user', editor, actions, send, html: null };
  }

  // A reply, its notes (`renderAssistantNotes`), and below them once written:
  // "+ Task from this" and Save as document (`renderAssistantReplyActions`).
  function createAssistantReplyNode(message) {
    const el = newEl('div', 'chat__msg');
    const label = newEl('div', 'chat__label label');
    const body = newEl('div', 'editor prose chat__reply');
    const looked = newEl('details', 'meta chat__looked');
    looked.hidden = true;
    const notes = newEl('div', 'chat__notes');
    const actions = newEl('div', 'chat__actions');
    actions.hidden = true;
    const task = newEl('button', 'btn', t('chat.task_from_this'));
    task.type = 'button';
    task.title = inLens ? t('chat.task_from_this_lens') : t('chat.task_from_this_title');
    el.append(label, body, looked, notes, actions);
    const node = {
      id: message.id, el, label, body, looked, notes, role: 'assistant', actions, task, saved: null, content: '', html: null,
      personal: false, proposals: [], proposalsEl: null, message: null, doing: false,
    };
    task.addEventListener('click', () => runAction('task.with', node.html, node.personal, inLens ? [assistantItem].filter(Boolean) : null));
    return node;
  }

  // The reply's Save as document -- "Saving..." while it is saved -- or, once
  // saved, the note of the document, while it is in the vault.
  function renderAssistantReplyActions(node) {
    const saved = assistantSaved.get(node.id);
    const key = saved?.busy ? 'busy' : saved && entities.has(saved.id) ? saved.id : '';
    if (node.saved === key) return;
    node.saved = key;
    if (key && key !== 'busy') {
      node.actions.replaceChildren(node.task, createdNote(t('chat.saved_as', { title: saved.title }), saved.id, t('chat.show_document')));
      return;
    }
    const save = newEl('button', 'btn', key ? t('chat.saving') : t('chat.save_as_document'));
    save.type = 'button';
    save.disabled = !!key;
    save.title = inLens ? t('chat.save_as_document_lens') : t('chat.save_as_document_title');
    save.addEventListener('click', () => assistantSaveReply(node));
    node.actions.replaceChildren(node.task, save);
  }

  function updateAssistantNode(node, message, children) {
    renderAssistantLabel(node, message, children);
    if (node.role === 'user') {
      if (node.html !== message.html && !node.editor.isEditable()) {
        node.editor.setHTML(message.html);
        node.html = message.html;
      }
      return;
    }
    node.body.classList.toggle('chat__reply--writing', message.status === 'writing');
    node.body.classList.toggle('error-note', message.status === 'failed');
    const html = message.status === 'failed' ? null : message.html;
    if (message.status === 'failed') {
      node.body.textContent = message.error ? textOf(message.error) : t('chat.reply_failed');
    } else if (node.html !== html) {
      node.body.innerHTML = html;
      renderCitations(node.body);
    }
    node.html = html;
    node.content = message.content ?? '';
    node.personal = !!message.personal;
    node.body.hidden = message.status === 'done' && !node.content.trim();
    node.message = message;
    renderAssistantNotes(node, message);
    renderAssistantProposals(node, message.proposals ?? []);
    node.actions.hidden = !['done', 'stopped'].includes(message.status) || !node.content.trim();
    if (!node.actions.hidden) renderAssistantReplyActions(node);
  }

  // What the reply proposes to write, under it and what was left out.
  function renderAssistantProposals(node, proposals) {
    node.proposals = proposals;
    if (!proposals.length) {
      node.proposalsEl?.remove();
      node.proposalsEl = null;
      return;
    }
    if (!node.proposalsEl) {
      node.proposalsEl = newEl('div', 'chat__proposals');
      node.actions.before(node.proposalsEl);
    }
    renderProposals(node.proposalsEl, assistantOpen, proposals, message => {
      if (assistantNodes.get(node.id) !== node) return showError(message);
      assistantNotice = message;
      renderAssistant();
    });
  }

  // The input's button: send (dimmed without text), or stop while the reply
  // is written; the edited message's send button follows the same rules.
  function updateAssistantButtons(setup = assistantSetup()) {
    const writing = assistantWriting();
    const busy = !!assistantSend || writing || !!setup.problem;
    const empty = !assistantDraftText();
    assistantInputEl.toggleAttribute('data-empty', empty);
    const enabled = !setup.problem;
    if (assistantInput.isEditable() !== enabled) {
      assistantInput.setEditable(enabled, false);
      if (enabled && !assistantInputEl.firstElementChild) assistantInput.setHTML(ASSISTANT_EMPTY_HTML);
    }
    assistantInputEl.dataset.placeholder = enabled ? t('chat.ask_anything') : t('chat.pick_to_chat');

    if (writing) {
      assistantSendEl.querySelector('use').setAttribute('href', '#i-stop');
      assistantSendEl.title = t('chat.stop_reply');
      assistantSendEl.dataset.mode = 'stop';
      assistantSendEl.disabled = false;
    } else {
      assistantSendEl.querySelector('use').setAttribute('href', '#i-send');
      assistantSendEl.title = t('chat.send');
      assistantSendEl.dataset.mode = 'send';
      assistantSendEl.disabled = empty || busy || (!!assistantOpen && !assistantConversation);
    }

    const node = assistantEditing && assistantNodes.get(assistantEditing.id);
    if (node) node.send.disabled = busy || !serializeMarkdown(node.body).trim();
  }

  // --------------------------------------------------------------------------
  // setup

  const assistantInput = createEditor(assistantInputEl, {
    name: t('chat.ask_anything'),
    onSubmit: () => assistantSendInput(),
    pickLink: pickAddress,
    onChange: () => updateAssistantButtons(),
  });
  assistantInput.setHTML(ASSISTANT_EMPTY_HTML);

  assistantSendEl.addEventListener('click', () => {
    if (assistantSendEl.dataset.mode === 'stop') assistantStop();
    else assistantSendInput();
  });

  assistantSwitchEl.addEventListener('click', ev => {
    ev.stopPropagation();
    assistantSwitch();
  });

  // Links in the chat never navigate the app away; one in a reply opens in
  // its default app (`openLink`, features/selection.js). A click in a
  // message of the user edits it instead.
  assistantMessagesEl.addEventListener('click', ev => {
    const link = ev.target.closest('a');
    if (!link) return;
    ev.preventDefault();
    if (link.closest('.chat__reply')) openLink(link.getAttribute('href'));
  });

  store.subscribe([state => state.accounts_rev, state => state.settings_rev, state => state.me], () => renderAssistant());

  rpcOn('conversation', conversation => onConversation(conversation.id, conversation));
  rpcOn('ai_delta', ({ conversation, message, html }) => onAiDelta(conversation, message, html));

  // The vault has changed. A conversation written (or deleted) changes the
  // switcher's count; the conversation shown leaving the vault is gone; a
  // reply's saved document leaving it brings back Save as document, a
  // proposal's task its proposal; a sender's name may change, and so may the
  // items a reply read.
  function update() {
    if (assistantConversation && !entities.has(assistantOpen)) onConversation(assistantOpen, null);
    scheduleRenderAssistantHead();
    if (assistantConversation?.messages.some(message => message.sender)) scheduleRenderAssistant();
    for (const node of assistantNodes.values()) {
      if (node.role !== 'assistant') continue;
      if (!node.actions.hidden) renderAssistantReplyActions(node);
      renderAssistantProposals(node, node.proposals);
      if (node.message) renderAssistantNotes(node, node.message);
    }
  }

  return {
    show,
    openChat: assistantOpenChat,
    opened: () => assistantOpen,
    begun: () => !!(assistantOpen || assistantSend || assistantDraftText()),
    focus: options => assistantInput.focus(options),
    scrollToEnd: assistantScrollDown,
    shown: assistantShown,
    update,
  };
}
