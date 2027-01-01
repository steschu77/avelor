// Import contacts (ui.md#contacts-import, accounts.md#contacts): Google's
// contacts as `contacts_read` gives them, reviewed against the vault's. A
// contact is matched on exact keys only, in this order: the Google id an
// earlier import kept, an email, a phone (`phoneKey`, also in Google's
// E.164 form); a key two of the vault's contacts share finds neither, and
// a title alone is only offered. Google's contacts sharing an email or a
// phone are one; those without a name are left out. A row waits while
// Google's version of it wasn't reviewed (`seen`) and it has something for
// the vault; the others were reviewed before (accounts.md#contacts).

import { compareText } from '../core/format.js';
import { contactIndex, contactOf, entryText, phoneKey } from './named.js';
import { CIRCLES } from './people.js';

const ENTRIES = ['email', 'phone', 'address'];
const FIELDS = ['called', 'org', 'role', 'birthday'];
const ORDER = CIRCLES.map(([circle]) => circle);

const lower = text => String(text ?? '').trim().toLowerCase();
const entryKey = (field, entry) => (field === 'phone' ? phoneKey(entryText(entry)) : lower(entryText(entry)) || null);

// The keys of `person`'s phone `entry`: as written, and in E.164.
function phoneKeys(person, entry) {
  const e164 = person.e164?.[entryText(entry)];
  return [phoneKey(entryText(entry)), phoneKey(e164)].filter(Boolean);
}

// The keys `person` is known by: its emails and its phones.
function keysOf(person) {
  const contact = person.contact ?? {};
  return [
    ...(contact.email ?? []).map(entry => entryKey('email', entry)),
    ...(contact.phone ?? []).flatMap(entry => phoneKeys(person, entry)),
  ].filter(Boolean);
}

// `people` in groups of those sharing a key, the groups and their members
// in the order Google lists them.
function grouped(people) {
  const parent = people.map((_, i) => i);
  const root = i => (parent[i] === i ? i : (parent[i] = root(parent[i])));
  const first = new Map();
  people.forEach((person, i) => {
    for (const key of keysOf(person)) {
      if (first.has(key)) parent[root(i)] = root(first.get(key));
      else first.set(key, i);
    }
  });
  const groups = new Map();
  people.forEach((person, i) => {
    const r = root(i);
    if (!groups.has(r)) groups.set(r, []);
    groups.get(r).push(person);
  });
  return [...groups.values()];
}

// `entries` of `field`, each once by its key, the first kept.
function unique(field, entries) {
  const seen = new Set();
  return entries.filter(entry => {
    const key = entryKey(field, entry);
    if (!key || seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

// One contact of a group: the one an earlier import wrote, else the first,
// with the others' entries and what it lacks; `twins` the others.
function joined(group) {
  const base = group.find(person => person.in_vault) ?? group[0];
  const twins = group.filter(person => person !== base);
  if (!twins.length) return { ...base, twins };
  const all = [base, ...twins];
  const seen = all.every(person => person.seen);
  const contact = { ...base.contact };
  for (const field of ENTRIES) {
    const entries = unique(field, all.flatMap(person => person.contact?.[field] ?? []));
    if (entries.length) contact[field] = entries;
  }
  for (const field of FIELDS) {
    const value = all.map(person => person.contact?.[field]).find(Boolean);
    if (value) contact[field] = value;
  }
  return {
    ...base,
    contact,
    twins,
    text: all.map(person => person.text).find(Boolean) ?? '',
    labels: [...new Set(all.flatMap(person => person.labels ?? []))],
    e164: Object.assign({}, ...all.map(person => person.e164)),
    photo: all.map(person => person.photo).find(Boolean) ?? null,
    birthday_without_year: !contact.birthday && all.some(person => person.birthday_without_year),
    seen,
  };
}

// The vault's contact `person` is, and what found it: `google` (an earlier
// import), `email` or `phone` (the entry, `key`), or `name` alone.
function matchOf(person, index) {
  const linked = person.in_vault && index.byId.get(person.in_vault);
  if (linked) return { doc: linked, by: 'google' };
  for (const entry of person.contact?.email ?? []) {
    const doc = index.byAddress.get(entryKey('email', entry));
    if (doc) return { doc, by: 'email', key: entryText(entry) };
  }
  for (const entry of person.contact?.phone ?? []) {
    const doc = phoneKeys(person, entry).map(key => index.byPhone.get(key)).find(Boolean);
    if (doc) return { doc, by: 'phone', key: entryText(entry) };
  }
  const doc = index.byTitle.get(lower(person.title));
  return doc ? { doc, by: 'name' } : null;
}

// The name of a contact's organization, a ContactRef.
export function orgName(ref) {
  return ref && String(ref).startsWith('@') ? contactOf(ref)?.title ?? ref : ref;
}

// What `person` adds to the vault's contact `doc`, and where it says
// otherwise: `adds`, each `{ field, entry }` for an email, a phone or an
// address the vault lacks, else `{ field, value }` of one of `fields`;
// `differs`, each `{ field, vault, google }`, the title or a field. Merge
// contacts compares two of the vault's (model/contacts-merge.js).
export function compared(doc, person, fields = FIELDS) {
  const mine = doc.contact ?? {};
  const theirs = person.contact ?? {};
  const adds = [];
  const differs = [];
  if (lower(doc.title) !== lower(person.title)) differs.push({ field: 'title', vault: doc.title, google: person.title });
  for (const field of ENTRIES) {
    const known = new Set((mine[field] ?? []).map(entry => entryKey(field, entry)));
    for (const entry of theirs[field] ?? []) {
      const keys = field === 'phone' ? phoneKeys(person, entry) : [entryKey(field, entry)];
      if (!keys.some(key => known.has(key))) adds.push({ field, entry });
    }
  }
  for (const field of fields) {
    const google = theirs[field];
    if (!google) continue;
    const vault = field === 'org' ? orgName(mine.org) : mine[field];
    if (!vault) adds.push({ field, value: google });
    else if (lower(vault) !== lower(google)) differs.push({ field, vault, google });
  }
  return { adds, differs };
}

// ----------------------------------------------------------------------------
// The review of `read`, `contacts_read`'s answer, against the vault:
// - `matches`, Google's contacts already in the vault, by the vault's
//   title, those the same as the vault last:
//   `{ person, doc, by, key, adds, differs, same }`, Google's photo among
//   the adds of a contact without one;
// - `news`, the others, by title: `{ person }`;
// - `nameless`, Google's contacts without a name;
// - `twins`, the contacts above that were several in Google.
// A person is Google's contact, with `twins`, the others it joined.
export function reviewOf(read) {
  const index = contactIndex();
  const people = read.people.filter(person => person.title.trim());
  const nameless = read.people.filter(person => !person.title.trim());
  const matches = [];
  const news = [];
  for (const person of grouped(people).map(joined)) {
    const match = matchOf(person, index);
    if (!match) {
      news.push({ person, waits: !person.seen });
      continue;
    }
    const { adds, differs } = compared(match.doc, person);
    if (person.photo && !match.doc.contact?.photo) adds.push({ field: 'photo' });
    const same = !adds.length && !differs.length;
    matches.push({ person, ...match, adds, differs, same, waits: !person.seen && !same });
  }
  matches.sort((a, b) => a.same - b.same || compareText(a.doc.title, b.doc.title));
  news.sort((a, b) => compareText(a.person.title, b.person.title));
  const twins = [...matches, ...news].filter(row => row.person.twins.length).map(row => row.person);
  const matched = new Set(matches.map(row => row.doc.doc_id));
  // Not one a contact of Google's matches, nor an alias: that names the
  // contact it was merged into, whose links these aren't.
  const gone = (read.gone ?? []).flatMap(({ id }) => {
    const doc = index.byId.get(id);
    return doc?.doc_id === id && !matched.has(id) ? [{ doc, gone: true }] : [];
  });
  gone.sort((a, b) => compareText(a.doc.title, b.doc.title));
  const seen = Object.fromEntries(read.people.map(person => [person.resource, person.etag]));
  return { matches, news, nameless, twins, gone, seen };
}

// How many rows of the review of `read` wait: new or changed in Google
// since they were reviewed, or deleted in Google.
export function waitingCount(read) {
  const review = reviewOf(read);
  return [...review.matches, ...review.news].filter(row => row.waits).length + review.gone.length;
}

// Whether a row of the review is ticked by default: one that waits, a
// match found by more than its name or a new contact; never one deleted
// in Google, which is kept unless ticked.
export function tickedFirst(row) {
  if (row.gone || !row.waits) return false;
  return row.doc ? row.by !== 'name' : true;
}

// The circle of a contact in `labels`: the closest of theirs in `circles`
// (each label's, else `known`), or `noLabel` without any.
export function circleOfLabels(labels, circles, noLabel) {
  if (!labels.length) return noLabel ?? 'known';
  const each = labels.map(label => ORDER.indexOf(circles[label] ?? 'known'));
  return ORDER[Math.min(...each)];
}

// The labels the new contacts of `review` are in, by name, each with how
// many: `[{ label, n }]`, `label` null for those without one.
export function labelsOfNews(review) {
  const counts = new Map();
  for (const { person } of review.news) {
    for (const label of person.labels.length ? person.labels : [null]) counts.set(label, (counts.get(label) ?? 0) + 1);
  }
  const named = [...counts.keys()].filter(label => label !== null).sort(compareText);
  const rows = named.map(label => ({ label, n: counts.get(label) }));
  return counts.has(null) ? [...rows, { label: null, n: counts.get(null) }] : rows;
}

// What `contacts_import` sends for `review` of the account `account`, as
// the user chose (`choice`):
// - `circles` (by label) and `noLabel`, for all of `labels`, Google's;
// - `ticked(row)`, whether a row is written; one deleted in Google goes to
//   the trash, else loses its link;
// - `circle(row)`, a new contact's circle;
// - `google(row)`, the fields of a match whose value is Google's.
// Every contact of the read counts as reviewed, taken or not.
export function importOf(account, review, labels, choice) {
  const circles = Object.fromEntries(labels.map(label => [label, choice.circles[label] ?? 'known']));
  const create = review.news.filter(choice.ticked).map(row => {
    const { person } = row;
    return {
      resource: person.resource,
      etag: person.etag,
      title: person.title,
      contact: { ...person.contact, circle: choice.circle(row) },
      text: person.text,
      ...(person.photo ? { photo: person.photo } : {}),
    };
  });
  const merge = review.matches.filter(choice.ticked).map(row => merged(row, choice.google(row)));
  const trash = review.gone.filter(choice.ticked).map(row => row.doc.doc_id);
  const unlink = review.gone.map(row => row.doc.doc_id).filter(id => !trash.includes(id));
  return { account, circles, no_label: choice.noLabel ?? 'known', create, merge, seen: review.seen, unlink, trash };
}

// What `row`, a match, sends: what Google adds, its photo among it, and its
// values for the fields in `google`.
function merged(row, google) {
  const add = {};
  let photo = {};
  for (const { field, entry, value } of row.adds) {
    if (field === 'photo') photo = { photo: row.person.photo };
    else if (entry === undefined) add[field] = value;
    else (add[field] ??= []).push(entry);
  }
  let title;
  for (const { field, google: value } of row.differs) {
    if (!google.has(field)) continue;
    if (field === 'title') title = value;
    else add[field] = value;
  }
  const { person } = row;
  return { id: row.doc.doc_id, resource: person.resource, etag: person.etag, ...(title ? { title } : {}), add, text: person.text, ...photo };
}
