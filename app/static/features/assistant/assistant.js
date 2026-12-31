// The assistant in the panel (assistant.md#conversations): the chat
// (features/assistant/chat.js) about what the panel shows, in its context
// column (expanded or half-open), the Conversation tab
// (features/context.js). A card's Ask opens it beside the card
// (`toggleCardChat`). A conversation about a topic or nothing is none of
// this chat's: the Assistant lens (features/lenses/assistant.js) or the
// panel itself (features/panel/chat-view.js) shows it, and the tab says so,
// or, with nothing shown, to select something.

import { $ } from '../../core/dom.js';
import { registerAction, runAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { store, vaultOpen } from '../../model/state.js';
import { besideItem, entities, isAiConversation, isLensConversation } from '../../model/entities.js';
import { chatShown, coveredMode, dayShows } from '../../model/selection.js';
import { registerContextTab, selectContextTab } from '../context.js';
import { newPanelChat } from '../panel/chat-view.js';
import { createChat } from './chat.js';

const chatEl = $('assistant-chat');
const noneEl = $('assistant-none');
const chat = createChat(chatEl);

registerContextTab({
  id: 'conversation', title: t('kind.conversation'), el: $('assistant'),
  show: focus => {
    chat.shown();
    if (focus) chat.focus({ preventScroll: true });
  },
});

// The item the panel shows: the thread in the thread view, the entity in
// the document view, the focused card's in the leg and the day view, also
// while a new entity's card covers it (`coveredMode`). An AI conversation
// shown in the panel opens in the chat, with the item it is linked to. A file
// not imported yet is no item: nothing can be linked to it.
function assistantShow(state) {
  let item = null;
  const mode = coveredMode(state);
  if (mode === 'thread') item = state.selected_thread;
  else if (mode === 'document' || mode === 'leg') item = state.selected_entity;
  else if (mode === 'day' && dayShows(state.selected_entity)) item = state.selected_entity;

  let open;
  const doc = item ? entities.get(item) : null;
  if (isAiConversation(doc)) {
    open = item;
    item = besideItem(doc);
  }
  if (doc?.imported === false) item = null;
  chatEl.hidden = !item;
  noneEl.hidden = !!item;
  noneEl.firstElementChild.textContent = mode === 'chat' ? t('chat.on_the_left') : t('chat.select_hint');
  if (item) {
    chat.show(item, open);
    chat.shown();
  }
}

// A new conversation about what is shown, beside it, or in the place of the
// chat the panel shows; with nothing shown or in the Assistant lens, one
// there, about the topic picked if one is.
registerAction({
  id: 'chat.new', group: 'assistant', title: t('chat.new_conversation'), icon: '#i-chat', also: t('chat.also'),
  when: vaultOpen,
  run: () => {
    if (coveredMode(store.getState()) === 'chat') return newPanelChat();
    if (chatEl.hidden || store.getState().selected_lens === 'assistant') return runAction('chat.in_lens');
    if (store.getState().panel_size !== 'expanded') store.setState({ panel_size: 'chat' });
    selectContextTab('conversation', true);
    chat.openChat(null);
    chat.focus();
  },
});

store.subscribe([
  state => state.selected_lens, state => state.selected_day?.getTime(), state => state.selected_entity,
  state => state.selected_thread, state => state.selected_transaction, state => state.selected_leg,
  state => state.selected_new, state => state.selected_chat, state => state.cards_rev,
  chatShown,
], (_values, state) => assistantShow(state));

// An AI conversation about an entity or a thread, selected in a lens, on the
// dashboard or through Go to, opens beside what it is about: the panel
// half-open (at full width it stays so) on the Conversation tab, the focus
// where it was. Only a new selection opens it, so a chat closed stays closed,
// or its first link to such an item.
function besideShown({ selected_entity }) {
  const doc = entities.get(selected_entity);
  return isAiConversation(doc) && !isLensConversation(doc) ? selected_entity : null;
}

store.subscribe(besideShown, id => {
  if (!id) return;
  if (store.getState().panel_size !== 'expanded') store.setState({ panel_size: 'chat' });
  selectContextTab('conversation');
});

// A chat in the panel needs none beside it: half-open, the panel goes back
// to its normal width.
store.subscribe(chatShown, shown => {
  if (shown && store.getState().panel_size === 'chat') store.setState({ panel_size: 'normal' });
});

// The cards' Ask buttons are pressed while the chat is open beside them.
store.subscribe(state => state.panel_size, panel_size => {
  for (const btn of document.querySelectorAll('#panel-body [data-cmd="chat"]')) {
    btn.setAttribute('aria-pressed', String(panel_size === 'chat'));
  }
});

store.subscribe([state => state.entities_rev, state => state.vault_state], () => chat.update());
