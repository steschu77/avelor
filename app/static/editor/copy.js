// Copy and cut (editor.md#copy): a selection over several blocks as their
// HTML and, for what takes only text, as markdown.

import { addBox, boxOf } from './checklist.js';
import { serializeMarkdown } from './markdown.js';
import { HEADING_TAGS } from './tags.js';

const ONE_PIECE = ['P', ...HEADING_TAGS, 'PRE', 'TABLE'];
const BLOCKS = [...ONE_PIECE, 'LI'].join();
const AROUND = ['UL', 'OL', 'BLOCKQUOTE'];

export function createCopy(editor, { getSelectionRange, isEditable }) {
  // The closest `selector` around `node` in the editor.
  function around(node, selector) {
    const el = (node.nodeType === Node.ELEMENT_NODE ? node : node.parentElement).closest(selector);
    return el !== editor && editor.contains(el) ? el : null;
  }

  // The blocks selected, in an element of their own; null within a single
  // one, whose words the browser copies.
  function selectedBlocks() {
    const range = getSelectionRange()?.cloneRange();
    if (!range || range.collapsed) return null;
    const first = around(range.startContainer, BLOCKS);
    const last = around(range.endContainer, BLOCKS);
    if (first && first === last) return null;
    // A table is markdown only with its header: it comes whole.
    const tables = [around(range.startContainer, 'table'), around(range.endContainer, 'table')];
    if (tables[0] && tables[0] === tables[1]) return null;
    if (tables[0]) range.setStartBefore(tables[0]);
    if (tables[1]) range.setEndAfter(tables[1]);

    // The list or quote that holds it all comes along.
    const { startContainer, commonAncestorContainer } = range;
    let copied = range.cloneContents();
    let top = commonAncestorContainer;
    for (; top !== editor; top = top.parentElement) {
      const shell = top.cloneNode();
      shell.append(copied);
      copied = shell;
      if (AROUND.includes(top.tagName)) break;
    }
    const root = document.createElement('div');
    root.append(copied);

    keepFirstBox(root, startContainer, top);
    if (last?.textContent && !tables[1]) dropEmptyEnd(root);
    return root.childElementCount === 1 && ONE_PIECE.includes(root.firstElementChild.tagName) ? null : root;
  }

  // The caret can't stand before a box, so a selection from an item's text
  // on lacks it. The items around the start come first in the copy.
  function keepFirstBox(root, start, top) {
    const li = around(start, 'li');
    const box = li && top.contains(li) && boxOf(li);
    if (!box) return;
    let depth = 0;
    for (let el = li; el && el !== top; el = el.parentElement) if (el.tagName === 'LI') depth++;
    const copy = root.querySelectorAll('li')[depth - 1];
    if (!boxOf(copy)) addBox(copy, box.hasAttribute('checked'));
  }

  // A selection of whole lines ends at the start of the next block, of which
  // nothing is selected.
  function dropEmptyEnd(root) {
    let el = [...root.querySelectorAll(BLOCKS)].at(-1);
    while (el && el !== root && !el.textContent && !el.querySelector('img')) {
      const parent = el.parentElement;
      el.remove();
      el = parent;
    }
  }

  function onCopy(e) {
    const cut = e.type === 'cut';
    if (cut && !isEditable()) return;
    const blocks = selectedBlocks();
    if (!blocks) return;
    e.preventDefault();
    e.clipboardData.setData('text/html', blocks.innerHTML);
    e.clipboardData.setData('text/plain', serializeMarkdown(blocks).trimEnd());
    if (cut) document.execCommand('delete');
  }

  return { onCopy };
}
