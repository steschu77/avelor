// The Assistant lens (ui.md#assistant-lens): a chat
// (features/assistant/chat.js) about nothing in particular, over the whole
// vault, with the conversations linked to nothing; those about an entity or
// a thread are the panel's (features/assistant/assistant.js). Such a
// conversation selected anywhere shows here (`selectDocument`,
// features/selection.js), its own card in the panel.

import { $ } from '../../core/dom.js';
import { registerAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { assistantConversations, entities, isUnlinkedConversation } from '../../model/entities.js';
import { store } from '../../model/state.js';
import { createChat } from '../assistant/chat.js';
import { selectLens } from '../selection.js';
import { invalidateLenses, registerLens } from './registry.js';

const lensEl = $('lens-assistant');
const scopeEl = $('assistant-scope');
const chat = createChat(lensEl, { wholeVault: true, onSwitch: switched });

// The conversation shown at first is the newest, once the vault is read,
// unless one was picked or begun meanwhile; another vault starts anew.
let picked = false;
store.subscribe(state => state.vault_state, vault_state => {
  if (vault_state === 'indexing') {
    picked = false;
    chat.openChat(null);
  }
  invalidateLenses('assistant');
});

function renderAssistantLens() {
  if (!picked && store.getState().vault_state === 'open') {
    picked = true;
    if (!chat.begun()) chat.openChat(assistantConversations(null)[0]?.doc_id ?? null);
  }
  chat.update();
}

// The head's note, while the lens is shown; shown again, the chat is at its
// end, the focus in its input.
function showLens(selected_lens) {
  const shown = selected_lens === 'assistant';
  scopeEl.hidden = !shown;
  if (!shown) return;
  chat.scrollToEnd();
  chat.focus({ preventScroll: true });
}

// The user picked the conversation `id`, or a new one (null): if the panel
// shows the card of one of the lens's conversations, it is this one's now.
function switched(id) {
  picked = true;
  const { selected_entity } = store.getState();
  if (selected_entity !== id && isUnlinkedConversation(entities.get(selected_entity))) {
    store.setState({ selected_entity: id, selected_thread: null });
  }
}

// The lens with the conversation `id`, or a new one (the dashboard's + New
// conversation, Go to's, the Ask of such a conversation's card).
registerAction({
  id: 'chat.in_lens', title: t('chat.new_conversation'),
  run: (id = null) => {
    selectLens('assistant');
    if (id) chat.show(null, id);
    else chat.openChat(null);
    switched(id);
    chat.focus({ preventScroll: true });
  },
});

registerLens('assistant', lensEl, renderAssistantLens);
store.subscribe(state => state.selected_lens, showLens);
store.subscribe(state => state.selected_entity, id => {
  if (isUnlinkedConversation(entities.get(id))) chat.show(null, id);
});
