// The assistant in the panel (assistant.md#conversations): the chat
// (features/assistant/chat.js) about what the panel shows, in its context
// column (expanded or half-open), the Conversation tab
// (features/context.js). A card's Ask opens it beside the card
// (`toggleCardChat`). A conversation about a topic or nothing is the
// Assistant lens's (features/lenses/assistant.js): with nothing shown, the
// tab says to select something.

import { $ } from '../../core/dom.js';
import { registerAction, runAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { store, vaultOpen } from '../../model/state.js';
import { entities, isAiConversation, isLensConversation } from '../../model/entities.js';
import { coveredMode, dayShows } from '../../model/selection.js';
import { registerContextTab, selectContextTab } from '../context.js';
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
    item = isLensConversation(doc) ? null : doc.linked_to[0];
  }
  if (doc?.imported === false) item = null;
  chatEl.hidden = !item;
  noneEl.hidden = !!item;
  if (item) {
    chat.show(item, open);
    chat.shown();
  }
}

// A new conversation about what is shown, beside it; with nothing shown or
// in the Assistant lens, one there, about the topic picked if one is.
registerAction({
  id: 'chat.new', group: 'assistant', title: t('chat.new_conversation'), icon: '#i-chat', also: t('chat.also'),
  when: vaultOpen,
  run: () => {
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
  state => state.selected_new, state => state.cards_rev,
], (_values, state) => assistantShow(state));

// An AI conversation about an entity or a thread, selected in a lens, on the
// dashboard or through Go to, opens beside what it is about: the panel
// half-open (at full width it stays so) on the Conversation tab, the focus
// where it was. Only a new selection opens it, so a chat closed stays closed.
store.subscribe(state => state.selected_entity, id => {
  const doc = entities.get(id);
  if (!isAiConversation(doc) || isLensConversation(doc)) return;
  if (store.getState().panel_size !== 'expanded') store.setState({ panel_size: 'chat' });
  selectContextTab('conversation');
});

// The cards' Ask buttons are pressed while the chat is open beside them.
store.subscribe(state => state.panel_size, panel_size => {
  for (const btn of document.querySelectorAll('#panel-body [data-cmd="chat"]')) {
    btn.setAttribute('aria-pressed', String(panel_size === 'chat'));
  }
});

store.subscribe([state => state.entities_rev, state => state.vault_state], () => chat.update());
