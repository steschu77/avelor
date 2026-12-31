// The panel's chat view (panel.md#the-chat-view): a conversation with the
// assistant about topics or nothing, selected in any lens but the
// Assistant's, or a new one (`selected_chat`), under the head of its card
// (`renderChatHead`, features/panel/panel.js).

import { $ } from '../../core/dom.js';
import { entities } from '../../model/entities.js';
import { setSelection } from '../../model/selection.js';
import { store } from '../../model/state.js';
import { createChat } from '../assistant/chat.js';
import { itsTopic } from '../selection.js';

const chat = createChat($('panel-chat'), {
  inLens: true,
  headed: true,
  onSwitch: id => (id ? setSelection({ selected_entity: id }) : selectNewChat()),
  // unless something else was selected since it was sent
  onBegun: id => {
    if (store.getState().selected_chat !== null) setSelection({ selected_entity: id });
  },
});
let about = null; // the topic the chat shown is about, or null

// Show the conversation `id`, or a new one (null) about `topic` or nothing
// (null), once the view is on screen.
export function showPanelChat(id, topic) {
  about = id ? itsTopic(entities.get(id)) : topic;
  chat.show(about, id);
  chat.shown();
}

function selectNewChat(also) {
  setSelection({ selected_entity: null, selected_thread: null, selected_chat: about ?? '' }, also);
}

// A new conversation about what the one shown is about, in its place, the
// focus in its input.
export function newPanelChat() {
  selectNewChat(store.getState().panel_size === 'closed' ? { panel_size: 'normal' } : {});
  chat.focus({ preventScroll: true });
}

store.subscribe([state => state.entities_rev, state => state.vault_state], () => chat.update());
store.subscribe(state => state.panel_size, () => chat.shown());
