// A contact's face (ui.md#faces): the initials of its name in a circle,
// its tint (tokens.css) from its id, so it stays when the name changes; an
// organization's in a square. A contact with a photo shows it once the
// host sent it (model/photos.js), and a new one once it changed.

import { accEl } from '../core/dom.js';
import { onPhoto, photoOf } from '../model/photos.js';

// `size`: 'sm' in a row and the card's head, 'lg' on a tile.
export function faceEl(doc, size = 'sm') {
  const org = doc.contact?.type === 'org';
  const face = accEl('span', `face${size === 'sm' ? '' : ` face--${size}`}${org ? ' face--org' : ''}`, initialsOf(doc.title));
  face.style.setProperty('--face-tint', `var(--c-face-${tintOf(doc.doc_id)})`);
  face.setAttribute('aria-hidden', 'true');
  if (doc.contact?.photo) {
    face.dataset.photo = doc.doc_id;
    showPhoto(face, photoOf(doc.doc_id));
  }
  return face;
}

// Until the photo asked for again comes, a face keeps the one it shows.
onPhoto(id => {
  for (const face of document.querySelectorAll(`.face[data-photo="${id}"]`)) {
    const url = photoOf(id);
    if (url !== undefined) showPhoto(face, url);
  }
});

// `url`: the photo's, or none for the initials.
function showPhoto(face, url) {
  let img = face.querySelector('.face__photo');
  face.classList.toggle('face--photo', Boolean(url));
  if (!url) return img?.remove();
  if (!img) {
    img = accEl('img', 'face__photo');
    img.alt = '';
    face.append(img);
  }
  img.src = url;
}

// The first letter or digit of a name's first and last word, "?" for none.
function initialsOf(title) {
  const firsts = String(title ?? '').split(/\s+/).map(word => /[\p{L}\p{N}]/u.exec(word)?.[0]).filter(Boolean);
  if (!firsts.length) return '?';
  return (firsts.length > 1 ? firsts[0] + firsts.at(-1) : firsts[0]).toLocaleUpperCase();
}

// One of the eight tints, by FNV-1a over the id's characters.
function tintOf(id) {
  let hash = 2166136261;
  for (const char of String(id ?? '')) hash = Math.imul(hash ^ char.charCodeAt(0), 16777619);
  return (hash >>> 0) % 8;
}
