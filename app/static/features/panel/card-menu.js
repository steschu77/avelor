// A card's actions (panel.md#card-actions): the row in its head, Ask, Task and
// Link with their words, then Delete and the more button, whose menu
// (`cardMenu`) a right-click on the head opens too. The menu is built as it
// opens, so what it offers is what the host may do now.

import { registerAction, runAction } from '../../core/actions.js';
import { newEl, titled } from '../../core/dom.js';
import { rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { googleLocked } from '../../model/calendar.js';
import { trySave } from '../../model/documents.js';
import { entities, getMeta, knownThreads, threads } from '../../model/entities.js';
import { duplicateEntity } from '../../model/new-entry.js';
import { showError, store, vaultOpen } from '../../model/state.js';
import { createThread, joinThread, leaveThread } from '../../model/structure.js';
import { armedButton } from '../../ui/confirm.js';
import { iconEl } from '../../ui/icons.js';
import { menuOnRightClick, showMenu } from '../../ui/menu.js';
import { informActions } from '../../ui/statusbar.js';
import { toolButton } from '../../ui/toolbar.js';
import { openLinkedTab, openTaskTab, toggleCardChat } from '../context.js';
import { aiFix, aiModelOf } from '../workspace/models.js';
import { classificationOf } from './classification.js';

// The row of the card `doc_id`'s actions, under its head `head`: Ask (the
// chat beside it, pressed while open, features/assistant/assistant.js),
// Task (the context column's Tasks tab, features/new.js), Link (the Linked
// tab, features/linked.js), Delete (`remove`, at the second click:
// `armedButton`) and the more button with `menu(button)`'s items.
// Returns the row, Ask, Delete and the more button (`renderCardChat` and
// `renderCardActions` keep their titles and Delete's state).
export function cardActions(doc_id, head, menu, remove) {
  const row = newEl('div', 'doc-head__acts');
  const chatBtn = toolButton(t('card.ask'), '', () => toggleCardChat(doc_id), '#i-chat');
  chatBtn.dataset.cmd = 'chat';
  chatBtn.setAttribute('aria-pressed', String(store.getState().panel_size === 'chat'));
  const taskBtn = toolButton(t('card.task'), '', () => openTaskTab(doc_id), '#i-clipboard-task');
  const linkBtn = toolButton(t('card.link'), '', () => openLinkedTab(doc_id), '#i-link');
  const deleteBtn = newEl('button', 'tool tool--danger push');
  deleteBtn.type = 'button';
  deleteBtn.dataset.cmd = 'delete';
  deleteBtn.setAttribute('aria-label', t('card.delete'));
  deleteBtn.append(iconEl('#i-delete'));
  armedButton(deleteBtn, t('panel.delete_armed'), remove);
  const moreBtn = newEl('button', 'icon-btn icon-btn--quiet', '\u22ef');
  moreBtn.type = 'button';
  moreBtn.setAttribute('aria-haspopup', 'menu');
  moreBtn.addEventListener('click', () => showMenu(moreBtn, menu(moreBtn)));
  menuOnRightClick(head, moreBtn, () => menu(moreBtn));
  row.append(chatBtn, taskBtn, linkBtn, deleteBtn, moreBtn);
  return { row, chatBtn, deleteBtn, moreBtn };
}

// The row of the card of `doc`, titled `title`, as the entity is now: the
// more button "Actions for" it; Delete dim while the entity isn't
// `deletable` or Google keeps it (it would come back), its tooltip saying
// why then.
export function renderCardActions({ moreBtn, deleteBtn }, doc, title) {
  titled(moreBtn, t('menu.actions', { name: title || t('untitled') }));
  const kept = googleLocked(doc);
  deleteBtn.setAttribute('aria-disabled', String(!doc.deletable || kept));
  deleteBtn.title = kept ? t('event.read_only_delete') : t('card.delete');
}

// The more menu of the card `doc_id`, opened at `anchor`: Thread, Duplicate,
// Read text, Analyse, which models read it, and Show file in folder. What the host
// may not do is dim.
export function cardMenu(doc_id, { anchor, thread = null }) {
  const doc = getMeta(doc_id);
  if (!doc) return [];
  return [
    { label: t('card.thread'), items: threadItems(doc, anchor, thread) },
    ...(doc.kind === 'contact' ? [mergeItem(doc)] : []),
    ...(DUPLICATED.includes(doc.kind) ? [duplicateItem(doc)] : []),
    ...requestItems(doc),
    modelsItem(doc),
    { label: t('card.show_file'), run: () => showFile(doc_id) },
  ];
}

// Thread's entries for the card of `doc`: Add to a thread... (one it isn't
// in, `joinThread`) and New thread with... (another entity,
// `createThread`), each picked as a link is, in a menu at `anchor`
// (`linked.pick`: features/linked.js's `showLinkMenu`), and in the thread
// `thread` shown Remove from thread.
// While the host can't write the entity, the first two are dim, Add to a
// thread also while there is no other thread.
function threadItems(doc, anchor, thread) {
  const id = doc.doc_id;
  const mine = knownThreads(doc);
  const others = doc.writable && [...threads.keys()].some(other => !mine.includes(other));
  return [
    {
      label: t('card.add_to_thread'), dim: !others,
      run: others ? () => runAction('linked.pick', anchor, { target: id, which: 'threads', skip: mine, onPick: to => joinThread(id, to) }) : undefined,
    },
    {
      label: t('card.new_thread'), dim: !doc.writable,
      run: doc.writable ? () => runAction('linked.pick', anchor, { target: id, which: 'entities', onPick: other => createThread(id, other) }) : undefined,
    },
    ...(thread ? [{ label: t('card.leave_thread'), separator: true, run: () => leaveThread(id, thread) }] : []),
  ];
}

// Merge...: another contact merged into this one (features/merge-contacts.js);
// dim while the host can't write it.
function mergeItem(doc) {
  return { label: t('card.merge'), dim: !doc.writable, run: doc.writable ? () => runAction('contacts.merge', doc.doc_id) : undefined };
}

// Duplicate: a copy of the entity (`duplicateEntity`), of the kinds the host
// copies (`Index::duplicate`); dim while the host can't write it. In Go to
// for the card shown.
const DUPLICATED = ['document', 'task', 'event', 'list', 'record'];

function duplicateItem(doc) {
  return { label: t('card.duplicate'), dim: !doc.writable, run: doc.writable ? () => duplicateEntity(doc.doc_id) : undefined };
}

function shownToDuplicate() {
  const doc = entities.get(store.getState().selected_entity);
  return DUPLICATED.includes(doc?.kind) && doc.writable ? doc : null;
}

registerAction({
  id: 'card.duplicate', group: 'edit', icon: '#i-copy',
  title: () => t('card.duplicate_go', { title: shownToDuplicate()?.title || t('untitled') }),
  also: t('card.duplicate_also'),
  when: () => vaultOpen() && Boolean(shownToDuplicate()),
  run: () => duplicateEntity(shownToDuplicate().doc_id),
});

// Read text, on what has a file and no text, and Analyse, on a document or an
// email (email.md#on-request), by command: jobs of the host, whatever the
// vault does by itself. What is typed in the card is saved first. A refusal
// shows in the status bar, for want of an AI provider with the way to set one
// up. Dim while the host can't write the entity; in Go
// to for the card shown.
const REQUESTS = {
  read_text: {
    label: t('card.read_text'), go: title => t('card.read_text_go', { title }), also: t('card.read_text_also'),
    icon: '#i-book-open', fits: doc => Boolean(doc.unread),
  },
  analyse: {
    label: t('card.analyse'), go: title => t('card.analyse_go', { title }), also: t('card.analyse_also'),
    icon: '#i-document-sparkle', fits: doc => ['document', 'email'].includes(doc.kind),
  },
};

function request(cmd, id) {
  trySave(id);
  rpcCall(cmd, { id }).catch(e => {
    if (e.code === 'cancelled') return;
    const ai = aiModelOf(null);
    if (e.code === 'not_connected' && ai.problem === 'provider') informActions(e.message, [aiFix(ai)], true);
    else showError(e.message);
  });
}

function requestItems(doc) {
  return Object.entries(REQUESTS).filter(([, { fits }]) => fits(doc)).map(([cmd, { label }]) => (
    { label, dim: !doc.writable, run: doc.writable ? () => request(cmd, doc.doc_id) : undefined }
  ));
}

for (const [cmd, { go, also, icon, fits }] of Object.entries(REQUESTS)) {
  const shown = () => {
    const doc = entities.get(store.getState().selected_entity);
    return doc?.writable && fits(doc) ? doc : null;
  };
  registerAction({
    id: `card.${cmd}`, group: 'edit', icon, also,
    title: () => go(shown()?.title || t('untitled')),
    when: () => vaultOpen() && Boolean(shown()),
    run: () => request(cmd, shown().doc_id),
  });
}

// The entity `id`'s file in the file manager, picked out in its folder
// (`show_file`).
function showFile(id) {
  rpcCall('show_file', { id }).catch(e => {
    if (e.code !== 'cancelled') showError(e.message);
  });
}

// Which models may read the entity `doc` (`classificationOf`), said beside
// the entry; its submenu sets its own, or none.
function modelsItem(doc) {
  const { own, fallback, byKind, name, choices } = classificationOf(doc);
  const shown = own ? name(own)
    : byKind ? t('class.default_type', { name: name(fallback) }) : t('class.default_vault', { name: name(fallback) });
  if (!doc.writable) return { label: t('class.which_models'), desc: shown, dim: true };
  return { label: t('class.which_models'), desc: shown, items: choices };
}
