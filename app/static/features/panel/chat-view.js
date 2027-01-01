// The panel's chat view (panel.md#the-chat-view): a conversation with the
// assistant about topics or nothing, or a new one (`selected_chat`), under the
// head of its card (`renderChatHead`, features/panel/panel.js); not one about
// nothing in the Assistant lens, which shows it. A topic's Ask (`askAbout`)
// and + New conversation (`newConversation`).

import { runAction } from '../../core/actions.js';
import { $ } from '../../core/dom.js';
import { assistantConversations, entities, isOwnChat, topicHere } from '../../model/entities.js';
import { setSelection } from '../../model/selection.js';
import { store } from '../../model/state.js';
import { createChat } from '../assistant/chat.js';
import { selectDocument } from '../selection.js';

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

// The topic the conversation `doc` is shown with: the one shown or picked if it
// is about that, else the first it is about, or none (null).
function itsTopic(doc) {
  const linked = doc.linked_to ?? [];
  return linked.includes(topicHere()) ? topicHere() : linked[0] ?? null;
}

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
  newAbout(about);
}

function newAbout(topic) {
  about = topic;
  selectNewChat(store.getState().panel_size === 'closed' ? { panel_size: 'normal' } : {});
  chat.focus({ preventScroll: true });
}

// The topic's Ask: its newest conversation about no entry, or a new one.
export function askAbout(topic) {
  const newest = assistantConversations(topic).find(isOwnChat);
  if (!newest) return newAbout(topic);
  selectDocument(newest.doc_id);
  chat.focus({ preventScroll: true });
}

// + New conversation: about the topic shown or picked, else about nothing, in the
// Assistant lens.
export function newConversation() {
  const topic = topicHere();
  if (topic) newAbout(topic);
  else runAction('chat.in_lens');
}

store.subscribe([state => state.entities_rev, state => state.vault_state], () => chat.update());
store.subscribe(state => state.panel_size, () => chat.shown());
