// Undo and redo (saving.md#undo), by their keys or from Go to; the host
// says what it did in the status bar (the `notice` event). Each is sent as
// a structural edit (`structureCall`) and ends as one does, the selection
// kept. In a field or an editor the keys are its own.

import { registerAction, shortcutOf } from '../core/actions.js';
import { typing } from '../core/dom.js';
import { t } from '../core/text.js';
import { store, vaultOpen } from '../model/state.js';
import { structureCall } from '../model/structure.js';
import { leaveEditModes } from './header.js';

function replay(cmd) {
  leaveEditModes();
  structureCall(cmd, {}, () => store.getState());
}

registerAction({
  id: 'undo', group: 'edit', title: t('undo.undo'), icon: '#i-arrow-undo',
  shortcut: 'Ctrl+Z', outsideFields: true,
  when: vaultOpen,
  run: () => replay('undo'),
});
registerAction({
  id: 'redo', group: 'edit', title: t('undo.redo'), icon: '#i-arrow-undo',
  shortcut: ['Ctrl+Y', 'Ctrl+Shift+Z'], outsideFields: true,
  when: vaultOpen,
  run: () => replay('redo'),
});

// A field's or an editor's own undo and redo: WebKitGTK binds no key to
// them, WebView2 does; run here, they work alike in both.
const IN_FIELDS = { 'Ctrl+Z': 'undo', 'Ctrl+Y': 'redo', 'Ctrl+Shift+Z': 'redo' };
document.addEventListener('keydown', e => {
  const command = IN_FIELDS[shortcutOf(e)];
  if (!command || e.defaultPrevented || e.isComposing || !typing()) return;
  e.preventDefault();
  document.execCommand(command);
});
