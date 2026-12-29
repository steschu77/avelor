// Back and forward (ui.md#back-and-forward): their buttons in the top bar,
// their keys and the mouse's two buttons. The places are model/history.js's.

import { $ } from '../core/dom.js';
import { registerAction, runAction, shortcutText } from '../core/actions.js';
import { rpcOn } from '../core/rpc.js';
import { t } from '../core/text.js';
import { canGo, go } from '../model/history.js';
import { store } from '../model/state.js';
import { closeMenu } from '../ui/menu.js';
import { closeVaultArea, openVaultOp } from '../ui/page.js';

function show(step) {
  const page = go(step);
  if (page) openVaultOp(page);
  else if (page === null) closeVaultArea();
}

const WAYS = [
  { id: 'history.back', step: -1, button: $('back-btn'), title: t('history.back'), icon: '#i-arrow-left', shortcut: 'Alt+ArrowLeft', also: t('history.back_also') },
  { id: 'history.forward', step: 1, button: $('forward-btn'), title: t('history.forward'), icon: '#i-arrow-right', shortcut: 'Alt+ArrowRight', also: t('history.forward_also') },
];
for (const { id, step, button, title, icon, shortcut, also } of WAYS) {
  registerAction({ id, group: 'go', title, icon, shortcut, also, when: () => canGo(step), run: () => show(step) });
  button.title = `${title} (${shortcutText(shortcut)})`;
  button.addEventListener('click', () => runAction(id));
}

// Not `disabled`: the focus stays on a button that has come to the end.
store.subscribe([
  state => state.places_rev, state => state.entities_rev, state => state.cards_rev, state => state.vault_expanded,
], () => {
  for (const { step, button } of WAYS) button.setAttribute('aria-disabled', String(!canGo(step)));
});

// ----------------------------------------------------------------------------
// The mouse's buttons, by `MouseEvent.button`: WebView2 gives them to the page,
// and would go through its own history on their release. WebKitGTK doesn't
// tell which button it was: there the host takes them (the `history` event).
function byMouse(step) {
  if (document.querySelector('dialog[open]')) return;
  closeMenu();
  runAction(step < 0 ? 'history.back' : 'history.forward');
}

const STEPS = { 3: -1, 4: 1 };
document.addEventListener('mousedown', e => {
  if (!STEPS[e.button]) return;
  e.preventDefault();
  byMouse(STEPS[e.button]);
});
document.addEventListener('mouseup', e => {
  if (STEPS[e.button]) e.preventDefault();
});
rpcOn('history', ({ step }) => byMouse(step));
