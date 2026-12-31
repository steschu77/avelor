// The editors' toolbar, cloned from index.html's template for a card's
// editor (features/panel/panel.js) and the project description
// (features/header.js); a tool button with a label (`toolButton`).

import { $, newEl } from '../core/dom.js';
import { shortcutText } from '../core/actions.js';
import { EDITOR_KEYS } from '../editor/editor.js';
import { iconEl } from './icons.js';

// Clones the shared toolbar markup (index.html #editor-toolbar-template),
// so each editor (a card's, the project description's) gets its own live
// set of buttons rather than sharing one DOM node across instances; a
// button whose command has a key says it. Returns a detached element -- the
// caller appends it wherever the editor needs it.
export function createEditorToolbar() {
  const template = $('editor-toolbar-template');
  const toolbar = template.content.firstElementChild.cloneNode(true);
  for (const { command, shortcut } of EDITOR_KEYS) {
    toolbar.querySelector(`[data-cmd="${command}"]`).title += ` (${shortcutText(shortcut)})`;
  }
  toolbar.hidden = false;
  return toolbar;
}

// A tool button labelled `label`, `title` its tooltip (none if empty),
// `icon` an icon before the label: `run(btn)` on a click.
export function toolButton(label, title, run, icon = '', key = null) {
  const btn = newEl('button', 'tool label', label);
  btn.type = 'button';
  if (title) btn.title = title;
  if (icon) btn.prepend(iconEl(icon));
  if (key) btn.dataset.focusKey = key;
  btn.addEventListener('click', () => run(btn));
  return btn;
}
