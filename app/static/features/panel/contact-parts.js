// What the vault holds of a contact, as parts of its card before its toolbar
// (panel.md#contact-parts): People, the persons whose organization it is;
// Next, the coming events that name it; In the vault, every entry that does,
// counted by kind, and the newest few. Each is there while it has something,
// whatever the filter shows (`entriesOf`, model/people.js).

import { timeNow } from '../../core/clock.js';
import { newEl } from '../../core/dom.js';
import { TIME_FORMAT, WEEKDAY, addDays, dayStart, shortDate } from '../../core/format.js';
import { t } from '../../core/text.js';
import { eventsBetween } from '../../model/calendar.js';
import { pairOf, transactionName } from '../../model/bank.js';
import { entriesOf, peopleOf } from '../../model/people.js';
import { faceEl } from '../../ui/face.js';
import { KIND_ICONS, iconEl } from '../../ui/icons.js';
import { linkedRow } from '../linked.js';
import { selectById, selectTransaction } from '../selection.js';
import { registerCardBlock } from './panel.js';

const SHOWN = 3; // of the coming events and of the newest entries
const DAYS_AHEAD = 366;

// The kinds counted, in their order, with their icon and how many in words;
// the others together after them.
const COUNTED = [
  ['email', KIND_ICONS.email.icon, n => t('count.emails', { n })],
  ['message', KIND_ICONS.message.icon, n => t('count.messages', { n })],
  ['event', KIND_ICONS.event.icon, n => t('count.events', { n })],
  ['task', KIND_ICONS.task.icon, n => t('count.tasks', { n })],
  ['document', KIND_ICONS.document.icon, n => t('count.documents', { n })],
  ['transaction', KIND_ICONS.statement.icon, n => t('count.payments', { n })],
  ['conversation', KIND_ICONS.conversation.icon, n => t('count.conversations', { n })],
];

function kindOf({ doc, transaction }) {
  if (transaction) return 'transaction';
  return doc.email ? 'email' : doc.kind;
}

registerCardBlock('parts', 'contact-parts', doc => {
  if (!doc?.contact) return null;
  const entries = entriesOf(doc.doc_id);
  const parts = [peoplePart(doc), nextPart(entries), vaultPart(entries)].filter(Boolean);
  return parts.length ? parts : null;
});

function partEl(title, note, ...rows) {
  const part = newEl('div', 'pane-section pane-section--ruled card-part');
  const head = newEl('div', 'card-part__head');
  head.append(newEl('span', 'label', title), ...(note ? [newEl('span', 'meta', note)] : []));
  part.append(head, ...rows);
  return part;
}

// `row` with its name found again once the part is drawn anew
// (`drawRows`, ui/field.js).
function refocused(row, part, id) {
  row.querySelector('.linked__name').dataset.focusKey = `contact-${part}:${id}`;
  return row;
}

// ----------------------------------------------------------------------------
// The persons of the organization `doc`: the face, the name and the role.
function peoplePart(doc) {
  const people = doc.contact.type === 'org' ? peopleOf(doc.doc_id) : [];
  return people.length ? partEl(t('contact_parts.people'), null, ...people.map(personRow)) : null;
}

function personRow(person) {
  const row = newEl('div', 'list-row linked__row');
  const name = newEl('button', 'row-title linked__name', person.title || t('untitled'));
  name.type = 'button';
  name.title = t('linked.show_it');
  name.addEventListener('click', () => selectById(person.doc_id));
  row.append(faceEl(person), name, newEl('span', 'meta', person.contact.role ?? ''));
  return refocused(row, 'person', person.doc_id);
}

// The events of `entries` that are on or come within a year, a recurring one
// by its next occurrence.
function nextPart(entries) {
  const now = timeNow();
  const events = entries.map(({ doc }) => doc).filter(doc => doc.event && doc.date && doc.event.status !== 'cancelled');
  const seen = new Set();
  const coming = eventsBetween(now, addDays(dayStart(now), DAYS_AHEAD), events)
    .filter(event => !seen.has(event.doc_id) && seen.add(event.doc_id)).slice(0, SHOWN);
  return coming.length ? partEl(t('contact_parts.next'), null, ...coming.map(eventRow)) : null;
}

function eventRow(event) {
  const when = [WEEKDAY.format(event.date), shortDate(event.date), ...(event.all_day ? [] : [TIME_FORMAT.format(event.date)])];
  return refocused(linkedRow(event.doc_id, { label: event.title || null, meta: newEl('span', 'meta', when.join(' ')) }), 'next', event.doc_id);
}

// How many `entries` there are of each kind, and the newest that aren't
// still to come.
function vaultPart(entries) {
  if (!entries.length) return null;
  const kinds = newEl('div', 'contact-parts__kinds');
  const left = new Map();
  for (const entry of entries) left.set(kindOf(entry), (left.get(kindOf(entry)) ?? 0) + 1);
  const add = (icon, text) => {
    const kind = newEl('span', 'meta contact-parts__kind', text);
    if (icon) kind.prepend(iconEl(icon));
    kinds.append(kind);
  };
  for (const [kind, icon, words] of COUNTED) {
    if (left.has(kind)) add(icon, words(left.get(kind)));
    left.delete(kind);
  }
  const others = [...left.values()].reduce((sum, n) => sum + n, 0);
  if (others) add(null, t('count.others', { n: others }));
  const now = timeNow();
  const newest = entries.filter(({ date }) => date && date <= now).slice(0, SHOWN);
  return partEl(t('contact_parts.in_the_vault'), t('count.entries', { n: entries.length }), kinds, ...newest.map(entryRow));
}

function entryRow({ doc, transaction, date }) {
  const row = linkedRow(doc.doc_id, {
    meta: newEl('span', 'meta', shortDate(date)),
    ...(transaction && {
      label: transactionName(transaction, pairOf(transaction)),
      onPick: () => selectTransaction(doc.doc_id, transaction.id),
    }),
  });
  return refocused(row, 'entry', transaction?.id ?? doc.doc_id);
}
