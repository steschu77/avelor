// The Assistant lens (ui.md#assistant-lens): a chat
// (features/assistant/chat.js) about the project picked in the sidebar,
// with the conversations linked to it, else about nothing in particular,
// over the whole vault, with those linked to nothing; those about an entity
// or a thread are the panel's (features/assistant/assistant.js). One of the
// lens's selected anywhere shows here (`selectDocument`,
// features/selection.js), its own card in the panel.

import { $ } from '../../core/dom.js';
import { registerAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { assistantConversations, entities, isLensConversation, projectScope } from '../../model/entities.js';
import { setSelection } from '../../model/selection.js';
import { store } from '../../model/state.js';
import { createChat } from '../assistant/chat.js';
import { selectLens, showItsLens } from '../selection.js';
import { invalidateLenses, registerLens } from './registry.js';

const lensEl = $('lens-assistant');
const scopeEl = $('assistant-scope');
const chat = createChat(lensEl, { inLens: true, onSwitch: switched });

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
    if (!chat.begun()) chat.openChat(assistantConversations(projectScope())[0]?.doc_id ?? null);
  }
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
  if (selected_entity !== id && isLensConversation(entities.get(selected_entity))) {
    setSelection({ selected_entity: id, selected_thread: null });
  }
}

// The lens with the conversation `id`, or a new one about the project picked
// or nothing (the dashboard's + New conversation, Go to's, the Ask of such a
// conversation's card).
registerAction({
  id: 'chat.in_lens', title: t('chat.new_conversation'),
  run: (id = null) => {
    if (id) {
      showItsLens(entities.get(id));
      chat.show(projectScope(), id);
    } else {
      selectLens('assistant');
      chat.openChat(null);
    }
    switched(id);
    chat.focus({ preventScroll: true });
  },
});

registerLens('assistant', lensEl, renderAssistantLens);
store.subscribe(projectScope, project => {
  chat.show(project);
  scopeEl.textContent = project ? t('assistant.this_project') : t('assistant.whole_vault');
});
store.subscribe(state => state.selected_lens, selected_lens => { scopeEl.hidden = selected_lens !== 'assistant'; });
store.subscribe(state => state.selected_lens, showLens);
// One of another project was selected in another lens, which stays.
store.subscribe(state => state.selected_entity, id => {
  const doc = entities.get(id);
  if (isLensConversation(doc) && (doc.linked_to ?? null) === projectScope()) chat.show(projectScope(), id);
});
