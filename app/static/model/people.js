// People (ui.md#people, vault.md#contact): the contacts, each in its
// circle, and the entries that name one -- by `@id`, by an address or an
// IBAN it holds, by a link, or by a name equal to its title (trimmed, case
// ignored). In a mail the address decides; an address, an IBAN or a title
// two contacts share names neither. The People lens counts by it, and
// `contactOf` finds a ContactRef's contact by it.

import { compareText, parseDate } from '../core/format.js';
import { fit, prepare } from '../core/match.js';
import { t } from '../core/text.js';
import { transactionInTopic } from './bank.js';
import { NO_TOPIC, addedBy, aliases, entities, matchesFilter, topicsOf } from './entities.js';
import { linkedIds } from './links.js';
import { store } from './state.js';

// The circles, closest to the household first, in words and what each
// holds; a contact without one is known.
export const CIRCLES = [
  ['household', t('circle.household'), t('circle.household_title')],
  ['close', t('circle.close'), t('circle.close_title')],
  ['known', t('circle.known'), t('circle.known_title')],
  ['other', t('circle.other'), t('circle.other_title')],
];

export function circleOf(doc) {
  return doc.contact?.circle ?? 'known';
}

// A contact's type in words, which its card's head names.
export function contactTypeName(doc) {
  return doc.contact?.type === 'org' ? t('contact_type.org') : t('contact_type.person');
}

// The text of `entry`, an email, a phone or an address of a contact: a text
// alone or `{ value, label }` (vault.md#contact).
export const entryText = entry => entry?.value ?? entry;

// Whether the words typed (`wordsOf`, core/match.js) find a contact, the
// vault's or one of Google's (model/contacts-import.js): in its name, what
// they are called, an email or a phone. No words find every one.
export function contactFits(words, { title, contact }) {
  if (!words.length) return true;
  const { called, email = [], phone = [] } = contact ?? {};
  const also = [called, ...email.map(entryText), ...phone.map(entryText)].filter(Boolean).map(String);
  return fit(words, prepare(title ?? '', also)) > 0;
}

const nameKey = name => String(name ?? '').trim().toLowerCase() || null;
const ibanKey = iban => String(iban ?? '').replace(/\s+/g, '').toUpperCase() || null;
const ADDRESS = /^[^\s@<>]+@[^\s@<>]+$/;

// A phone number as its digits, with a + for one written with its country
// code, by + or 00: "0049 40 555-0129" is "+49405550129".
export function phoneKey(phone) {
  const text = String(phone ?? '').trim();
  const digits = text.replace(/\D/g, '');
  if (!digits) return null;
  if (text.startsWith('+')) return `+${digits}`;
  return digits.startsWith('00') ? `+${digits.slice(2)}` : digits;
}

// The vault's contacts by id (a merged contact's too), address, phone, IBAN
// and title; a key two contacts share is kept as null, so it finds
// neither.
export function contactIndex() {
  const index = { byId: new Map(), byAddress: new Map(), byPhone: new Map(), byIban: new Map(), byTitle: new Map() };
  const put = (map, key, doc) => {
    if (key) map.set(key, map.has(key) && map.get(key) !== doc ? null : doc);
  };
  for (const doc of entities.values()) {
    if (doc.kind !== 'contact') continue;
    index.byId.set(doc.doc_id, doc);
    for (const address of doc.contact?.email ?? []) put(index.byAddress, nameKey(entryText(address)), doc);
    for (const phone of doc.contact?.phone ?? []) put(index.byPhone, phoneKey(entryText(phone)), doc);
    put(index.byIban, ibanKey(doc.contact?.iban), doc);
    put(index.byTitle, nameKey(doc.title), doc);
  }
  for (const [alias, kept] of aliases) {
    if (!entities.has(alias) && index.byId.has(kept)) index.byId.set(alias, index.byId.get(kept));
  }
  return index;
}

// The contact the ContactRef `ref` names in `index`, or null.
function find(index, ref) {
  const id = /^@(.+)$/.exec(ref)?.[1];
  if (id) return index.byId.get(id) ?? null;
  const address = /<([^<>]+)>\s*$/.exec(ref)?.[1] ?? (ADDRESS.test(ref.trim()) ? ref : null);
  if (address) return index.byAddress.get(nameKey(address)) ?? null;
  return index.byTitle.get(nameKey(ref)) ?? null;
}

// The contact the ContactRef `ref` names, or null.
export function contactOf(ref) {
  return ref ? find(contactIndex(), String(ref)) : null;
}

// The ContactRefs `doc` names people by: a mail's addresses, a message's
// sender and recipient, a document's author, a task's assignee, an
// event's guests, whose work a calendar is, a bank account's holder, a
// recurring payment's party, a chat's senders, who added it.
function refsOf(doc) {
  const mail = doc.email ?? {};
  return [
    mail.from, ...[].concat(mail.to ?? [], mail.cc ?? [], mail.bcc ?? []),
    doc.message?.sender, doc.message?.recipient, doc.document?.author, doc.task?.assignee,
    ...(doc.event?.guests ?? []), doc.calendar?.['work-of'], doc['bank-account']?.holder,
    doc['recurring-payment']?.party, ...(doc.conversation?.messages ?? []).map(message => message.sender),
    addedBy(doc),
  ];
}

// The contacts an entry names, each once: by its `refs`, its `iban` and
// its `links`.
function namedBy(index, refs, iban, links) {
  const named = new Set();
  for (const ref of refs) {
    const doc = ref ? find(index, String(ref)) : null;
    if (doc) named.add(doc);
  }
  for (const doc of [index.byIban.get(ibanKey(iban)), ...links.map(id => index.byId.get(id))]) if (doc) named.add(doc);
  return named;
}

// ----------------------------------------------------------------------------
// Each entry of the vault panel's filter `state` with the contacts it names:
// `visit(named, { doc, transaction, date })`. A transaction is an entry
// (`doc` its statement), in a topic through its links
// (`transactionInTopic`); its statement isn't. A contact is no entry of
// its own.
function eachEntry(state, visit) {
  const index = contactIndex();
  const statements = state.selected_topic ? { ...state, selected_topic: null } : state;
  for (const doc of entities.values()) {
    if (doc.statement) {
      if (!matchesFilter(doc, statements)) continue;
      for (const transaction of doc.statement.transactions ?? []) {
        if (!transactionInTopic(transaction, state.selected_topic)) continue;
        const named = namedBy(index, [transaction.sender, transaction.receiver], transaction.iban, linkedIds(transaction));
        visit(named, { doc, transaction, date: dated(parseDate(transaction.date)) });
      }
    } else if (matchesFilter(doc, state)) {
      const named = namedBy(index, refsOf(doc), null, doc.linked_to ?? []);
      named.delete(doc);
      visit(named, { doc, transaction: null, date: dated(doc.date) });
    }
  }
}

const dated = date => (date && !isNaN(date) ? date : null);

// The entries of the filter `state` that name each contact:
// `Map(id -> { n, latest })`, `latest` the date of the newest, null while
// none has one.
export function entriesOfContacts(state = store.getState()) {
  const found = new Map();
  eachEntry(state, (named, { date }) => {
    for (const doc of named) {
      const entry = found.get(doc.doc_id) ?? { n: 0, latest: null };
      entry.n++;
      if (date && !(entry.latest >= date)) entry.latest = date;
      found.set(doc.doc_id, entry);
    }
  });
  return found;
}

const NO_FILTER = { selected_topic: null, selected_source: null, selected_labels: [], word_filter: null };

// The entries of the whole vault that name the contact `id`, the newest
// first, those without a date last: `{ doc, transaction, date }` each.
export function entriesOf(id) {
  const contact = entities.get(id);
  const entries = [];
  eachEntry(NO_FILTER, (named, entry) => {
    if (named.has(contact)) entries.push(entry);
  });
  return entries.sort((a, b) => (b.date ?? -Infinity) - (a.date ?? -Infinity));
}

// The persons whose organization is the contact `id`, by name.
export function peopleOf(id) {
  const index = contactIndex();
  return [...index.byId.values()]
    .filter(({ contact }) => contact?.type !== 'org' && contact?.org && find(index, String(contact.org))?.doc_id === id)
    .sort((a, b) => compareText(a.title ?? '', b.title ?? ''));
}

// Whether the contact `doc` shows in the vault panel's filter `state`:
// under a topic, one without a topic or in it; under No topic, one
// without; one without labels always, one with labels where it carries
// every label picked; the source and the words as for any entity.
export function contactInScope(doc, state = store.getState()) {
  const own = topicsOf(doc);
  const topic = state.selected_topic;
  if (topic === NO_TOPIC ? own.length : topic && own.length && !own.includes(topic)) return false;
  const labels = doc.labels ?? [];
  if (labels.length && !state.selected_labels.every(label => labels.includes(label))) return false;
  return matchesFilter(doc, { ...state, selected_topic: null, selected_labels: [] });
}
