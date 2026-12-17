import { equal, test } from './harness.js';
import { isLink, safeUrl } from '../../static/editor/links.js';

// The host's `is_link` (av-utils) has the same cases.
test('a link the app opens is a web, email or phone one', () => {
  for (const url of ['https://a.example', 'HTTP://a.example', 'mailto:a@b', 'tel:+49']) equal([url, isLink(url)], [url, true]);
  for (const url of ['javascript:alert(1)', 'file:///c:/x', 'id:01a0', 'a.md', '', 'http:a.example', ' https://a.example']) equal([url, isLink(url)], [url, false]);
});

test('a URL is kept if it opens, leads into the vault or is relative', () => {
  for (const url of ['https://a.example/b?c#d', 'mailto:a@b', 'id:01a0', 'a b.md', '#c', '/a:b']) equal(safeUrl(url), url);
  for (const url of ['javascript:alert(1)', 'http:a.example', 'data:text/html,x', 'C:/x', '']) equal(safeUrl(url), null);
});

test('a URL is taken as a browser reads it', () => {
  equal(safeUrl(' https://a.example/b\n'), 'https://a.example/b');
  equal(safeUrl('\u00a0https://a.ex\nample'), 'https://a.example');
  for (const url of [' javascript:x', 'java\nscript:x', '\u0001javascript:x', 'java\tscript:x']) equal(safeUrl(url), null);
});
