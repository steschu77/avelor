// Shortcuts drawn as their keys, in Go to and on the pages.

import { shortcutKeys } from '../core/actions.js';
import { newEl } from '../core/dom.js';
import { t } from '../core/text.js';

// Shortcuts as their keys, each drawn as one.
export function keysEl(shortcuts) {
  const el = newEl('span', 'keys');
  shortcuts.forEach((shortcut, i) => {
    if (i) el.append(newEl('span', 'meta', t('palette.or')));
    el.append(...shortcutKeys(shortcut).map(key => newEl('kbd', 'key', key)));
  });
  return el;
}
