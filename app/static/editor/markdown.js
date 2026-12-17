// DOM -> markdown serializer for the WYSIWYG editor's own HTML vocabulary.
// See markdown.md#dom-contract for the DOM shape and
// mapping table this implements, markdown.md#serializing for the
// serializer's rules (unknown tags unwrapped, placeholders dropped,
// escaping), markdown.md#testing for its test page
// (markdown.selftest.html) and how to add a construct, and
// markdown.md#overview for why this half of the conversion lives in
// the webview while markdown -> HTML (`av_vault::markdown::to_html`) stays
// in Rust.
//
//   const markdown = serializeMarkdown(rootElement);

import { CONTENT_TAGS, ROOT_BLOCK_TAGS } from './tags.js';

const MD_KNOWN_TAGS = new Set(CONTENT_TAGS);
const MD_BLOCK_TAGS = new Set(ROOT_BLOCK_TAGS);

// The markdown of a block that ends a paragraph without a blank line before
// it: a heading, a quote, a fence, or a list whose first item has text and,
// if numbered, starts at 1 (a `-` alone would make the paragraph a heading).
const MD_INTERRUPTING = /^(#|>|```|(-|1\.) \S)/;

// The inline marks: the delimiter on both sides of the text.
const MD_MARKS = { STRONG: '**', EM: '*', DEL: '~~' };

// What is one when side by side, as the delimiters would run together.
const MD_JOINED_TAGS = new Set([...Object.keys(MD_MARKS), 'CODE']);

// The editor root's content as a markdown body (markdown.md#serializing).
export function serializeMarkdown(root) {
  const blocks = [];
  for (const node of mdChildren(root)) {
    if (!mdIsElement(node) || !MD_BLOCK_TAGS.has(node.tagName)) continue;
    const block = mdRenderBlock(node);
    if (block !== null) blocks.push(block);
  }
  const text = blocks.join('\n\n').replace(/\n+$/, '');
  return text === '' ? '' : text + '\n';
}

// ---------------------------------------------------------------------------
// Tree access. Unknown elements are unwrapped here, once, so every renderer
// below only ever sees known tags and text.

function mdIsElement(node) {
  return node.nodeType === Node.ELEMENT_NODE;
}

function mdIsTag(node, tagName) {
  return mdIsElement(node) && node.tagName === tagName;
}

function mdChildren(node) {
  const out = [];
  for (const child of node.childNodes) {
    if (child.nodeType === Node.TEXT_NODE) {
      out.push(child);
    } else if (mdIsElement(child)) {
      if (MD_KNOWN_TAGS.has(child.tagName)) out.push(child);
      else out.push(...mdChildren(child));
    }
    // Comments and anything else are dropped.
  }
  return out;
}

// A literal U+00A0 is the editing-time artifact `contenteditable` leaves
// behind for a typed trailing/leading space (editor.md#shortcuts); markdown
// has no reason to know about it.
function mdText(node) {
  return node.data.replace(/\u00a0/g, ' ');
}

// ---------------------------------------------------------------------------
// Blocks. Each returns the block's markdown without a trailing newline, or
// null for a block that has no markdown form and should be skipped.

function mdRenderBlock(el) {
  switch (el.tagName) {
    case 'P': return mdRenderParagraph(mdChildren(el)) || null;
    case 'H1': case 'H2': case 'H3': case 'H4': case 'H5': case 'H6': {
      // A `#` at the end would be read as the closing ones.
      const text = mdRenderLine(el).replace(/(^|[ \t])(?=#+$)/, '$1\\');
      const hashes = '#'.repeat(Number(el.tagName[1]));
      return text === '' ? hashes : hashes + ' ' + text;
    }
    case 'BLOCKQUOTE': return mdRenderBlockquote(el);
    case 'UL': return mdRenderList(el, false);
    case 'OL': return mdRenderList(el, true);
    case 'PRE': return mdRenderCodeBlock(el);
    case 'HR': return '---';
    case 'TABLE': return mdRenderTable(el);
    default: return null;
  }
}

// Each child block on its own line(s), then every line prefixed with `> `
// (an empty line becomes a bare `>`). A nested quote's own prefix is
// prefixed again here, giving `> > text` -- recursion falls out naturally.
function mdRenderBlockquote(el) {
  const inner = [];
  for (const child of mdChildren(el)) {
    if (!mdIsElement(child)) continue;
    const block = mdRenderBlock(child);
    if (block !== null) inner.push(block);
  }
  if (inner.length === 0) return '>';
  return inner.join('\n\n').split('\n').map(line => (line === '' ? '>' : '> ' + line)).join('\n');
}

function mdRenderList(el, ordered) {
  const parsedStart = parseInt(el.getAttribute('start') ?? '', 10);
  let num = Number.isNaN(parsedStart) ? 1 : parsedStart;
  const items = mdChildren(el).filter(n => mdIsTag(n, 'LI'));
  // A "loose" list (blank line between items, each wrapped in its own <p>)
  // is preserved as loose; a "tight" list stays tight.
  const loose = items.some(item => mdChildren(item).some(n => mdIsTag(n, 'P')));

  const lines = [];
  for (const item of items) {
    const marker = ordered ? `${num++}. ` : '- ';
    lines.push(mdRenderListItem(item, marker, loose));
  }
  return lines.join(loose ? '\n\n' : '\n');
}

function mdRenderListItem(item, marker, loose) {
  let out = marker;
  // A task's checkbox, in a loose item inside its first paragraph.
  const box = item.querySelector(':scope > input, :scope > p:first-child > input');
  if (box) out += box.hasAttribute('checked') ? '[x] ' : '[ ] ';

  // The item's blocks in their order; a tight item's inline nodes are a
  // paragraph without its <p>.
  const blocks = [];
  let run = [];
  const add = (tag, text) => {
    if (text) blocks.push({ tag, text });
  };
  const flushRun = () => {
    add('P', mdRenderParagraph(run));
    run = [];
  };
  for (const node of mdChildren(item)) {
    if (mdIsElement(node) && MD_BLOCK_TAGS.has(node.tagName)) {
      flushRun();
      add(node.tagName, mdRenderBlock(node));
    } else {
      run.push(node);
    }
  }
  flushRun();

  // Only a blank line keeps two blocks apart that would run together, and
  // none may come into a tight list without need, as it makes it loose.
  blocks.forEach(({ tag, text }, i) => {
    const apart = loose || tag === 'P' || tag === blocks[i - 1]?.tag || !MD_INTERRUPTING.test(text);
    if (i > 0) out += apart ? '\n\n' : '\n';
    else if (tag === 'UL' || tag === 'OL' || tag === 'HR' || (box && tag !== 'P')) out += '\n';
    out += text;
  });
  // Indented to the marker's width, every line stays inside the item.
  const indent = ' '.repeat(marker.length);
  return out.replace(/\n(?=[^\n])/g, '\n' + indent);
}

function mdRenderCodeBlock(el) {
  const lang = el.getAttribute('data-lang') ?? '';
  const children = mdChildren(el);
  let body = '';
  // `<pre><br></pre>` is the empty-block placeholder, not one blank line.
  if (!(children.length === 1 && mdIsTag(children[0], 'BR'))) {
    body = mdCodeText(children);
    if (body !== '' && !body.endsWith('\n')) body += '\n';
  }
  // Longer than a fence in the code, which would end the block.
  const inner = (body.match(/^ {0,3}`{3,}/gm) ?? []).map(line => line.trimStart().length);
  const fence = '`'.repeat(Math.max(3, ...inner.map(n => n + 1)));
  return fence + lang + '\n' + body + fence;
}

// Code content is literal -- no markdown escaping, matching how `to_html`
// writes it on the way in.
function mdCodeText(nodes) {
  let out = '';
  for (const node of nodes) {
    if (!mdIsElement(node)) out += mdText(node);
    else if (node.tagName === 'BR') out += '\n';
    else out += mdCodeText(mdChildren(node));
  }
  return out;
}

function mdRenderTable(table) {
  const thead = mdChildren(table).find(n => mdIsTag(n, 'THEAD'));
  const headerRow = thead && mdChildren(thead).find(n => mdIsTag(n, 'TR'));
  if (!headerRow) return null;
  const headerCells = mdChildren(headerRow).filter(n => mdIsTag(n, 'TH'));

  const lines = [mdRenderTableRow(headerCells)];
  lines.push('|' + headerCells.map(cell => {
    switch (cell.getAttribute('align')) {
      case 'left': return ' :--- |';
      case 'center': return ' :---: |';
      case 'right': return ' ---: |';
      default: return ' --- |';
    }
  }).join(''));

  const tbody = mdChildren(table).find(n => mdIsTag(n, 'TBODY'));
  if (tbody) {
    for (const row of mdChildren(tbody).filter(n => mdIsTag(n, 'TR'))) {
      lines.push(mdRenderTableRow(mdChildren(row).filter(n => mdIsTag(n, 'TD'))));
    }
  }
  return lines.join('\n');
}

function mdRenderTableRow(cells) {
  return '|' + cells.map(cell => ' ' + mdRenderLine(cell).replace(/\|/g, '\\|') + ' |').join('');
}

// ---------------------------------------------------------------------------
// Inline content.

// The inline content `nodes` of a paragraph, without its trailing <br>s
// (markdown.md#serializing), its lines escaped.
function mdRenderParagraph(nodes) {
  return mdEscapeLines(mdRenderInlineNodes(nodes));
}

// The inline content of a block that has only one line, a heading or a
// cell: its breaks are spaces.
function mdRenderLine(el) {
  return mdRenderInlineNodes(mdChildren(el)).replace(/[ \t]*\n[ \t]*/g, ' ').trim();
}

function mdRenderInlineNodes(nodes) {
  return mdInlinePieces(nodes, '', '').join('');
}

// What a mark's end may move past as a whole (`mdMarkPieces`): a
// punctuation character with its escape, joined symbols (an emoji), a run
// of spaces, a run of anything else.
const MD_PIECES = /\\?[\p{P}\p{S}][\p{M}\p{S}\u200d]*|\s+|[^\s\p{P}\p{S}]+/gu;

// The inline content `nodes` in pieces, a link, an image, code and a marked
// text each one. `before` and `after` are the characters around it.
function mdInlinePieces(nodes, before, after) {
  const out = [];
  for (let i = 0; i < nodes.length; i++) {
    const node = nodes[i];
    const { tagName } = node;
    const children = mdIsElement(node) ? mdChildren(node) : [];
    while (MD_JOINED_TAGS.has(tagName) && i + 1 < nodes.length && mdIsTag(nodes[i + 1], tagName)) {
      children.push(...mdChildren(nodes[++i]));
    }
    // With a `!` before it a link would be an image.
    if (tagName === 'A' && out.at(-1) === '!') out[out.length - 1] = '\\!';
    const last = out.at(-1)?.match(/([^*])\**$/u)[1] ?? before;
    const next = mdFirstChar(nodes, i + 1) || after;
    for (const piece of mdRenderInline(node, children, last, next)) mdAddPiece(out, piece);
  }
  return out;
}

// Adds `piece` to `pieces`; a marked text right after one with the same
// mark, left there by a mark that ended before it, becomes one with it.
function mdAddPiece(pieces, piece) {
  const mark = pieces.at(-1)?.match(/^[*~].*[^*~\\](\*\*?|~~)$/s)?.[1];
  if (mark && mark === piece.match(/^[*~]+/)?.[0]) piece = pieces.pop().slice(0, -mark.length) + piece.slice(mark.length);
  pieces.push(piece);
}

// The first character `nodes` have in markdown from `from` on, or for a link
// or an image any punctuation. A mark's own doesn't count, as it may join
// the one before it or be dropped.
function mdFirstChar(nodes, from = 0) {
  for (let i = from; i < nodes.length; i++) {
    const node = nodes[i];
    if (mdIsTag(node, 'BR')) return '\n';
    if (mdIsTag(node, 'A') || mdIsTag(node, 'IMG')) return '[';
    const first = mdIsElement(node) ? mdFirstChar(mdChildren(node)) : mdText(node).match(/./su)?.[0];
    if (first) return mdIsTag(node, 'CODE') ? '`' : first;
  }
  return '';
}

function mdRenderInline(node, children, before, after) {
  if (!mdIsElement(node)) return mdEscapeText(mdText(node)).match(MD_PIECES) ?? [];
  switch (node.tagName) {
    case 'STRONG': case 'EM': case 'DEL': {
      const pieces = mdInlinePieces(children, before, after);
      // Inside the same mark it adds nothing.
      return node.parentNode.closest(node.tagName.toLowerCase()) ? pieces : mdMarkPieces(MD_MARKS[node.tagName], pieces, before, after);
    }
    case 'CODE': return [mdRenderCode(mdCodeText(children).replace(/\n/g, ' '))].filter(Boolean);
    case 'A': return ['[' + mdRenderInlineNodes(children) + '](' + mdTarget(node, 'href') + ')'];
    case 'IMG': return ['![' + mdEscapeText(node.getAttribute('alt') ?? '') + '](' + mdTarget(node, 'src') + ')'];
    case 'BR': return ['  \n'];
    // A block-level or structural tag where only inline content belongs;
    // keep its text rather than dropping it.
    default: return mdInlinePieces(children, before, after);
  }
}

// `pieces` between two `mark`s, less what can't be at its ends
// (markdown.md#serializing): spaces, and beside a letter or digit
// punctuation, as a link, an image, code and `~~` have it at theirs.
function mdMarkPieces(mark, pieces, before, after) {
  const isWord = c => /[^\s\p{P}\p{S}]/u.test(c);
  const isBlank = piece => piece.trim() === '';
  // Delimiters of `*` side by side are one, so the text inside them counts.
  const inner = piece => (mark === '~~' || piece[0] === '\\' ? piece : piece.replace(/^\*+|\*+$/g, ''));
  let start = 0;
  let end = pieces.length;
  if (isWord(after)) while (end > 0 && /[\p{P}\p{S}]$/u.test(inner(pieces[end - 1]))) end--;
  while (end > 0 && isBlank(pieces[end - 1])) end--;
  // `~~` opens beside a letter too.
  if (isWord(before) && mark !== '~~') while (start < end && /^[\p{P}\p{S}]/u.test(inner(pieces[start]))) start++;
  while (start < end && isBlank(pieces[start])) start++;
  if (start === end) return pieces;
  return [...pieces.slice(0, start), mark + pieces.slice(start, end).join('') + mark, ...pieces.slice(end)];
}

// Inline code, its delimiter longer than a run of backticks inside. The
// parser takes a space off both ends, so there is one more where `text`
// has its own or a backtick.
function mdRenderCode(text) {
  if (text === '') return '';
  const runs = (text.match(/`+/g) ?? []).map(run => run.length);
  const ticks = '`'.repeat(Math.max(0, ...runs) + 1);
  const pad = /^`|`$|^ .*[^ ].* $/.test(text) ? ' ' : '';
  return ticks + pad + text + pad + ticks;
}

// What stands in a link's or image's parentheses: the URL in the attribute
// `name`, in `<...>` where it wouldn't end at its end, and the title.
function mdTarget(el, name) {
  const url = mdEscapeQuoted(el.getAttribute(name) ?? '');
  const title = el.getAttribute('title');
  const bare = url !== '' && !/[\s<>]/.test(url) && mdIsBalanced(url);
  return (bare ? url : '<' + url.replace(/[<>]/g, '\\$&') + '>') +
    (title ? ` "${mdEscapeQuoted(title).replace(/"/g, '\\"')}"` : '');
}

// Whether every parenthesis in `url` has its other one.
function mdIsBalanced(url) {
  let open = 0;
  for (const c of url) {
    if (c === '(') open++;
    if (c === ')' && --open < 0) return false;
  }
  return open === 0;
}

// ---------------------------------------------------------------------------
// Escaping.

// Tier 1 of markdown.md#escaping.
function mdEscapeText(text) {
  return mdEscapeEntities(text.replace(/[\\`*_~[\]<]/g, '\\$&'));
}

// A URL or a title, in which only a backslash and an entity are syntax.
function mdEscapeQuoted(text) {
  return mdEscapeEntities(text.replace(/\\(?=[!-/:-@[-`{-~]|$)/g, '\\\\'));
}

// What would read as a character's name or number, as `&copy;` does.
function mdEscapeEntities(text) {
  return text.replace(/&(?=#\d+;|#x[\da-f]+;|[a-z][a-z\d]*;)/gi, '\\&');
}

// Tier 2 of markdown.md#escaping, on every line of a paragraph's `text`.
function mdEscapeLines(text) {
  const lines = text.replace(/[ \t\n]+$/, '').split('\n').map(line => line.replace(/^[ \t]+/, ''));
  if (lines.length === 1) return mdEscapeLeadingMarker(lines[0]);
  // A line left empty would end the paragraph; a lone backslash is a break.
  return lines.map((line, i) => {
    if (line === '') return '\\';
    return i > 0 && MD_UNDERLINE.test(line) ? '\\' + line : mdEscapeLeadingMarker(line);
  }).join('\n');
}

// What makes the line above it a heading, or a table's header row.
const MD_UNDERLINE = /^(=+|[|:][ \t|:-]*)[ \t]*$/;

function mdEscapeLeadingMarker(line) {
  if (/^[#>+-]/.test(line)) return '\\' + line;
  return line.replace(/^(\d+)([.)])/, '$1\\$2');
}
