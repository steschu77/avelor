// A button that asks by itself, without a dialog: the first click arms it
// (`data-armed`, filled red; `armedText` as its label, beside the icon on
// an icon button), a second one runs `run`. It disarms after 3 s, when the
// pointer leaves it, or once it has run; while aria-disabled it does
// nothing. One button is armed at a time, page-wide. A block drawn anew on
// a change (the panel's) names the button by `key`: the one drawn again
// with the armed button's key comes back armed; a page that keeps its
// button needs none. The card's delete, the trash's, the Workspace pages'
// Disconnect and Remove, Fetch email and Import scans replacing text, a
// transaction's Not a transfer, Import of a file whose keys it drops.

import { newEl } from '../core/dom.js';

let armed = null; // { key, button, restore, timer } of the armed button

function disarm() {
  if (!armed) return;
  clearTimeout(armed.timer);
  armed.restore();
  armed = null;
}

export function armedButton(button, armedText, run, key = null) {
  // an icon button shows its sprite icon (ui/icons.js), no text
  const icon = Boolean(button.querySelector(':scope > .icon'));
  const word = icon ? newEl('span', 'label', armedText) : null;
  let shown = null; // the name or label to come back to
  const arm = () => {
    button.setAttribute('data-armed', '');
    if (icon) {
      shown = button.getAttribute('aria-label');
      button.append(word);
      button.setAttribute('aria-label', armedText);
    } else {
      shown = button.textContent;
      button.textContent = armedText;
    }
  };
  const restore = () => {
    button.removeAttribute('data-armed');
    if (!icon) {
      button.textContent = shown;
      return;
    }
    word.remove();
    if (shown === null) button.removeAttribute('aria-label');
    else button.setAttribute('aria-label', shown);
  };

  if (key !== null && armed?.key === key) {
    arm();
    Object.assign(armed, { button, restore });
  }
  button.addEventListener('mouseleave', () => {
    if (armed?.button === button) disarm();
  });
  button.addEventListener('click', () => {
    if (button.getAttribute('aria-disabled') === 'true') return;
    if (armed?.button === button) {
      disarm();
      run();
      return;
    }
    disarm();
    arm();
    armed = { key, button, restore, timer: setTimeout(disarm, 3000) };
  });
}
