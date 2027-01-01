// The panel's context column (index.html, .panel__context):
// panel.md#context-column. Its tabs are Conversation
// (features/assistant/assistant.js), Tasks (features/new.js) and Linked
// (features/linked.js); one shows at a time, the one picked last while the
// app runs. A tab registers itself, and the strip shows them in the order
// app.js imports their files.

import { runAction } from '../core/actions.js';
import { $, newEl } from '../core/dom.js';
import { t } from '../core/text.js';
import { entities, isLensChat, isOwnChat } from '../model/entities.js';
import { coveredMode, dayShows } from '../model/selection.js';
import { store } from '../model/state.js';
import { tabStrip, tieTab } from '../ui/tab-strip.js';
import { expandPanel, selectDocument } from './selection.js';

const contextTabsEl = $('context-tabs');
const contextTabs = []; // { id, title, el, show, button }, in the strip's order
let contextTab = null; // the id of the tab shown

// An arrow shows its tab at once, the focus staying on the strip.
const markTab = tabStrip(contextTabsEl, button => selectContextTab(contextTabs.find(tab => tab.button === button).id));

export function shownContextTab() {
  return contextTab;
}

// `el`: the tab's part of the column; `show(focus)`: renders it as it is
// shown -- `focus` when the user asked for it, so its first field can take
// the focus, with `preventScroll`: the column may still be opening, 0px
// wide at the window's edge, and a plain focus would scroll the whole page
// sideways to it. The first tab registered is shown at first.
export function registerContextTab(tab) {
  const button = newEl('button');
  button.type = 'button';
  button.textContent = tab.title;
  button.addEventListener('click', () => selectContextTab(tab.id, true));
  contextTabs.push({ ...tab, button });
  contextTabsEl.append(button);
  tieTab(button, tab.el);
  selectContextTab(contextTab ?? tab.id);
}

// What the Tasks and Linked tabs are about: the selected card (a thread's,
// a leg's or a day's focused one, the document or the chat shown), else the thread
// shown, also while a new entity's card covers it (`coveredMode`); '' for
// nothing.
export function contextTarget(state) {
  const mode = coveredMode(state);
  if (mode === 'day') return dayShows(state.selected_entity) ? state.selected_entity : '';
  if (mode !== 'document' && mode !== 'thread' && mode !== 'leg' && mode !== 'chat') return '';
  return state.selected_entity ?? state.selected_thread ?? '';
}

// Show the tab `id`; `focus`: the user asked for it.
export function selectContextTab(id, focus = false) {
  contextTab = id;
  for (const tab of contextTabs) {
    const shown = tab.id === id;
    if (shown) markTab(tab.button);
    tab.el.hidden = !shown;
    if (shown) tab.show?.(focus);
  }
}

// ----------------------------------------------------------------------------
// A card's Task button: the Tasks tab for the card, in the expanded panel,
// + Task focused.
export function openTaskTab(doc_id) {
  selectDocument(doc_id);
  expandPanel();
  selectContextTab('task', true);
}

// A card's Link button: the Linked tab for the card, in the expanded panel,
// with the search focused.
export function openLinkedTab(doc_id) {
  selectDocument(doc_id);
  expandPanel();
  selectContextTab('linked', true);
}

// A card's Ask: the Conversation tab beside the card, the panel
// half-open (`panel_size: 'chat'`; at full width it stays so), the input
// focused. Pressed while the chat is open, it goes back to the normal panel.
// A conversation about a topic or nothing is the chat itself, in the panel;
// one about nothing, in the Assistant lens, there.
export function toggleCardChat(doc_id) {
  const doc = entities.get(doc_id);
  if (isOwnChat(doc)) {
    if (isLensChat(doc) && store.getState().selected_lens === 'assistant') runAction('chat.in_lens', doc_id);
    else selectDocument(doc_id);
    return;
  }
  if (store.getState().panel_size === 'chat') {
    store.setState({ panel_size: 'normal' });
    return;
  }
  selectDocument(doc_id);
  if (store.getState().panel_size !== 'expanded') store.setState({ panel_size: 'chat' });
  selectContextTab('conversation', true);
}

// ----------------------------------------------------------------------------
// The note that `id` was made -- `text`, and Open, which shows it (`hint` its
// tooltip): an assistant reply's saved as a document.
export function createdNote(text, id, hint) {
  const note = newEl('div', 'note new__created', text);
  const open = newEl('button', 'tool', t('context.open'));
  open.type = 'button';
  open.title = hint;
  open.addEventListener('click', () => selectDocument(id));
  note.append(open);
  return note;
}
