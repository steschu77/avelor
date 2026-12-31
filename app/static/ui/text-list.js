// A list of texts as a field (panel.md#contact-fields): a contact's emails,
// phones and addresses, a list's items. Each is typed in; Enter adds an
// empty one after it, Backspace in an empty one removes it, x removes one,
// + adds one at the end. `write(values)` gets the whole list, empty ones
// left out, once a value changed or one went; an empty one added waits to
// be typed in. A contact's each have a label too, picked from a menu or
// typed in its box: such a value is `{ value, label }`, without a label its
// text (vault.md#contact); other keys it has stay with it. Each can have Copy.

import { newEl, titled } from '../core/dom.js';
import { t } from '../core/text.js';
import { copyButton } from './clipboard.js';
import { iconEl } from './icons.js';
import { showMenu } from './menu.js';

// `label` in words, one of `labels` or as it was typed.
export function labelWord(label, labels) {
  return labels.find(([one]) => one === label)?.[1] ?? label;
}

// `value` of the list as a row to edit, and the row as a value again.
function rowOf(value) {
  const { value: text, label = null, ...own } = typeof value === 'object' ? value : { value };
  return { text, label, own };
}

function valueOf({ text, label, own = {} }) {
  const entry = { value: text.trim(), ...(label && { label }), ...own };
  return Object.keys(entry).length > 1 ? entry : entry.value;
}

// `values` as such a field, each input named `name`; `key` finds its inputs again once their block
// is drawn anew (`${key}:${index}`), `type` and `placeholder` are each
// input's; `labels`, `[label, its word]` each, are those offered; `copy`:
// with Copy.
export function textListField(name, values, key, write, { type = 'text', placeholder = '', labels = null, copy = false } = {}) {
  const field = newEl('span', 'text-list');
  const rows = values.map(rowOf);
  const commit = () => write(rows.filter(({ text }) => text.trim()).map(valueOf));
  const add = newEl('button', 'tool label', t('list.add'));
  add.type = 'button';
  add.dataset.focusKey = `${key}:add`;
  add.addEventListener('click', () => {
    rows.push({ text: '', label: null });
    render(rows.length - 1);
  });

  function render(focus = null) {
    field.replaceChildren(...rows.map(item), add);
    if (focus !== null) field.querySelectorAll('input')[focus]?.focus();
  }

  function item(row, i) {
    const el = newEl('span', 'text-list__item');
    const input = newEl('input', 'form-input');
    input.type = type;
    input.placeholder = placeholder;
    input.setAttribute('aria-label', name);
    input.value = row.text;
    input.dataset.focusKey = `${key}:${i}`;
    input.addEventListener('change', () => {
      row.text = input.value;
      commit();
    });
    input.addEventListener('keydown', e => {
      if (e.key === 'Enter' && !e.ctrlKey) {
        e.preventDefault();
        row.text = input.value;
        commit();
        rows.splice(i + 1, 0, { text: '', label: null });
        render(i + 1);
      } else if (e.key === 'Backspace' && !input.value) {
        e.preventDefault();
        rows.splice(i, 1);
        commit();
        render(Math.max(0, i - 1));
      }
    });
    const remove = newEl('button', 'tool text-list__remove');
    remove.type = 'button';
    remove.append(iconEl('#i-dismiss'));
    titled(remove, t('list.remove'));
    remove.addEventListener('click', () => {
      rows.splice(i, 1);
      commit();
      render();
    });
    el.append(input, ...(copy ? [copyButton(() => input.value)] : []), remove, ...(labels ? [labelButton(row, i)] : []));
    return el;
  }

  function labelButton(row, i) {
    const button = newEl('button', 'tool label text-list__label', row.label ? labelWord(row.label, labels) : t('contact_label.add'));
    button.type = 'button';
    button.classList.toggle('is-empty', !row.label);
    button.dataset.focusKey = `${key}:label:${i}`;
    button.setAttribute('aria-haspopup', 'menu');
    button.addEventListener('click', e => {
      e.stopPropagation();
      const pick = label => {
        row.label = label;
        commit();
        render();
      };
      const own = row.label && !labels.some(([label]) => label === row.label) ? [[row.label, row.label]] : [];
      const isOffered = text => [...labels, ...own].some(([, word]) => word.toLowerCase() === text.toLowerCase());
      showMenu(button, [
        ...[...labels, ...own].map(([label, word]) => ({ label: word, checked: label === row.label, run: () => pick(label) })),
        { label: t('contact_label.none'), checked: !row.label, separator: true, run: () => pick(null) },
      ], {
        filter: {
          placeholder: t('contact_label.filter'),
          extra: text => (isOffered(text) ? [] : [{ label: t('contact_label.use', { label: text }), checked: false, run: () => pick(text) }]),
        },
      });
    });
    return button;
  }

  render();
  return field;
}
