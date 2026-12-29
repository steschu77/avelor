// Workspace -> Accounts (accounts.md): the open vault's accounts, rendered
// into the expanded vault area while its op is "accounts" -- the Google
// accounts and their connect (google-accounts.js), then the AI providers
// (ai-accounts.js). A model picker's way here is the `accounts.open` action
// (`openAccountsPage`). The sidebar follows `accounts_rev` (app.js).

import { accEl, keyedList, placeChildren } from '../../core/dom.js';
import { registerAction } from '../../core/actions.js';
import { t } from '../../core/text.js';
import { accounts } from '../../model/entities.js';
import {
  addTile, detailPane, draftKind, itemCard, listDetailPage, listSection, markCurrent, pageList, focusOnPage,
  openVaultOp, registerView,
} from '../../ui/page.js';
import { isAiAccount } from './models.js';
import { vaultButtons } from '../welcome.js';
import { accountsPage } from './accounts.js';
import { fillGoogleCard, connectPane, googlePane } from './google-accounts.js';
import { fillAiCard, renderAiConnect, aiPane } from './ai-accounts.js';

// ----------------------------------------------------------------------------
// rendering: the page is built as it opens, and again as the vault opens
// or closes; its cards are kept by account id, and the detail pane is built
// for the account selected and filled while it stays

// The page's elements; `detail`: the pane shown, `{ key, el, fill, first }`
// (`accountDetail`).
const els = {};

// It follows the vault, the accounts, the entities, and what picked a model
// (the watches, the vault's settings: "Used by").
const render = registerView({
  id: 'accounts',
  follows: [
    state => state.vault_path, state => state.accounts_rev, state => state.entities_rev, state => state.watches_rev,
    state => state.settings_rev, state => state.vault_state,
  ],
  shape: state => !!state.vault_path,
  build: buildAccounts,
  fill: (_state, open) => {
    if (!open) return;
    fillAccountList();
    fillAccountDetail();
  },
  placed: open => {
    if (accountsPage.focusDraft && open) focusOnPage(els.detail.first?.());
    accountsPage.focusDraft = false;
  },
});

accountsPage.redraw = render;

function buildAccounts(open) {
  els.list = pageList(t('workspace.accounts'), t('accounts.intro'));
  els.detail = null;
  if (!open) {
    els.list.append(accEl('div', 'page-text', t('accounts.no_vault')), vaultButtons());
    els.page = listDetailPage(els.list, detailPane());
    return els.page;
  }
  els.listTop = [...els.list.children];
  els.cards = keyedList(account => account.id, accountCard);
  els.googleHead = listSection(t('sidebar.sources'));
  els.aiHead = listSection(t('accounts.ai_providers'));
  els.connectHead = listSection(t('accounts.connect'));
  els.addGoogle = addTile({
    label: t('accounts.google_account'),
    hint: t('accounts.sign_in_hint'),
    onClick: () => {
      accountsPage.selected = 'new';
      render();
    },
  });
  els.addAi = renderAiConnect();
  els.page = listDetailPage(els.list, detailPane());
  return els.page;
}

// The cards: the Google accounts', then the AI providers'.
function fillAccountList() {
  const all = [...accounts.values()];
  const cards = els.cards(all);
  const google = cards.filter((_, i) => !isAiAccount(all[i]));
  const ai = cards.filter((_, i) => isAiAccount(all[i]));
  markCurrent(els.addGoogle, accountsPage.selected === 'new');
  markCurrent(els.addAi, !!draftKind(accountsPage.selected));
  placeChildren(els.list, [
    ...els.listTop,
    ...(google.length ? [els.googleHead, ...google] : []),
    ...(ai.length ? [els.aiHead, ...ai] : []),
    els.connectHead, els.addGoogle, els.addAi,
  ]);
}

function accountCard({ id }) {
  const el = itemCard({
    onSelect: () => {
      accountsPage.selected = id;
      render();
    },
  });
  return { el, fill: account => (isAiAccount(account) ? fillAiCard : fillGoogleCard)(el, account) };
}

// The selected account's pane, a new AI account's, or the Google connect.
function fillAccountDetail() {
  const kind = draftKind(accountsPage.selected);
  const account = accounts.get(accountsPage.selected);
  const key = kind || account ? accountsPage.selected : 'new';
  if (els.detail?.key !== key) {
    els.detail = { key, ...accountDetail(kind, account) };
    placeChildren(els.page, [els.list, els.detail.el]);
  }
  els.detail.fill();
}

function accountDetail(kind, account) {
  if (kind) return aiPane(accountsPage.selected, kind);
  if (!account) return connectPane();
  return isAiAccount(account) ? aiPane(account.id, account.kind) : googlePane(account.id);
}

// Open Workspace -> Accounts on `account`'s pane, or on the page as it is:
// the `accounts.open` action, a model picker's way here
// (features/workspace/models.js).
function openAccountsPage(account) {
  if (account) {
    accountsPage.selected = account;
  }
  openVaultOp('accounts');
}
registerAction({ id: 'accounts.open', title: t('accounts.open'), run: openAccountsPage });
