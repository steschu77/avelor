// Import contacts (ui.md#contacts-import, `contacts_read`,
// `contacts_import`): a Google account's contacts, read when it opens,
// reviewed against the vault's (model/contacts-import.js): what waits, the
// reviewed before on request, and those deleted in Google, narrowed by a
// filter that leaves what it hides ticked; written on
// Import as one step to undo, rendered into the expanded vault area while
// its op is "contacts". Opened from the People lens (Import), the Contacts row of an
// account on the Accounts page, and Go to. Esc closes it, Ctrl+Enter
// imports (`registerVaultPage`).

import { accEl } from '../../core/dom.js';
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
import { closeVaultArea, failedRetry, notice, openVaultOp, registerVaultPage, replaceVaultPage, setPageFocus } from '../../ui/page.js';
import { accSeg, keyedSeg } from '../../ui/segmented.js';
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
// rendering, the whole page on every change

function render() {
  if (imp) replaceVaultPage(pageOf(imp));
}

function pageOf(m) {
  const page = accEl('div', 'page cimp');
  const account = accounts.get(m.account);
  const where = [account?.email ?? t('accounts.google_account'), 'Google Contacts', ACCESS[account?.scope?.contacts]];
  const head = accEl('div', 'page-head');
  head.append(accEl('span', 'page-title', t('contacts_import.title')), accEl('span', 'meta cimp__where', where.filter(Boolean).join(' \u00b7 ')));
  page.append(head);
  if (m.error) {
    page.append(errorOf(m));
    return page;
  }
  if (!m.read) {
    page.append(accEl('div', 'page-text', t('contacts_import.reading')));
    return page;
  }
  page.append(accEl('div', 'page-text', t('contacts_import.intro', { n: m.read.people.length, date: pageDate(m.read.read, true) })));
  const matches = shownOf(m, m.review.matches);
  const news = shownOf(m, m.review.news);
  const labels = labelsOfNews({ news });
  if (labels.length) page.append(labelsPart(m, labels));
  const words = wordsOf(m.filter);
  const fits = row => found(words, row) && (!m.kept || m.kept.has(keyOf(row)));
  const [hits, newHits, goneHits] = [matches, news, m.review.gone].map(rows => rows.filter(fits));
  if (!matches.length && !news.length && !m.review.gone.length) page.append(accEl('div', 'page-text', t('contacts_import.nothing_new')));
  else page.append(filterOf(m));
  if ((words.length || m.kept) && !hits.length && !newHits.length && !goneHits.length && (matches.length || news.length || m.review.gone.length)) {
    page.append(accEl('div', 'page-text', m.kept?.size === 0 ? t('contacts_import.none_ticked') : t('contacts_import.none_found')));
  }
  if (hits.length) page.append(matchesPart(m, hits));
  if (newHits.length) page.append(newsPart(m, newHits));
  if (goneHits.length) page.append(gonePart(m, goneHits));
  const earlier = earlierOf(m).length;
  if (earlier) {
    const label = m.earlier ? t('contacts_import.hide_earlier', { n: earlier }) : t('contacts_import.show_earlier', { n: earlier });
    const toggle = button(label, () => {
      m.earlier = !m.earlier;
      setView(m);
      render();
    }, 'tool label cimp__more');
    toggle.dataset.focusKey = 'cimp-earlier';
    page.append(toggle);
  }
  if (m.review.nameless.length || m.review.twins.length) page.append(leftPart(m));
  page.append(footOf(m));
  if (m.importError) page.append(notice('error', m.importError));
  return page;
}

// The filter over the parts' rows and All or Ticked, each part starting
// again from the top; Refresh while Ticked shows a row unticked since.
function filterOf(m) {
  const box = accEl('input', 'input cimp__filter');
  box.type = 'search';
  box.value = m.filter;
  box.placeholder = t('contacts_import.filter');
  box.setAttribute('aria-label', t('contacts_import.filter'));
  box.spellcheck = false;
  box.dataset.focusKey = 'cimp-filter';
  box.addEventListener('input', () => {
    m.filter = box.value;
    m.shown = firstRows();
    setView(m);
    render();
  });
  const views = [['all', t('contacts_import.show_all')], ['ticked', t('contacts_import.show_ticked')]];
  const seg = accSeg(views, m.kept ? 'ticked' : 'all', view => {
    m.kept = view === 'ticked' ? tickedKeys(m) : null;
    m.shown = firstRows();
    render();
  });
  const bar = accEl('div', 'cimp__bar');
  bar.append(box, keyedSeg(seg, views, 'cimp-view'));
  if (stale(m)) {
    const refresh = button(t('contacts_import.refresh'), () => {
      m.kept = tickedKeys(m);
      setPageFocus('cimp-view:ticked');
      render();
    });
    refresh.dataset.focusKey = 'cimp-refresh';
    bar.append(refresh);
  }
  return bar;
}

function errorOf(m) {
  if (!HOST_SIDE.includes(m.error.code)) return failedRetry(m.error.message, () => readContacts(m));
  return notice('error', m.error.message, button(t('accounts.open'), () => runAction('accounts.open', m.account)));
}

function button(label, run, className = 'btn') {
  const el = accEl('button', className, label);
  el.type = 'button';
  el.addEventListener('click', run);
  return el;
}

function part(title, note) {
  const section = accEl('section', 'cimp__part');
  const head = accEl('div', 'section-head', title);
  head.append(accEl('span', 'section-head__note', note));
  section.append(head);
  return section;
}

// All and None over a part's `rows`, with what the part's `note` says.
function selectBar(m, rows, note) {
  const bar = accEl('div', 'select-bar');
  const all = on => () => {
    for (const row of rows) m.ticks.set(keyOf(row), on);
    render();
  };
  bar.append(button(t('email.select.all'), all(true), ''), button(t('email.select.none'), all(false), ''));
  bar.append(accEl('span', 'select-bar__note', note));
  return bar;
}

// The first rows of a part, then Show N more.
function shownRows(m, which, rows, draw) {
  const els = rows.slice(0, m.shown[which]).map(draw);
  const more = rows.length - m.shown[which];
  if (more > 0) {
    els.push(button(t('contacts_import.more', { n: more }), () => {
      m.shown[which] += PAGE;
      render();
    }, 'tool label cimp__more'));
  }
  return els;
}

// Google's labels, each with the circle its new contacts go to.
function labelsPart(m, labels) {
  const section = part(t('contacts_import.labels'), t('contacts_import.labels_note'));
  for (const { label, n } of labels) {
    const current = label === null ? m.noLabel : m.circles[label] ?? 'known';
    const seg = accSeg(CHOICES, current, circle => {
      if (label === null) m.noLabel = circle;
      else m.circles[label] = circle;
      render();
    });
    const row = accEl('div', 'list-row cimp-map');
    row.append(accEl('span', 'cimp-map__name', label ?? t('contacts_import.no_label')), accEl('span', 'meta', String(n)),
      keyedSeg(seg, CHOICES, `cimp-label:${label ?? ''}`));
    section.append(row);
  }
  return section;
}

function matchesPart(m, matches) {
  const section = part(t('contacts_import.matches'), t('contacts_import.matches_note', { n: matches.length }));
  section.append(selectBar(m, matches, t('contacts_import.vault_stays')));
  section.append(...shownRows(m, 'matches', matches, row => matchRow(m, row)));
  return section;
}

function newsPart(m, news) {
  const section = part(t('contacts_import.news'), t('contacts_import.news_note', { n: news.length }));
  section.append(selectBar(m, news, t('contacts_import.circle_note')));
  section.append(...shownRows(m, 'news', news, row => newRow(m, row)));
  return section;
}

// The vault's contacts whose contact Google deleted: a ticked one goes to
// the trash, the others stay without their link to Google.
function gonePart(m, gone) {
  const section = part(t('contacts_import.gone'), t('contacts_import.gone_note', { n: gone.length }));
  section.append(selectBar(m, gone, t('contacts_import.gone_ticked')));
  section.append(...shownRows(m, 'gone', gone, row => goneRow(m, row)));
  return section;
}

function leftPart(m) {
  const { nameless, twins } = m.review;
  const section = part(t('contacts_import.left'), t('contacts_import.left_note'));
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

// Import 25, merge 7, move 1 to the trash; Mark as reviewed with nothing
// ticked while something waits.
function footOf(m) {
  const { create, merge, trash } = importOf(m.account, m.review, m.read.labels, choiceOf(m));
  const [n, k, d] = [create.length, merge.length, trash.length];
  let label = t('contacts_import.import_n', { n });
  if (n && k) label = t('contacts_import.import_merge', { n, m: k });
  else if (k) label = t('contacts_import.merge_n', { n: k });
  if (d) label = n || k ? t('contacts_import.and_trash', { label, n: d }) : t('contacts_import.trash_n', { n: d });
  else if (!(n + k) && waits(m)) label = t('contacts_import.reviewed');
  const go = button('', importContacts, 'btn btn--primary');
  go.append(iconEl(IMPORT_ICON), accEl('span', '', label));
  go.disabled = m.importing || !(n + k + d || waits(m));
  go.dataset.focusKey = 'cimp-import';
  const foot = accEl('div', 'cimp__foot');
  foot.append(go, accEl('span', 'meta', shortcutText('Ctrl+Enter')), accEl('span', 'note cimp__stay', t('contacts_import.stay')));
  return foot;
}

// ----------------------------------------------------------------------------
// the rows

function tick(m, row) {
  const on = isTicked(m, row);
  const box = button('\u2713', () => {
    m.ticks.set(keyOf(row), !on);
    render();
  }, 'check');
  box.setAttribute('aria-pressed', String(on));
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
function matchRow(m, row) {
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
    const current = picked(m, row).has(field) ? 'google' : 'vault';
    const seg = keyedSeg(accSeg(PICKS, current, value => pick(m, row, field, value)), PICKS, `cimp-pick:${keyOf(row)}:${field}`);
    diff.append(line(`${FIELD_NAMES[field]}:`,
      accEl('span', current === 'vault' ? 'diff__kept' : 'diff__same', t('contacts_import.in_vault', { value: shown(field, vault) })),
      '\u00b7',
      accEl('span', current === 'google' ? 'diff__kept' : 'diff__same', t('contacts_import.in_google', { value: shown(field, google) })),
      seg));
  }
  const el = accEl('div', 'list-row cimp-row cimp-row--match');
  el.append(tick(m, row), faceEl(doc), who(doc.title, meta.filter(Boolean).join(' \u00b7 ')), diff);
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
function newRow(m, row) {
  const { person } = row;
  const { called, org, role } = person.contact;
  const about = called ? t('contacts_import.called', { called }) : [role, org].filter(Boolean).join(', ') || noteOf(person);
  const labels = person.labels.length
    ? accEl('span', 'chip cimp-row__labels', person.labels.join(', '))
    : accEl('span', 'meta', t('contacts_import.no_label'));
  labels.title = person.labels.join(', ');
  const seg = keyedSeg(accSeg(CHOICES, circleOfRow(m, row), circle => {
    m.circle.set(keyOf(row), circle);
    render();
  }), CHOICES, `cimp-circle:${keyOf(row)}`);
  const el = accEl('div', 'list-row cimp-row');
  const face = faceEl({ title: person.title, doc_id: person.resource, contact: person.contact });
  el.append(tick(m, row), face, who(person.title, [about, ...notes(person)].filter(Boolean).join(' \u00b7 ')),
    accEl('span', 'meta cimp-row__reach', reachOf(person)), labels, seg);
  return el;
}

// A row of Deleted in Google: the vault's contact, its circle and how to
// reach it.
function goneRow(m, row) {
  const { doc } = row;
  const circle = CIRCLES.find(([c]) => c === circleOf(doc))?.[1];
  const el = accEl('div', 'list-row cimp-row');
  el.append(tick(m, row), faceEl(doc), who(doc.title, [circle, reachOf({ contact: doc.contact ?? {} })].filter(Boolean).join(' \u00b7 ')));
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
