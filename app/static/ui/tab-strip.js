// A strip of tabs (ui.md#keys-and-actions), the lens tabs and the context
// column's: one Tab stop, Left and Right from tab to tab, going round, Home
// and End to the first and the last. The Tab stop is the tab shown, and goes
// with the focus while that is in the strip: Tab then leaves the strip from
// any of its tabs.

// The strip `el`, its children the tabs; `onArrow(tab)`: a key moved the
// focus to `tab`, which shows nothing by itself. Returns `mark(tab)`, which
// marks the tab shown.
export function tabStrip(el, onArrow = () => {}) {
  let shown = null;
  const stopAt = stop => {
    for (const tab of el.children) tab.tabIndex = tab === stop ? 0 : -1;
  };
  el.setAttribute('role', 'tablist');
  el.addEventListener('focusin', e => stopAt(e.target));
  el.addEventListener('focusout', e => {
    if (!el.contains(e.relatedTarget)) stopAt(shown);
  });
  el.addEventListener('keydown', e => {
    if (e.ctrlKey || e.altKey || e.shiftKey || e.metaKey) return;
    const n = el.children.length;
    const at = [...el.children].indexOf(e.target);
    const to = { ArrowLeft: (at + n - 1) % n, ArrowRight: (at + 1) % n, Home: 0, End: n - 1 }[e.key];
    if (at < 0 || to === undefined) return;
    e.preventDefault();
    el.children[to].focus();
    onArrow(el.children[to]);
  });
  return tab => {
    shown = tab;
    for (const one of el.children) one.setAttribute('aria-selected', String(one === tab));
    if (!el.contains(document.activeElement)) stopAt(tab);
  };
}

// Tie `tab` to the part of the page it shows, `part`, which has an id.
export function tieTab(tab, part) {
  tab.id = `tab-${part.id}`;
  tab.setAttribute('role', 'tab');
  tab.setAttribute('aria-controls', part.id);
  part.setAttribute('role', 'tabpanel');
  part.setAttribute('aria-labelledby', tab.id);
}
