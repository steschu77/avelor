// A lens row's files (ui.md#documents): the paper clip of an entry with
// attachments, then the symbol of the file a document stands for (its
// original). Only signs: a click on one is a click on the row.

import { newEl } from '../../core/dom.js';
import { fileSize } from '../../core/format.js';
import { t } from '../../core/text.js';
import { attachmentsOf } from '../../model/links.js';
import { fileIcon, iconEl } from '../../ui/icons.js';

const shown = new WeakMap(); // a row's `filesCell` -> what its signs say

// The row's place for them, right after its title.
export const filesCell = () => newEl('span', 'row-files');

// Show in `cell` the attachments of `docs` (the row's entity, or a thread's
// members) and `original`, if the row's entity has one. Called on every
// render: an attachment comes and goes without its email changing.
export function showFiles(cell, docs, original) {
  const count = docs.reduce((sum, doc) => sum + attachmentsOf(doc.doc_id).length, 0);
  const name = original ? original.name ?? original.file ?? '' : '';
  const says = [];
  if (count) says.push(['#i-attach', t('email.count.attachments', { n: count })]);
  if (original) says.push([fileIcon(name), original.size != null ? `${name} \u00b7 ${fileSize(original.size)}` : name]);
  const key = says.flat().join('\n');
  if ((shown.get(cell) ?? '') === key) return;
  shown.set(cell, key);
  cell.replaceChildren(...says.map(([icon, title]) => {
    const sign = newEl('span', 'row-files__sign');
    sign.setAttribute('role', 'img');
    sign.setAttribute('aria-label', title);
    sign.title = title;
    sign.append(iconEl(icon));
    return sign;
  }));
}
