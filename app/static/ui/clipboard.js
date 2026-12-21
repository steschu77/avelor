// A text on the clipboard, and Copy beside a value: a contact's addresses
// and numbers (features/panel/contact-fields.js), its ID documents'.

import { accEl, titled } from '../core/dom.js';
import { t } from '../core/text.js';
import { iconEl } from './icons.js';

// How long Copy says it copied.
export const COPIED_MS = 1500;

// `text` on the clipboard: by the Clipboard API, else (a page it isn't
// offered to) by copying it selected in a textarea out of sight; the focus
// stays where it was.
export async function copyText(text) {
  try {
    await navigator.clipboard.writeText(text);
  } catch {
    const active = document.activeElement;
    const area = accEl('textarea', 'clipboard-area');
    area.value = text;
    document.body.append(area);
    area.select();
    document.execCommand('copy');
    area.remove();
    active?.focus?.({ preventScroll: true });
  }
}

// Copy of what `text()` gives, in a row that shows it (`.text-list__item`).
export function copyButton(text) {
  const button = accEl('button', 'tool text-list__copy');
  button.type = 'button';
  const show = (icon, title) => {
    button.replaceChildren(iconEl(icon));
    titled(button, title);
  };
  show('#i-copy', t('clipboard.copy'));
  button.addEventListener('click', async () => {
    await copyText(text().trim());
    show('#i-checkmark', t('clipboard.copied'));
    setTimeout(() => show('#i-copy', t('clipboard.copy')), COPIED_MS);
  });
  return button;
}
