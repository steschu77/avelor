// Workspace -> Accounts: the user's own Google client (accounts.md#own-client)
// in a build that has none of its own, above the access rows of the Google
// connect and of each Google account. It is given as its id and secret, or
// as the file Google hands out (`set_google_client`, `load_google_client`);
// the host checks it with Google before it keeps it. Kept, it shows as its
// id and its secret's ends, with Replace. `google_client` (`ready`, and its
// event) is 'built-in', the own client, or null while there is none.

import { accEl, placeChildren } from '../../core/dom.js';
import { rpcCall, rpcOn } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { store } from '../../model/state.js';
import { notice } from '../../ui/page.js';
import { openLink } from '../selection.js';

const GUIDE = 'https://github.com/steschu77/avelor/blob/main/docs/accounts.md#own-client';

// The client being given, { id, secret, checking, error }; null while the
// kept one shows.
let draft = null;

// A client was kept: the form closes.
rpcOn('google_client', client => {
  draft = null;
  store.setState({ google_client: client });
});

// Whether the build takes the user's own client.
export function ownGoogleClient() {
  return store.getState().google_client !== 'built-in';
}

// Whether there is a client to sign in with.
export function hasGoogleClient() {
  return store.getState().google_client != null;
}

// Send the client (`call`), the form waiting for the answer; the event
// before it closes the form.
function keepClient(call, args, rerender) {
  const sent = draft;
  sent.checking = true;
  sent.error = null;
  rpcCall(call, args).then(() => {
    sent.checking = false;
    rerender();
  }, e => {
    sent.checking = false;
    if (e.code !== 'cancelled') sent.error = e.message;
    rerender();
  });
  rerender();
}

// The box of the client, kept by its pane: `fill()` shows the kept client,
// or the form, whose inputs stay while it is open.
export function googleClientPart(rerender) {
  const el = accEl('div', 'accounts__sub');
  const head = accEl('div', 'accounts__client');
  const guide = accEl('button', 'btn btn--ghost accounts__guide', t('accounts.client.guide'));
  guide.type = 'button';
  guide.addEventListener('click', () => openLink(GUIDE));
  head.append(accEl('span', 'subtitle', t('accounts.client.head')), guide);
  const text = accEl('div', 'page-text', t('accounts.client.text'));
  const kept = clientRow(rerender);
  let form = null; // the form of `draft`, while it is open
  const fill = () => {
    const client = store.getState().google_client;
    if (client && !draft) {
      form = null;
      kept.fill(client);
      placeChildren(el, [head, text, kept.el]);
      return;
    }
    draft ??= { id: '', secret: '', checking: false, error: null };
    if (form?.draft !== draft) form = clientForm(draft, rerender);
    placeChildren(el, [head, text, ...form.fill(client)]);
  };
  return { el, fill };
}

function clientRow(rerender) {
  const el = accEl('div', 'accounts__client');
  const id = accEl('span', 'mono accounts__client-id');
  const secret = accEl('span', 'meta');
  const replace = accEl('button', 'btn', t('accounts.client.replace'));
  replace.type = 'button';
  replace.addEventListener('click', () => {
    draft = { id: '', secret: '', checking: false, error: null };
    rerender();
  });
  el.append(accEl('span', 'label', t('accounts.client.id')), id, secret, replace);
  const fill = client => {
    id.textContent = client.id;
    secret.textContent = t('accounts.client.secret_ends', { secret: client.secret });
  };
  return { el, fill };
}

// The id and the secret, Save, and Google's file; Cancel while replacing.
// `fill(client)` gives what to show.
function clientForm(form, rerender) {
  const canSave = () => !form.checking && form.id.trim() !== '' && form.secret.trim() !== '';
  const save = accEl('button', 'btn btn--primary', t('field.save'));
  save.type = 'button';
  const submit = () => {
    if (canSave()) keepClient('set_google_client', { id: form.id, secret: form.secret }, rerender);
  };
  save.addEventListener('click', submit);

  const field = (name, type, label, placeholder) => {
    const input = accEl('input', 'input input--mono edit-field__input');
    input.type = type;
    input.value = form[name];
    input.placeholder = placeholder;
    input.spellcheck = false;
    input.autocomplete = 'off';
    input.addEventListener('input', () => {
      form[name] = input.value;
      save.disabled = !canSave();
    });
    input.addEventListener('keydown', e => {
      if (e.key !== 'Enter') return;
      e.preventDefault();
      submit();
    });
    const row = accEl('label', 'accounts__client');
    row.append(accEl('span', 'label', label), input);
    return { row, input };
  };
  const id = field('id', 'text', t('accounts.client.id'), '\u2026.apps.googleusercontent.com');
  const secret = field('secret', 'password', t('accounts.client.secret'), 'GOCSPX-\u2026');

  const load = accEl('button', 'btn', t('accounts.client.load'));
  load.type = 'button';
  load.addEventListener('click', () => keepClient('load_google_client', {}, rerender));
  const cancel = accEl('button', 'btn btn--ghost', t('field.cancel'));
  cancel.type = 'button';
  cancel.addEventListener('click', () => {
    draft = null;
    rerender();
  });
  const actions = accEl('div', 'accounts__actions');
  const checking = accEl('span', 'meta', t('accounts.client.checking'));
  const error = accEl('div', 'error-note');
  const replacing = notice('hint', t('accounts.client.replace_note'));

  const fill = client => {
    id.input.disabled = form.checking;
    secret.input.disabled = form.checking;
    save.disabled = !canSave();
    load.disabled = form.checking;
    cancel.disabled = form.checking;
    placeChildren(actions, [save, load, ...(client ? [cancel] : [])]);
    error.textContent = form.error ?? '';
    return [id.row, secret.row, actions, ...(form.checking ? [checking] : form.error ? [error] : []),
      ...(client ? [replacing] : [])];
  };
  return { draft: form, fill };
}
