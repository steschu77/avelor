// People (ui.md#people, vault.md#contact): the contacts, each in its
// circle, and the entries that name one (model/named.js), which the People lens
// counts.

import { compareText, parseDate } from '../core/format.js';
import { fit, prepare } from '../core/match.js';
import { t } from '../core/text.js';
import { statementFilter, transactionMatches } from './bank.js';
import { entities, inTopics, topicsOf } from './entities.js';
import { lensFilter, matchesFilter } from './filter.js';
import { contactIndex, contactNamed, entryText, namedIn, namedInTransaction } from './named.js';
import { NO_FILTER } from './state.js';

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

// Whether the words typed (`wordsOf`, core/match.js) find a contact, the
// vault's or one of Google's (model/contacts-import.js): in its name, what
// they are called, an email or a phone. No words find every one.
export function contactFits(words, { title, contact }) {
  if (!words.length) return true;
  const { called, email = [], phone = [] } = contact ?? {};
  const also = [called, ...email.map(entryText), ...phone.map(entryText)].filter(Boolean).map(String);
  return fit(words, prepare(title ?? '', also)) > 0;
}

// ----------------------------------------------------------------------------
// Each entry of `filter` with the contacts it names:
// `visit(named, { doc, transaction, date })`. A transaction is an entry
// (`doc` its statement), in a topic through its links
// (`transactionMatches`); its statement isn't. A contact is no entry of
// its own.
function eachEntry(filter, visit) {
  const ofStatements = statementFilter(filter);
  for (const doc of entities.values()) {
    if (doc.statement) {
      if (!matchesFilter(doc, ofStatements)) continue;
      for (const transaction of doc.statement.transactions ?? []) {
        if (!transactionMatches(transaction, filter)) continue;
        visit(namedInTransaction(transaction), { doc, transaction, date: dated(parseDate(transaction.date)) });
      }
    } else if (matchesFilter(doc, filter)) {
      visit(namedIn(doc), { doc, transaction: null, date: dated(doc.date) });
    }
  }
}

const dated = date => (date && !isNaN(date) ? date : null);

// The entries of `filter` that name each contact:
// `Map(id -> { n, latest })`, `latest` the date of the newest, null while
// none has one.
export function entriesOfContacts(filter = lensFilter()) {
  const found = new Map();
  eachEntry(filter, (named, { date }) => {
    for (const doc of named) {
      const entry = found.get(doc.doc_id) ?? { n: 0, latest: null };
      entry.n++;
      if (date && !(entry.latest >= date)) entry.latest = date;
      found.set(doc.doc_id, entry);
    }
  });
  return found;
}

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
    .filter(({ contact }) => contact?.type !== 'org' && contact?.org && contactNamed(index, String(contact.org))?.doc_id === id)
    .sort((a, b) => compareText(a.title ?? '', b.title ?? ''));
}

// Whether the contact `doc` shows under `filter`: one without a topic
// always, one with topics where it is in any picked; one without labels
// always, one with labels where it carries every label picked; the sources
// and the words as for any entity.
export function contactInScope(doc, filter = lensFilter()) {
  const own = topicsOf(doc);
  if (own.length && !inTopics(own, filter.topics)) return false;
  const labels = doc.labels ?? [];
  if (labels.length && !filter.labels.every(label => labels.includes(label))) return false;
  return matchesFilter(doc, { ...filter, topics: [], labels: [] });
}
