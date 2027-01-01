// A topic's facts in its header (features/blueprint.js, panel.md#blueprint):
// each its label, its value and a pencil, shown on hover, that edits it in
// place by its type (blueprints.rs): typed in (text, an amount), a date, a
// trip's days (from and to), or picked from a menu (contacts, a calendar, a
// choice). An edit writes the whole block through `set_topic`
// (`setTopic`), if the value changed; empty removes the fact. Its owner is
// one of them, and how it ended, whose day alone can change. While a trip's
// dates aren't set, they show what its sketch says of them, and setting
// them opens Set the dates (features/set-dates.js) instead. The menus of
// calendars and contacts serve New and Sources too.

import { newEl, pressable } from '../core/dom.js';
import {
  DATE_FORMAT, DAY_MONTH, SHORT_MONTH_YEAR, amountText, compareText, dayStart, daysBetween, parseAmount,
  parseDate,
} from '../core/format.js';
import { t } from '../core/text.js';
import { entities, parseContact, topics } from '../model/entities.js';
import { factsOf, withFact, withOwner } from '../model/blueprint.js';
import { idDocumentType, idDocumentState, idDocumentsOf } from '../model/id-documents.js';
import { editEntity, setTopic } from '../model/structure.js';
import { daysText, tripEndOf } from '../model/trip.js';
import { fieldInput, nameFields, penButton } from '../ui/field.js';
import { iconEl } from '../ui/icons.js';
import { showMenu } from '../ui/menu.js';
import { contactChip, entityChip, linkTarget } from './chips.js';
import { openSetDates } from './set-dates.js';
import { calendarMenu } from './panel/event-fields.js';

// The facts that are picked or dates: changed by a click on their value,
// with no pen (ui.md#the-pen).
const PICKED = new Set(['contacts', 'calendar', 'choice', 'date', 'days']);

// The fact `fact` (`factsOf`) of the topic `id`, its block `topic`, as
// the header shows it; `meta` a note after its value (what the budget has
// booked). A text or an amount is changed by its pen, a pick or a date by
// a click on its value, a chip's name in it still opening what it names.
// Read-only while the host can't write the topic.
// A write starts from the block as the host last pushed it (`blockOf`): a
// fact being edited outlives the write of the one before it.
export function factEl(fact, { id, topic, writable }, meta = null) {
  const el = newEl('div', 'bp__fact');
  const value = newEl('span', 'bp__value');
  el.append(newEl('span', 'label', fact.label), value);
  const save = next => {
    if (JSON.stringify(next ?? null) === JSON.stringify(fact.value ?? null)) return;
    const block = blockOf(id, topic);
    if (fact.part === 'ended') return next && editEntity(id, { ended: { as: 'gone', ...block.ended, on: next } });
    if (fact.part === 'owner') return setTopic(id, withOwner(block, next));
    if (fact.type === 'days' && block.sketch && parseDate(next?.to) > parseDate(next?.from)) return openSetDates(id, next);
    setTopic(id, withFact(block, fact.name, next));
  };
  const picked = PICKED.has(fact.type);
  const show = () => {
    value.replaceChildren(...valueParts(fact, topic), ...(meta ? [newEl('span', 'meta', meta)] : []));
    if (!writable || picked) return;
    const pen = penButton(t('facts.change', { label: fact.label }), () => edit(fact, value, pen, save, show));
    pen.dataset.focusKey = `fact:${fact.name}`;
    value.append(pen);
  };
  if (writable && picked) {
    pressable(value);
    value.classList.add('bp__value--picked');
    value.title = t('facts.change', { label: fact.label });
    value.addEventListener('click', e => {
      if (e.target.closest('.chip__name') || value.querySelector('.bp__edit')) return;
      edit(fact, value, value, save, show);
    });
  }
  show();
  return el;
}

const blockOf = (id, topic) => topics.get(id)?.topic ?? topic;

// "+ Fact" after the topic `id`'s facts: a fact the blueprint doesn't
// name, its name and its value typed in, as a record's + Field
// (features/panel/details.js); Enter writes it as text (`withFact`), Esc
// drops it. A name the topic has a fact of already isn't written: the
// fact is edited by its own pencil.
export function newFactEl({ id, topic }) {
  const el = newEl('div', 'bp__add-fact');
  const add = newEl('button', 'tool label', t('facts.add'));
  add.type = 'button';
  add.dataset.focusKey = 'fact-new';
  add.addEventListener('click', () => {
    const name = fieldInput('text', 'fact-new:name', '', 'form-input');
    name.placeholder = t('facts.name');
    nameFields(name.placeholder, [name]);
    const value = fieldInput('text', 'fact-new:value', '', 'form-input');
    value.placeholder = t('facts.value');
    nameFields(value.placeholder, [value]);
    const line = newEl('span', 'bp__new-fact');
    line.append(name, value);
    add.replaceWith(line);
    name.focus();
    const done = write => {
      const block = blockOf(id, topic);
      const known = new Set(factsOf(block).map(fact => fact.name));
      const key = name.value.trim();
      if (write && known.has(key)) {
        name.setAttribute('aria-invalid', 'true');
        name.title = t('facts.exists', { name: key });
        return;
      }
      line.replaceWith(add);
      if (write && key && value.value.trim()) setTopic(id, withFact(block, key, value.value.trim()));
    };
    for (const input of [name, value]) {
      input.addEventListener('keydown', e => {
        e.stopPropagation();
        if (e.key === 'Enter') done(true);
        else if (e.key === 'Escape') done(false);
      });
    }
  });
  el.append(add);
  return el;
}

// ----------------------------------------------------------------------------
// What a fact's value shows: a dash while it has none, but for open days what
// the topic's sketch says of them. A fact's value as its row says it, as
// text: a chip's words, a trip's days with their nights.
export function factText(fact, topic) {
  return valueParts(fact, topic).map(part => (typeof part === 'string' ? part : part.textContent)).join(' ');
}

function valueParts(fact, topic) {
  const { type, value } = fact;
  if (value == null || value === '' || (Array.isArray(value) && !value.length)) {
    return (type === 'days' && openParts(topic.sketch)) || [newEl('span', 'meta', '\u2014')];
  }
  if (type === 'date') return [DATE_FORMAT.format(parseDate(String(value)))];
  if (type === 'amount') return [amountText(Number(value))];
  if (type === 'days') return daysParts(value);
  if (type === 'contacts' && fact.name === 'travelers') {
    return [].concat(value).map(ref => travelerChip(String(ref), tripEndOf(topic)));
  }
  if (type === 'contacts') return [].concat(value).map(ref => contactChip(String(ref)));
  if (type === 'calendar') {
    const calendar = entities.get(String(value));
    return [calendar ? entityChip(calendar.doc_id, calendar.title || t('untitled')) : String(value)];
  }
  const named = typeof value === 'string' && value.startsWith('@') ? linkTarget(value.slice(1)) : null;
  if (named) return [entityChip(value.slice(1), named.title || t('untitled'))];
  return [typeof value === 'object' ? JSON.stringify(value) : String(value)];
}

// A traveler of a trip as a chip: with ID documents, their state against
// the trip's last day `until` -- a check, or a warning when one runs out
// before -- and each in its tooltip ("Passport, to 04/30/2031").
function travelerChip(ref, until) {
  const chip = contactChip(ref);
  const planned = idDocumentsOf(ref);
  if (!planned?.items.length) return chip;
  const states = planned.items.map(item => idDocumentState(item, until));
  chip.title = planned.items.map((item, i) => {
    const expiry = states[i].expiry;
    return expiry ? t('facts.id_to', { type: idDocumentType(item.type), date: DATE_FORMAT.format(expiry) }) : idDocumentType(item.type);
  }).join(' \u00b7 ');
  const short = states.some(state => state.short);
  chip.append(iconEl(short ? '#i-warning' : '#i-checkmark', short ? 'chip__state is-short' : 'chip__state'));
  return chip;
}

// A trip's days: from and to with their weekdays, the nights and how far
// off they are.
function daysParts(days) {
  const from = parseDate(days?.from);
  const to = parseDate(days?.to);
  if (!from || !to) return [String(days?.from ?? days)];
  const ahead = daysBetween(dayStart(new Date()), from);
  const meta = [t('trip.nights', { n: daysBetween(from, to) }), ahead > 0 ? t('facts.in_days', { n: ahead }) : null];
  return [daysText(days), newEl('span', 'meta', meta.filter(Boolean).join(' \u00b7 '))];
}

// A trip's days while they are open (vault.md#topic): the window its
// sketch falls within ("Aug 2028" for a whole month) and how long it takes;
// none if the sketch says neither.
function openParts(sketch) {
  const from = parseDate(sketch?.window?.from);
  const to = parseDate(sketch?.window?.to);
  const n = sketch?.nights;
  const nights = n == null ? null
    : typeof n === 'number' ? t('trip.nights', { n }) : t('facts.nights_text', { nights: String(n).replace('-', '\u2013') });
  const window = from && to ? windowText(from, to) : null;
  if (!window && !nights) return null;
  const meta = [window && nights, t('facts.not_set')].filter(Boolean).join(' \u00b7 ');
  return [window ?? nights, newEl('span', 'meta', meta)];
}

function windowText(from, to) {
  const last = new Date(from.getFullYear(), from.getMonth() + 1, 0);
  const wholeMonth = from.getDate() === 1 && daysBetween(last, to) === 0;
  return wholeMonth ? SHORT_MONTH_YEAR.format(from) : `${DAY_MONTH.format(from)} \u2013 ${DATE_FORMAT.format(to)}`;
}

// ----------------------------------------------------------------------------
// Edit `fact` in `value` (its pencil `anchor`): a menu for what is picked,
// inputs in place for what is typed. `save(next)` writes it, `show()` puts
// the value back.
function edit(fact, value, anchor, save, show) {
  const { type } = fact;
  if (type === 'contacts') return pickContacts(fact, anchor, save);
  if (type === 'calendar') return pickCalendar(fact, anchor, save);
  if (type === 'choice') return pickChoice(fact, anchor, save);
  if (type === 'days') {
    const days = fact.value ?? {};
    const from = input('date', days.from ?? '', t('props.from'));
    const to = input('date', days.to ?? '', t('props.to'));
    return editInPlace(value, [from, to],
      () => (from.value || to.value ? { from: from.value, to: to.value } : null), save, show);
  }
  if (type === 'date') {
    const day = input('date', fact.value ? String(fact.value).slice(0, 10) : '', fact.label);
    return editInPlace(value, [day], () => day.value || null, save, show);
  }
  const text = input('text', fact.value == null ? '' : type === 'amount' ? amountText(Number(fact.value)) : String(fact.value), fact.label);
  return editInPlace(value, [text], () => {
    const typed = text.value.trim();
    if (type !== 'amount' || !typed) return typed || null;
    return parseAmount(typed) ?? fact.value;
  }, save, show);
}

function input(type, value, label) {
  const el = newEl('input', 'form-input bp__input');
  el.type = type;
  el.value = value;
  el.setAttribute('aria-label', label);
  if (type === 'text') el.placeholder = label;
  return el;
}

// Inputs in place of the value: Enter, or the focus leaving them, writes
// what `read()` gives; Esc puts the value back.
function editInPlace(value, inputs, read, save, show) {
  const group = newEl('span', 'bp__edit');
  group.append(...inputs);
  value.replaceChildren(group);
  inputs[0].focus();
  let done = false;
  const end = write => {
    if (done) return;
    done = true;
    if (write) save(read());
    show();
  };
  group.addEventListener('click', e => e.stopPropagation());
  group.addEventListener('keydown', e => {
    e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      end(true);
    } else if (e.key === 'Escape') {
      end(false);
    }
  });
  group.addEventListener('focusout', e => {
    if (!group.contains(e.relatedTarget)) end(true);
  });
}

// ----------------------------------------------------------------------------
// The vault's contacts to tick, and a name typed that the vault has none for.
function pickContacts(fact, anchor, save) {
  const refs = [].concat(fact.value ?? []).map(String);
  const toggle = ref => save(refs.includes(ref) ? refs.filter(r => r !== ref) : [...refs, ref]);
  const items = [
    ...refs.filter(ref => !parseContact(ref).id)
      .map(ref => ({ label: parseContact(ref).name, checked: true, run: () => toggle(ref) })),
    ...vaultContacts().map(doc => ({
      label: doc.title || t('untitled'), checked: refs.includes(`@${doc.doc_id}`), run: () => toggle(`@${doc.doc_id}`),
    })),
  ];
  showMenu(anchor, items, {
    head: fact.label,
    filter: { placeholder: t('facts.filter_contacts'), extra: text => [{ label: t('facts.add_named', { name: text }), run: () => toggle(text) }] },
  });
}

// The vault's contacts at `anchor`, to pick one of (`onPick('@id')`) or
// nobody (null), `current` ticked (a name the vault has no contact for too);
// `make(name)`: a name typed that no contact has is offered as a new one.
export function contactMenu(anchor, current, onPick, head, { make } = {}) {
  const named = current && !parseContact(current).id ? [{ label: parseContact(current).name, checked: true, run: () => {} }] : [];
  showMenu(anchor, [
    { label: t('facts.nobody'), checked: !current, run: () => onPick(null) },
    ...named,
    ...vaultContacts().map(doc => ({
      label: doc.title || t('untitled'), checked: current === `@${doc.doc_id}`, run: () => onPick(`@${doc.doc_id}`),
    })),
  ], { head, filter: { placeholder: t('facts.filter_contacts'), extra: name => newContact(name, make) } });
}

function newContact(name, make) {
  const known = vaultContacts().some(doc => (doc.title || '').toLowerCase() === name.toLowerCase());
  return make && !known ? [{ label: t('facts.new_contact', { name }), checked: false, run: () => make(name) }] : [];
}

function vaultContacts() {
  return [...entities.values()].filter(doc => doc.kind === 'contact')
    .sort((a, b) => compareText(a.title || '', b.title || ''));
}

function pickCalendar(fact, anchor, save) {
  calendarMenu(anchor, fact.value, save, fact.label, { writable: true });
}

// A choice's values to pick one of, or none.
function pickChoice(fact, anchor, save) {
  showMenu(anchor, [
    { label: t('watch.none'), checked: !fact.value, run: () => save(null) },
    ...(fact.choices ?? []).map(choice => ({ label: choice, checked: fact.value === choice, run: () => save(choice) })),
  ], { head: fact.label });
}
