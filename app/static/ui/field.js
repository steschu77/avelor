// Editing in place: the pen, a title where it shows, the Workspace pages'
// editable fields with the edits under way (`fieldEdits`) and their list of
// patterns, and blocks of rows drawn anew that keep what is typed and the
// focus (`drawRows`).

import { keyedList, newEl, placeChildren, titled } from '../core/dom.js';
import { t } from '../core/text.js';
import { parseContact } from '../model/entities.js';
import { iconEl } from './icons.js';

// The pen (ui.md#the-pen): it edits the text next to it, a name or a
// content, and nothing else, and looks the same everywhere; `title` says
// what it changes.
export function penButton(title, onClick = null) {
  const pen = newEl('button', 'icon-btn icon-btn--quiet pen');
  pen.type = 'button';
  titled(pen, title);
  pen.append(iconEl('#i-edit'));
  if (onClick) pen.addEventListener('click', onClick);
  return pen;
}

// End an in-place edit of `el` (an input or a contenteditable element):
// Enter or leaving it calls `finish(true)`, Esc `finish(false)`. Only the
// first of them counts; the listeners are removed before `finish` runs.
export function onEditEnd(el, finish) {
  const listening = new AbortController();
  const options = { signal: listening.signal };
  const end = save => {
    listening.abort();
    finish(save);
  };
  el.addEventListener('click', e => e.stopPropagation(), options);
  el.addEventListener('keydown', e => {
    e.stopPropagation();
    if (e.key === 'Enter') {
      e.preventDefault();
      end(true);
    } else if (e.key === 'Escape') {
      end(false);
    }
  }, options);
  el.addEventListener('blur', () => end(true), options);
}

// Edit `el`'s text in place, a title of one line: it shows `current()`,
// all selected; Enter or leaving it calls `commit(title)` with the text
// trimmed (whitespace runs, e.g. pasted line breaks, as one space) if it
// changed, Esc cancels. Either way `el` shows `current()` again, until the
// host's push renames it. A draggable ancestor (a thread card's head)
// stops dragging meanwhile, so the mouse selects text. `focus`: the options
// it is focused with. `text`: what it starts with, if not `current()`. The project header's, a card's and the thread
// header's title.
export function editTextInPlace(el, current, commit, focus = undefined, text = current()) {
  const dragged = el.closest('[draggable="true"]');
  if (dragged) dragged.draggable = false;
  el.textContent = text;
  el.setAttribute('contenteditable', 'plaintext-only');
  el.setAttribute('role', 'textbox');
  el.setAttribute('aria-label', t('docs.name'));
  onEditEnd(el, save => {
    const title = el.textContent.replace(/\s+/g, ' ').trim();
    for (const name of ['contenteditable', 'role', 'aria-label']) el.removeAttribute(name);
    if (dragged) dragged.draggable = true;
    el.textContent = current();
    if (save && title !== text) commit(title);
  });
  el.focus(focus);
  window.getSelection().selectAllChildren(el);
}

// ----------------------------------------------------------------------------
// An input of a card's details block, of `type`, holding `value`; `key` finds
// it again once the block is drawn anew.
export function fieldInput(type, key, value, className) {
  const input = newEl('input', className);
  input.type = type;
  input.value = value;
  input.dataset.focusKey = key;
  return input;
}

// A field of a card's details block: Enter or leaving it writes what it
// holds, if that changed (`write(value)`); Esc puts back what it held
// (`onEditEnd`). A date input's change fires for every digit typed, so it
// isn't what writes.
export function editField(input, write) {
  const arm = () => {
    const before = input.value;
    onEditEnd(input, save => {
      if (!save) input.value = before;
      else if (input.value !== before) write(input.value);
      if (document.activeElement === input) arm();
    });
  };
  input.addEventListener('focus', arm);
}

// Name the inputs in `content` that have no name yet by `label`, what stands
// beside them: a placeholder is no name, it goes once something is typed. A
// time beside its day says so.
export function nameFields(label, content) {
  if (!label) return;
  for (const input of inputsOf(content.filter(node => node instanceof Element))) {
    if (input.hasAttribute('aria-label') || input.closest('label')) continue;
    input.setAttribute('aria-label', input.type === 'time' ? t('field.time_of', { name: label }) : label);
  }
}

// A contact typed in (a ContactRef, vault.md#shared-types), `key` its
// focus key: a contact of the vault (`@id`) shows its name and stays the
// contact until the text is changed; `write(ref)` with the text, null for
// none.
export function contactField(key, ref, placeholder, write) {
  const input = fieldInput('text', key, ref ? parseContact(ref).name : '', 'form-input');
  input.placeholder = placeholder;
  editField(input, value => write(value.trim() || null));
  return input;
}

// ----------------------------------------------------------------------------
// A block of rows drawn anew on every change (a card's details and its
// parts, its chips, a project's blueprint), but for the row one types in or
// presses: that one stays in the page until it is left, so what is typed,
// the caret and the button pressed stay (the host's answer to a field
// written comes as the next one has the focus). Its other inputs take the
// values the host changed. A radio or a checkbox is no typing.
const drawnBlocks = new WeakMap(); // block -> { rows: Map key -> nodes, pressed, redraw }
const drawnValues = new WeakMap(); // input -> the value it was last drawn with

const isTyped = el => el.tagName === 'INPUT' && el.type !== 'radio' && el.type !== 'checkbox';
const inputsOf = nodes => nodes.flatMap(node => [node, ...node.querySelectorAll('input')]).filter(isTyped);

// Draw `block` as `rows`, each `[key, ...elements]`; `redraw()` draws it
// again once a row that stayed is left. A field or button of a new row that
// had the focus gets it back, found by its focus key (`fieldInput`).
export function drawRows(block, rows, redraw) {
  const drawn = drawnBlocks.get(block) ?? watched(block);
  const next = new Map(rows.map(([key, ...nodes]) => [String(key), nodes]));
  const active = block.contains(document.activeElement) ? document.activeElement : null;
  let before = null; // the last row passed that is in the new drawing too
  let focusKey = active?.dataset.focusKey;
  drawn.redraw = null;
  for (const input of inputsOf([...next.values()].flat())) drawnValues.set(input, input.value);
  for (const [key, nodes] of drawn.rows) {
    const holds = el => el && nodes.some(node => node.contains(el));
    if ((active && isTyped(active) && holds(active)) || holds(drawn.pressed)) {
      drawn.redraw = redraw;
      if (holds(active)) focusKey = undefined;
      if (next.has(key)) {
        takeValues(nodes, next.get(key), active);
        next.set(key, nodes);
      } else {
        insertAfter(next, before, key, nodes);
      }
    }
    if (next.has(key)) before = key;
  }
  drawn.rows = next;
  placeChildren(block, [...next.values()].flat());
  const again = focusKey && [...block.querySelectorAll('[data-focus-key]')].find(el => el.dataset.focusKey === focusKey);
  again?.focus({ preventScroll: true });
}

// The inputs of the row that stays take the values of the new one's, but
// the one with the focus, and one the host changed nothing of.
function takeValues(kept, fresh, active) {
  const values = new Map(inputsOf(fresh).map(input => [input.dataset.focusKey, input.value]));
  for (const input of inputsOf(kept)) {
    const value = values.get(input.dataset.focusKey);
    if (input === active || value === undefined || value === drawnValues.get(input)) continue;
    input.value = value;
    drawnValues.set(input, value);
  }
}

// Put `key` into the map `rows` after the key `before`, first without one.
function insertAfter(rows, before, key, nodes) {
  const entries = [...rows];
  entries.splice(entries.findIndex(([other]) => other === before) + 1, 0, [key, nodes]);
  rows.clear();
  for (const [other, value] of entries) rows.set(other, value);
}

function watched(block) {
  const drawn = { rows: new Map(), pressed: null, redraw: null };
  drawnBlocks.set(block, drawn);
  // where the focus went, and whether a click followed the mouseup, is
  // known only after the event
  const release = () => setTimeout(() => drawn.redraw?.());
  block.addEventListener('mousedown', e => {
    drawn.pressed = e.target;
    document.addEventListener('mouseup', () => {
      drawn.pressed = null;
      release();
    }, { capture: true, once: true });
  });
  block.addEventListener('focusout', release);
  return drawn;
}

// ----------------------------------------------------------------------------
// `${owner}\n${field}` -> { value, checking, error } while a field is
// edited; `owner` is what the field belongs to: an account or watch id, or
// 'new:<kind>' for one not saved yet. Absent: the saved value shows.
const fieldEdits = new Map();

function fieldEditKey(owner, field) {
  return `${owner}\n${field}`;
}

// The edit of a field is over: its saved value shows from the next render.
export function endFieldEdit(owner, field) {
  fieldEdits.delete(fieldEditKey(owner, field));
}

// `owner` is gone, and the edits of its fields with it.
export function forgetFieldEdits(owner) {
  for (const key of fieldEdits.keys()) {
    if (key.startsWith(fieldEditKey(owner, ''))) fieldEdits.delete(key);
  }
}

// The host checks `value` for a field, which can't be edited until then.
export function checkFieldEdit(owner, field, value) {
  fieldEdits.set(fieldEditKey(owner, field), { value, checking: true, error: null });
}

export function isFieldChecking(owner, field) {
  return !!fieldEdits.get(fieldEditKey(owner, field))?.checking;
}

// A field's edit goes on, with what was wrong with its value (`error`, null
// for a check that was given up); one that ended meanwhile stays closed.
export function resumeFieldEdit(owner, field, error = null) {
  const key = fieldEditKey(owner, field);
  const edit = fieldEdits.get(key);
  if (edit) fieldEdits.set(key, { ...edit, checking: false, error });
}

// A field shown as text with its pen, or as an input while it is edited
// -- and, if `required`, while nothing valid is saved. Enter or leaving the
// input saves it, as a card's field does, if its text changed (else it
// just closes), Esc cancels; a field the host checks first (`checked`: a
// key, an address, a folder) has Save and an x instead, and leaving it
// keeps it open. `opts`: { saved (text, or null if nothing valid is saved),
// empty (the text without a saved value), required, checked, value (the
// input's start), placeholder, type, mono, textClass (of the saved text),
// editTitle (the pen's title), byClick (a name: a click on it edits it
// too, ui.md#the-pen), onSave(value), rerender (the page's scheduler),
// after (elements kept at its end: the folder's Browse), hint }.
// `penField` builds it for its page part, `name` its input's name, `fillPenField` fills it on every
// render: its input is made when an edit starts and kept until it ends, so
// what is typed, its caret and its undo stay. Its note (`f.note`, placed by
// the caller) says it is being checked, the error, or `hint`; hidden with
// none of them.
export function penField(owner, field, name) {
  return {
    name, key: fieldEditKey(owner, field), opts: null, checking: false,
    wrap: newEl('span', 'edit-field'), note: newEl('span', 'meta'),
    text: null, pen: null, input: null, save: null, close: null,
  };
}

export function fillPenField(f, opts) {
  f.opts = opts;
  const state = fieldEdits.get(f.key);
  if (!state && (opts.saved != null || !opts.required)) showPenText(f);
  else showPenInput(f, state);
  const checking = !!state?.checking;
  const error = !checking && state?.error;
  f.note.textContent = checking ? t('field.checking') : error || (opts.hint ?? '');
  f.note.hidden = !f.note.textContent;
  f.note.classList.toggle('error-note', !!error);
  f.note.classList.toggle('meta', !error);
  // a check that failed gives the input back its focus, which it lost while
  // it was disabled
  if (f.checking && !checking && error) f.input?.focus();
  f.checking = checking;
}

// The saved text and its pen; the input of an edit that ended goes, its
// focus to the pen.
function showPenText(f) {
  const { opts } = f;
  if (!f.text) {
    f.text = newEl('span');
    const start = () => {
      fieldEdits.set(f.key, { value: f.opts.value ?? '' });
      fillPenField(f, f.opts);
      f.input.focus();
      f.opts.rerender();
    };
    if (opts.byClick) {
      f.text.classList.add('renamable');
      f.text.addEventListener('click', start);
    }
    f.pen = penButton(opts.editTitle ?? t('field.edit'), start);
  }
  f.text.className = opts.textClass ?? (opts.mono ? 'edit-field__text mono' : 'subtitle');
  if (opts.byClick) f.text.classList.add('renamable');
  f.text.textContent = opts.saved ?? opts.empty ?? '';
  const focused = f.input && f.input === document.activeElement;
  f.input = null;
  f.wrap.classList.remove('edit-field--edit');
  placeChildren(f.wrap, [f.text, f.pen, ...(opts.after ?? [])]);
  if (focused) f.pen.focus({ preventScroll: true });
}

// The input of an edit, made as it starts; Save and the x of a field the
// host checks.
function showPenInput(f, state) {
  const { opts } = f;
  if (!f.input) makePenInput(f);
  const checking = !!state?.checking;
  const value = state?.value ?? opts.value ?? '';
  if (f.input !== document.activeElement && f.input.value !== value) f.input.value = value;
  f.input.placeholder = opts.placeholder ?? '';
  f.input.disabled = checking;
  f.save.disabled = !penCanSave(f);
  const cancelable = opts.saved != null || !opts.required;
  f.wrap.classList.add('edit-field--edit');
  placeChildren(f.wrap, [f.input, ...(opts.checked ? [f.save] : []),
    ...(opts.checked && cancelable && !checking ? [f.close] : []), ...(opts.after ?? [])]);
}

function penCanSave(f) {
  return !fieldEdits.get(f.key)?.checking && (f.input.value.trim() !== '' || !f.opts.required);
}

function makePenInput(f) {
  const { opts, key } = f;
  const input = newEl('input', opts.mono ? 'input input--mono edit-field__input' : 'input edit-field__input');
  input.type = opts.type ?? 'text';
  input.setAttribute('aria-label', f.name);
  input.spellcheck = false;
  input.autocomplete = 'off';
  f.input = input;
  f.save = newEl('button', 'btn btn--primary', t('field.save'));
  f.save.type = 'button';
  f.close = newEl('button', 'btn btn--ghost', '\u00d7');
  f.close.type = 'button';
  titled(f.close, t('field.cancel'));

  const cancelable = () => f.opts.saved != null || !f.opts.required;
  const submit = () => {
    if (penCanSave(f)) f.opts.onSave(input.value.trim());
  };
  const cancel = () => {
    fieldEdits.delete(key);
    fillPenField(f, f.opts);
    f.opts.rerender();
  };
  const done = () => {
    if (input.value.trim() === String(f.opts.value ?? '').trim() || !penCanSave(f)) cancel();
    else submit();
  };
  input.addEventListener('input', () => {
    const current = fieldEdits.get(key);
    fieldEdits.set(key, { ...current, value: input.value, error: current?.error ?? null });
    f.save.disabled = !penCanSave(f);
  });
  input.addEventListener('keydown', e => {
    if (e.key === 'Enter') {
      e.preventDefault();
      if (f.opts.checked) submit();
      else done();
    } else if (e.key === 'Escape' && cancelable()) {
      e.preventDefault();
      cancel();
    }
  });
  // an input taken off the page (its pane built for another item) is no
  // leaving it; nor is a field the host checks
  input.addEventListener('blur', () => {
    if (!f.opts.checked && input === f.input && input.isConnected && fieldEdits.has(key)) done();
  });
  f.save.addEventListener('click', submit);
  f.close.addEventListener('click', cancel);
}

// ----------------------------------------------------------------------------
// File name patterns (`*.pdf`) of `owner`: a chip per pattern (click to
// remove it), then an input that adds what is typed on Enter (several
// separated by commas). `onChange(patterns)` gets the list as changed. A
// watch's file types, and the attachments an email filter saves. Kept in
// `field` (a form row's field, which holds nothing else), the input named
// `name`: `patternField` builds it, `fillPatternField` places a chip per
// pattern, kept by pattern, before the input, which stays. Enter adds to the
// patterns filled last and empties the input.
export function patternField(field, name, owner, onChange) {
  const f = { field, key: fieldEditKey(owner, 'pattern'), onChange, patterns: [], chips: keyedList(pattern => pattern, pattern => patternChip(f, pattern)) };
  const input = newEl('input', 'form-input mono mono--small');
  input.type = 'text';
  input.setAttribute('aria-label', name);
  input.spellcheck = false;
  input.autocomplete = 'off';
  input.value = fieldEdits.get(f.key)?.value ?? '';
  input.addEventListener('input', () => fieldEdits.set(f.key, { value: input.value }));
  input.addEventListener('keydown', e => {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    const added = input.value.split(/[,;]/).map(p => p.trim()).filter(p => p && !f.patterns.includes(p));
    fieldEdits.delete(f.key);
    input.value = '';
    if (added.length) f.onChange([...f.patterns, ...new Set(added)]);
  });
  f.input = input;
  return f;
}

export function fillPatternField(f, patterns) {
  f.patterns = patterns;
  f.input.placeholder = patterns.length ? t('field.add') : t('field.add_pattern');
  placeChildren(f.field, [...f.chips(patterns), f.input]);
}

function patternChip(f, pattern) {
  const el = newEl('button', 'chip chip--action chip--mono', `${pattern} \u00d7`);
  el.type = 'button';
  el.title = t('field.remove_pattern', { pattern });
  el.addEventListener('click', () => f.onChange(f.patterns.filter(p => p !== pattern)));
  return { el, fill() {} };
}
