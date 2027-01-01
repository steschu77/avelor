// The Assistant lens (ui.md#assistant-lens): a chat
// (features/assistant/chat.js) about nothing in particular, over the whole
// vault, with the conversations linked to nothing; it follows no filter. Those
// about a topic, an entity or a thread are the panel's
// (features/panel/chat-view.js, features/assistant/assistant.js). One of the
// lens's selected while it shows opens here, its own card in the panel; in
// another lens the panel shows it.

import { $ } from '../../core/dom.js';
import { registerAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { assistantConversations, entities, isLensChat } from '../../model/entities.js';
import { setSelection } from '../../model/selection.js';
import { store } from '../../model/state.js';
import { createChat } from '../assistant/chat.js';
import { selectLens } from '../selection.js';
import { invalidateLenses, registerLens } from './registry.js';

const lensEl = $('lens-assistant');
const chat = createChat(lensEl, { inLens: true, onSwitch: switched });
const openNewest = () => chat.openChat(assistantConversations(null)[0]?.doc_id ?? null);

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
    if (!chat.begun()) openNewest();
  }
  // linked to a topic or an entry meanwhile, it is no longer the lens's
  const shown = entities.get(chat.opened());
  if (shown && !isLensChat(shown)) openNewest();
  chat.update();
}

// Shown again, the chat is at its end, the focus in its input.
function showLens(selected_lens) {
  if (selected_lens !== 'assistant') return;
  chat.scrollToEnd();
  chat.focus({ preventScroll: true });
}

// The user picked the conversation `id`, or a new one (null): if the panel
// shows the card of one of the lens's conversations, it is this one's now.
function switched(id) {
  picked = true;
  const { selected_entity } = store.getState();
  if (selected_entity !== id && isLensChat(entities.get(selected_entity))) {
    setSelection({ selected_entity: id, selected_thread: null });
  }
}

// The lens with its conversation `id`, or a new one (+ New conversation
// without a topic picked, the Ask of such a conversation's card beside the
// lens).
registerAction({
  id: 'chat.in_lens', title: t('chat.new_conversation'),
  run: (id = null) => {
    selectLens('assistant');
    chat.openChat(id);
    switched(id);
    chat.focus({ preventScroll: true });
  },
});

registerLens('assistant', lensEl, renderAssistantLens);
store.subscribe(state => state.selected_lens, showLens);
// One of the lens's selected, in any lens, is the one it shows.
store.subscribe(state => state.selected_entity, id => {
  if (isLensChat(entities.get(id))) chat.show(null, id);
});
