// The segmented control (the `seg` component), a named group of buttons: what
// is beside it names it for the eye alone.

import { newEl } from '../core/dom.js';
import { iconEl } from './icons.js';

// The segmented control `name` of `options` ([value, label, { title,
// disabled, icon }?]):
// `current` is pressed, a click on another option calls `onPick(value)`;
// `disabled` turns them all off (while a request runs). An option with an
// icon shows it in place of its label, which is its tooltip (`seg--icons`).
// A page that keeps it presses another with `setSeg`.
const segValues = new WeakMap(); // a seg -> its options' values

function segEl(name) {
  const seg = newEl('span', 'seg');
  seg.setAttribute('role', 'group');
  seg.setAttribute('aria-label', name);
  return seg;
}

export function accSeg(name, options, current, onPick, disabled = false) {
  const seg = segEl(name);
  segValues.set(seg, options.map(([value]) => value));
  for (const [value, label, extra = {}] of options) {
    const option = newEl('button', '', extra.icon ? undefined : label);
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

// Press the option of `seg` (an `accSeg`) whose value is `current`; with
// `disabled`, enable or disable all its options.
export function setSeg(seg, current, disabled = undefined) {
  segValues.get(seg).forEach((value, i) => {
    const option = seg.children[i];
    option.setAttribute('aria-pressed', String(value === current));
    if (disabled !== undefined) option.disabled = disabled;
  });
}

// ----------------------------------------------------------------------------
// The segmented control `seg` of `options` (as `accSeg` took them), its
// buttons named `<key>:<value>`: found again once their block is drawn anew
// (`drawRows`, ui/field.js), and by Settings' palette entries.
export function keyedSeg(seg, options, key) {
  [...seg.children].forEach((option, i) => { option.dataset.focusKey = `${key}:${options[i][0]}`; });
  return seg;
}

// ----------------------------------------------------------------------------
// The segmented control `name` of `options` ([value, label]) any of which are
// pressed, `current` their values: a click presses or releases one and
// calls `onPick(values)`, but leaves one pressed at least.
export function accSegMany(name, options, current, onPick) {
  const seg = segEl(name);
  for (const [value, label] of options) {
    const option = newEl('button', '', label);
    const on = current.includes(value);
    option.type = 'button';
    option.setAttribute('aria-pressed', String(on));
    option.addEventListener('click', () => {
      const next = on ? current.filter(v => v !== value) : [...current, value];
      if (next.length) onPick(next);
    });
    seg.append(option);
  }
  return seg;
}
