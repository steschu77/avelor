// Who an entry names: the vault's contacts by their keys, and the contacts a
// ContactRef, an address, an IBAN or a link finds -- by `@id`, by an address or
// an IBAN it holds, by a link, or by a name equal to its title (trimmed, case
// ignored). In a mail the address decides; an address, an IBAN or a title two
// contacts share names neither.

import { addedBy, aliases, entities } from './entities.js';
import { linkedIds } from './links.js';
import { store } from './state.js';

// The text of `entry`, an email, a phone or an address of a contact: a text
// alone or `{ value, label }` (vault.md#contact).
export const entryText = entry => entry?.value ?? entry;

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
export function contactNamed(index, ref) {
  const id = /^@(.+)$/.exec(ref)?.[1];
  if (id) return index.byId.get(id) ?? null;
  const address = /<([^<>]+)>\s*$/.exec(ref)?.[1] ?? (ADDRESS.test(ref.trim()) ? ref : null);
  if (address) return index.byAddress.get(nameKey(address)) ?? null;
  return index.byTitle.get(nameKey(ref)) ?? null;
}

// The contact the ContactRef `ref` names, or null.
export function contactOf(ref) {
  return ref ? contactNamed(contactIndex(), String(ref)) : null;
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
    const doc = ref ? contactNamed(index, String(ref)) : null;
    if (doc) named.add(doc);
  }
  for (const doc of [index.byIban.get(ibanKey(iban)), ...links.map(id => index.byId.get(id))]) if (doc) named.add(doc);
  return named;
}

let found = new WeakMap(); // an entity or a transaction -> the contacts it names
let index = null;
let indexRev = null; // the `entities_rev` both were made for

function namedOnce(entry, findNamed) {
  const { entities_rev } = store.getState();
  if (indexRev !== entities_rev) {
    index = contactIndex();
    found = new WeakMap();
    indexRev = entities_rev;
  }
  if (!found.has(entry)) found.set(entry, findNamed(index));
  return found.get(entry);
}

// The contacts (a Set of entities, not to be changed) the entity `doc` names,
// and those the transaction `transaction` does.
export const namedIn = doc => namedOnce(doc, index => {
  const named = namedBy(index, refsOf(doc), null, doc.linked_to ?? []);
  named.delete(doc);
  return named;
});
export const namedInTransaction = transaction => namedOnce(transaction, index => (
  namedBy(index, [transaction.sender, transaction.receiver], transaction.iban, linkedIds(transaction))));
