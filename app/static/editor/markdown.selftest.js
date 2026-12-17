// The markdown selftest (markdown.md#testing): `serializeMarkdown` over
// the editor's HTML vocabulary, each case's result compared with the
// markdown expected; markdown.selftest.html shows the table. build.rs
// bundles the two into the build's OUT_DIR, where the page opens from
// disk (development.md#the-bundled-page).

import { serializeMarkdown } from './markdown.js';

// [name, editor HTML, expected markdown]
const CASES = [
  // --- the editor's mapping table ---
  ['paragraph', '<p>text</p>', 'text\n'],
  ['paragraphs', '<p>a</p><p>b</p>', 'a\n\nb\n'],
  ['strong', '<p><strong>text</strong></p>', '**text**\n'],
  ['em', '<p><em>text</em></p>', '*text*\n'],
  ['strong em', '<p><strong><em>text</em></strong></p>', '***text***\n'],
  ['inline code', '<p><code>text</code></p>', '`text`\n'],
  ['h1', '<h1>text</h1>', '# text\n'],
  ['h4', '<h4>text</h4>', '#### text\n'],
  ['bullet list', '<ul><li>a</li><li>b</li></ul>', '- a\n- b\n'],
  ['numbered list with start', '<ol start="3"><li>a</li><li>b</li></ol>', '3. a\n4. b\n'],
  ['nested bullet list', '<ul><li>a<ul><li>b</li></ul></li></ul>', '- a\n  - b\n'],
  ['nested numbered list', '<ol><li>a<ol><li>b</li></ol></li></ol>', '1. a\n   1. b\n'],
  ['loose list', '<ul><li><p>a</p></li><li><p>b</p></li></ul>', '- a\n\n- b\n'],
  ['loose item with two paragraphs', '<ul><li><p>a</p><p>b</p></li><li><p>c</p></li></ul>', '- a\n\n  b\n\n- c\n'],
  ['task list',
    '<ul><li><input type="checkbox" checked disabled>done</li><li><input type="checkbox" disabled>open</li></ul>',
    '- [x] done\n- [ ] open\n'],
  ['blockquote paragraphs', '<blockquote><p>a</p><p>b</p></blockquote>', '> a\n>\n> b\n'],
  ['nested blockquote', '<blockquote><p>a</p><blockquote><p>b</p></blockquote></blockquote>', '> a\n>\n> > b\n'],
  ['heading inside quote', '<blockquote><h2>title</h2></blockquote>', '> ## title\n'],
  ['code block', '<pre>line one<br>line two</pre>', '```\nline one\nline two\n```\n'],
  ['code block with language', '<pre data-lang="rust">fn x() {}</pre>', '```rust\nfn x() {}\n```\n'],
  ['empty code block placeholder', '<pre><br></pre>', '```\n```\n'],
  ['empty code block', '<pre></pre>', '```\n```\n'],
  ['code block trailing break', '<pre>line<br></pre>', '```\nline\n```\n'],
  ['code content is verbatim', '<pre>**not bold** &lt;b&gt;</pre>', '```\n**not bold** <b>\n```\n'],
  ['rule', '<p>a</p><hr><p>b</p>', 'a\n\n---\n\nb\n'],
  ['strikethrough', '<p><del>x</del></p>', '~~x~~\n'],
  ['link with title', '<p><a href="http://x" title="T">t</a></p>', '[t](http://x "T")\n'],
  ['link', '<p><a href="http://x">t</a></p>', '[t](http://x)\n'],
  ['image', '<p><img src="img.png" alt="alt text" title="T"></p>', '![alt text](img.png "T")\n'],
  ['table',
    '<table><thead><tr><th>a</th><th align="center">b</th><th align="right">c</th></tr></thead>' +
    '<tbody><tr><td>1</td><td align="center">2</td><td align="right">3</td></tr></tbody></table>',
    '| a | b | c |\n| --- | :---: | ---: |\n| 1 | 2 | 3 |\n'],
  ['table cell escapes pipe',
    '<table><thead><tr><th>a|b</th></tr></thead><tbody></tbody></table>',
    '| a\\|b |\n| --- |\n'],
  ['hard break', '<p>a<br>b</p>', 'a  \nb\n'],
  ['two hard breaks stay in the paragraph', '<p>a<br><br>b</p>', 'a  \n\\\nb\n'],
  ['a break in a heading or a cell is a space',
    '<h1>a<br>b</h1><table><thead><tr><th>a<br>b</th></tr></thead></table>',
    '# a b\n\n| a b |\n| --- |\n'],
  ['empty input', '', ''],

  // --- list items that hold more than their text ---
  ['text after a nested list', '<ul><li><p>a</p><ul><li>b</li></ul><p>c</p></li></ul>', '- a\n\n  - b\n\n  c\n'],
  ['code block in a list item',
    '<ul><li>a<pre data-lang="sh">x<br><br>y</pre></li><li>b</li></ul>',
    '- a\n  ```sh\n  x\n\n  y\n  ```\n- b\n'],
  ['quote in a list item', '<ul><li>a<blockquote><p>q</p></blockquote></li></ul>', '- a\n  > q\n'],
  ['table in a list item',
    '<ul><li><p>a</p><table><thead><tr><th>b</th></tr></thead><tbody></tbody></table></li></ul>',
    '- a\n\n  | b |\n  | --- |\n'],
  ['empty nested item makes no heading', '<ul><li>a<ul><li><br></li></ul></li></ul>', '- a\n\n  - \n'],
  ['nested numbered list from 3', '<ul><li>a<ol start="3"><li>b</li></ol></li></ul>', '- a\n\n  3. b\n'],
  ['loose task list',
    '<ul><li><p><input type="checkbox" checked disabled>a</p></li><li><p><input type="checkbox" disabled>b</p></li></ul>',
    '- [x] a\n\n- [ ] b\n'],
  ['code right after a checkbox', '<ul><li><input type="checkbox" disabled><pre>x</pre></li></ul>', '- [ ] \n  ```\n  x\n  ```\n'],

  // --- escaping literal text on the way out ---
  ['escapes inline marker characters everywhere',
    '<p>a * b _ c ~ d ` e [ f ] g \\ h &lt; i</p>',
    'a \\* b \\_ c \\~ d \\` e \\[ f \\] g \\\\ h \\< i\n'],
  ['escapes leading # ', '<p># not a heading</p>', '\\# not a heading\n'],
  ['escapes leading -', '<p>- not a list</p>', '\\- not a list\n'],
  ['escapes leading >', '<p>&gt; not a quote</p>', '\\> not a quote\n'],
  ['escapes leading N.', '<p>1. not a list</p>', '1\\. not a list\n'],
  ['escapes leading marker after hard break', '<p>a<br>- b</p>', 'a  \n\\- b\n'],
  ['escapes leading marker in list item', '<ul><li>- a</li></ul>', '- \\- a\n'],
  ['no escaping mid-sentence', '<p>well-known, 5 &gt; 3, a#b</p>', 'well-known, 5 > 3, a#b\n'],
  ['already-escaped source survives a no-op edit',
    '<p>1. not a list, a * b, well-known</p>',
    '1\\. not a list, a \\* b, well-known\n'],
  ['nbsp becomes a plain space', '<p>a\u00a0b</p>', 'a b\n'],
  ['nbsp entity becomes a plain space', '<p>a&nbsp;b</p>', 'a b\n'],
  ['escapes what reads as an entity', '<p>AT&amp;T, &amp;copy; and &amp;#35;</p>', 'AT&T, \\&copy; and \\&#35;\n'],
  ['escapes = under a line', '<p>a<br>===</p>', 'a  \n\\===\n'],
  ['escapes a table\'s row of dashes', '<p>a<br>| - |</p>', 'a  \n\\| - |\n'],
  ['escapes # at the end of a heading', '<h2>C #</h2>', '## C \\#\n'],
  ['escapes ! before a link', '<p>Look!<a href="http://x">t</a></p>', 'Look\\![t](http://x)\n'],
  ['leading spaces go, and the marker after them is escaped', '<p>&nbsp;&nbsp;&nbsp;&nbsp;# a<br>&nbsp;- b</p>', '\\# a  \n\\- b\n'],
  ['inline code with a backtick', '<p><code>a`b</code></p>', '``a`b``\n'],
  ['inline code with a backtick at its end', '<p><code>`a`</code></p>', '`` `a` ``\n'],
  ['inline code keeps its spaces', '<p><code> a </code></p>', '`  a  `\n'],
  ['code block with a fence in it', '<pre>a<br>```<br>b</pre>', '````\na\n```\nb\n````\n'],
  ['link with a space', '<p><a href="http://x/a b">t</a></p>', '[t](<http://x/a b>)\n'],
  ['link with an open parenthesis', '<p><a href="http://x/a(b">t</a></p>', '[t](<http://x/a(b>)\n'],
  ['link with both parentheses', '<p><a href="http://x/a_(b)">t</a></p>', '[t](http://x/a_(b))\n'],
  ['image text and title are escaped',
    '<p><img src="x.png" alt="a]b" title="say &quot;hi&quot;"></p>',
    '![a\\]b](x.png "say \\"hi\\"")\n'],
  ['raw html text is not resurrected',
    '<p>&lt;script&gt;alert(1)&lt;/script&gt;</p>',
    '\\<script>alert(1)\\</script>\n'],

  // --- marks ---
  ['spaces at a mark\'s ends go outside', '<p>a<strong> b </strong>c</p>', 'a **b** c\n'],
  ['a break at a mark\'s end goes outside', '<p><em>a<br></em>b</p>', '*a*  \nb\n'],
  ['a mark around spaces is dropped', '<p>a<strong> </strong>b</p>', 'a b\n'],
  ['marks side by side are one', '<p><strong>a</strong><strong>b</strong><code>c</code><code>d</code></p>', '**ab**`cd`\n'],
  ['punctuation at a mark\'s end goes outside beside a letter',
    '<p><strong>Note:</strong>text, <em>5 \u20ac</em>x, <del>a!</del>b</p>', '**Note**:text, *5* \u20acx, ~~a~~!b\n'],
  ['punctuation at a mark\'s start goes outside beside a letter',
    '<p>text<strong>(Note)</strong>, a<del>(b</del></p>', 'text(**Note)**, a~~(b~~\n'],
  ['punctuation at a mark\'s end stays beside anything else',
    '<p><strong>Note:</strong> text (<em>a!</em>)<br><strong>b.</strong></p>', '**Note:** text (*a!*)  \n**b.**\n'],
  ['punctuation goes outside of two marks',
    '<p><strong><em>Note:</em></strong>text, <del><em>a.</em></del>b</p>', '***Note***:text, *a*.b\n'],
  ['a mark\'s last link or code goes outside beside a letter',
    '<p><strong>see <a href="u">t</a></strong>s, <strong><code>c</code></strong>s</p>', '**see** [t](u)s, `c`s\n'],
  ['an emoji goes outside of a mark whole', '<p><strong>hi \u{1f468}\u200d\u{1f469}\u200d\u{1f467}</strong>x</p>', '**hi** \u{1f468}\u200d\u{1f469}\u200d\u{1f467}x\n'],
  ['marks left side by side are one', '<p><strong>(<del>a</del></strong><del>b</del></p>', '(~~ab~~\n'],
  ['a mark in the same mark is dropped', '<p><strong>a<strong>b</strong></strong></p>', '**ab**\n'],

  // --- unrecognized tags are unwrapped, not dropped ---
  ['unwraps styled span', '<p><span style="color:red">text abc</span></p>', 'text abc\n'],
  ['unwraps span around markup', '<p><span><strong>bold</strong></span></p>', '**bold**\n'],
  ['unwraps div around blocks', '<div><p>a</p><p>b</p></div>', 'a\n\nb\n'],
  ['unwraps nested unknown wrappers', '<p><span><font>text</font></span></p>', 'text\n'],

  // --- editing-time placeholders ---
  ['trailing placeholder paragraph is dropped', '<p>a</p><p><br></p>', 'a\n'],
  ['lone placeholder paragraph is an empty document', '<p><br></p>', ''],
  ['placeholder paragraph mid-document is dropped', '<p>a</p><p><br></p><p>b</p>', 'a\n\nb\n'],
  ['trailing br in a paragraph is dropped', '<p>Hello<br></p>', 'Hello\n'],
  ['trailing br in a tight item is dropped', '<ul><li>a<br></li><li>b<br><ul><li>c</li></ul></li></ul>', '- a\n- b\n  - c\n'],
  ['empty heading keeps its level', '<h2><br></h2>', '##\n'],
  ['root-level text is ignored', 'stray<p>a</p>', 'a\n'],
];

const container = document.createElement('div');
const results = document.getElementById('results');
let failed = 0;

for (const [name, html, expected] of CASES) {
  container.innerHTML = html;
  let actual;
  try {
    actual = serializeMarkdown(container);
  } catch (err) {
    actual = 'THREW: ' + err;
  }
  const ok = actual === expected;
  if (!ok) failed++;
  const tr = document.createElement('tr');
  tr.className = ok ? 'pass' : 'fail';
  for (const text of [ok ? 'pass' : 'FAIL', name, html, JSON.stringify(expected), JSON.stringify(actual)]) {
    const td = document.createElement('td');
    const pre = document.createElement('pre');
    pre.textContent = text;
    td.appendChild(pre);
    tr.appendChild(td);
  }
  results.appendChild(tr);
}

const summary = document.getElementById('summary');
summary.textContent = `${CASES.length - failed} passed, ${failed} failed`;
summary.className = failed ? 'fail' : 'pass';
document.title = `markdown.js selftest: ${failed ? failed + ' FAILED' : 'all passed'}`;
document.body.dataset.failed = String(failed);
