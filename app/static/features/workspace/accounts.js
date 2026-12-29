// What the Google and the AI accounts share on the Accounts page (accounts.md):
// the account shown, the last failed call, and Disconnect... and Remove....

import { accEl } from '../../core/dom.js';
import { rpcCall } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { accounts } from '../../model/entities.js';
import { armedButton } from '../../ui/confirm.js';
import { detailFooter } from '../../ui/page.js';

// The page: `selected`, an account id, 'new' for the Google connect pane, or
// 'new:<kind>' for a new AI account; `focusDraft`, whether a new pane's first
// field takes the focus once the pane is built; `redraw`, its scheduler
// (accounts-page.js).
export const accountsPage = { selected: 'new', focusDraft: false, redraw: () => {} };

let failed = null; // { account, message } from the last failed op

export function setAccountError(error) {
  failed = error;
}

// What the last failed op says about `account` (an id, or 'new'), or null.
export function accountError(account) {
  return failed?.account === account ? failed.message : null;
}

// What to show for a failed call about `account` (an id, or 'new'); null
// for one that was cancelled or replaced.
export function accountErrorText(e, account) {
  switch (e.code) {
    case 'cancelled':
    case 'superseded':
      return null;
    case 'timeout':
      return t('signin.timed_out');
    case 'denied':
      return t('signin.declined');
    case 'wrong_account':
      return accounts.get(account)?.email ? t('signin.other_account', { email: accounts.get(account).email })
        : t('signin.other_account_this');
    case 'not_connected':
      return t('accounts.not_connected');
    case 'not_found':
      return t('accounts.gone');
    case 'invalid_path':
      return t('accounts.open_vault_first');
    default:
      return e.message;
  }
}

// `disconnect_account` or `remove_account`, on the second click of its
// button (`armedButton`); `rerender`, the page's scheduler.
function accountOp(cmd, id, rerender) {
  const settled = e => {
    const message = e && accountErrorText(e, id);
    setAccountError(message ? { account: id, message } : null);
    rerender();
  };
  rpcCall(cmd, { account: id }).then(() => settled(null), settled);
}

// Disconnect... or Remove... (`op`), armed by its first click; a new one
// for another op. Its text is filled by the pane.
export function accountFooter(id, op, label, armed, rerender) {
  const button = accEl('button', 'btn btn--ghost', label);
  button.type = 'button';
  armedButton(button, armed, () => accountOp(op, id, rerender));
  const el = detailFooter('', button);
  return { op, el, button, text: el.firstElementChild };
}
