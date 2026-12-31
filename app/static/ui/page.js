// The pages of the expanded vault area (ui.md#layout). A page registers what
// Esc and Ctrl+Enter do on it (ui.md#keys-and-actions); `replaceVaultPage`
// shows it in place of the one shown as it opens, and a change fills the page
// in place.

import { $, newEl, oncePerFrame, placeChildren } from '../core/dom.js';
import { registerAction } from '../core/actions.js';
import { t } from '../core/text.js';
import { store } from '../model/state.js';
import { iconEl } from './icons.js';

// The pages of the expanded vault area: op -> { close, submit?, ofVault? }.
// While one is open, Esc closes it and Ctrl+Enter runs its main action
// (`submit`); an open menu takes Esc first. `ofVault: false`: it isn't about
// the open vault, and stays when another opens.
const vaultPages = new Map();

export function registerVaultPage(op, page) {
  vaultPages.set(op, page);
}

// The registered page shown in the expanded vault area, if any.
export function shownVaultPage() {
  const { vault_op, vault_expanded } = store.getState();
  return vault_expanded ? vaultPages.get(vault_op) : undefined;
}

registerAction({
  id: 'page.close', title: t('page.close'), shortcut: 'Escape',
  when: () => !!shownVaultPage(),
  run: () => shownVaultPage().close(),
});
registerAction({
  id: 'page.submit', title: t('page.submit'), shortcut: 'Ctrl+Enter',
  when: () => !!shownVaultPage()?.submit,
  run: () => shownVaultPage().submit(),
});

// ----------------------------------------------------------------------------
// Show `page` in the vault area in place of the one shown, as it opens;
// the area stays scrolled where it was (a page built again as a vault opens
// or closes).
export function replaceVaultPage(page) {
  const body = $('vault-area-body');
  const top = body.scrollTop;
  body.replaceChildren(page);
  body.scrollTop = top; // WebKit goes to the top if the page has container queries
}

// The kind of a new item's pane ('new:openai' for an AI account, 'new:images'
// for a folder watch), else null.
export function draftKind(selected) {
  return typeof selected === 'string' && selected.startsWith('new:') ? selected.slice(4) : null;
}

// ----------------------------------------------------------------------------
// The vault area is expanded only while a page is shown in it: a page
// opens it (`openVaultOp`), its x, Esc (`registerVaultPage`), a filter
// click or a lens picked closes it (`closeVaultArea`). The layout follows
// `vault_expanded` (features/layout.js).

// vault operations: selecting one titles the page and expands the panel
const vaultOpTitles = {
  new: t('vault_op.new'),
  vault: t('vault_op.vault'),
  about: t('about.name'),
  trash: t('vault_op.trash'),
};
const vaultAreaTitle = $('vault-area-title');

// Selecting an op titles its page and expands the vault area; each op renders its
// own body, a view (`registerView`) at once. Ops without a sidebar entry
// (Fetch email, Import scans) pass their title.
export function openVaultOp(op, title) {
  const { vault_op, vault_expanded } = store.getState();
  vaultAreaTitle.textContent = title ?? vaultOpTitles[op] ?? '';
  if (vault_op !== op) {
    $('vault-area-body').replaceChildren();
    store.setState({ vault_op: op });
  }
  store.setState({ vault_expanded: true });
  views.get(op)?.show(vault_op === op && vault_expanded);
}

// A page of the vault area built once and filled while it is shown; closed,
// it does nothing, and is filled again as it opens. Returns what asks for a
// fill in the next frame, for what isn't in the store.
// - `id`: its op;
// - `follows`: selectors of the state, a change of which fills it;
// - `shape(state)`: what it is built for, built again when that changes;
// - `build(shape)` gives the page's element, `fill(state, shape)` fills it;
// - `opened()`: it comes into view, before it is filled;
// - `ready(state)`: false while there is nothing to draw yet;
// - `placed(shape)`: it was filled and is in the page, to focus a control
//   asked for.
// It fills from `openVaultOp`, not as `vault_expanded` changes: then the
// area may not be laid out yet (features/layout.js).
const views = new Map(); // op -> { show }

export function registerView({
  id, follows, shape = () => null, build, fill, opened = () => {}, ready = () => true, placed = () => {},
}) {
  let page = null;
  let builtFor = null;
  const draw = () => {
    const state = store.getState();
    if (state.vault_op !== id || !state.vault_expanded || !ready(state)) return;
    const now = shape(state);
    const opening = !page?.isConnected || now !== builtFor;
    if (opening) {
      page = build(now);
      builtFor = now;
    }
    fill(state, now);
    if (opening) replaceVaultPage(page);
    placed(now);
  };
  const render = oncePerFrame(draw);
  const show = already => {
    if (!already) opened();
    render.cancel();
    draw();
  };
  views.set(id, { show });
  store.subscribe(follows, () => render());
  return render;
}

// Focus `el` on a page of the vault area. While the area slides open it is
// too narrow to scroll in: `el` comes into view once it has its width.
export function focusOnPage(el) {
  if (!el) return;
  el.focus({ preventScroll: true });
  const slides = document.querySelector('.shell').getAnimations?.() ?? [];
  Promise.allSettled(slides.map(slide => slide.finished)).then(() => {
    if (document.activeElement === el) el.scrollIntoView({ block: 'nearest' });
  });
}

export function closeVaultArea() {
  store.setState({ vault_expanded: false });
}

const closeBtn = $('vault-area-close-btn');
closeBtn.addEventListener('click', closeVaultArea);

// ----------------------------------------------------------------------------
// The top bar over the main view and the vault area: the tabs of the page
// shown, or its title if it has none (`registerPageTabs`), and its x; the lens
// tabs while no page is. It stays where it is, so nothing in it moves as a page
// opens or closes.

const topbar = document.querySelector('.topbar');
const lensTabs = $('lens-tabs');
const pageTabs = new Map(); // op -> its strip of tabs

// The pages `ops` have the tabs `strip` (`tabStrip`, ui/tab-strip.js), an
// element of the top bar.
export function registerPageTabs(strip, ops) {
  for (const op of ops) pageTabs.set(op, strip);
}

store.subscribe([state => state.vault_op, state => state.vault_expanded], ([vault_op, vault_expanded]) => {
  const shown = vault_expanded ? pageTabs.get(vault_op) ?? vaultAreaTitle : lensTabs;
  for (const el of new Set([lensTabs, vaultAreaTitle, ...pageTabs.values()])) el.hidden = el !== shown;
  closeBtn.hidden = !vault_expanded;
  topbar.classList.toggle('is-page', vault_expanded);
});

// ----------------------------------------------------------------------------
// A list + detail page (the Sources and AI models pages): the list of items
// with the tiles that add one, then the selected item's detail; each part
// is built from the component classes (css/components.css).

export function listDetailPage(list, detail) {
  const page = newEl('div', 'list-detail');
  page.append(list, detail);
  return page;
}

// The list, under the page's title and what the page is about.
export function pageList(title, text) {
  const list = newEl('div', 'page list-detail__list');
  list.append(newEl('div', 'page-title', title), newEl('div', 'page-text', text));
  return list;
}

// A heading over a part of the list.
export function listSection(label) {
  return newEl('div', 'label list-detail__section', label);
}

// An item of the list, its `icon` (if any) before its kind, `onSelect` on a
// click; `fillItemCard` fills it.
export function itemCard({ icon, onSelect }) {
  const card = newEl('button', 'tile item-card');
  card.type = 'button';
  const head = newEl('div', 'label item-card__head');
  if (icon) head.append(iconEl(icon));
  head.append(newEl('span', 'item-card__kind'), newEl('span', 'item-card__status'));
  card.append(head, newEl('div', 'item-card__title'), newEl('div', 'meta'));
  card.addEventListener('click', onSelect);
  return card;
}

// Fill an `itemCard`: its kind and `status`, its `title`, and a line about
// it (`sub`, cut to one line if `cut`); marked while `current`.
export function fillItemCard(card, { kind, status, title, sub, cut = false, current }) {
  const [head, titleEl, subEl] = card.children;
  head.querySelector('.item-card__kind').textContent = kind;
  head.querySelector('.item-card__status').textContent = status;
  titleEl.textContent = title;
  subEl.textContent = sub;
  subEl.className = cut ? 'meta item-card__cut' : 'meta';
  markCurrent(card, current);
}

// Mark a card or a tile that a page keeps as the item shown, or not.
export function markCurrent(el, current) {
  if (current) el.setAttribute('aria-current', 'true');
  else el.removeAttribute('aria-current');
}

// A tile that adds an item: `label`, then `hint` at its right (a menu's
// caret); `onClick(tile)` on a click, with the tile to anchor a menu to.
// A page that keeps it sets `aria-current` itself.
export function addTile({ label, hint, current, onClick }) {
  const tile = newEl('button', 'tile add-tile');
  tile.type = 'button';
  if (current) tile.setAttribute('aria-current', 'true');
  tile.append(label, newEl('span', 'label', hint));
  tile.addEventListener('click', () => onClick(tile));
  return tile;
}

// The detail of the selected item, or of a new one.
export function detailPane() {
  return newEl('div', 'page list-detail__detail');
}

// The detail's head: the kind's `icon`, if any, its kind and state
// (`label`), and an action (`button`) at its right.
export function detailHead(label, { icon, button } = {}) {
  const head = newEl('div', 'detail-head');
  if (icon) head.append(iconEl(icon));
  head.append(newEl('span', 'label', label));
  if (button) head.append(button);
  return head;
}

// The row of facts under the detail's title; a fact is a label, a value
// (text or an element) and an optional note (text or an element).
export function stats(...cells) {
  const row = newEl('div', 'stats');
  row.append(...cells);
  return row;
}

export function stat(label, value, note) {
  const cell = newEl('div', 'stat');
  cell.append(newEl('span', 'label', label));
  cell.append(typeof value === 'string' ? newEl('span', 'subtitle', value) : value);
  if (note) cell.append(typeof note === 'string' ? newEl('span', 'meta', note) : note);
  return cell;
}

// A fact of text kept by its page: `fillStat` writes its value and its
// note, which is hidden while there is none.
export function statCell(label) {
  const value = newEl('span', 'subtitle');
  const note = newEl('span', 'meta');
  return { el: stat(label, value, note), value, note };
}

export function fillStat(cell, value, note = null) {
  cell.value.textContent = value;
  cell.note.textContent = note ?? '';
  cell.note.hidden = !note;
}

// A notice in the detail: news ('info'), what failed ('error') or a hint
// ('hint'), of text and elements, a button after the text.
const NOTICE_TYPES = { info: 'prose', error: 'error-note', hint: 'note' };

export function notice(kind, ...content) {
  const el = newEl('div', `notice ${NOTICE_TYPES[kind]}`);
  el.append(...content);
  return el;
}

// What failed (`message`), with Retry, which calls `retry`.
export function failedRetry(message, retry) {
  const button = newEl('button', 'btn', t('page.retry'));
  button.type = 'button';
  button.addEventListener('click', retry);
  return notice('error', message, button);
}

// What failed, with Retry (`failedRetry`), kept: `fill(message)` words it.
export function keptFailedRetry(retry) {
  const text = document.createTextNode('');
  const el = failedRetry(text, retry);
  return { el, fill: message => { text.data = message; } };
}

// The detail's foot: what its action does (`text`), then the action.
export function detailFooter(text, button) {
  const footer = newEl('div', 'detail-footer');
  footer.append(newEl('span', 'page-text', text), button);
  return footer;
}

// ----------------------------------------------------------------------------
// A page of parts (Settings, About): the parts one under the other, beside
// a list that stays while they scroll. The list names each part with what
// it is now, a press going to the part, and the pages where more is, a
// press going there. Built once when its page opens, then filled.

// The page: the list's `title` and `text`, the parts' links, the `places`
// ([name, where, open]) under `elsewhere`, and a part for each of `ids`;
// `fill(id, { title, scope, now, rows })` fills one, its `rows` elements
// the page keeps.
export function partsPage({ title, text, elsewhere, places, ids }) {
  const parts = new Map(ids.map(id => [id, pagePart(id)]));
  const links = newEl('div', 'parts__links');
  links.append(...[...parts.values()].map(part => part.link));
  const others = newEl('div', 'parts__links');
  others.append(...places.map(([name, where, open]) => {
    const end = newEl('span', 'meta parts__place', where);
    end.append(iconEl('#i-chevron-right'));
    return partLink(name, end, open);
  }));
  const inner = newEl('div', 'parts__list');
  inner.append(newEl('div', 'page-title', title), newEl('div', 'page-text', text),
    listSection(t('page.here')), links, listSection(elsewhere), others);
  const list = newEl('div', 'page list-detail__list');
  list.append(inner);

  const detail = detailPane();
  detail.classList.add('parts__detail');
  detail.append(...[...parts.values()].map(part => part.el));
  const page = listDetailPage(list, detail);
  page.classList.add('list-detail--parts');
  return { page, fill: (id, content) => parts.get(id).fill(content) };
}

// A row of the list: its name, and at its end what it is now or where.
function partLink(name, end, open) {
  const row = newEl('button', 'list-row parts__link');
  row.type = 'button';
  const title = newEl('span', 'row-title', name);
  title.title = name;
  row.append(title, end);
  row.addEventListener('click', open);
  return row;
}

// A part and its row of the list, filled with its `title`, what it holds
// for (`scope`), what it is now (`now`) and its `rows`.
function pagePart(id) {
  const now = newEl('span', 'meta');
  const link = partLink('', now, () => showPart(id));
  const el = newEl('section', 'parts__part');
  el.id = `part-${id}`;
  const name = document.createTextNode('');
  const scopeEl = newEl('span', 'section-head__note');
  const head = newEl('div', 'label section-head');
  head.append(name, scopeEl);
  el.append(head);
  const fill = ({ title, scope, now: nowText, rows }) => {
    link.firstChild.textContent = link.firstChild.title = title;
    now.textContent = nowText;
    el.setAttribute('aria-label', title);
    name.data = title;
    scopeEl.textContent = scope;
    placeChildren(el, [head, ...rows]);
  };
  return { link, el, fill };
}

// Go to the part `id`, its first control focused.
function showPart(id) {
  const part = $(`part-${id}`);
  part.scrollIntoView({ block: 'start' });
  part.querySelector('[data-focus-key]:not([aria-pressed="false"])')?.focus({ preventScroll: true });
}

// A row of a part: its name over what it is (`note`, texts and elements), its
// controls at the end.
export function partRow(name, note, ...controls) {
  const row = newEl('div', 'part-row');
  const text = newEl('div', 'part-row__text');
  text.append(newEl('span', 'part-row__name', name), newEl('span', 'note'));
  row.append(text, newEl('div', 'part-row__control'));
  fillPartRow(row, note, controls);
  return row;
}

// Fill the `partRow` a page keeps anew: its `note`, its `controls`, and
// what shows `below` them.
export function fillPartRow(row, note, controls, below = []) {
  const [text, control] = row.children;
  text.lastChild.replaceChildren(...note);
  placeChildren(control, controls);
  placeChildren(row, [text, control, ...below]);
}

// ----------------------------------------------------------------------------
// Changes sent to the host for an item, shown until the last call for it
// has settled (the host's event, which comes before each answer, has the
// item then): `get(id)` the changes still shown; `send(id, change, call)`
// shows `change` and returns `call()`'s promise; `forget(id)` for an item
// that is gone.
export function sentDrafts() {
  const drafts = new Map(); // id -> the changes sent
  const pending = new Map(); // id -> how many of its calls are unsettled
  return {
    get: id => drafts.get(id),
    send(id, change, call) {
      drafts.set(id, { ...drafts.get(id), ...change });
      pending.set(id, (pending.get(id) ?? 0) + 1);
      return call().finally(() => {
        const left = (pending.get(id) ?? 1) - 1;
        if (left > 0) {
          pending.set(id, left);
        } else {
          pending.delete(id);
          drafts.delete(id);
        }
      });
    },
    forget(id) {
      drafts.delete(id);
      pending.delete(id);
    },
  };
}
