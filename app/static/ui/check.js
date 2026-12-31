// A check (the `check` component): a small box that switches something on or
// off, or ticks a row. Its mark is drawn by the CSS while it is pressed. A
// real checkbox takes the class `check` and looks the same.

import { newEl, titled } from '../core/dom.js';

// A check that calls `onToggle` on a click (null: one that is always on);
// `setCheck` shows its state.
export function checkButton(onToggle) {
  const check = newEl('button', 'check');
  check.type = 'button';
  check.addEventListener('click', onToggle);
  return check;
}

// Show `check` as `on`, its tooltip and name `title` (left as they are
// without one).
export function setCheck(check, on, title = null) {
  check.setAttribute('aria-pressed', String(on));
  if (title) titled(check, title);
}

// A check and a note of what holds now, which switches it too:
// `fill(on, name, note)`.
export function noteCheck(onToggle) {
  const el = newEl('label', 'check-label');
  const check = checkButton(onToggle);
  const noteEl = newEl('span', 'note');
  el.append(check, noteEl);
  const fill = (on, name, note) => {
    setCheck(check, !!on, name);
    noteEl.textContent = note;
  };
  return { el, fill };
}
