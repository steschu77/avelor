// Importing a file of the vault that isn't Avelor's yet (import.md#notes):
// a line at the top of its card, with Import and what the import drops
// (`import` of its `entity`), or why it can't be imported.

import { newEl } from '../../core/dom.js';
import { newGroup } from '../../core/rpc.js';
import { locale, t } from '../../core/text.js';
import { showError, store } from '../../model/state.js';
import { structureCall } from '../../model/structure.js';
import { informUndoable } from '../../ui/statusbar.js';
import { registerCardBlock } from '../panel/panel.js';

const LIST = new Intl.ListFormat(locale);

// What the import of `doc` does that its reader should know, a line each.
function importNotes({ import: { drops, own, refused }, deletable }) {
  if (refused) return [t('import.note_refused', { why: refused })];
  if (!deletable) return [t('lens.read_only_file')];
  return [
    ...(drops.length ? [t('import.note_drops', { keys: LIST.format(drops) })] : []),
    ...(own ? [t('import.note_own')] : []),
  ];
}

// The card is built anew once the file is an entity, as it can be edited then.
function importNote({ doc_id, title }) {
  const group = newGroup('import');
  structureCall('import_note', { id: doc_id }, () => store.getState(), group).then(reply => {
    if (!reply?.conflict) informUndoable(t('import.note_done', { title }), group);
  }, e => showError(e.message));
}

registerCardBlock('head', 'pane-section pane-section--ruled card-import', doc => {
  if (!doc?.import) return null;
  const head = newEl('div', 'card-import__head');
  const button = newEl('button', 'btn', t('import.note'));
  button.type = 'button';
  button.disabled = Boolean(doc.import.refused) || !doc.deletable;
  button.addEventListener('click', () => importNote(doc));
  head.append(newEl('span', 'label', t('import.note_yet')), button);
  return [head, ...importNotes(doc).map(text => newEl('div', 'meta', text))];
});
