// A contact's fields on its card (vault.md#contact, panel.md#field-edits):
// its type and circle (known removing the key), its emails, phones and
// addresses (each a list, its entries with a label or without,
// ui/text-list.js), its birthday and IBAN. While
// the host can write it, each writes by itself through `edit_entities`'
// `fields` (`setFieldsLocal`), a list written whole, an empty value
// removing its key; else as text.

import { accEl } from '../../core/dom.js';
import { DATE_FORMAT, localDay, parseDate } from '../../core/format.js';
import { t } from '../../core/text.js';
import { CIRCLES, circleOf, entryText } from '../../model/people.js';
import { setFieldsLocal } from '../../model/structure.js';
import { editField, fieldInput } from '../../ui/field.js';
import { accSeg, keyedSeg } from '../../ui/segmented.js';
import { labelWord, textListField } from '../../ui/text-list.js';

const CONTACT_TYPES = [['person', t('contact_type.person')], ['org', t('contact_type.org')]];
const CIRCLE_OPTIONS = CIRCLES.map(([value, label, title]) => [value, label, { title }]);
const LABELS = [['mobile', t('contact_label.mobile')], ['home', t('contact_label.home')], ['work', t('contact_label.work')]];
const LISTS = [
  ['email', t('contact.email'), 'email'],
  ['phone', t('contact.phone'), 'tel'],
  ['address', t('contact.address'), 'text'],
];

// An email, a phone or an address with its label, as text.
function entryInWords(entry) {
  return entry.label ? `${entryText(entry)} (${labelWord(entry.label, LABELS)})` : entryText(entry);
}

// ----------------------------------------------------------------------------
// The contact `doc`'s rows into the card's grid (`add(label, ...content)`,
// features/panel/details.js).
export function contactFields(doc, add) {
  const contact = doc.contact ?? {};
  const typeWord = Object.fromEntries(CONTACT_TYPES)[contact.type];
  if (!doc.writable) {
    if (typeWord) add(t('props.type'), typeWord);
    add(t('contact.circle'), CIRCLES.find(([value]) => value === circleOf(doc))[1]);
    for (const [key, label] of LISTS) if (contact[key]?.length) add(label, contact[key].map(entryInWords).join(', '));
    if (contact.birthday) add(t('contact.birthday'), DATE_FORMAT.format(parseDate(contact.birthday)));
    if (contact.iban) add(t('contact.iban'), accEl('span', 'mono', contact.iban));
    return;
  }
  const set = (key, value) => setFieldsLocal(doc.doc_id, { [`contact.${key}`]: value });
  add(t('props.type'), keyedSeg(accSeg(CONTACT_TYPES, contact.type ?? 'person', type => set('type', type)), CONTACT_TYPES, 'contact-type'));
  const circle = accSeg(CIRCLE_OPTIONS, circleOf(doc), value => set('circle', value === 'known' ? null : value));
  add(t('contact.circle'), keyedSeg(circle, CIRCLE_OPTIONS, 'contact-circle'));
  for (const [key, label, type] of LISTS) {
    add(label, textListField(contact[key] ?? [], `contact-${key}`, values => set(key, values.length ? values : null), { type, labels: LABELS }));
  }
  const birthday = fieldInput('date', 'contact-birthday', contact.birthday ? localDay(parseDate(contact.birthday)) : '', 'form-input props__date');
  editField(birthday, day => set('birthday', day || null));
  add(t('contact.birthday'), birthday);
  const iban = fieldInput('text', 'contact-iban', contact.iban ?? '', 'form-input mono');
  iban.placeholder = t('list.add');
  editField(iban, value => set('iban', value.replace(/\s+/g, '').toUpperCase() || null));
  add(t('contact.iban'), iban);
}
