// Merge contacts (ui.md#contacts-merge, `contacts_merge`): the contacts a
// contact may be merged with, the likely ones first, and the review of two
// with the comparison Import contacts uses (`compared`): this contact
// stays, the other goes to the trash.

import { compareText } from '../core/format.js';
import { compared, orgName } from './contacts-import.js';
import { entities } from './entities.js';
import { entryText, phoneKey } from './named.js';
import { circleOf } from './people.js';

const FIELDS = ['called', 'org', 'role', 'birthday', 'iban'];
const RANK = { email: 0, phone: 0, name: 1 };

const lower = text => String(text ?? '').trim().toLowerCase();
const typeOf = doc => doc.contact?.type ?? 'person';

// The contacts `doc` may be merged with, those of its type, as `{ doc, by,
// key }`: first those sharing an email or a phone with it (`by` 'email' or
// 'phone', `key` the entry), then those of its name (`by` 'name'), then the
// others (`by` null), each part by title.
export function candidatesOf(doc) {
  const emails = new Set((doc.contact?.email ?? []).map(entry => lower(entryText(entry))).filter(Boolean));
  const phones = new Set((doc.contact?.phone ?? []).map(entry => phoneKey(entryText(entry))).filter(Boolean));
  const rows = [];
  for (const other of entities.values()) {
    if (other.kind !== 'contact' || other.doc_id === doc.doc_id || typeOf(other) !== typeOf(doc)) continue;
    rows.push({ doc: other, ...likeness(other, emails, phones, lower(doc.title)) });
  }
  return rows.sort((a, b) => (RANK[a.by] ?? 2) - (RANK[b.by] ?? 2) || compareText(a.doc.title, b.doc.title));
}

function likeness(other, emails, phones, title) {
  const email = (other.contact?.email ?? []).find(entry => emails.has(lower(entryText(entry))));
  if (email) return { by: 'email', key: entryText(email) };
  const phone = (other.contact?.phone ?? []).find(entry => phones.has(phoneKey(entryText(entry))));
  if (phone) return { by: 'phone', key: entryText(phone) };
  return { by: lower(other.title) === title ? 'name' : null };
}

// What merging `other` into `doc` does: `adds` and `differs` as Import
// contacts has them (`compared`: `vault` this contact's value, `google` the
// other's), the circle among the differences; the photo, the other's
// joining where `doc` has none, a difference where both have one, its
// values the contacts; `topics` and `labels`, the other's that `doc`
// lacks; `documents`, how many ID documents it has.
export function mergeReviewOf(doc, other) {
  const contact = { ...other.contact, org: orgName(other.contact?.org) };
  const { adds, differs } = compared(doc, { title: other.title, contact }, FIELDS);
  const [mine, theirs] = [circleOf(doc), circleOf(other)];
  if (mine !== theirs) differs.push({ field: 'circle', vault: mine, google: theirs });
  if (other.contact?.photo) {
    if (!doc.contact?.photo) adds.push({ field: 'photo', value: other });
    else differs.push({ field: 'photo', vault: doc, google: other });
  }
  return {
    adds,
    differs,
    topics: (other.topics ?? []).filter(topic => !(doc.topics ?? []).includes(topic)),
    labels: (other.labels ?? []).filter(label => !(doc.labels ?? []).includes(label)),
    documents: (other['id-documents'] ?? []).length,
  };
}

// `contacts_merge`'s request: `other` into `doc`, what the review adds and
// the other's value of each field in `picked`; `photo` when its photo is
// taken.
export function mergeOf(doc, other, review, picked) {
  const take = {};
  const request = { keep: doc.doc_id, other: other.doc_id, take };
  for (const { field, entry } of review.adds) {
    if (field === 'photo') request.photo = true;
    else if (entry === undefined) take[field] = valueOf(other, field);
    else take[field] = [...(take[field] ?? []), entry];
  }
  for (const { field } of review.differs) {
    if (!picked.has(field)) continue;
    if (field === 'title') request.title = other.title;
    else if (field === 'photo') request.photo = true;
    else take[field] = valueOf(other, field);
  }
  return request;
}

// The other's own value of `field`: its organization as written, a
// ContactRef.
const valueOf = (other, field) => (field === 'circle' ? circleOf(other) : other.contact?.[field]);
