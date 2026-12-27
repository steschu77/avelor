// The segmented control (the `seg` component), on the Workspace pages
// and in Fetch email.

import { accEl } from '../core/dom.js';
import { iconEl } from './icons.js';

// A segmented control of `options` ([value, label, { title, disabled, icon }?]):
// `current` is pressed, a click on another option calls `onPick(value)`;
// `disabled` turns them all off (while a request runs). An option with an
// icon shows it in place of its label, which is its tooltip (`seg--icons`).
// A page that keeps it presses another with `setSeg`.
const segValues = new WeakMap(); // a seg -> its options' values

export function accSeg(options, current, onPick, disabled = false) {
  const seg = accEl('span', 'seg');
  segValues.set(seg, options.map(([value]) => value));
  for (const [value, label, extra = {}] of options) {
    const option = accEl('button', '', extra.icon ? undefined : label);
    if (extra.icon) {
      option.append(iconEl(extra.icon));
      option.setAttribute('aria-label', label);
      seg.classList.add('seg--icons');
    }
    option.type = 'button';
    option.setAttribute('aria-pressed', String(value === current));
    option.disabled = disabled || !!extra.disabled;
    if (extra.title || extra.icon) option.title = extra.title ?? label;
    option.addEventListener('click', () => {
      if (option.getAttribute('aria-pressed') !== 'true') onPick(value);
    });
    seg.append(option);
  }
  return seg;
}

// Press the option of `seg` whose value is `current`; of an `accSegMany`,
// those whose values `current` lists.
export function setSeg(seg, current) {
  const on = Array.isArray(current) ? value => current.includes(value) : value => value === current;
  if (manyPressed.has(seg)) manyPressed.set(seg, current);
  segValues.get(seg).forEach((value, i) => seg.children[i].setAttribute('aria-pressed', String(on(value))));
}

// ----------------------------------------------------------------------------
// The segmented control `seg` of `options` (as `accSeg` took them), its
// buttons found again by `<key>:<value>` once their block is drawn anew
// (`keepingFocus`, ui/field.js).
export function keyedSeg(seg, options, key) {
  [...seg.children].forEach((option, i) => { option.dataset.focusKey = `${key}:${options[i][0]}`; });
  return seg;
}

// ----------------------------------------------------------------------------
// A segmented control of `options` ([value, label]) any of which are
// pressed, `current` their values: a click presses or releases one and
// calls `onPick(values)`, but leaves one pressed at least.
const manyPressed = new WeakMap(); // an accSegMany -> the values pressed

export function accSegMany(options, current, onPick) {
  const seg = accEl('span', 'seg');
  segValues.set(seg, options.map(([value]) => value));
  manyPressed.set(seg, current);
  for (const [value, label] of options) {
    const option = accEl('button', '', label);
    option.type = 'button';
    option.setAttribute('aria-pressed', String(current.includes(value)));
    option.addEventListener('click', () => {
      const pressed = manyPressed.get(seg);
      const next = pressed.includes(value) ? pressed.filter(v => v !== value) : [...pressed, value];
      if (next.length) onPick(next);
    });
    seg.append(option);
  }
  return seg;
}
