// A contact's photo on its card (ui.md#faces): the face in the card's head
// is a button whose menu chooses a photo in the system's file picker or
// removes it; an image dropped on it, or pasted while it has the focus,
// becomes the photo. Each is a step to undo, said in the status bar.
// WebKitGTK gives the page no dropped file, and a pasted image only from
// 2.54.1 on (architecture.md#platforms).

import { newEl } from '../../core/dom.js';
import { newGroup } from '../../core/rpc.js';
import { t } from '../../core/text.js';
import { entities } from '../../model/entities.js';
import { showError } from '../../model/state.js';
import { structureCall } from '../../model/structure.js';
import { dropTarget } from '../../ui/dropzone.js';
import { faceEl } from '../../ui/face.js';
import { showMenu } from '../../ui/menu.js';
import { informUndoable } from '../../ui/statusbar.js';

// The button of the card `doc_id`, shown by `renderPhotoButton`.
export function photoButton(doc_id) {
  const button = newEl('button', 'face-btn');
  button.type = 'button';
  button.hidden = true;
  button.dataset.id = doc_id;
  button.setAttribute('aria-haspopup', 'menu');
  button.addEventListener('click', () => showMenu(button, photoMenu(doc_id)));
  dropTarget(button, {
    over: ev => (!button.disabled && ev.dataTransfer.types.includes('Files') ? { el: button } : null),
    drop: (_at, ev) => setPhoto(doc_id, fileOf(ev.dataTransfer)),
  });
  return button;
}

// The button as `doc` is now: a contact's face, a button while it can be
// written; hidden for any other entity.
export function renderPhotoButton(button, doc) {
  button.hidden = doc.kind !== 'contact';
  if (button.hidden) return;
  button.disabled = !doc.writable;
  button.classList.toggle('face-btn--org', doc.contact?.type === 'org');
  button.title = doc.writable ? t('contact_photo.change') : '';
  button.setAttribute('aria-label', t('contact_photo.change'));
  button.replaceChildren(faceEl(doc));
}

function photoMenu(id) {
  const items = [{ label: t('contact_photo.choose'), icon: '#i-image', run: () => choosePhoto(id) }];
  if (entities.get(id)?.contact?.photo) items.push({ label: t('contact_photo.remove'), icon: '#i-delete', run: () => removePhoto(id) });
  return items;
}

const titleOf = id => entities.get(id)?.title || t('untitled');

// The answer has no id when the picker was cancelled.
function choosePhoto(id) {
  send('contact_photo_choose', { id }, t('undo.contact_photo_set', { title: titleOf(id) }));
}

function removePhoto(id) {
  send('contact_photo_remove', { id }, t('undo.contact_photo_remove', { title: titleOf(id) }));
}

// The file's bytes go as base64; the host says whether it is an image.
function setPhoto(id, file) {
  if (!file) return;
  const done = t('undo.contact_photo_set', { title: titleOf(id) });
  const reader = new FileReader();
  reader.addEventListener('load', () => send('contact_photo_set', { id, data: String(reader.result).split(',')[1] ?? '' }, done));
  reader.addEventListener('error', () => showError(t('contact_photo.unreadable')));
  reader.readAsDataURL(file);
}

function send(cmd, args, done) {
  const group = newGroup('photo');
  structureCall(cmd, args, null, group).then(reply => {
    if (reply?.id && !reply.conflict) informUndoable(done, group);
  }, e => showError(e.message));
}

// A dropped or pasted file, or an image copied from a page or an app.
function fileOf(data) {
  return data?.files?.[0] ?? [...(data?.items ?? [])].find(item => item.kind === 'file')?.getAsFile() ?? null;
}

// ----------------------------------------------------------------------------
// Pasted while a card's face has the focus. WebKit sends a paste to where
// the selection is, not to the focused button, and offers it outside a
// text only when `beforepaste` is cancelled.
const focusedFace = () => document.activeElement?.closest?.('.face-btn:not(:disabled)') ?? null;

document.addEventListener('beforepaste', ev => {
  if (focusedFace()) ev.preventDefault();
}, true);
document.addEventListener('paste', ev => {
  const button = focusedFace();
  const file = button && fileOf(ev.clipboardData);
  if (!file) return;
  ev.preventDefault();
  ev.stopImmediatePropagation();
  setPhoto(button.dataset.id, file);
}, true);
