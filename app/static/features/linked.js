// The Linked tab of the panel's context column (panel.md#links):
// the links of what the panel shows (`contextTarget`) -- the entity it
// links to and those that link to it -- and a search over the titles in
// the vault panel's filter to link it to another. The card's Link button
// opens it (`openLinkedTab`). A target's part is built once, so the search
// keeps its focus and its text; the lists are drawn anew as the entities
// or the filter change (`drawRows`). Links are written with `setLinkLocal`.

import { registerAction } from '../core/actions.js';
import { $, accEl, oncePerFrame } from '../core/dom.js';
import { linkFrom } from '../editor/links.js';
import { newGroup } from '../core/rpc.js';
import { titled } from '../core/dom.js';
import { DATE_FORMAT } from '../core/format.js';
import { t } from '../core/text.js';
import { store } from '../model/state.js';
import {
  entities, likelyFirst, matchesFilter, projectsInOrder, threadMatchesFilter, threads,
} from '../model/entities.js';
import { linksOf } from '../model/links.js';
import { setLinkLocal } from '../model/structure.js';
import { drawRows } from '../ui/field.js';
import { informUndoable } from '../ui/statusbar.js';
import { iconEl } from '../ui/icons.js';
import { showMenu } from '../ui/menu.js';
import { selectTransaction, selectById } from './selection.js';
import {
  contextTarget, registerContextTab, shownContextTab,
} from './context.js';
import { linkTarget } from './chips.js';

const LINKED_RESULTS = 20; // the search shows at most this many
const NO_FILTER = { selected_project: null, selected_source: null, selected_labels: [], word_filter: null };

const linkedTabEl = $('context-linked');
let linkedShown = null; // { target, query, els } of the target shown

registerContextTab({ id: 'linked', title: t('linked.tab'), el: linkedTabEl, show: focus => renderLinkedTab(focus) });

store.subscribe(contextTarget, () => {
  if (shownContextTab() === 'linked') renderLinkedTab();
});

// A link written, an entity changed, another filter in the vault panel: the
// lists follow.
const scheduleLinkedLists = oncePerFrame(() => {
  if (shownContextTab() === 'linked') renderLinkedLists();
});
store.subscribe([
  state => state.entities_rev, state => state.cards_rev, state => state.selected_project,
  state => state.selected_source, state => state.selected_labels, state => state.word_filter,
], scheduleLinkedLists);

// Whether the entity or thread `id` can be written: its link set.
function linkedWritable(id) {
  return !!(entities.get(id) ?? threads.get(id))?.writable;
}

// Show the links of what the panel shows; the same target's part stays as
// it is (and keeps the focus), only its lists are drawn anew. `focus`:
// the search takes it.
function renderLinkedTab(focus = false) {
  const target = contextTarget(store.getState());
  if (linkedShown?.target !== target) buildLinkedTab(target);
  renderLinkedLists();
  if (focus) linkedShown.els.search?.focus({ preventScroll: true });
}

// The part of `target` ('' for nothing shown): "Links to", "Linked from",
// and the search when its link can be set.
function buildLinkedTab(target) {
  linkedShown = { target, query: '', els: {} };
  if (!target) {
    linkedTabEl.replaceChildren(accEl('div', 'note', t('linked.select_hint')));
    return;
  }
  const els = linkedShown.els;
  els.to = accEl('div');
  els.from = accEl('div');
  const parts = [
    accEl('div', 'section-head', t('linked.to')), els.to,
    accEl('div', 'section-head linked__head', t('linked.from')), els.from,
  ];
  if (linkedWritable(target)) {
    els.head = accEl('div', 'section-head linked__head');
    els.search = accEl('input', 'input linked__search');
    els.search.type = 'search';
    els.search.placeholder = t('linked.search');
    els.search.setAttribute('aria-label', t('linked.search'));
    els.search.addEventListener('input', () => {
      linkedShown.query = els.search.value;
      renderLinkedResults();
    });
    els.search.addEventListener('keydown', e => {
      if (e.key !== 'Enter') return;
      e.preventDefault();
      const first = linkedResults(target, linkedShown.query)[0];
      if (first) relink(target, first);
    });
    els.results = accEl('div');
    parts.push(els.head, els.search, els.results);
  }
  linkedTabEl.replaceChildren(...parts);
}

// The lists of the target shown: its links, both ways, and the results,
// under "Change the link" while it has one, else "Link to...".
function renderLinkedLists() {
  const target = linkedShown?.target;
  if (!target) return;
  const { to, from, items } = linksOf(target);
  if (linkedShown.els.head) linkedShown.els.head.textContent = to ? t('linked.change') : t('linked.link_to');
  const unlink = id => (linkedWritable(id) ? () => setLinkLocal(id, null) : null);
  const none = () => accEl('div', 'meta linked__none', t('linked.none'));

  const keyed = (key, id, options) => [key, linkedRow(id, { key, ...options })];
  const rows = [
    ...from.map(id => keyed(id, id, { onRemove: unlink(id) })),
    ...items.map((item, i) => keyed(`${item.doc_id}:${item.transaction ?? `at-${i}`}`, item.doc_id, {
      label: item.title || null,
      onPick: item.transaction ? () => selectTransaction(item.doc_id, item.transaction) : null,
    })),
  ];
  drawRows(linkedShown.els.to, [to ? keyed(to, to, { onRemove: unlink(target) }) : ['', none()]], renderLinkedLists);
  drawRows(linkedShown.els.from, rows.length ? rows : [['', none()]], renderLinkedLists);
  renderLinkedResults();
}

// The search's results: a pick links the target to it.
function renderLinkedResults() {
  const { target, query, els } = linkedShown;
  if (!els.results) return;
  const rows = linkedResults(target, query).map(id => [id, linkedRow(id, {
    key: id,
    title: t('linked.link_this'),
    onPick: () => relink(target, id),
  })]);
  drawRows(els.results, rows.length ? rows : [['', accEl('div', 'meta linked__none', t('linked.no_match'))]], renderLinkedResults);
}

// Link `target` to `to` (`setLinkLocal`), the Linked tab's pick.
function relink(target, to) {
  const was = (entities.get(target) ?? threads.get(target))?.linked_to;
  replacing(was, to, step => setLinkLocal(target, to, step));
}

// `send(step)` links something to `to` in place of `was`: a link replaced is
// said, with Undo (`informUndoable`). A transaction's link too
// (features/panel/transaction.js).
export function replacing(was, to, send) {
  if (!was || was === to || !linkTarget(was)) return send(undefined);
  const group = newGroup('link');
  const title = id => linkTarget(id)?.title || t('untitled');
  send(group).then(() => informUndoable(t('linked.replaced', { to: title(to), was: title(was) }), group));
}

// The entities and threads in the vault panel's filter (project, source,
// labels: `matchesFilter`; a thread while one of its members is; `scope`
// makes it another, a project's link's without the project) whose title
// holds `query` (any case), the likeliest for `target` first
// (`likelyFirst`), at most LINKED_RESULTS -- but `target`, what it links
// to (`current`, the target's own link by default; a transaction's card
// passes its transaction's, features/panel/transaction.js) and `skip`'s;
// `which`: 'entities' or 'threads' only.
function linkedResults(target, query, {
  current = (entities.get(target) ?? threads.get(target))?.linked_to, scope = state => state, which = null, skip = [],
} = {}) {
  const q = query.trim().toLowerCase();
  const state = scope(store.getState());
  const found = [
    ...(which === 'threads' ? [] : [...entities.values()].filter(doc => matchesFilter(doc, state))),
    ...(which === 'entities' ? [] : [...threads.values()].filter(thread => threadMatchesFilter(thread.id, state))),
  ]
    .map(doc => doc.id)
    .filter(id => id !== target && id !== current && !skip.includes(id))
    .filter(id => !q || (linkTarget(id)?.title ?? '').toLowerCase().includes(q));
  return likelyFirst(target, found).slice(0, LINKED_RESULTS);
}

// A "+" chip titled `title` whose menu offers what to link to
// (`showLinkMenu`). A transaction's link (features/panel/transaction.js) and
// a project's own (features/header.js).
export function linkMenuChip(title, pick) {
  const add = accEl('button', 'chip chip--action', '+');
  add.type = 'button';
  add.dataset.focusKey = 'link-add';
  titled(add, title);
  add.addEventListener('click', () => showLinkMenu(add, pick));
  return add;
}

// The menu at `anchor` that offers what to link to: `before()`'s items,
// then the likeliest entities and threads in the vault panel's filter
// (made another by `scope`; `which`: entities or threads only), the search
// finding the others (`linkedResults`, but `target`, `current` and
// `skip`'s). A pick calls `onPick(id)`. Also a project's Link to
// (features/header.js), and a card's thread to join or entity to make one
// with (features/panel/card-menu.js).
export function showLinkMenu(anchor, {
  target = null, current = null, before = () => [], scope = undefined, which = null, skip = [], onPick,
}) {
  const item = id => pickItem(id, onPick);
  const options = { current, scope, which, skip };
  const likely = linkedResults(target, '', options);
  const listed = new Set(likely);
  const found = text => linkedResults(target, text, options).filter(id => !listed.has(id)).map(item);
  showMenu(anchor, [...before(), { head: t('linked.suggested') }, ...likely.map(item)],
    { filter: { placeholder: t('linked.search'), extra: found } });
}
// for a card's menu, which this file's imports import (`linked.pick`)
registerAction({ id: 'linked.pick', run: showLinkMenu });

// A menu's item for `id`, which calls `onPick(id)`.
function pickItem(id, onPick) {
  const target = linkTarget(id);
  return { label: target?.title || t('untitled'), icon: target?.icon ?? '', run: () => onPick(id) };
}

// The menu that sets, changes or removes a link in a text (an editor's
// `pickLink`, editor.md#links): an address typed in, or the entities,
// threads and projects of the whole vault, whatever the vault panel filters
// by, the likeliest for `target` first. `vault` false: addresses only, the
// chat's, as a title there reaches the model.
export function showTextLinkMenu({ anchor, at, href, text }, { pick, remove, refocus }, { target = null, vault = true } = {}) {
  const linked = /^id:(.+)$/i.exec(href ?? '')?.[1] ?? null;
  const item = id => pickItem(id, () => pick(`id:${id}`, linkTarget(id)?.title || t('untitled')));
  const address = typed => ({ label: t('editor.link_to', { url: linkFrom(typed).url }), run: () => pick(linkFrom(typed).url, typed) });
  const options = { current: linked, scope: () => NO_FILTER };
  const known = linked && linkTarget(linked);

  const rows = typed => {
    const link = linkFrom(typed);
    const q = typed.toLowerCase();
    const found = !vault ? [] : [
      ...projectsInOrder().map(project => project.id)
        .filter(id => id !== target && id !== linked && linkTarget(id).title.toLowerCase().includes(q)),
      ...linkedResults(target, typed, options),
    ].map(item);
    if (!link) return found;
    return link.sure ? [address(typed), ...found] : [...found, address(typed)];
  };
  const selected = !href && linkFrom(text)?.sure ? text : '';
  const items = [
    ...(href ? [
      { label: known ? known.title || t('untitled') : href, icon: known?.icon, checked: true, run: () => {} },
      { label: t('editor.remove_link'), run: remove },
    ] : []),
    ...(selected ? [address(selected)] : []),
    ...(vault ? [{ head: t('linked.suggested') }, ...linkedResults(target, '', options).map(item)] : []),
  ];
  showMenu(anchor, items, {
    at, refocus,
    filter: { placeholder: vault ? t('editor.link_search') : t('editor.link_address'), value: linked ? '' : href ?? selected, rows },
  });
}
// for the panel and the chat, which this file's imports import
registerAction({ id: 'linked.text', run: showTextLinkMenu });

// One row: the icon, the title -- `label` instead, for a transaction --
// and the date of `id`, `meta` in its place (the Tasks tab's,
// features/new.js). A click on the title selects it, or runs `onPick`
// (titled `title`); an x calls `onRemove` (none without it). `key`, one of
// its own among the rows beside it, makes the focus keys (`drawRows`).
export function linkedRow(id, { key = null, label = null, title = t('linked.show_it'), meta = null, onPick = null, onRemove = null } = {}) {
  const target = linkTarget(id);
  const row = accEl('div', 'list-row linked__row');
  const name = accEl('button', 'row-title linked__name', label ?? (target?.title || t('untitled')));
  name.type = 'button';
  name.title = title;
  if (key) name.dataset.focusKey = key;
  name.addEventListener('click', onPick ?? (() => selectById(id)));
  const date = meta ?? accEl('span', 'meta', target?.date ? DATE_FORMAT.format(target.date) : '');
  row.append(iconEl(target?.icon ?? '', 'linked__icon'), name, date);
  if (onRemove) {
    const remove = accEl('button', 'tool');
    remove.type = 'button';
    remove.append(iconEl('#i-dismiss'));
    remove.title = t('panel.unlink');
    if (key) remove.dataset.focusKey = `${key}:remove`;
    remove.addEventListener('click', onRemove);
    row.append(remove);
  }
  return row;
}
