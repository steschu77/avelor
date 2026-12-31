// The DOM helpers every module uses.

export const $ = id => document.getElementById(id);

// A scheduler that runs `fn()` once in the next animation frame however often
// it is called before then; `.cancel()` drops a pending run. `fn` gets no
// arguments (not rAF's timestamp).
export function oncePerFrame(fn) {
  let frame = null;
  const schedule = () => {
    if (frame !== null) return;
    frame = requestAnimationFrame(() => {
      frame = null;
      fn();
    });
  };
  schedule.cancel = () => {
    if (frame !== null) cancelAnimationFrame(frame);
    frame = null;
  };
  return schedule;
}

// Make `container`'s children exactly `nodes`, in order, moving only the
// ones out of place: a node that stays is never detached, so it keeps its
// hover and drop-target state. The one with the focus isn't moved either,
// the others are placed around it: a node put elsewhere loses the focus.
export function placeChildren(container, nodes) {
  const keep = new Set(nodes);
  for (let child = container.firstElementChild; child;) {
    const next = child.nextElementSibling;
    if (!keep.has(child)) child.remove();
    child = next;
  }
  const active = document.activeElement;
  let cursor = container.firstElementChild;
  for (const node of nodes) {
    const focused = node.parentNode === container && node.contains(active);
    if (node === cursor || focused) cursor = node.nextElementSibling;
    else container.insertBefore(node, cursor);
  }
}

// The rows of a list kept by key: the function returned gives the elements of
// the items it is called with, to be placed (`placeChildren`). `build(item)`
// makes `{ el, fill }` for a key (`key(item)`) it had no row for the last
// time, `fill(item)` runs on every call -- an entity changes in place, so an
// item can't tell what is new -- and a row not asked for is dropped. A `fill`
// that returns elements has those placed instead of `el`. What `build` binds
// holds for the key alone: a listener reads the rest as it is when it runs.
export function keyedList(key, build) {
  let rows = new Map();
  return items => {
    const next = new Map();
    const els = items.flatMap(item => {
      const id = key(item);
      const row = next.get(id) ?? rows.get(id) ?? build(item);
      next.set(id, row);
      return row.fill(item) ?? row.el;
    });
    rows = next;
    return els;
  };
}

// A new `tag` element with `className` and the text `text`, if given.
export function newEl(tag, className, text) {
  const el = document.createElement(tag);
  if (className) el.className = className;
  if (text !== undefined) el.textContent = text;
  return el;
}

// An element clicked like a button that can't be one, since it holds
// controls of its own (a row with its buttons): Tab reaches it, and Enter
// or Space clicks it (below). In the markup: `tabindex="0" role="button"`.
export function pressable(el) {
  el.tabIndex = 0;
  el.setAttribute('role', 'button');
  return el;
}

// A key on a control inside a pressable element is the control's; Ctrl+Enter
// is the action's (ui/page.js). An SVG has no `.click()`.
document.addEventListener('keydown', e => {
  if (e.defaultPrevented || (e.key !== 'Enter' && e.key !== ' ') || e.ctrlKey || e.altKey) return;
  const el = e.target;
  if (el.getAttribute?.('role') !== 'button' || el.localName === 'button') return;
  e.preventDefault();
  el.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }));
});

// The tooltip `text` of a control that shows a glyph (an x, a +, an arrow,
// a check mark) or an icon alone, and its name too: a screen reader reads
// the words, not the glyph. Attributes, since an SVG has no `title`.
export function titled(el, text) {
  el.setAttribute('title', text);
  el.setAttribute('aria-label', text);
  return el;
}

// Whether the focus is where keys go to typing: a field, a select or
// an editor, whose own Ctrl+Z, Esc and the like come first. A checkbox has
// none.
export function typing(el = document.activeElement) {
  return !!el && (el.matches?.('input:not([type="checkbox"]), textarea, select') || el.isContentEditable);
}

// A boolean ARIA state: present as "true" when `on`, absent otherwise.
export function setAria(el, name, on) {
  if (on) el.setAttribute(name, 'true');
  else el.removeAttribute(name);
}
