// Merge contacts (ui.md#contacts-merge, `contacts_merge`): another contact
// merged into the one whose card is shown, rendered into the expanded vault
// area while its op is "merge". First the other is picked, the likely ones
// first; then the review (model/contacts-merge.js): what joins, and where
// the two differ This | Other, This pressed. Opened from the card's menu
// and Go to. Esc closes it, Ctrl+Enter merges (`registerVaultPage`). Built
// as it opens, the review as a contact is picked, then filled on a change.

import { accEl, placeChildren } from '../core/dom.js';
import { registerAction, shortcutText } from '../core/actions.js';
import { DATE_FORMAT, parseDate } from '../core/format.js';
import { wordsOf } from '../core/match.js';
import { newGroup } from '../core/rpc.js';
import { t } from '../core/text.js';
import { orgName } from '../model/contacts-import.js';
import { candidatesOf, mergeOf, mergeReviewOf } from '../model/contacts-merge.js';
import { entities, projects } from '../model/entities.js';
import { CIRCLES, circleOf, contactFits, entryText } from '../model/people.js';
import { store, vaultOpen } from '../model/state.js';
import { structureCall } from '../model/structure.js';
import { faceEl } from '../ui/face.js';
import { closeVaultArea, notice, openVaultOp, registerVaultPage, replaceVaultPage } from '../ui/page.js';
import { accSeg, keyedSeg, setSeg } from '../ui/segmented.js';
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
const candidates = new Map(); // a contact's id -> { row, of: what it shows, as JSON }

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
  candidates.clear();
  els.page = accEl('div', 'page cmerge');
  els.head = accEl('div', 'page-head');
  els.keepName = accEl('span', 'meta');
  els.head.append(accEl('span', 'page-title', t('contacts_merge.title')), els.keepName);
  els.pickText = accEl('div', 'page-text');
  const filter = els.filter = accEl('input', 'form-input cmerge__filter');
  filter.type = 'search';
  filter.placeholder = t('contacts_merge.filter');
  filter.setAttribute('aria-label', t('contacts_merge.filter'));
  filter.dataset.focusKey = 'cmerge-filter';
  filter.addEventListener('input', () => {
    merge.filter = filter.value;
    merge.shown = PAGE;
    render();
  });
  filter.addEventListener('keydown', e => {
    const first = e.key === 'Enter' && !e.ctrlKey && candidateRows(merge)[0];
    if (first) pickOther(merge, first.doc.doc_id);
  });
  els.none = accEl('div', 'page-text');
  els.list = accEl('div', 'cmerge__list');
  els.more = button('', () => {
    merge.shown += PAGE;
    render();
  }, 'tool label cmerge__more');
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
  placeChildren(els.list, [...shown.map(candidateRow), ...(more > 0 ? [els.more] : [])]);
  const listed = new Set(shown.map(row => row.doc.doc_id));
  for (const id of candidates.keys()) if (!listed.has(id)) candidates.delete(id);
  return [els.pickText, els.filter, els.list];
}

// A contact that may be the other, refilled in place when what it shows
// changed, so a focused row stays focused.
function candidateRow({ doc, by, key }) {
  const found = by === 'name' ? t('contacts_merge.by_name') : by ? t('contacts_merge.by', { key }) : null;
  const meta = [circleName(circleOf(doc)), found].filter(Boolean).join(' \u00b7 ');
  const of = JSON.stringify([doc, meta]);
  const kept = candidates.get(doc.doc_id);
  if (kept?.of === of) return kept.row;
  const row = kept?.row ?? button('', () => pickOther(merge, doc.doc_id), 'list-row cmerge-row');
  row.replaceChildren(faceEl(doc), who(doc, meta));
  row.dataset.focusKey = `cmerge-pick:${doc.doc_id}`;
  candidates.set(doc.doc_id, { row, of });
  return row;
}

// ----------------------------------------------------------------------------
// the review

function buildReview(m) {
  const r = els.review = { other: m.other, of: null, lines: new Map() };
  r.pair = accEl('div', 'cmerge__pair');
  r.again = button(t('contacts_merge.another'), () => pickAgain(merge), 'tool label cmerge__again');
  r.joins = part(t('contacts_merge.joins'));
  r.differs = part(t('contacts_merge.differs'), t('contacts_merge.this_stays'));
  r.refs = accEl('div', 'page-text cmerge__refs');
  r.go = button(t('contacts_merge.merge'), mergeContacts, 'btn btn--primary');
  r.go.dataset.focusKey = 'cmerge-go';
  r.foot = accEl('div', 'cmerge__foot');
  r.foot.append(r.go, accEl('span', 'meta', shortcutText('Ctrl+Enter')));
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
      const el = accEl('div', 'cmerge__side');
      el.append(faceEl(doc), who(doc, note));
      return el;
    };
    placeChildren(r.pair, [side(keep, t('contacts_merge.stays')), side(other, t('contacts_merge.goes')), r.again]);
    r.joins.diff.replaceChildren(...joinLines(review));
    r.refs.textContent = t('contacts_merge.refs', { other: other.title, title: keep.title });
  }
  placeChildren(r.differs.diff, review.differs.map(differ => differsLine(m, r, differ)));
  const differing = new Set(review.differs.map(({ field }) => field));
  for (const field of r.lines.keys()) if (!differing.has(field)) r.lines.delete(field);
  r.go.disabled = m.merging;
  r.error.textContent = m.error ?? '';
  return [r.pair, r.joins.section, ...(review.differs.length ? [r.differs.section] : []), r.refs, r.foot,
    ...(m.error ? [r.error] : [])];
}

function part(title, note) {
  const section = accEl('section', 'cmerge__part');
  const head = accEl('div', 'section-head', title);
  if (note) head.append(accEl('span', 'section-head__note', note));
  const diff = accEl('div', 'diff');
  section.append(head, diff);
  return { section, diff };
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
function joinLines(review) {
  const lines = review.adds.map(({ field, entry, value }) => {
    const add = entry === undefined ? valueEl('diff__add', field, value) : accEl('span', 'diff__add', entryText(entry));
    return line(add, accEl('span', 'meta', entry?.label ?? FIELD_NAMES[field]));
  });
  const names = review.projects.map(id => projects.get(id)?.name).filter(Boolean);
  if (names.length) lines.push(line(accEl('span', 'diff__add', names.join(', ')), accEl('span', 'meta', t('contacts_merge.projects'))));
  if (review.labels.length) lines.push(line(accEl('span', 'diff__add', review.labels.join(', ')), accEl('span', 'meta', t('contacts_merge.labels'))));
  if (review.documents) lines.push(line(accEl('span', 'diff__add', t('contacts_merge.documents', { n: review.documents }))));
  lines.push(line(accEl('span', 'diff__same', t('contacts_merge.text'))));
  return lines;
}

// Where the two differ in `field`: its values, the kept one marked, and
// This | Other, kept while the field differs; its values refilled when they
// change.
function differsLine(m, r, { field, vault, google }) {
  let kept = r.lines.get(field);
  if (!kept) {
    const seg = keyedSeg(accSeg(PICKS, 'this', value => pick(merge, field, value)), PICKS, `cmerge-pick:${field}`);
    const values = [accEl('span'), accEl('span')];
    kept = { line: line(`${FIELD_NAMES[field]}:`, values[0], '\u00b7', values[1], seg), seg, values, of: null };
    r.lines.set(field, kept);
  }
  const of = JSON.stringify([vault, google]);
  if (kept.of !== of) {
    kept.of = of;
    const values = [valueEl('', field, vault), valueEl('', field, google)];
    kept.values.forEach((el, i) => el.replaceWith(values[i]));
    kept.values = values;
  }
  const current = m.picked.has(field) ? 'other' : 'this';
  kept.values[0].className = current === 'this' ? 'diff__kept' : 'diff__same';
  kept.values[1].className = current === 'other' ? 'diff__kept' : 'diff__same';
  setSeg(kept.seg, current);
  return kept.line;
}
