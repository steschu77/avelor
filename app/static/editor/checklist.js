// A checklist's boxes (editor.md#checklists): a list item's is an <input>,
// first in the item or in its first paragraph (markdown.md#dom-contract).

import { ROOT_BLOCK_TAGS } from './tags.js';

export function boxOf(li) {
  return li.querySelector(':scope > input, :scope > p:first-child > input');
}

// The markdown is written from the attribute, which a click leaves as it is.
export function setTicked(box, on) {
  box.checked = on;
  box.toggleAttribute('checked', on);
}

export function createBox(ticked) {
  const box = document.createElement('input');
  box.type = 'checkbox';
  setTicked(box, ticked);
  return box;
}

export function addBox(li, ticked = false) {
  const box = createBox(ticked);
  (li.firstChild?.tagName === 'P' ? li.firstChild : li).prepend(box);
  keepLine(box);
  return box;
}

// With nothing beside it, `box` gets a <br> to put the caret at.
export function keepLine(box) {
  while (box.nextSibling?.nodeType === Node.TEXT_NODE && box.nextSibling.data === '') box.nextSibling.remove();
  const next = box.nextSibling;
  if (!next || ROOT_BLOCK_TAGS.includes(next.tagName)) box.after(document.createElement('br'));
}

// The boxes in `editor` after an edit: one for an item, before its text, and
// none elsewhere. `ticks`: a click ticks them; `keys`: Tab reaches them.
export function settleBoxes(editor, { ticks, keys }) {
  for (const box of editor.querySelectorAll('input')) {
    const li = box.closest('li');
    if (!li || boxOf(li) !== box) {
      box.remove();
      continue;
    }
    if (box.previousSibling) box.parentNode.prepend(box);
    box.disabled = !ticks;
    box.tabIndex = keys ? 0 : -1;
  }
}
