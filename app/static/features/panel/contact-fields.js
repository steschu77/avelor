// A contact's fields on its card (vault.md#contact, panel.md#contact-fields):
// its circle (known removing the key), what it is called, a person's
// organization with their role, its emails, phones and addresses (each a
// list, written whole, an entry with a label if it has one), its birthday
// and its IBAN. Its details show filled; the empty ones are behind
// + Detail, under the circle that keeps each. Editable while the host can
// write the contact, as text otherwise; what is written is the contact's
// own fields (`setFields`), an empty value removing its key.

import { newEl, titled } from '../../core/dom.js';
import { runAction } from '../../core/actions.js';
import { DATE_FORMAT, localDay, parseDate } from '../../core/format.js';
import { t } from '../../core/text.js';
import { parseContact } from '../../model/entities.js';
import { contactOf, entryText } from '../../model/named.js';
import { CIRCLES, circleOf } from '../../model/people.js';
import { setFields } from '../../model/structure.js';
import { copyButton } from '../../ui/clipboard.js';
import { faceEl } from '../../ui/face.js';
import { contactField, editField, fieldInput, nameFields } from '../../ui/field.js';
import { showMenu } from '../../ui/menu.js';
import { accSeg, keyedSeg } from '../../ui/segmented.js';
import { labelWord, textListField } from '../../ui/text-list.js';
import { selectById } from '../selection.js';

const CIRCLE_OPTIONS = CIRCLES.map(([value, label, title]) => [value, label, { title }]);
const ORG_CIRCLES = ['known', 'other'];
const LABELS = [['mobile', t('contact_label.mobile')], ['home', t('contact_label.home')], ['work', t('contact_label.work')]];

// The details in their order on the card: each one's name, the focus key of
// its editor and, of a list, its inputs' type; `person`: a person's only.
const DETAILS = {
  called: { label: t('contact.called'), focus: 'contact-called' },
  work: { label: t('contact.work'), focus: 'contact-org', person: true },
  email: { label: t('contact.email'), focus: 'contact-email:0', list: 'email' },
  phone: { label: t('contact.phone'), focus: 'contact-phone:0', list: 'tel' },
  address: { label: t('contact.address'), focus: 'contact-address:0', list: 'text' },
  birthday: { label: t('contact.birthday'), focus: 'contact-birthday', person: true },
  iban: { label: t('contact.iban'), focus: 'contact-iban' },
};

// What + Detail offers, by the circle that keeps it; the household's are the
// ID documents (features/panel/id-documents.js).
const KEPT_BY = [
  ['other', ['email', 'phone']],
  ['known', ['address', 'called', 'work']],
  ['close', ['birthday', 'iban']],
];

function isFilled(contact, key) {
  if (key === 'work') return !!(contact.org || contact.role);
  return DETAILS[key].list ? !!contact[key]?.length : !!contact[key];
}

// ----------------------------------------------------------------------------
// The contact `doc`'s rows into the card's grid (`add(label, ...content)`,
// features/panel/details.js). `rows`: the empty rows shown until the card is
// left -- `has(key)`; `keep(key)` as one is emptied; `pick(key, focus)`,
// which shows it and focuses its editor.
export function contactFields(doc, add, rows) {
  const contact = doc.contact ?? {};
  const circle = circleOf(doc);
  const shown = Object.keys(DETAILS).filter(key => isFilled(contact, key) || (doc.writable && rows.has(key)));
  if (!doc.writable) {
    add(t('contact.circle'), CIRCLES.find(([value]) => value === circle)[1]);
    for (const key of shown) add(DETAILS[key].label, ...detailText(contact, key));
    return;
  }
  const options = contact.type === 'org'
    ? CIRCLE_OPTIONS.filter(([value]) => ORG_CIRCLES.includes(value) || value === circle) : CIRCLE_OPTIONS;
  const set = (key, value) => setFields(doc.doc_id, { [`contact.${key}`]: value });
  const seg = accSeg(t('contact.circle'), options, circle, value => set('circle', value === 'known' ? null : value));
  add(t('contact.circle'), keyedSeg(seg, options, 'contact-circle'));
  for (const key of shown) {
    const write = (value, field = key) => {
      if (value === null) rows.keep(key);
      set(field, value);
    };
    add(DETAILS[key].label, ...detailField(contact, key, write));
  }
  const more = addDetailButton(doc, shown, rows);
  if (more) add('', more);
}

// The detail `key` as text.
function detailText(contact, key) {
  if (key === 'work') return workText(contact);
  if (key === 'birthday') return [DATE_FORMAT.format(parseDate(contact.birthday))];
  if (key === 'iban') return [newEl('span', 'mono', contact.iban)];
  return [DETAILS[key].list ? contact[key].map(entryInWords).join(', ') : contact[key]];
}

// An email, a phone or an address with its label, as text.
function entryInWords(entry) {
  return entry.label ? `${entryText(entry)} (${labelWord(entry.label, LABELS)})` : entryText(entry);
}

// The detail `key` to edit: `write(value)`, null removing it.
function detailField(contact, key, write) {
  const { label, list, focus } = DETAILS[key];
  if (key === 'work') return workField(contact, write);
  if (list) {
    const values = contact[key]?.length ? contact[key] : [''];
    return [textListField(label, values, `contact-${key}`, all => write(all.length ? all : null), { type: list, labels: LABELS, copy: true })];
  }
  if (key === 'birthday') {
    const birthday = fieldInput('date', focus, contact.birthday ? localDay(parseDate(contact.birthday)) : '', 'form-input props__date');
    editField(birthday, day => write(day || null));
    return [birthday];
  }
  const input = fieldInput('text', focus, contact[key] ?? '', key === 'iban' ? 'form-input mono' : 'form-input');
  if (key !== 'iban') {
    editField(input, value => write(value.trim() || null));
    return [input];
  }
  editField(input, value => write(value.replace(/\s+/g, '').toUpperCase() || null));
  const row = newEl('span', 'text-list__item');
  row.append(input, copyButton(() => input.value));
  return [row];
}

// ----------------------------------------------------------------------------
// Where they work and what they do there. An organization that is a contact
// of the vault has its face, which selects it.
function workField(contact, write) {
  const org = contactOf(contact.org);
  const orgInput = contactField('contact-org', contact.org, t('contact_type.org'), ref => write(ref, 'org'));
  const roleInput = fieldInput('text', 'contact-role', contact.role ?? '', 'form-input');
  roleInput.placeholder = t('contact.role');
  nameFields(orgInput.placeholder, [orgInput]);
  nameFields(roleInput.placeholder, [roleInput]);
  editField(roleInput, value => write(value.trim() || null, 'role'));
  const field = newEl('span', 'work-field');
  field.append(...(org ? [orgButton(org)] : []), orgInput, roleInput);
  return [field];
}

function workText(contact) {
  const org = contactOf(contact.org);
  const name = contact.org && (org ? orgButton(org, org.title) : parseContact(contact.org).name);
  return [name, contact.role].filter(Boolean).flatMap((part, i) => (i ? [' \u00b7 ', part] : [part]));
}

function orgButton(org, name = '') {
  const button = newEl('button', 'tool label work-field__org', name);
  button.type = 'button';
  button.dataset.focusKey = 'contact-org-card';
  button.prepend(faceEl(org));
  titled(button, t('contact.show', { name: org.title || t('untitled') }));
  button.addEventListener('click', () => selectById(org.doc_id));
  return button;
}

// ----------------------------------------------------------------------------
// + Detail: a menu of the details not on the card, under the circle that
// keeps each; a pick leaves the contact in its own. None if it has all.
function addDetailButton(doc, shown, rows) {
  const isOrg = doc.contact?.type === 'org';
  const button = newEl('button', 'tool label', t('contact.add_detail'));
  const groups = KEPT_BY.map(([circle, keys]) => [circle, keys
    .filter(key => !shown.includes(key) && !(isOrg && DETAILS[key].person))
    .map(key => ({ label: DETAILS[key].label, run: () => rows.pick(key, DETAILS[key].focus) }))]);
  if (!doc['id-documents']?.length) {
    groups.push(['household', [{ label: t('contact.id_document'), run: () => runAction('id_document.new', button, doc) }]]);
  }
  const offered = groups.filter(([, items]) => items.length);
  if (!offered.length) return null;
  button.type = 'button';
  button.dataset.focusKey = 'contact-detail-add';
  button.setAttribute('aria-haspopup', 'menu');
  button.addEventListener('click', e => {
    e.stopPropagation();
    showMenu(button, offered.flatMap(([circle, items], i) => [
      { head: CIRCLES.find(([value]) => value === circle)[1], separator: i > 0 }, ...items]));
  });
  return button;
}
