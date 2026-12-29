// The People lens (ui.md#people): the contacts in the scope by circle,
// closest first (model/people.js) -- the household as tiles, each with its
// next ID document to run out; the others as rows, the organizations
// after the persons of their circle, each with how to reach them, its
// entries in the scope and the newest's date. The scope is the vault
// panel's filter, as `contactInScope` takes it for a contact; the box
// filters by name, what they are called, an email or a phone
// (`contactFits`), and a circle is in the order picked: by
// name, the newest entry first, or the most entries first. A tile or a row
// selects its contact, its card in the panel. The head counts the
// contacts shown, of how many in the scope while the box filters; New contact makes a person or an organization, Import
// brings a Google account's contacts (features/import/contacts.js), with
// how many wait to be reviewed (model/contacts-sync.js).

import { $, accEl, placeChildren, pressable, setAria } from '../../core/dom.js';
import { DATE_FORMAT, compareText, shortDate } from '../../core/format.js';
import { wordsOf } from '../../core/match.js';
import { t } from '../../core/text.js';
import { NO_PROJECT, entities, me, projects } from '../../model/entities.js';
import { idDocumentIcon, idDocumentType, nextExpiry } from '../../model/id-documents.js';
import { CIRCLES, circleOf, contactFits, contactInScope, entriesOfContacts, entryText } from '../../model/people.js';
import { onWaiting, waitingOf } from '../../model/contacts-sync.js';
import { accounts } from '../../model/entities.js';
import { store } from '../../model/state.js';
import { faceEl } from '../../ui/face.js';
import { pickContactsImport } from '../import/contacts.js';
import { readsContacts } from '../sources.js';
import { KIND_ICONS, iconEl } from '../../ui/icons.js';
import { showMenu } from '../../ui/menu.js';
import { accSeg } from '../../ui/segmented.js';
import { newTypeItems } from '../new.js';
import { selectDocument } from '../selection.js';
import { invalidateLenses, registerLens } from './registry.js';

const lensEl = $('lens-people');
const countEl = $('people-count');
const newEl = $('people-new');
const importEl = $('people-import');

// The order within a circle, for the session.
let order = 'name';

const ORDERS = [
  ['name', t('people.by_name')],
  ['recent', t('people.by_recent'), { title: t('people.by_recent_title') }],
  ['most', t('people.by_most'), { title: t('people.by_most_title') }],
];

// The bar stays while the lens renders, so the box keeps its focus.
const bar = accEl('div', 'filter-bar people-bar');
const box = accEl('input', 'input people-bar__box');
box.type = 'search';
box.placeholder = t('people.filter');
box.setAttribute('aria-label', t('people.filter'));
box.spellcheck = false;
box.addEventListener('input', () => invalidateLenses('people'));
const listEl = accEl('div', 'people');

// The head's count, New contact and Import, while the lens is shown;
// without a contact, New contact and Import are the lens's own. The box is
// emptied once the lens is left: no other lens shows what it filters.
let anyContact = false;
function showHead() {
  const shown = store.getState().selected_lens === 'people';
  countEl.hidden = !shown;
  newEl.hidden = !shown || !anyContact;
  importEl.hidden = newEl.hidden;
  if (!shown && box.value) {
    box.value = '';
    invalidateLenses('people');
  }
}
store.subscribe(state => state.selected_lens, showHead);
newEl.addEventListener('click', () => pickNew(newEl));
importEl.addEventListener('click', () => pickContactsImport(importEl));

const waitingEl = accEl('span', 'chip chip--label people__waiting');
importEl.append(waitingEl);
function showWaiting() {
  const n = [...accounts.values()].filter(readsContacts).reduce((sum, account) => sum + waitingOf(account.id), 0);
  waitingEl.hidden = !n;
  waitingEl.textContent = n ? String(n) : '';
  importEl.title = n ? t('sidebar.contacts_waiting', { n }) : '';
}
onWaiting(showWaiting);
store.subscribe(state => state.accounts_rev, showWaiting);
store.subscribe(state => state.me, () => invalidateLenses('people'));

// A tile or a row selects its contact, by click, Enter or Space.
lensEl.addEventListener('click', e => {
  const el = e.target.closest('[data-contact]');
  if (el) selectDocument(el.dataset.contact);
});

// The selected contact's tile or row is marked, without a render.
function markSelected() {
  const { selected_entity } = store.getState();
  for (const el of lensEl.querySelectorAll('[data-contact]')) {
    setAria(el, el.classList.contains('tile') ? 'aria-current' : 'aria-selected', el.dataset.contact === selected_entity);
  }
}
store.subscribe(state => state.selected_entity, markSelected);

// ----------------------------------------------------------------------------
function renderPeopleLens() {
  const state = store.getState();
  const all = [...entities.values()].filter(doc => doc.kind === 'contact');
  anyContact = all.length > 0;
  showHead();
  showWaiting();
  if (!all.length) {
    countEl.textContent = '';
    lensEl.replaceChildren(renderEmpty());
    return;
  }
  const words = wordsOf(box.value);
  const inScope = all.filter(doc => contactInScope(doc, state));
  const shown = inScope.filter(doc => contactFits(words, doc));
  const entries = entriesOfContacts(state);
  const project = state.selected_project === NO_PROJECT ? t('people.without_project')
    : state.selected_project ? t('people.in_project', { name: projects.get(state.selected_project)?.name || t('untitled') }) : null;
  const count = words.length ? t('people.count_of', { at: shown.length, n: inScope.length })
    : t('people.count', { n: shown.length });
  countEl.textContent = [count, project].filter(Boolean).join(' \u00b7 ');

  // Taken out of the page, if only for a moment, the box loses its focus.
  placeChildren(bar, [box, orderSeg()]);
  const groups = CIRCLES.map(([circle, word, note]) => renderCircle(circle, word, note,
    shown.filter(doc => circleOf(doc) === circle), entries)).filter(Boolean);
  listEl.replaceChildren(...(groups.length ? groups : [accEl('p', 'note people__none', t('people.none_here'))]));
  placeChildren(lensEl, [bar, listEl]);
  markSelected();
}

function orderSeg() {
  const seg = accSeg(t('people.order'), ORDERS, order, value => {
    order = value;
    invalidateLenses('people');
  });
  seg.classList.add('push');
  return seg;
}

// `contacts` in the order picked, each by name after it.
function sorted(contacts, entries) {
  const name = (a, b) => compareText(a.title ?? '', b.title ?? '');
  const of = doc => entries.get(doc.doc_id) ?? { n: 0, latest: null };
  const by = {
    name,
    recent: (a, b) => (of(b).latest ?? 0) - (of(a).latest ?? 0) || name(a, b),
    most: (a, b) => of(b).n - of(a).n || name(a, b),
  }[order];
  return [...contacts].sort(by);
}

// A circle under its head: the household's as tiles, another's as rows,
// its organizations after its persons.
function renderCircle(circle, word, note, contacts, entries) {
  if (!contacts.length) return null;
  const group = accEl('section', 'people__circle');
  const head = accEl('div', 'section-head label people__head', word);
  head.append(accEl('span', 'meta', String(contacts.length)), accEl('span', 'section-head__note', note));
  group.append(head);
  const inOrder = sorted(contacts, entries);
  if (circle === 'household') {
    const tiles = accEl('div', 'people__tiles');
    tiles.append(...inOrder.map(renderTile));
    group.append(tiles);
    return group;
  }
  const persons = inOrder.filter(doc => doc.contact?.type !== 'org');
  const orgs = inOrder.filter(doc => doc.contact?.type === 'org');
  group.append(...persons.map(doc => renderRow(doc, entries)));
  if (orgs.length) {
    group.append(accEl('div', 'label people__orgs', t('people.organizations')), ...orgs.map(doc => renderRow(doc, entries)));
  }
  return group;
}

// A member of the household: the face, the name ("me" for the user) and
// the ID document that runs out first.
function renderTile(doc) {
  const name = doc.title || t('untitled');
  const tile = accEl('button', 'tile people-tile');
  tile.type = 'button';
  tile.dataset.contact = doc.doc_id;
  tile.title = t('open.named', { name });
  tile.append(faceEl(doc, 'lg'), nameCell(doc, name, 'people-tile__name'));
  const next = nextExpiry(doc);
  if (next) {
    const args = { document: idDocumentType(next.item.type), day: DATE_FORMAT.format(next.state.expiry) };
    const due = accEl('span', `meta people-tile__due${next.state.expired ? ' is-expired' : next.state.soon ? ' is-soon' : ''}`);
    due.append(iconEl(idDocumentIcon(next.item.type)), next.state.expired ? t('people.ran_out', args) : t('people.expires', args));
    tile.append(due);
  }
  return tile;
}

// A contact: the face, the name, the first address or phone, its entries in
// the scope and the newest's date.
function renderRow(doc, entries) {
  const name = doc.title || t('untitled');
  const { n, latest } = entries.get(doc.doc_id) ?? { n: 0, latest: null };
  const row = pressable(accEl('div', 'list-row table__row people-row'));
  row.dataset.contact = doc.doc_id;
  row.title = t('open.named', { name });
  const reach = entryText(doc.contact?.email?.[0] ?? doc.contact?.phone?.[0]) ?? '';
  row.append(faceEl(doc), nameCell(doc, name, 'people-row__name'), accEl('span', 'meta people-row__reach', reach),
    accEl('span', 'meta people-row__n', n ? t('count.entries', { n }) : ''),
    accEl('span', 'meta people-row__last', latest ? shortDate(latest) : ''));
  return row;
}

// The name, "me" after the user's.
function nameCell(doc, name, className) {
  const cell = accEl('span', className);
  cell.append(accEl('span', 'row-title', name));
  if (doc.doc_id === me()) cell.append(accEl('span', 'chip people__me', t('people.me')));
  return cell;
}

// New contact's menu at `anchor`.
function pickNew(anchor) {
  showMenu(anchor, newTypeItems({}, 'contact'));
}

// No contact yet: a line, New contact and Import.
function renderEmpty() {
  const empty = accEl('div', 'empty');
  const add = accEl('button', 'btn btn--primary', t('new.contact'));
  add.type = 'button';
  add.setAttribute('aria-haspopup', 'menu');
  add.addEventListener('click', () => pickNew(add));
  const bring = accEl('button', 'btn', t('contacts_import.button'));
  bring.type = 'button';
  bring.setAttribute('aria-haspopup', 'menu');
  bring.addEventListener('click', () => pickContactsImport(bring));
  const buttons = accEl('span', 'empty__actions');
  buttons.append(add, bring);
  empty.append(iconEl(KIND_ICONS.contact.icon, 'empty__icon'), accEl('span', 'empty__title', t('people.none')), buttons);
  return empty;
}

registerLens('people', lensEl, renderPeopleLens);
