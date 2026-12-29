// A proposal's row: what it writes, ticked or not, with why under it and
// what is told at its end. A list of them is a `ul.proposal`.

import { accEl } from '../core/dom.js';
import { iconEl } from './icons.js';

// `key` finds the box again when the page is drawn anew (ui/page.js);
// `icon`: its symbol; `end`: the elements at the row's end; `onTick`
// hears whether it is ticked now.
export function proposalRow({ key, icon, title, why, end = [], ticked, disabled = false, onTick }) {
  const item = accEl('li');
  const label = accEl('label', 'proposal__row');
  const box = accEl('input', 'check');
  box.type = 'checkbox';
  box.checked = ticked;
  box.disabled = disabled;
  box.dataset.focusKey = key;
  box.addEventListener('change', () => onTick(box.checked));
  const text = accEl('span', 'proposal__text');
  text.append(accEl('span', '', title));
  if (why) text.append(accEl('span', 'proposal__why', why));
  const ends = accEl('span', 'proposal__end');
  ends.append(...end);
  label.append(box, iconEl(icon), text, ends);
  item.append(label);
  return item;
}
