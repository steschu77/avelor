// Merge contacts (ui.md#contacts-merge, `contacts_merge`): another contact
// merged into the one whose card is shown, rendered into the expanded vault
// area while its op is "merge". First the other is picked, the likely ones
// first; then the review (model/contacts-merge.js): what joins, and where
// the two differ This | Other, This pressed. Opened from the card's menu
// and Go to. Esc closes it, Ctrl+Enter merges (`registerVaultPage`).

import { accEl } from '../core/dom.js';
import { registerAction, shortcutText } from '../core/actions.js';
import { DATE_FORMAT, parseDate } from '../core/format.js';
import { newGroup } from '../core/rpc.js';
import { t } from '../core/text.js';
import { orgName } from '../model/contacts-import.js';
import { candidatesOf, mergeOf, mergeReviewOf } from '../model/contacts-merge.js';
import { entities, projects } from '../model/entities.js';
import { CIRCLES, circleOf, entryText } from '../model/people.js';
import { store, vaultOpen } from '../model/state.js';
import { structureCall } from '../model/structure.js';
import { faceEl } from '../ui/face.js';
import { closeVaultArea, notice, openVaultOp, registerVaultPage, replaceVaultPage, setPageFocus } from '../ui/page.js';
import { accSeg, keyedSeg } from '../ui/segmented.js';
import { informUndoable } from '../ui/statusbar.js';

const OP = 'merge';
const PAGE = 20; // contacts listed, then Show N more
const PICKS = [['this', t('contacts_merge.this')], ['other', t('contacts_merge.other')]];
const FIELD_NAMES = {
  title: t('contacts_merge.name'), called: t('contact.called'), org: t('contact.work'), role: t('contact.role'),
  birthday: t('contact.birthday'), iban: t('contact.iban'), circle: t('contact.circle'),
  email: t('contact.email'), phone: t('contact.phone'), address: t('contact.address'), photo: t('contact.photo'),
};

// The open page: { keep (the contact that stays), other (the one picked,
// null while picking), filter, shown (contacts listed), picked (the fields
// whose value is the other's), merging, error }.
let merge = null;

// ----------------------------------------------------------------------------
// opening and closing

function openMergeContacts(id) {
  if (entities.get(id)?.kind !== 'contact') return;
  merge = { keep: id, other: null, filter: '', shown: PAGE, picked: new Set(), merging: false, error: null };
  openVaultOp(OP, t('contacts_merge.title'));
  setPageFocus('cmerge-filter');
  render();
}

store.subscribe(state => state.vault_op, vault_op => {
  if (vault_op !== OP) merge = null;
});

// A contact gone: without the one that stays the page closes, without the
// other it is picked again.
store.subscribe(state => state.entities_rev, () => {
  if (!merge) return;
  if (!entities.has(merge.keep)) return closeVaultArea();
  if (merge.other && !entities.has(merge.other)) merge.other = null;
  if (!merge.merging) render();
});

registerVaultPage(OP, { close: closeVaultArea, submit: () => mergeContacts() });

// The contact whose card is shown, if it can be written.
function shownContact() {
  const doc = entities.get(store.getState().selected_entity);
  return doc?.kind === 'contact' && doc.writable ? doc : null;
}

registerAction({
  id: 'contacts.merge', group: 'edit', icon: '#i-person', page: true,
  title: () => t('contacts_merge.go', { title: shownContact()?.title ?? '' }),
  also: t('contacts_merge.also'),
  when: () => vaultOpen() && Boolean(shownContact()),
  run: (id = shownContact()?.doc_id) => openMergeContacts(id),
});

// ----------------------------------------------------------------------------
// the user's choices

function pickOther(m, id) {
  m.other = id;
  m.picked = new Set();
  m.error = null;
  setPageFocus('cmerge-go');
  render();
}

function pickAgain(m) {
  m.other = null;
  setPageFocus('cmerge-filter');
  render();
}

function pick(m, field, value) {
  if (value === 'other') m.picked.add(field);
  else m.picked.delete(field);
  render();
}

// Merge is disabled while the host writes, and so loses the focus: a
// refusal or a conflict gives it back.
function mergeContacts() {
  const m = merge;
  const [keep, other] = [entities.get(m?.keep), entities.get(m?.other)];
  if (!keep || !other || m.merging) return;
  const request = mergeOf(keep, other, mergeReviewOf(keep, other), m.picked);
  const done = t('undo.contacts_merge', { other: other.title, title: keep.title });
  m.merging = true;
  m.error = null;
  render();
  const group = newGroup('merge');
  structureCall('contacts_merge', request, null, group).then(reply => {
    if (reply?.conflict) {
      m.merging = false;
      setPageFocus('cmerge-go');
      return render();
    }
    if (merge === m) closeVaultArea();
    informUndoable(done, group);
  }, e => {
    if (merge !== m) return;
    m.merging = false;
    m.error = e.message;
    setPageFocus('cmerge-go');
    render();
  });
}

// ----------------------------------------------------------------------------
// rendering, the whole page on every change

function render() {
  if (merge) replaceVaultPage(pageOf(merge));
}

function pageOf(m) {
  const keep = entities.get(m.keep);
  const other = m.other && entities.get(m.other);
  const page = accEl('div', 'page cmerge');
  const head = accEl('div', 'page-head');
  head.append(accEl('span', 'page-title', t('contacts_merge.title')), accEl('span', 'meta', keep?.title ?? ''));
  page.append(head);
  if (keep) page.append(...(other ? reviewOf(m, keep, other) : pickOf(m, keep)));
  return page;
}

function button(label, run, className = 'btn') {
  const el = accEl('button', className, label);
  el.type = 'button';
  el.addEventListener('click', run);
  return el;
}

function who(doc, meta) {
  const cell = accEl('span', 'cmerge__who');
  cell.append(accEl('span', 'row-title', doc.title || t('untitled')));
  if (meta) cell.append(accEl('span', 'meta', meta));
  return cell;
}

const circleName = circle => CIRCLES.find(([c]) => c === circle)?.[1] ?? circle;

// ----------------------------------------------------------------------------
// the pick

function pickOf(m, keep) {
  const words = m.filter.trim().toLowerCase();
  const rows = candidatesOf(keep).filter(row => row.doc.writable && (!words || matches(row.doc, words)));
  const filter = accEl('input', 'form-input cmerge__filter');
  filter.type = 'search';
  filter.value = m.filter;
  filter.placeholder = t('contacts_merge.filter');
  filter.setAttribute('aria-label', t('contacts_merge.filter'));
  filter.dataset.focusKey = 'cmerge-filter';
  filter.addEventListener('input', () => {
    m.filter = filter.value;
    m.shown = PAGE;
    render();
  });
  filter.addEventListener('keydown', e => {
    if (e.key === 'Enter' && !e.ctrlKey && rows.length) pickOther(m, rows[0].doc.doc_id);
  });
  const els = [accEl('div', 'page-text', t('contacts_merge.pick', { title: keep.title })), filter];
  if (!rows.length) {
    els.push(accEl('div', 'page-text', words ? t('contacts_merge.none_found') : t('contacts_merge.none')));
    return els;
  }
  const list = accEl('div', 'cmerge__list');
  list.append(...rows.slice(0, m.shown).map(row => candidateRow(m, row)));
  const more = rows.length - m.shown;
  if (more > 0) {
    list.append(button(t('contacts_merge.more', { n: more }), () => {
      m.shown += PAGE;
      render();
    }, 'tool label cmerge__more'));
  }
  els.push(list);
  return els;
}

function matches(doc, words) {
  const { email = [], phone = [] } = doc.contact ?? {};
  return [doc.title, ...email.map(entryText), ...phone.map(entryText)].some(text => String(text ?? '').toLowerCase().includes(words));
}

function candidateRow(m, { doc, by, key }) {
  const found = by === 'name' ? t('contacts_merge.by_name') : by ? t('contacts_merge.by', { key }) : null;
  const row = button('', () => pickOther(m, doc.doc_id), 'list-row cmerge-row');
  row.append(faceEl(doc), who(doc, [circleName(circleOf(doc)), found].filter(Boolean).join(' \u00b7 ')));
  row.dataset.focusKey = `cmerge-pick:${doc.doc_id}`;
  return row;
}

// ----------------------------------------------------------------------------
// the review

function reviewOf(m, keep, other) {
  const review = mergeReviewOf(keep, other);
  const pair = accEl('div', 'cmerge__pair');
  const side = (doc, note) => {
    const el = accEl('div', 'cmerge__side');
    el.append(faceEl(doc), who(doc, note));
    return el;
  };
  pair.append(side(keep, t('contacts_merge.stays')), side(other, t('contacts_merge.goes')),
    button(t('contacts_merge.another'), () => pickAgain(m), 'tool label cmerge__again'));
  const els = [pair, joinsPart(review), differsPart(m, review)];
  els.push(accEl('div', 'page-text cmerge__refs', t('contacts_merge.refs', { other: other.title, title: keep.title })));
  els.push(footOf(m));
  if (m.error) els.push(notice('error', m.error));
  return els.filter(Boolean);
}

function part(title, note) {
  const section = accEl('section', 'cmerge__part');
  const head = accEl('div', 'section-head', title);
  if (note) head.append(accEl('span', 'section-head__note', note));
  section.append(head);
  return section;
}

function line(...parts) {
  const el = accEl('span', 'diff__line');
  el.append(...parts);
  return el;
}

function shown(field, value) {
  if (field === 'birthday') return DATE_FORMAT.format(parseDate(value));
  if (field === 'circle') return circleName(value);
  return field === 'org' ? orgName(value) : value;
}

// A value of `field` in a span of `className`; a photo's, its contact's
// face.
function valueEl(className, field, value) {
  if (field !== 'photo') return accEl('span', className, shown(field, value));
  const el = accEl('span', className);
  el.append(faceEl(value));
  return el;
}

// What joins the contact that stays: the other's entries and fields it
// lacks, its projects, labels and ID documents, its text.
function joinsPart(review) {
  const section = part(t('contacts_merge.joins'));
  const diff = accEl('div', 'diff');
  for (const { field, entry, value } of review.adds) {
    const add = entry === undefined ? valueEl('diff__add', field, value) : accEl('span', 'diff__add', entryText(entry));
    diff.append(line(add, accEl('span', 'meta', entry?.label ?? FIELD_NAMES[field])));
  }
  const names = review.projects.map(id => projects.get(id)?.name).filter(Boolean);
  if (names.length) diff.append(line(accEl('span', 'diff__add', names.join(', ')), accEl('span', 'meta', t('contacts_merge.projects'))));
  if (review.labels.length) diff.append(line(accEl('span', 'diff__add', review.labels.join(', ')), accEl('span', 'meta', t('contacts_merge.labels'))));
  if (review.documents) diff.append(line(accEl('span', 'diff__add', t('contacts_merge.documents', { n: review.documents }))));
  diff.append(line(accEl('span', 'diff__same', t('contacts_merge.text'))));
  section.append(diff);
  return section;
}

function differsPart(m, review) {
  if (!review.differs.length) return null;
  const section = part(t('contacts_merge.differs'), t('contacts_merge.this_stays'));
  const diff = accEl('div', 'diff');
  for (const { field, vault, google } of review.differs) {
    const current = m.picked.has(field) ? 'other' : 'this';
    const seg = keyedSeg(accSeg(PICKS, current, value => pick(m, field, value)), PICKS, `cmerge-pick:${field}`);
    diff.append(line(`${FIELD_NAMES[field]}:`,
      valueEl(current === 'this' ? 'diff__kept' : 'diff__same', field, vault),
      '\u00b7',
      valueEl(current === 'other' ? 'diff__kept' : 'diff__same', field, google),
      seg));
  }
  section.append(diff);
  return section;
}

function footOf(m) {
  const go = button(t('contacts_merge.merge'), mergeContacts, 'btn btn--primary');
  go.disabled = m.merging;
  go.dataset.focusKey = 'cmerge-go';
  const foot = accEl('div', 'cmerge__foot');
  foot.append(go, accEl('span', 'meta', shortcutText('Ctrl+Enter')));
  return foot;
}
