// Import contacts (ui.md#contacts-import, `contacts_read`,
// `contacts_import`): a Google account's contacts, read when it opens,
// reviewed against the vault's (model/contacts-import.js): what waits, the
// reviewed before on request, and those deleted in Google, narrowed by a
// filter that leaves what it hides ticked; written on
// Import as one step to undo, rendered into the expanded vault area while
// its op is "contacts". Opened from the People lens (Import), the Contacts row of an
// account on the Accounts page, and Go to. Esc closes it, Ctrl+Enter
// imports (`registerVaultPage`). Built as it opens, then filled on a change.

import { accEl, placeChildren } from '../../core/dom.js';
import { registerActions, runAction, shortcutText } from '../../core/actions.js';
import { DATE_FORMAT, compareText, pageDate, parseDate } from '../../core/format.js';
import { wordsOf } from '../../core/match.js';
import { newGroup, rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { circleOfLabels, importOf, labelsOfNews, reviewOf, tickedFirst } from '../../model/contacts-import.js';
import { keepRead, reviewed } from '../../model/contacts-sync.js';
import { accounts } from '../../model/entities.js';
import { CIRCLES, circleOf, contactFits, entryText } from '../../model/people.js';
import { store, vaultOpen } from '../../model/state.js';
import { faceEl } from '../../ui/face.js';
import { IMPORT_ICON, iconEl } from '../../ui/icons.js';
import { showMenu } from '../../ui/menu.js';
import { closeVaultArea, failedRetry, notice, openVaultOp, registerVaultPage, replaceVaultPage } from '../../ui/page.js';
import { accSeg, keyedSeg, setSeg } from '../../ui/segmented.js';
import { informUndoable } from '../../ui/statusbar.js';
import { selectLens } from '../selection.js';
import { readsContacts } from '../sources.js';

const OP = 'contacts';
const PAGE = 20; // rows of a part shown, then Show N more
const CHOICES = CIRCLES.filter(([circle]) => circle !== 'household').map(([circle, name, title]) => [circle, name, { title }]);
const PICKS = [['vault', t('contacts_import.vault')], ['google', t('contacts_import.google')]];
const FIELD_NAMES = {
  title: t('contacts_import.name'), called: t('contact.called'), org: t('contact.work'), role: t('contact.role'),
  birthday: t('contact.birthday'), email: t('contact.email'), phone: t('contact.phone'), address: t('contact.address'),
  photo: t('contact.photo'),
};
const ACCESS = { read: t('access.read'), full: t('access.full') };
const HOST_SIDE = ['unsupported', 'not_connected', 'not_found']; // fixed on the Accounts page

// The open page: { account, read (contacts_read's answer, null while
// read), error, review, circles (by label), noLabel, ticks, google, circle
// (each by a row's key: ticked or not, the fields whose value is Google's,
// a new contact's own circle), shown (rows of each part), earlier (the
// reviewed before shown), filter (the words typed), kept (on Ticked, the
// keys of the rows it shows; null on All), importing, importError }.
let imp = null;

const firstRows = () => ({ matches: PAGE, news: PAGE, gone: PAGE });

// ----------------------------------------------------------------------------
// opening and closing

// The import of `anchor`'s pick: the one Google account with contacts
// access, else a menu of them by address, else a menu saying how to get
// one.
export function pickContactsImport(anchor) {
  const able = [...accounts.values()].filter(readsContacts).sort((a, b) => compareText(a.email ?? '', b.email ?? ''));
  if (able.length === 1) return openContactsImport(able[0].id);
  if (able.length) {
    return showMenu(anchor, able.map(account => ({ label: account.email ?? t('accounts.google_account'), run: () => openContactsImport(account.id) })));
  }
  const google = [...accounts.values()].find(account => account.kind === 'google');
  showMenu(anchor, [
    { label: t('contacts_import.allow'), dim: true },
    { label: t('accounts.open'), run: () => runAction('accounts.open', google?.id ?? 'new') },
  ]);
}

export function openContactsImport(account) {
  if (!accounts.has(account)) return;
  const m = {
    account, read: null, error: null, review: null, circles: {}, noLabel: 'known',
    ticks: new Map(), google: new Map(), circle: new Map(), shown: firstRows(),
    earlier: false, filter: '', kept: null, importing: false, importError: null,
  };
  imp = m;
  openVaultOp(OP, t('contacts_import.title'));
  readContacts(m);
}

function readContacts(m) {
  m.read = null;
  m.error = null;
  render();
  rpcCall('contacts_read', { account: m.account }).then(read => {
    if (imp !== m) return;
    m.read = read;
    m.review = reviewOf(read);
    m.circles = { ...read.circles };
    keepRead(m.account, read);
    m.noLabel = read.no_label ?? 'known';
    render();
  }, e => {
    if (imp !== m) return;
    m.error = e;
    render();
  });
}

// Leaving the page (another op) forgets it.
store.subscribe(state => state.vault_op, vault_op => {
  if (vault_op !== OP) imp = null;
});

store.subscribe(state => state.accounts_rev, () => {
  if (imp && !accounts.has(imp.account)) closeVaultArea();
});

registerVaultPage(OP, { close: closeVaultArea, submit: () => importContacts() });

registerActions(() => [...accounts.values()].filter(readsContacts).map(account => ({
  id: `contacts.import.${account.id}`, group: 'get', icon: IMPORT_ICON, page: true, when: vaultOpen,
  title: t('contacts_import.from', { name: account.email ?? t('accounts.google_account') }),
  also: t('contacts_import.also'),
  run: () => openContactsImport(account.id),
})));

// ----------------------------------------------------------------------------
// the user's choices

const keyOf = row => (row.gone ? `gone:${row.doc.doc_id}` : row.person.resource);
const isTicked = (m, row) => m.ticks.get(keyOf(row)) ?? tickedFirst(row);
const isShown = (m, row) => row.gone || row.waits || m.earlier;
// The rows of a part that are shown: those that wait, else with the
// reviewed before.
const shownOf = (m, rows) => rows.filter(row => isShown(m, row));
const earlierOf = m => [...m.review.matches, ...m.review.news].filter(row => !row.waits);
const waits = m => m.review.gone.length > 0 || [...m.review.matches, ...m.review.news].some(row => row.waits);
// Whether the filter's `words` find a row: Google's contact, or the
// vault's it matches or that Google deleted.
const found = (words, row) => (!row.gone && contactFits(words, row.person)) || (!!row.doc && contactFits(words, row.doc));
const circleOfRow = (m, row) => m.circle.get(keyOf(row)) ?? circleOfLabels(row.person.labels, m.circles, m.noLabel);
const picked = (m, row) => m.google.get(keyOf(row)) ?? new Set();

function choiceOf(m) {
  return {
    circles: m.circles, noLabel: m.noLabel,
    ticked: row => isShown(m, row) && isTicked(m, row), circle: row => circleOfRow(m, row), google: row => picked(m, row),
  };
}

// The keys of the rows Import acts on. Ticked shows those it took when its
// view was set (switched to, the words or the reviewed before changed,
// Refresh), so a row unticked there stays until then.
function tickedKeys(m) {
  const { ticked } = choiceOf(m);
  return new Set([...m.review.matches, ...m.review.news, ...m.review.gone].filter(ticked).map(keyOf));
}

function setView(m) {
  if (m.kept) m.kept = tickedKeys(m);
}

function stale(m) {
  if (!m.kept) return false;
  const now = tickedKeys(m);
  return now.size !== m.kept.size || [...now].some(key => !m.kept.has(key));
}

function pick(m, row, field, value) {
  const fields = new Set(picked(m, row));
  if (value === 'google') fields.add(field);
  else fields.delete(field);
  m.google.set(keyOf(row), fields);
  render();
}

function importContacts() {
  const m = imp;
  if (!m?.review || m.importing) return;
  const request = importOf(m.account, m.review, m.read.labels, choiceOf(m));
  if (!request.create.length && !request.merge.length && !request.trash.length && !waits(m)) return;
  m.importing = true;
  m.importError = null;
  render();
  const group = newGroup('contacts');
  rpcCall('contacts_import', request, { step: group }).then(done => {
    reviewed(m.account);
    if (imp === m) closeVaultArea();
    informUndoable(doneText(done), group, { show: showsPeople(done) });
  }, e => {
    if (imp !== m) return;
    m.importing = false;
    m.importError = e.message;
    render();
  });
}

// The notice's Show: People, unless no contact came in or it is shown.
function showsPeople({ created, merged }) {
  if (!created && !merged) return null;
  return store.getState().selected_lens === 'people' ? null : () => selectLens('people');
}

// "Contacts from Google: 25 imported, 7 merged, 1 moved to the trash".
function doneText({ created, merged, trashed, failed }) {
  const parts = [
    created && t('contacts_import.done_created', { n: created }),
    merged && t('contacts_import.done_merged', { n: merged }),
    trashed && t('contacts_import.done_trashed', { n: trashed }),
    failed.length && t('contacts_import.done_failed', { n: failed.length }),
  ].filter(Boolean);
  return parts.length ? t('contacts_import.done', { parts: parts.join(', ') }) : t('contacts_import.done_reviewed');
}

// ----------------------------------------------------------------------------
// rendering: the page built for each opening (`of`, its state); a change
// fills it, a part's rows kept by key while the read stays, their ticks and
// picks pressed in place

const els = {};

function render() {
  const m = imp;
  if (!m) return;
  const opening = els.of !== m || !els.page.isConnected;
  if (opening) build(m);
  const account = accounts.get(m.account);
  const where = [account?.email ?? t('accounts.google_account'), 'Google Contacts', ACCESS[account?.scope?.contacts]];
  els.where.textContent = where.filter(Boolean).join(' \u00b7 ');
  placeChildren(els.page, [els.head, ...(m.error ? [errorEl(m)] : m.read ? fillRead(m) : [els.reading])]);
  if (opening) replaceVaultPage(els.page);
}

function build(m) {
  els.of = m;
  els.error = null;
  els.errorOf = null;
  els.left = null;
  els.leftOf = null;
  els.page = accEl('div', 'page cimp');
  els.head = accEl('div', 'page-head');
  els.where = accEl('span', 'meta cimp__where');
  els.head.append(accEl('span', 'page-title', t('contacts_import.title')), els.where);
  els.reading = accEl('div', 'page-text', t('contacts_import.reading'));
  els.intro = accEl('div', 'page-text');
  els.labels = { ...part(t('contacts_import.labels'), t('contacts_import.labels_note')), rows: new Map() };
  els.nothing = accEl('div', 'page-text', t('contacts_import.nothing_new'));
  buildBar();
  els.noneFound = accEl('div', 'page-text');
  els.parts = {
    matches: rowsPart('matches', t('contacts_import.matches'), t('contacts_import.vault_stays'), matchRow),
    news: rowsPart('news', t('contacts_import.news'), t('contacts_import.circle_note'), newRow),
    gone: rowsPart('gone', t('contacts_import.gone'), t('contacts_import.gone_ticked'), goneRow),
  };
  els.earlier = button('', () => {
    imp.earlier = !imp.earlier;
    setView(imp);
    render();
  }, 'tool label cimp__more');
  els.earlier.dataset.focusKey = 'cimp-earlier';
  buildFoot();
  els.importError = notice('error');
}

function fillRead(m) {
  els.intro.textContent = t('contacts_import.intro', { n: m.read.people.length, date: pageDate(m.read.read, true) });
  const out = [els.intro];
  const matches = shownOf(m, m.review.matches);
  const news = shownOf(m, m.review.news);
  const labels = labelsOfNews({ news });
  if (labels.length) out.push(fillLabels(m, labels));
  const words = wordsOf(m.filter);
  const fits = row => found(words, row) && (!m.kept || m.kept.has(keyOf(row)));
  const [hits, newHits, goneHits] = [matches, news, m.review.gone].map(rows => rows.filter(fits));
  const any = matches.length || news.length || m.review.gone.length;
  out.push(any ? fillBar(m) : els.nothing);
  if ((words.length || m.kept) && !hits.length && !newHits.length && !goneHits.length && any) {
    els.noneFound.textContent = m.kept?.size === 0 ? t('contacts_import.none_ticked') : t('contacts_import.none_found');
    out.push(els.noneFound);
  }
  const { parts } = els;
  if (hits.length) out.push(fillPart(m, parts.matches, hits, t('contacts_import.matches_note', { n: hits.length })));
  if (newHits.length) out.push(fillPart(m, parts.news, newHits, t('contacts_import.news_note', { n: newHits.length })));
  if (goneHits.length) out.push(fillPart(m, parts.gone, goneHits, t('contacts_import.gone_note', { n: goneHits.length })));
  const earlier = earlierOf(m).length;
  if (earlier) {
    els.earlier.textContent = m.earlier ? t('contacts_import.hide_earlier', { n: earlier }) : t('contacts_import.show_earlier', { n: earlier });
    out.push(els.earlier);
  }
  if (m.review.nameless.length || m.review.twins.length) out.push(leftOf(m));
  out.push(fillFoot(m));
  els.importError.textContent = m.importError ?? '';
  if (m.importError) out.push(els.importError);
  return out;
}

// What failed reading, made again when the error is another.
function errorEl(m) {
  if (els.errorOf !== m.error) {
    els.errorOf = m.error;
    els.error = HOST_SIDE.includes(m.error.code)
      ? notice('error', m.error.message, button(t('accounts.open'), () => runAction('accounts.open', m.account)))
      : failedRetry(m.error.message, () => readContacts(m));
  }
  return els.error;
}

// The filter over the parts' rows and All or Ticked, each part starting
// again from the top; Refresh while Ticked shows a row unticked since.
function buildBar() {
  const box = els.filter = accEl('input', 'input cimp__filter');
  box.type = 'search';
  box.placeholder = t('contacts_import.filter');
  box.setAttribute('aria-label', t('contacts_import.filter'));
  box.spellcheck = false;
  box.dataset.focusKey = 'cimp-filter';
  box.addEventListener('input', () => {
    imp.filter = box.value;
    imp.shown = firstRows();
    setView(imp);
    render();
  });
  const views = [['all', t('contacts_import.show_all')], ['ticked', t('contacts_import.show_ticked')]];
  els.view = keyedSeg(accSeg(views, 'all', view => {
    imp.kept = view === 'ticked' ? tickedKeys(imp) : null;
    imp.shown = firstRows();
    render();
  }), views, 'cimp-view');
  els.refresh = button(t('contacts_import.refresh'), () => {
    imp.kept = tickedKeys(imp);
    render();
    els.view.children[1].focus();
  });
  els.refresh.dataset.focusKey = 'cimp-refresh';
  els.bar = accEl('div', 'cimp__bar');
}

function fillBar(m) {
  setSeg(els.view, m.kept ? 'ticked' : 'all');
  placeChildren(els.bar, [els.filter, els.view, ...(stale(m) ? [els.refresh] : [])]);
  return els.bar;
}

function button(label, run, className = 'btn') {
  const el = accEl('button', className, label);
  el.type = 'button';
  el.addEventListener('click', run);
  return el;
}

function part(title, note = '') {
  const section = accEl('section', 'cimp__part');
  const head = accEl('div', 'section-head', title);
  const noteEl = accEl('span', 'section-head__note', note);
  head.append(noteEl);
  section.append(head);
  return { section, head, note: noteEl };
}

// A part of rows (`which`: matches, news or gone), each drawn by `draw`:
// All and None over the rows it shows (`rows`, those the filter finds),
// with what `barNote` says; the first rows, then Show N more.
function rowsPart(which, title, barNote, draw) {
  const p = { which, draw, rows: [], kept: new Map(), ...part(title) };
  const all = on => () => {
    for (const row of p.rows) imp.ticks.set(keyOf(row), on);
    render();
  };
  p.bar = accEl('div', 'select-bar');
  p.bar.append(button(t('email.select.all'), all(true), ''), button(t('email.select.none'), all(false), ''),
    accEl('span', 'select-bar__note', barNote));
  p.more = button('', () => {
    imp.shown[which] += PAGE;
    render();
  }, 'tool label cimp__more');
  return p;
}

function fillPart(m, p, rows, note) {
  p.rows = rows;
  p.note.textContent = note;
  const shown = rows.slice(0, m.shown[p.which]);
  const more = rows.length - m.shown[p.which];
  p.more.textContent = t('contacts_import.more', { n: more });
  placeChildren(p.section, [p.head, p.bar, ...shown.map(row => keptRow(m, p, row)), ...(more > 0 ? [p.more] : [])]);
  const listed = new Set(shown.map(keyOf));
  for (const key of p.kept.keys()) if (!listed.has(key)) p.kept.delete(key);
  return p.section;
}

// Google's labels, each with the circle its new contacts go to.
function fillLabels(m, labels) {
  const { rows } = els.labels;
  const shown = labels.map(({ label, n }) => {
    const key = label ?? '';
    let kept = rows.get(key);
    if (!kept) {
      const seg = keyedSeg(accSeg(CHOICES, 'known', circle => {
        if (label === null) imp.noLabel = circle;
        else imp.circles[label] = circle;
        render();
      }), CHOICES, `cimp-label:${key}`);
      const count = accEl('span', 'meta');
      const row = accEl('div', 'list-row cimp-map');
      row.append(accEl('span', 'cimp-map__name', label ?? t('contacts_import.no_label')), count, seg);
      kept = { row, count, seg };
      rows.set(key, kept);
    }
    kept.count.textContent = String(n);
    setSeg(kept.seg, label === null ? m.noLabel : m.circles[label] ?? 'known');
    return kept.row;
  });
  placeChildren(els.labels.section, [els.labels.head, ...shown]);
  const listed = new Set(labels.map(({ label }) => label ?? ''));
  for (const key of rows.keys()) if (!listed.has(key)) rows.delete(key);
  return els.labels.section;
}

// What the import leaves out, the same for the whole read.
function leftOf(m) {
  if (els.leftOf !== m.review) {
    els.leftOf = m.review;
    els.left = leftPart(m);
  }
  return els.left;
}

function leftPart(m) {
  const { nameless, twins } = m.review;
  const { section } = part(t('contacts_import.left'), t('contacts_import.left_note'));
  if (nameless.length) {
    const reach = nameless.map(reachOf).filter(Boolean).join(', ');
    section.append(leftRow(t('contacts_import.nameless'), reach, nameless.length));
  }
  if (twins.length) {
    const joined = twins.map(person => t('contacts_import.twins_into', {
      names: person.twins.map(twin => twin.title).join(', '), title: person.title,
    }));
    section.append(leftRow(t('contacts_import.twins'), joined.join('; '), twins.reduce((n, person) => n + person.twins.length, 0)));
  }
  return section;
}

function leftRow(name, note, n) {
  const row = accEl('div', 'list-row cimp__left');
  const cell = accEl('span', 'cimp-map__name', name);
  if (note) cell.append(accEl('span', 'meta cimp__left-note', note));
  row.append(cell, accEl('span', 'meta', String(n)));
  return row;
}

function buildFoot() {
  els.goLabel = accEl('span', '');
  els.go = button('', importContacts, 'btn btn--primary');
  els.go.append(iconEl(IMPORT_ICON), els.goLabel);
  els.go.dataset.focusKey = 'cimp-import';
  els.foot = accEl('div', 'cimp__foot');
  els.foot.append(els.go, accEl('span', 'meta', shortcutText('Ctrl+Enter')), accEl('span', 'note cimp__stay', t('contacts_import.stay')));
}

// Import 25, merge 7, move 1 to the trash; Mark as reviewed with nothing
// ticked while something waits.
function fillFoot(m) {
  const { create, merge, trash } = importOf(m.account, m.review, m.read.labels, choiceOf(m));
  const [n, k, d] = [create.length, merge.length, trash.length];
  let label = t('contacts_import.import_n', { n });
  if (n && k) label = t('contacts_import.import_merge', { n, m: k });
  else if (k) label = t('contacts_import.merge_n', { n: k });
  if (d) label = n || k ? t('contacts_import.and_trash', { label, n: d }) : t('contacts_import.trash_n', { n: d });
  else if (!(n + k) && waits(m)) label = t('contacts_import.reviewed');
  els.goLabel.textContent = label;
  els.go.disabled = m.importing || !(n + k + d || waits(m));
  return els.foot;
}

// ----------------------------------------------------------------------------
// the rows, each kept with its tick and the fills of its picks

// The row of `row` in the part `p`, drawn again only for another read.
function keptRow(m, p, row) {
  const key = keyOf(row);
  let kept = p.kept.get(key);
  if (kept?.row !== row) {
    kept = { row, tick: tickOf(row), fills: [] };
    kept.el = p.draw(kept);
    p.kept.set(key, kept);
  }
  kept.tick.setAttribute('aria-pressed', String(isTicked(m, row)));
  for (const fill of kept.fills) fill(m);
  return kept.el;
}

function tickOf(row) {
  const box = button('\u2713', () => {
    imp.ticks.set(keyOf(row), !isTicked(imp, row));
    render();
  }, 'check');
  box.setAttribute('aria-label', row.gone ? t('contacts_import.trash_one', { title: row.doc.title }) : row.person.title);
  box.dataset.focusKey = `cimp-tick:${keyOf(row)}`;
  return box;
}

function who(title, meta) {
  const cell = accEl('span', 'cimp-row__who');
  cell.append(accEl('span', 'row-title', title));
  if (meta) cell.append(accEl('span', 'meta', meta));
  return cell;
}

// A row of Already in the vault: the vault's contact, how it was found,
// what Google adds and where it says otherwise, each with Vault | Google.
function matchRow(kept) {
  const { row } = kept;
  const { doc, person } = row;
  const circle = CIRCLES.find(([c]) => c === circleOf(doc))?.[1];
  const meta = [circle, foundBy(row), ...notes(person)];
  const diff = accEl('span', 'diff');
  if (row.same) diff.append(line(accEl('span', 'diff__same', t('contacts_import.same'))));
  for (const { field, entry, value } of row.adds) {
    if (field === 'photo') {
      diff.append(line(accEl('span', 'diff__add', FIELD_NAMES.photo)));
      continue;
    }
    const text = entry === undefined ? shown(field, value) : entryText(entry);
    diff.append(line(accEl('span', 'diff__add', text), accEl('span', 'meta', entry?.label ?? FIELD_NAMES[field])));
  }
  for (const { field, vault, google } of row.differs) {
    const seg = keyedSeg(accSeg(PICKS, 'vault', value => pick(imp, row, field, value)), PICKS, `cimp-pick:${keyOf(row)}:${field}`);
    const inVault = accEl('span', '', t('contacts_import.in_vault', { value: shown(field, vault) }));
    const inGoogle = accEl('span', '', t('contacts_import.in_google', { value: shown(field, google) }));
    diff.append(line(`${FIELD_NAMES[field]}:`, inVault, '\u00b7', inGoogle, seg));
    kept.fills.push(m => {
      const current = picked(m, row).has(field) ? 'google' : 'vault';
      inVault.className = current === 'vault' ? 'diff__kept' : 'diff__same';
      inGoogle.className = current === 'google' ? 'diff__kept' : 'diff__same';
      setSeg(seg, current);
    });
  }
  const el = accEl('div', 'list-row cimp-row cimp-row--match');
  el.append(kept.tick, faceEl(doc), who(doc.title, meta.filter(Boolean).join(' \u00b7 ')), diff);
  return el;
}

function foundBy(row) {
  if (row.by === 'google') return t('contacts_import.by_google');
  if (row.by === 'name') return t('contacts_import.by_name');
  return t('contacts_import.by', { key: row.key });
}

// What a row says of Google's contact beside its name: that it was several
// in Google, and a birthday left out.
function notes(person) {
  return [
    person.twins.length ? t('contacts_import.joined', { n: person.twins.length + 1 }) : null,
    person.birthday_without_year ? t('contacts_import.no_year') : null,
  ];
}

function line(...parts) {
  const el = accEl('span', 'diff__line');
  el.append(...parts);
  return el;
}

function shown(field, value) {
  return field === 'birthday' ? DATE_FORMAT.format(parseDate(value)) : value;
}

// A row of New from Google: its face, name, what it is called, its work or
// Google's note, how to reach it, its labels and its circle.
function newRow(kept) {
  const { row } = kept;
  const { person } = row;
  const { called, org, role } = person.contact;
  const about = called ? t('contacts_import.called', { called }) : [role, org].filter(Boolean).join(', ') || noteOf(person);
  const labels = person.labels.length
    ? accEl('span', 'chip cimp-row__labels', person.labels.join(', '))
    : accEl('span', 'meta', t('contacts_import.no_label'));
  labels.title = person.labels.join(', ');
  const seg = keyedSeg(accSeg(CHOICES, 'known', circle => {
    imp.circle.set(keyOf(row), circle);
    render();
  }), CHOICES, `cimp-circle:${keyOf(row)}`);
  kept.fills.push(m => setSeg(seg, circleOfRow(m, row)));
  const el = accEl('div', 'list-row cimp-row');
  const face = faceEl({ title: person.title, doc_id: person.resource, contact: person.contact });
  el.append(kept.tick, face, who(person.title, [about, ...notes(person)].filter(Boolean).join(' \u00b7 ')),
    accEl('span', 'meta cimp-row__reach', reachOf(person)), labels, seg);
  return el;
}

// A row of Deleted in Google: the vault's contact, its circle and how to
// reach it.
function goneRow(kept) {
  const { doc } = kept.row;
  const circle = CIRCLES.find(([c]) => c === circleOf(doc))?.[1];
  const el = accEl('div', 'list-row cimp-row');
  el.append(kept.tick, faceEl(doc), who(doc.title, [circle, reachOf({ contact: doc.contact ?? {} })].filter(Boolean).join(' \u00b7 ')));
  return el;
}

function noteOf(person) {
  const text = person.text.replace(/\s+/g, ' ');
  if (!text) return '';
  return t('contacts_import.note', { text: text.length > 60 ? `${text.slice(0, 59)}\u2026` : text });
}

function reachOf(person) {
  const { email = [], phone = [] } = person.contact;
  return [email[0], phone[0]].filter(Boolean).map(entryText).join(' \u00b7 ');
}
