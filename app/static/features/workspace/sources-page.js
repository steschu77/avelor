// Workspace -> Sources (ui.md#sources): where the open vault's things come
// from -- its Google accounts (google-accounts.js), its folder watches and its
// bank accounts with their statements (folders.js) -- as one list with one
// selection (source-shown.js), then what adds one. The ways here are the
// actions `sources.open` and `sources.add`.

import { keyedList, newEl, placeChildren } from '../../core/dom.js';
import { registerAction, runAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { accounts, watches } from '../../model/entities.js';
import {
  addTile, detailPane, draftKind, focusOnPage, listDetailPage, listSection, markCurrent, openVaultOp, pageList,
  registerView,
} from '../../ui/page.js';
import { vaultButtons } from '../welcome.js';
import { bringIn } from '../whose.js';
import { isAiAccount } from './models.js';
import { sourceShown } from './source-shown.js';
import { connectPane, googleCard, googlePane } from './google-accounts.js';
import { renderAccountAdd, renderWatchAdd, watchCard, watchDetail, watchDetailKey, watchStartDraft } from './folders.js';

// The page's elements; `detail`: the pane shown, `{ key, el, fill, first }`.
const els = {};

// It follows the vault, the accounts, the watches, the entities (a statements
// watch's account, a calendar's Work of).
const render = registerView({
  id: 'sources',
  follows: [
    state => state.vault_path, state => state.accounts_rev, state => state.watches_rev, state => state.entities_rev,
    state => state.vault_state, state => state.shown_source,
  ],
  shape: state => !!state.vault_path,
  build: buildSources,
  fill: (_state, open) => {
    if (!open) return;
    const listed = listedSources();
    keepSelection(listed);
    fillList(listed);
    fillDetail();
  },
  placed: open => {
    if (sourceShown.focusDraft && open) focusOnPage(els.detail.first?.());
    sourceShown.focusDraft = false;
  },
});
sourceShown.redraw = render;

function buildSources(open) {
  els.list = pageList(t('workspace.sources'), t('sources.intro'));
  els.detail = null;
  if (!open) {
    els.list.append(newEl('div', 'page-text', t('sources.no_vault')), vaultButtons());
    els.page = listDetailPage(els.list, detailPane());
    return els.page;
  }
  els.listTop = [...els.list.children];
  els.googleCards = keyedList(account => account.id, googleCard);
  els.watchCards = keyedList(watch => watch.id, watchCard);
  els.accountCards = keyedList(watch => watch.id, watchCard);
  els.googleHead = listSection(t('sources.section.google'));
  els.foldersHead = listSection(t('sources.section.folders'));
  els.accountsHead = listSection(t('watch.section.accounts'));
  els.addHead = listSection(t('sources.section.add'));
  els.addGoogle = addTile({
    label: t('accounts.google_account'),
    hint: t('accounts.sign_in_hint'),
    onClick: () => runAction('sources.add', 'google'),
  });
  els.addWatch = renderWatchAdd();
  els.addAccount = renderAccountAdd();
  els.page = listDetailPage(els.list, detailPane());
  return els.page;
}

function listedSources() {
  const all = [...watches.values()];
  return {
    google: [...accounts.values()].filter(account => !isAiAccount(account)),
    folders: all.filter(watch => watch.type !== 'statements'),
    statements: all.filter(watch => watch.type === 'statements'),
  };
}

// What is gone, or nothing yet, gives way to the list's first.
function keepSelection({ google, folders, statements }) {
  const { selected } = sourceShown;
  const listed = [...google, ...folders, ...statements];
  if (draftKind(selected) || listed.some(({ id }) => id === selected)) return;
  sourceShown.selected = listed[0]?.id ?? null;
}

function fillList({ google, folders, statements }) {
  const kind = draftKind(sourceShown.selected);
  markCurrent(els.addGoogle, kind === 'google');
  markCurrent(els.addWatch, !!kind && kind !== 'google' && kind !== 'statements');
  markCurrent(els.addAccount, kind === 'statements');
  placeChildren(els.list, [
    ...els.listTop,
    ...(google.length ? [els.googleHead, ...els.googleCards(google)] : []),
    ...(folders.length ? [els.foldersHead, ...els.watchCards(folders)] : []),
    ...(statements.length ? [els.accountsHead, ...els.accountCards(statements)] : []),
    els.addHead, els.addGoogle, els.addWatch, els.addAccount,
  ]);
}

// The pane of what is selected, built when that changes; without a source,
// what one is.
function fillDetail() {
  const { selected } = sourceShown;
  const google = selected === 'new:google' || accounts.has(selected);
  const key = google ? selected : watchDetailKey(selected) ?? 'none';
  if (els.detail?.key !== key) {
    els.detail = { key, ...detail(key, selected, google) };
    placeChildren(els.page, [els.list, els.detail.el]);
  }
  els.detail.fill();
}

function detail(key, selected, google) {
  if (google) return selected === 'new:google' ? connectPane() : googlePane(selected);
  if (key !== 'none') return watchDetail(selected);
  const el = detailPane();
  el.append(newEl('div', 'page-text', t('sources.none_yet')));
  return { el, fill: () => {} };
}

// Sources on the pane of `id` (an account or a watch), or on the page as it
// is.
function openSource(id) {
  if (id) sourceShown.selected = id;
  openVaultOp('sources');
}
registerAction({ id: 'sources.open', title: t('sources.open'), run: openSource });

// Sources on a new source's pane: 'google', or a watch type; in the sample
// it is asked first whose it is (`bringIn`).
function addSource(kind) {
  if (kind === 'google') sourceShown.selected = 'new:google';
  else watchStartDraft(kind);
  openVaultOp('sources');
}
registerAction({ id: 'sources.add', run: kind => bringIn(() => addSource(kind)) });
