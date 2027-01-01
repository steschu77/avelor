// Merge contacts (ui.md#contacts-merge, `contacts_merge`): another contact
// merged into the one whose card is shown, rendered into the expanded vault
// area while its op is "merge". First the other is picked, the likely ones
// first; then the review (model/contacts-merge.js): what joins, and where
// the two differ This | Other, This pressed. Opened from the card's menu
// and Go to. Esc closes it, Ctrl+Enter merges (`registerVaultPage`). Built
// as it opens, the review as a contact is picked, then filled on a change.

import { keyedList, newEl, placeChildren } from '../core/dom.js';
import { registerAction, shortcutText } from '../core/actions.js';
import { DATE_FORMAT, parseDate } from '../core/format.js';
import { wordsOf } from '../core/match.js';
import { newGroup } from '../core/rpc.js';
import { t } from '../core/text.js';
import { orgName } from '../model/contacts-import.js';
import { candidatesOf, mergeOf, mergeReviewOf } from '../model/contacts-merge.js';
import { entities, topics } from '../model/entities.js';
import { entryText } from '../model/named.js';
import { CIRCLES, circleOf, contactFits } from '../model/people.js';
import { store, vaultOpen } from '../model/state.js';
import { structureCall } from '../model/structure.js';
import { faceEl } from '../ui/face.js';
import { closeVaultArea, notice, openVaultOp, registerVaultPage, replaceVaultPage } from '../ui/page.js';
import { accSeg, setSeg } from '../ui/segmented.js';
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
  render();
  els.filter.focus();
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
  render();
  els.review?.go.focus();
}

function pickAgain(m) {
  m.other = null;
  render();
  els.filter.focus();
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
    if (reply?.conflict) return takeBack(m, null);
    if (merge === m) closeVaultArea();
    informUndoable(done, group);
  }, e => takeBack(m, e.message));
}

function takeBack(m, error) {
  if (merge !== m) return;
  m.merging = false;
  m.error = error;
  render();
  els.review?.go.focus();
}

// ----------------------------------------------------------------------------
// rendering: the page built for each opening (`of`, its state), the review
// for each contact picked; a change fills them, the rows kept by contact and
// the differing fields by field

const els = {};

function render() {
  const m = merge;
  if (!m) return;
  const opening = els.of !== m || !els.page.isConnected;
  if (opening) build(m);
  const keep = entities.get(m.keep);
  const other = m.other && entities.get(m.other);
  els.keepName.textContent = keep?.title ?? '';
  const body = !keep ? [] : other ? fillReview(m, keep, other) : fillPick(m, keep);
  placeChildren(els.page, [els.head, ...body]);
  if (opening) replaceVaultPage(els.page);
}

function build(m) {
  els.of = m;
  els.review = null;
  els.candidates = keyedList(({ doc }) => doc.doc_id, candidateRow);
  els.page = newEl('div', 'page cmerge');
  els.head = newEl('div', 'page-head');
  els.keepName = newEl('span', 'meta');
  els.head.append(newEl('span', 'page-title', t('contacts_merge.title')), els.keepName);
  els.pickText = newEl('div', 'page-text');
  const filter = els.filter = newEl('input', 'form-input cmerge__filter');
  filter.type = 'search';
  filter.placeholder = t('contacts_merge.filter');
  filter.setAttribute('aria-label', t('contacts_merge.filter'));
  filter.addEventListener('input', () => {
    merge.filter = filter.value;
    merge.shown = PAGE;
    render();
  });
  filter.addEventListener('keydown', e => {
    const first = e.key === 'Enter' && !e.ctrlKey && candidateRows(merge)[0];
    if (first) pickOther(merge, first.doc.doc_id);
  });
  els.none = newEl('div', 'page-text');
  els.list = newEl('div', 'cmerge__list');
  els.more = button('', () => {
    merge.shown += PAGE;
    render();
  }, 'tool label cmerge__more');
}

function button(label, run, className = 'btn') {
  const el = newEl('button', className, label);
  el.type = 'button';
  el.addEventListener('click', run);
  return el;
}

function who(doc, meta) {
  const cell = newEl('span', 'cmerge__who');
  cell.append(newEl('span', 'row-title', doc.title || t('untitled')));
  if (meta) cell.append(newEl('span', 'meta', meta));
  return cell;
}

const circleName = circle => CIRCLES.find(([c]) => c === circle)?.[1] ?? circle;

// ----------------------------------------------------------------------------
// the pick

function candidateRows(m) {
  const words = wordsOf(m.filter);
  return candidatesOf(entities.get(m.keep)).filter(row => row.doc.writable && contactFits(words, row.doc));
}

function fillPick(m, keep) {
  const rows = candidateRows(m);
  els.pickText.textContent = t('contacts_merge.pick', { title: keep.title });
  if (!rows.length) {
    els.none.textContent = wordsOf(m.filter).length ? t('contacts_merge.none_found') : t('contacts_merge.none');
    return [els.pickText, els.filter, els.none];
  }
  const shown = rows.slice(0, m.shown);
  const more = rows.length - m.shown;
  els.more.textContent = t('contacts_merge.more', { n: more });
  placeChildren(els.list, [...els.candidates(shown), ...(more > 0 ? [els.more] : [])]);
  return [els.pickText, els.filter, els.list];
}

// A contact that may be the other; its face is drawn again only when what the
// row shows changed.
function candidateRow({ doc: { doc_id } }) {
  const el = button('', () => pickOther(merge, doc_id), 'list-row cmerge-row');
  let of = null; // what it shows, as JSON
  const fill = ({ doc, by, key }) => {
    const found = by === 'name' ? t('contacts_merge.by_name') : by ? t('contacts_merge.by', { key }) : null;
    const meta = [circleName(circleOf(doc)), found].filter(Boolean).join(' \u00b7 ');
    const now = JSON.stringify([doc, meta]);
    if (of === now) return;
    of = now;
    el.replaceChildren(faceEl(doc), who(doc, meta));
  };
  return { el, fill };
}

// ----------------------------------------------------------------------------
// the review

function buildReview(m) {
  const r = els.review = { other: m.other, of: null, lines: keyedList(({ field }) => field, differsLine) };
  r.pair = newEl('div', 'cmerge__pair');
  r.again = button(t('contacts_merge.another'), () => pickAgain(merge), 'tool label cmerge__again');
  r.joins = part(t('contacts_merge.joins'));
  r.differs = part(t('contacts_merge.differs'), t('contacts_merge.this_stays'));
  r.refs = newEl('div', 'page-text cmerge__refs');
  r.go = button(t('contacts_merge.merge'), mergeContacts, 'btn btn--primary');
  r.foot = newEl('div', 'cmerge__foot');
  r.foot.append(r.go, newEl('span', 'meta', shortcutText('Ctrl+Enter')));
  r.error = notice('error');
}

function fillReview(m, keep, other) {
  if (els.review?.other !== m.other) buildReview(m);
  const r = els.review;
  const review = mergeReviewOf(keep, other);
  const of = JSON.stringify([keep, other]);
  if (r.of !== of) {
    r.of = of;
    const side = (doc, note) => {
      const el = newEl('div', 'cmerge__side');
      el.append(faceEl(doc), who(doc, note));
      return el;
    };
    placeChildren(r.pair, [side(keep, t('contacts_merge.stays')), side(other, t('contacts_merge.goes')), r.again]);
    r.joins.diff.replaceChildren(...joinLines(review));
    r.refs.textContent = t('contacts_merge.refs', { other: other.title, title: keep.title });
  }
  placeChildren(r.differs.diff, r.lines(review.differs));
  r.go.disabled = m.merging;
  r.error.textContent = m.error ?? '';
  return [r.pair, r.joins.section, ...(review.differs.length ? [r.differs.section] : []), r.refs, r.foot,
    ...(m.error ? [r.error] : [])];
}

function part(title, note) {
  const section = newEl('section', 'cmerge__part');
  const head = newEl('div', 'section-head', title);
  if (note) head.append(newEl('span', 'section-head__note', note));
  const diff = newEl('div', 'diff');
  section.append(head, diff);
  return { section, diff };
}

function line(...parts) {
  const el = newEl('span', 'diff__line');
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
  if (field !== 'photo') return newEl('span', className, shown(field, value));
  const el = newEl('span', className);
  el.append(faceEl(value));
  return el;
}

// What joins the contact that stays: the other's entries and fields it
// lacks, its topics, labels and ID documents, its text.
function joinLines(review) {
  const lines = review.adds.map(({ field, entry, value }) => {
    const add = entry === undefined ? valueEl('diff__add', field, value) : newEl('span', 'diff__add', entryText(entry));
    return line(add, newEl('span', 'meta', entry?.label ?? FIELD_NAMES[field]));
  });
  const names = review.topics.map(id => topics.get(id)?.name).filter(Boolean);
  if (names.length) lines.push(line(newEl('span', 'diff__add', names.join(', ')), newEl('span', 'meta', t('contacts_merge.topics'))));
  if (review.labels.length) lines.push(line(newEl('span', 'diff__add', review.labels.join(', ')), newEl('span', 'meta', t('contacts_merge.labels'))));
  if (review.documents) lines.push(line(newEl('span', 'diff__add', t('contacts_merge.documents', { n: review.documents }))));
  lines.push(line(newEl('span', 'diff__same', t('contacts_merge.text'))));
  return lines;
}

// Where the two differ in `field`: its values, the kept one marked, and
// This | Other; a photo's face is drawn again only when the values change.
function differsLine({ field }) {
  const seg = accSeg(FIELD_NAMES[field], PICKS, 'this', value => pick(merge, field, value));
  let values = [newEl('span'), newEl('span')];
  let of = null; // the values, as JSON
  const el = line(`${FIELD_NAMES[field]}:`, values[0], '\u00b7', values[1], seg);
  const fill = ({ vault, google }) => {
    const now = JSON.stringify([vault, google]);
    if (of !== now) {
      of = now;
      const drawn = [valueEl('', field, vault), valueEl('', field, google)];
      values.forEach((value, i) => value.replaceWith(drawn[i]));
      values = drawn;
    }
    const current = merge.picked.has(field) ? 'other' : 'this';
    values[0].className = current === 'this' ? 'diff__kept' : 'diff__same';
    values[1].className = current === 'other' ? 'diff__kept' : 'diff__same';
    setSeg(seg, current);
  };
  return { el, fill };
}
