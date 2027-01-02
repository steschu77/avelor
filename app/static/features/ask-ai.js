// Whether AI may help, asked on the way in (ui.md#ai-question): between the
// first screen and the app, in the place of what was shown there, the AI offer
// with Not now as a full answer (features/workspace/ai-offer.js). There is no
// vault yet, so Back and Esc lead back with nothing made; the answer is kept
// until the vault is open. The store's `asking` keeps the first screen up
// meanwhile: 'ai' while it is asked, 'vault' while the vault is made or opened.

import { registerAction, runAction } from '../core/actions.js';
import { newEl } from '../core/dom.js';
import { t } from '../core/text.js';
import { showError, store } from '../model/state.js';
import { setAccountError } from './workspace/accounts.js';
import { aiOffer, setUpAi } from './workspace/ai-offer.js';

let page = null; // the question's element, until the vault is open

// For the first screen; null if it isn't asked.
export const aiQuestion = () => page;

// Back to what was shown before, or on into the app.
export function endAsking() {
  page = null;
  store.setState({ asking: null });
}

// Ask, while `n` files wait, then call `go(enter)`, which makes or opens the
// vault, and `endAsking` if it can't; once the vault is open, `enter(step)`
// stores the answer and runs `step` in the app.
export function askAi(go, n = 0) {
  const asked = newEl('div', 'start__page start__question');
  const onTheWay = answer => {
    if (page !== asked) return; // Back was pressed while a key was checked
    for (const el of asked.querySelectorAll('button, input')) el.disabled = true;
    store.setState({ asking: 'vault' });
    go(step => enter(answer, step));
  };
  const back = newEl('button', 'btn', t('folder.back'));
  back.type = 'button';
  back.addEventListener('click', endAsking);
  const head = newEl('div', 'start__back');
  head.append(back, n ? newEl('span', 'page-text', t('start.files_wait', { n })) : newEl('span', 'label', t('welcome.title')));
  asked.append(head, aiOffer({ onTheWay }).el);
  page = asked;
  store.setState({ asking: 'ai' });
  // Not an answer, which the ring would make look chosen.
  const title = asked.querySelector('h1');
  title.tabIndex = -1;
  title.focus({ preventScroll: true });
}

async function enter(answer, step) {
  const { account, error } = answer ? await setUpAi(answer) : {};
  endAsking();
  step();
  if (!error) return;
  if (account) setAccountError({ account, message: error });
  else showError(error);
  runAction('models.open', account);
}

registerAction({
  id: 'ask_ai.back', shortcut: 'Escape', run: endAsking,
  when: () => store.getState().asking === 'ai' && document.body.hasAttribute('data-start'),
});

// Another vault was opened instead, from a page shown in its place.
store.subscribe(state => state.vault_path, () => {
  if (store.getState().asking === 'ai') endAsking();
});
