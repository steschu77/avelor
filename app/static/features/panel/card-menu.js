// A card's actions (panel.md#cards): the row in its head, Ask, Task and
// Link with their words, then Delete and the more button, whose menu
// (`cardMenu`) a right-click on the head opens too. The menu is built as it
// opens, so what it offers is what the host may do now.

import { runAction } from '../../core/actions.js';
import { accEl } from '../../core/dom.js';
import { titled } from '../../core/dom.js';
import { rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { googleLocked } from '../../model/calendar.js';
import { getMeta, knownThreads, threads, vaultSettings } from '../../model/entities.js';
import { showError, store } from '../../model/state.js';
import { createThreadLocal, joinThreadLocal, leaveThreadLocal, setFieldsLocal } from '../../model/structure.js';
import { armedButton } from '../../ui/confirm.js';
import { iconEl } from '../../ui/icons.js';
import { showMenu } from '../../ui/menu.js';
import { toolButton } from '../../ui/toolbar.js';
import { openLinkedTab, openTaskTab, toggleCardChat } from '../context.js';
import { CLASSIFICATIONS } from '../workspace/models.js';

// The row of the card `doc_id`'s actions, under its head `head`: Ask (the
// chat beside it, pressed while open, features/assistant/assistant.js),
// Task (the context column's Task tab, features/new.js), Link (the Linked
// tab, features/linked.js), Delete (`remove`, at the second click:
// `armedButton`) and the more button with `menu(button)`'s items.
// Returns the row, Ask, Delete and the more button (`renderCardChat` and
// `renderCardActions` keep their titles and Delete's state).
export function cardActions(doc_id, head, menu, remove) {
  const row = accEl('div', 'doc-head__acts');
  const chatBtn = toolButton(t('card.ask'), '', () => toggleCardChat(doc_id), '#i-chat');
  chatBtn.dataset.cmd = 'chat';
  chatBtn.setAttribute('aria-pressed', String(store.getState().panel_size === 'chat'));
  const taskBtn = toolButton(t('card.task'), '', () => openTaskTab(doc_id), '#i-clipboard-task');
  const linkBtn = toolButton(t('card.link'), '', () => openLinkedTab(doc_id), '#i-link');
  const deleteBtn = accEl('button', 'tool tool--danger push');
  deleteBtn.type = 'button';
  deleteBtn.dataset.cmd = 'delete';
  deleteBtn.setAttribute('aria-label', t('card.delete'));
  deleteBtn.append(iconEl('#i-delete'));
  armedButton(deleteBtn, t('panel.delete_armed'), remove);
  const moreBtn = accEl('button', 'icon-btn icon-btn--quiet', '\u22ef');
  moreBtn.type = 'button';
  moreBtn.setAttribute('aria-haspopup', 'menu');
  moreBtn.addEventListener('click', () => showMenu(moreBtn, menu(moreBtn)));
  // a key's has no point of its own (0, 0): the menu opens at the button; a title
  // being typed keeps the field's own menu
  head.addEventListener('contextmenu', e => {
    if (e.target.closest('[contenteditable]')) return;
    e.preventDefault();
    const at = e.clientX || e.clientY ? { x: e.clientX, y: e.clientY } : null;
    showMenu(moreBtn, menu(moreBtn), at ? { at } : {});
  });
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

// The more menu of the card `doc_id`, opened at `anchor`: Thread, which
// models read it, both submenus, and Show file in folder. What the host
// may not do is dim.
export function cardMenu(doc_id, { anchor, thread = null }) {
  const doc = getMeta(doc_id);
  if (!doc) return [];
  return [
    { label: t('card.thread'), items: threadItems(doc, anchor, thread) },
    modelsItem(doc),
    { label: t('card.show_file'), run: () => showFile(doc_id) },
  ];
}

// Thread's entries for the card of `doc`: Add to a thread... (one it isn't
// in, `joinThreadLocal`) and New thread with... (another entity,
// `createThreadLocal`), each picked as a link is, in a menu at `anchor`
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
      run: others ? () => runAction('linked.pick', anchor, { target: id, which: 'threads', skip: mine, onPick: to => joinThreadLocal(id, to) }) : undefined,
    },
    {
      label: t('card.new_thread'), dim: !doc.writable,
      run: doc.writable ? () => runAction('linked.pick', anchor, { target: id, which: 'entities', onPick: other => createThreadLocal(id, other) }) : undefined,
    },
    ...(thread ? [{ label: t('card.leave_thread'), separator: true, run: () => leaveThreadLocal(id, thread) }] : []),
  ];
}

// The entity `id`'s file in the file manager, picked out in its folder
// (`show_file`).
function showFile(id) {
  rpcCall('show_file', { id }).catch(e => {
    if (e.code !== 'cancelled') showError(e.message);
  });
}

// Which models may read the entity `doc` (vault.md#metadata): its own
// classification, else the stricter of its kind's (a bank account, a
// statement: masked) and the vault's, said beside the entry; its submenu
// sets its own, or none.
function modelsItem(doc) {
  const own = doc.classification ?? null;
  const vault = vaultSettings().classification ?? 'open';
  const rank = value => (i => (i < 0 ? CLASSIFICATIONS.length : i))(CLASSIFICATIONS.findIndex(([v]) => v === value));
  const kind = (doc['bank-account'] || doc.statement) && rank('masked') > rank(vault) ? 'masked' : null;
  const fallback = kind ?? vault;
  const name = value => CLASSIFICATIONS.find(([v]) => v === value)?.[1] ?? value;
  const shown = own ? name(own)
    : kind ? t('class.default_type', { name: name(fallback) }) : t('class.default_vault', { name: name(fallback) });
  const set = value => {
    if (value !== own) setFieldsLocal(doc.doc_id, { classification: value });
  };
  if (!doc.writable) return { label: t('class.which_models'), desc: shown, dim: true };
  return {
    label: t('class.which_models'), desc: shown,
    items: [
      { label: kind ? t('class.type_s', { name: name(fallback) }) : t('class.vault_s', { name: name(fallback) }), checked: !own, run: () => set(null) },
      ...CLASSIFICATIONS.map(([value, label, what]) => ({ label, desc: what, checked: own === value, run: () => set(value) })),
    ],
  };
}
