// The vault panel (ui.md#vault-panel): the topics (starred first, the
// archived folded), each leading to its page, after No topic, and the
// sources, each a filter, with their counts; renaming, adding, starring and dropping onto topics;
// each pill's menu (a topic's, features/topics.js; a source's import,
// sync and settings); the vault's name and menu. It renders at most
// once per frame (`scheduleRenderSidebar`), following the model (app.js).
// The filter bar (features/filter-bar.js) filters by several, and by labels.

import { $, keyedList, newEl, oncePerFrame, placeChildren, pressable, setAria, titled } from '../core/dom.js';
import { rpcCall } from '../core/rpc.js';
import { registerAction, registerActions, runAction } from '../core/actions.js';
import { t } from '../core/text.js';
import { canRun, showError, store, vaultOpen } from '../model/state.js';
import { NO_TOPIC, accounts, entities, pageTopic, sourceKeyOf, topics, topicsInOrder, topicsOf } from '../model/entities.js';
import { joinTopic, setTitle, structureCall } from '../model/structure.js';
import { BLUEPRINTS, kindIcon, newTopicBlock } from '../model/blueprint.js';
import { IMPORT_ICON, KIND_ICONS, iconEl } from '../ui/icons.js';
import { onEditEnd, penButton } from '../ui/field.js';
import { menuOnRightClick, showMenu } from '../ui/menu.js';
import { dropTarget } from '../ui/dropzone.js';
import { onlyOrNone, openTopic, selectFilter } from './selection.js';
import { toggleStar, topicMenu } from './topics.js';
import { openNewTopic } from './lenses/topic-page.js';
import { accountSources, addSourceItems, lensOf, syncCalendar, syncTaskList, vaultSources } from './sources.js';
import { onWaiting, waitingOf } from '../model/contacts-sync.js';
import { openContactsImport } from './import/contacts.js';
import { canImport, importLabel, importWatch, openWatch, renameWatch } from './workspace/folders.js';
import { openEmailFetch } from './import/email.js';
import { revealVault, switchVault } from './workspace/vault.js';

const topicsContainer = $('topics');
const sourcesContainer = $('sources');
const allTopicsEl = $('all-topics');
const noTopicEl = $('no-topic');
const allSourcesEl = $('all-sources');

// ----------------------------------------------------------------------------
// The sidebar's per-topic counts are derived, never sent
// (panel.md#host-pushes): the entities whose `topics` list the
// topic, those in none for No topic, and every one for All Topics
// and All Sources -- the entries, as the lenses count them; the files only
// on the Vault page. Re-rendered at most once per frame, since every
// `entity` event of a scan may change it.
export const scheduleRenderSidebar = oncePerFrame(renderSidebar);
onWaiting(scheduleRenderSidebar);

// A sidebar row without its count and highlight, which `updateNavItem` sets;
// `nameNavItem` changes its name.
// `pen` ({ title, onClick }) becomes a pen right after the name;
// `menu(button)`, the items of the row's menu, a round button with three dots at its right
// end, in the count's place: both are shown while the row is hovered or has
// the focus. A right-click on the row (the Menu key and Shift+F10 too) opens
// the same menu, at its point. `onClick`s get the row.
function sidebarNavItem(className, name, classIcon, icon, onClick, { pen, menu } = {}) {
  const el = pressable(newEl('a', className));
  const elName = newEl('span', 'nav-item__name', name);
  const elCount = newEl('span', 'meta nav-item__count');
  const elIcon = iconEl(icon, classIcon);
  el.append(elIcon, elName);
  if (pen) {
    const btn = penButton(pen.title, e => {
      e.stopPropagation();
      pen.onClick(el);
    });
    btn.classList.add('nav-item__pen');
    el.appendChild(btn);
  }
  el.appendChild(elCount);
  if (menu) {
    const btn = newEl('button', 'icon-btn icon-btn--quiet nav-item__more', '\u22ef');
    btn.type = 'button';
    btn.setAttribute('aria-haspopup', 'menu');
    titled(btn, t('menu.actions', { name }));
    btn.addEventListener('click', e => {
      e.stopPropagation();
      showMenu(btn, menu(btn));
    });
    el.appendChild(btn);
    menuOnRightClick(el, btn, () => menu(btn));
  }
  el.addEventListener('click', onClick);
  return el;
}

function nameNavItem(row, name) {
  const nameEl = row.querySelector('.nav-item__name');
  if (nameEl.textContent === name) return;
  nameEl.textContent = name;
  const more = row.querySelector('.nav-item__more');
  if (more) titled(more, t('menu.actions', { name }));
}

// `current`: the row's topic has its page shown, or its source is picked; `starred`: a
// topic is starred.
function updateNavItem(row, count, current, starred) {
  const countEl = row.querySelector('.nav-item__count');
  if (countEl.textContent !== String(count)) countEl.textContent = count;
  setAria(row, 'aria-current', current);
  setAria(row, 'aria-selected', starred);
}

// The row being renamed in place (see `editSidebarName`): while it is,
// `renderSidebar` leaves the sidebar alone, and runs once the edit ends.
let sidebarEditing = false;

// Swap `row`'s name for a text input: Enter or leaving it commits (calling
// `commit` with the trimmed text if it changed), Esc cancels.
function editSidebarName(row, name, commit) {
  const nameEl = row.querySelector('.nav-item__name');
  const input = newEl('input', 'nav-item__edit');
  input.value = name;
  input.setAttribute('aria-label', t('docs.name'));
  nameEl.replaceWith(input);
  row.classList.add('nav-item--editing');
  sidebarEditing = true;

  onEditEnd(input, save => {
    sidebarEditing = false;
    input.replaceWith(nameEl);
    row.classList.remove('nav-item--editing');
    const title = input.value.trim();
    if (save && title !== name) commit(title);
    scheduleRenderSidebar();
  });
  input.focus();
  input.select();
}

// The sidebar's rows, kept across renders: a scan re-renders the sidebar
// every frame, and a replaced row would lose its hover (flickering its action
// button), its drop-target highlight and the focus. A source's is another
// one once it gets a pen or loses it (`sourcePen`).
const topicRow = keyedList(({ id }) => id, buildTopicRow);
const sourceRow = keyedList(({ source }) => `${source.key}\n${!!sourcePen(source)}`, buildSourceRow);
let archivedRow = null; // the "Archived" row, once there is an archived topic

function buildTopicRow({ id, name }) {
  const el = sidebarNavItem('nav-item nav-item--topic', name, 'nav-item__icon nav-item__icon--star', '#i-star', () => openTopic(id),
    { pen: { title: t('header.rename'), onClick: row => editTopic(id, row) }, menu: btn => [filterByTopic(id), ...topicMenu(id, btn)] });
  el.dataset.id = id; // the drop target of `joinTopic`, see below
  const kind = iconEl('', 'nav-item__icon');
  el.querySelector('.nav-item__name').before(kind);
  // the mouse's star; the keyboard's is in the menu
  const star = el.querySelector('.nav-item__icon');
  star.addEventListener('click', e => {
    e.stopPropagation();
    toggleStar(id);
  });
  const fill = ({ name: now, icon, starred, archived, count, current }) => {
    nameNavItem(el, now);
    kind.querySelector('use').setAttribute('href', icon);
    el.classList.toggle('nav-item--archived', archived);
    updateNavItem(el, count, current, starred);
    // The star's symbol follows `starred`: an SVG's can't change in CSS.
    star.querySelector('use').setAttribute('href', starred ? '#i-star-filled' : '#i-star');
    titled(star, starred ? t('sidebar.unstar') : t('sidebar.star'));
  };
  return { el, fill };
}

// A row click filters by the source; its menu gets new things from it
// (`sourceMenu`). A source that syncs on its own says "auto" after its
// name; an account's contacts, how many wait to be reviewed.
function buildSourceRow({ source }) {
  const { key, name, icon, kind, watch, account } = source;
  let shown = source; // as it was last filled, for its pen
  const pen = sourcePen(source);
  const el = sidebarNavItem('nav-item nav-item--compact', name, 'nav-item__icon', icon, () => selectSource(key),
    watch || account ? { pen: pen && { title: pen.title, onClick: row => sourcePen(shown)?.onClick(row) }, menu: () => sourceMenu(key) } : {});
  const auto = newEl('span', 'meta nav-item__auto', t('sidebar.auto'));
  auto.title = t('sidebar.auto_title');
  const waiting = newEl('span', 'chip chip--label nav-item__waiting');
  if (account) el.querySelector('.nav-item__name').after(auto);
  if (kind === 'contacts') auto.after(waiting);
  const fill = ({ source: now, count, current }) => {
    shown = now;
    nameNavItem(el, now.name);
    updateNavItem(el, count, current);
    auto.hidden = !now.autoSync;
    if (kind !== 'contacts') return;
    const n = waitingOf(account);
    waiting.hidden = !n;
    waiting.textContent = n ? String(n) : '';
    waiting.title = t('sidebar.contacts_waiting', { n });
  };
  return { el, fill };
}

// How many entities each topic and each source has, and how many no topic.
function sidebarCounts() {
  const byTopic = new Map();
  const bySource = new Map();
  let noTopic = 0;
  for (const doc of entities.values()) {
    for (const id of doc.topics ?? []) byTopic.set(id, (byTopic.get(id) ?? 0) + 1);
    if (!topicsOf(doc).length) noTopic++;
    const key = sourceKeyOf(doc);
    if (key) bySource.set(key, (bySource.get(key) ?? 0) + 1);
  }
  return { byTopic, bySource, noTopic };
}

// Starred topics first; otherwise in the order they arrived, a new one
// last. The archived ones follow, folded under an "Archived" row (`archivedUnfolded`).
function renderTopicRows(byTopic) {
  const inOrder = topicsInOrder();
  const shown = pageTopic();
  const rows = topicRow(inOrder.map(({ id, name, topic, starred, archived }) =>
    ({ id, name, icon: kindIcon(topic), starred, archived, count: byTopic.get(id) ?? 0, current: id === shown })));
  const topicRows = rows.filter((_, i) => !inOrder[i].archived);
  const archivedRows = rows.filter((_, i) => inOrder[i].archived);
  if (archivedRows.length) {
    archivedRow ??= sidebarNavItem('nav-item nav-item--compact', t('sidebar.archived'), 'nav-item__icon disclosure', '#i-chevron-down', toggleArchived);
    archivedRow.setAttribute('aria-expanded', String(archivedUnfolded));
    updateNavItem(archivedRow, archivedRows.length, false, false);
    topicRows.push(archivedRow);
    if (archivedUnfolded) topicRows.push(...archivedRows);
  }
  placeChildren(topicsContainer, topicRows);
}

function renderSidebar() {
  if (sidebarEditing) return;
  const { byTopic, bySource, noTopic } = sidebarCounts();
  const { filter } = store.getState();
  renderTopicRows(byTopic);
  placeChildren(sourcesContainer, sourceRow(vaultSources().map(source =>
    ({ source, count: bySource.get(source.key) ?? 0, current: filter.sources.includes(source.key) }))));

  // a row is marked while it narrows the list; All Topics and All Sources,
  // the default, never are
  updateNavItem(allTopicsEl, entities.size, false);
  updateNavItem(noTopicEl, noTopic, filter.topics.includes(NO_TOPIC));
  updateNavItem(allSourcesEl, entities.size, false);
}

// Filter by this, in a topic's menu: the topic alone, or none if it was. Picked
// where nothing is filtered by it, it shows Documents.
function filterByTopic(id) {
  const { filter, selected_lens } = store.getState();
  const picked = onlyOrNone(filter.topics, id);
  const away = picked.length && ['topics', 'assistant'].includes(selected_lens);
  return {
    label: t('topic.filter_by'), checked: !picked.length,
    run: () => selectFilter({ topics: picked }, away ? { selected_lens: 'documents' } : {}),
  };
}

// Filter rows: No topic or all topics, one source or all
// (clicking the selected one again, or its "All" row, selects all). A
// click closes the open vault page (`selectFilter`, features/selection.js),
// even if the filter stays the same.

function selectSource(key) {
  const sources = onlyOrNone(store.getState().filter.sources, key);
  if (sources.length) onlySource(key);
  else selectFilter({ sources });
}

// The filter by the source `key` alone; an account's contacts show in People.
function onlySource(key) {
  selectFilter({ sources: [key] }, lensOf(key) === 'people' ? { selected_lens: 'people' } : {});
}

// Rename a topic in place; the host writes the new title (an empty one
// removes it) and pushes the topic back as `entity`.
function editTopic(topic_id, row) {
  const name = topics.get(topic_id)?.name ?? '';
  editSidebarName(row, name, title => setTitle(topic_id, title));
}

// A new topic of the kind `blueprint`: the host writes it with the
// blueprint's block (`newTopicBlock`); its page shows and its name opens
// there (`openNewTopic`).
function addTopic(blueprint) {
  const title = blueprint.untitled;
  const topic = newTopicBlock(blueprint);
  structureCall('create_topic', { title, topic }, topic_id => {
    if (topic_id) openNewTopic(topic_id);
    return store.getState();
  });
}

// Sources' last row, "+ Source": a place things come from set up
// (`addSourceItems`).
const addSourceEl = $('add-source');
addSourceEl.addEventListener('click', () => showMenu(addSourceEl, addSourceItems()));

// The New topic menu at `anchor`, the "+" of All Topics or the empty Topics
// lens's button: the kinds of topics, each with what it has.
export function pickNewTopic(anchor) {
  showMenu(anchor, BLUEPRINTS.map(blueprint => ({
    label: blueprint.title, icon: blueprint.icon, desc: blueprint.note, run: () => addTopic(blueprint),
  })), { head: t('sidebar.new_topic') });
}

const addTopicBtn = $('add-topic-btn');
titled(addTopicBtn, t('sidebar.new_topic'));
addTopicBtn.addEventListener('click', e => {
  e.stopPropagation();
  pickNewTopic(addTopicBtn);
});

for (const blueprint of BLUEPRINTS) {
  registerAction({
    id: `topic.new_${blueprint.name}`, group: 'new', title: blueprint.untitled, icon: blueprint.icon,
    also: `${blueprint.title}, ${t('sidebar.new_topic')}`,
    when: vaultOpen,
    run: () => addTopic(blueprint),
  });
}

// Dropping an entity (a table row, which drags its doc_id as text/plain; see
// features/lenses/documents.js) on a topic pill adds it to that topic. The
// listeners sit on the container, since `renderSidebar` replaces a renamed
// pill, possibly mid-drag. Only a pill is a valid drop target: over
// the gaps between them `dragover` isn't cancelled, so a drop there is a no-op.
dropTarget(topicsContainer, {
  over: ev => {
    const row = ev.target.closest('.nav-item--topic');
    return row && { el: row };
  },
  drop: ({ el: row }, ev) => {
    const doc_id = ev.dataTransfer.getData('text/plain');
    if (doc_id) joinTopic(doc_id, row.dataset.id);
  },
});

allTopicsEl.addEventListener('click', () => selectFilter({ topics: [] }));
noTopicEl.addEventListener('click', () => selectFilter({ topics: onlyOrNone(store.getState().filter.topics, NO_TOPIC) }));
allSourcesEl.addEventListener('click', () => selectFilter({ sources: [] }));

// The "Archived" row folds and unfolds the archived topics; not kept
// across restarts.
let archivedUnfolded = false;

function toggleArchived() {
  archivedUnfolded = !archivedUnfolded;
  scheduleRenderSidebar();
}

// The pen of a source whose name can be changed: a watch's, renamed with
// `set_watch` (empty, its folder's name), and a bank account's, its
// account's title (never empty); none while the account is
// gone, nor for an email's or a calendar's, which are Google's.
function sourcePen({ watch }) {
  if (!watch) return null;
  if (watch.type !== 'statements') {
    return { title: t('panel.rename'), onClick: row => editSidebarName(row, watch.name ?? '', name => renameWatch(watch.id, name)) };
  }
  const account = entities.get(watch.account);
  if (!account) return null;
  return {
    title: t('watch.rename_account'),
    onClick: row => editSidebarName(row, account.title ?? '', title => {
      if (title) setTitle(account.id, title);
    }),
  };
}

// What an account's source syncs with at once, by its kind.
const SYNC_CMDS = { calendar: 'calendar_sync', tasks: 'task_list_sync' };

// The menu of the source `key`, as it is when it opens: first what gets new
// things from it -- a watch's import (`importWatch`, dim while it can't,
// `canImport`), an account's email, calendar or task list sync (`syncSource`,
// the last two dim while the vault is being read) or its Import contacts,
// with its auto-sync -- then its settings, its pane under Sources.
function sourceMenu(key) {
  const source = vaultSources().find(s => s.key === key);
  if (!source) return [];
  const { kind, watch, account, autoSync } = source;
  if (watch) {
    return [
      { label: importLabel(watch), dim: !canImport(watch), run: canImport(watch) ? () => importWatch(watch.id) : undefined },
      { label: t('sidebar.menu_settings'), run: () => openWatch(watch.id) },
    ];
  }
  const waits = !canRun(SYNC_CMDS[kind]);
  const gets = kind === 'contacts'
    ? { label: t('contacts_import.open'), run: () => openContactsImport(account) }
    : { label: kind === 'email' ? t('sidebar.menu_fetch') : t('sidebar.menu_sync_now'), dim: waits, run: waits ? undefined : () => syncSource(source) };
  return [
    gets,
    { label: t('accounts.auto_sync'), checked: autoSync, run: () => setAutoSync(source, !autoSync) },
    { label: t('sidebar.menu_settings'), run: () => runAction('sources.open', account) },
  ];
}

// Auto-sync on or off, as the account's pane switches it; a refusal is said
// in the status bar.
function setAutoSync(source, enabled) {
  const { kind, account, calendar, list } = source;
  const [cmd, args] = {
    calendar: ['set_calendar_sync', { account, calendar, enabled }],
    tasks: ['set_task_list_sync', { account, list, enabled }],
    email: ['set_email_sync', { account, enabled }],
    contacts: ['set_contacts_sync', { account, enabled }],
  }[kind];
  rpcCall(cmd, args).catch(e => {
    if (e.code !== 'cancelled') showError(e.message);
  });
}

// The vault panel's rows as places Go to finds: a topic's page, the filter
// by a source.
function topicPlace({ id, name, topic, starred, archived }) {
  const n = () => [...entities.values()].filter(doc => doc.topics?.includes(id)).length;
  return {
    id: `place.${id}`, place: 'topic', archived, title: name || t('untitled'),
    icon: starred ? '#i-star-filled' : kindIcon(topic),
    end: () => (archived ? t('palette.archived_n', { n: n() }) : t('palette.topic_n', { n: n() })),
    run: () => openTopic(id),
  };
}

registerActions(() => [
  { id: 'place.all_topics', place: 'topic', title: t('sidebar.all_topics'), icon: '#i-layer', run: () => selectFilter({ topics: [] }) },
  { id: 'place.no_topic', place: 'topic', title: t('sidebar.no_topic'), icon: KIND_ICONS.topic.icon, run: () => selectFilter({ topics: [NO_TOPIC] }) },
  ...topicsInOrder().map(topicPlace),
  { id: 'place.all_sources', place: 'source', title: t('sidebar.all_sources'), icon: '#i-plug-connected', run: () => selectFilter({ sources: [] }) },
  ...vaultSources().map(({ key, name, icon, also }) => ({
    id: `place.source.${key}`, place: 'source', title: name, icon, also,
    end: () => t('palette.source_n', { n: [...entities.values()].filter(doc => sourceKeyOf(doc) === key).length }),
    run: () => onlySource(key),
  })),
].map(place => ({ ...place, when: vaultOpen })));

// An account's source's sync, its menu's first entry and Go to's: Email
// opens the Fetch email page (features/import/email.js); a calendar and
// a task list sync right away (`syncCalendar`, `syncTaskList`).
function syncSource(source) {
  if (source.kind === 'email') return openEmailFetch(source.account);
  if (source.kind === 'calendar') return syncCalendar(source.account, source.calendar, source.name);
  if (source.kind === 'tasks') return syncTaskList(source.account, source.list, source.name);
}

registerActions(() => [...accounts.values()].flatMap(accountSources).filter(source => source.kind !== 'contacts').map(source => ({
  id: `sync.${source.key}`, group: 'get', also: source.also,
  ...(source.kind === 'email'
    ? { title: t('sidebar.fetch_email_for', { name: source.name }), icon: IMPORT_ICON, page: true }
    : { title: t('sidebar.sync_now', { name: source.name }), icon: '#i-arrow-sync', when: () => canRun(SYNC_CMDS[source.kind]) }),
  run: () => syncSource(source),
})));

// ----------------------------------------------------------------------------
store.subscribe(pageTopic, scheduleRenderSidebar);
store.subscribe(state => state.vault_name,
  vault_name => { $('vault-name').textContent = vault_name || t('sidebar.no_vault'); });

// The vault menu: without a vault New vault... and Open a vault...; with one
// Switch vault..., Show in folder and New vault....
$('vault-menu-btn').addEventListener('click', ev => {
  ev.stopPropagation();
  const make = { label: t('vault.new_dots'), run: () => runAction('vault.new') };
  const items = vaultOpen()
    ? [
      { label: t('sidebar.switch_vault'), run: switchVault },
      { label: t('sidebar.show_in_folder'), run: revealVault },
      make,
    ]
    : [make, { label: t('vault.open_dots'), run: switchVault }];
  showMenu(ev.currentTarget, items);
});
