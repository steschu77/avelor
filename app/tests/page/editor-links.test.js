import { equal, test } from './harness.js';
import { linkFrom } from '../../static/editor/links.js';

test('an address typed in is a link, its scheme added where it is missing', () => {
  const sure = url => ({ url, sure: true });
  equal(linkFrom(' https://example.com/a?b=c '), sure('https://example.com/a?b=c'));
  equal(linkFrom('mailto:ann@example.com'), sure('mailto:ann@example.com'));
  equal(linkFrom('tel:+49301234'), sure('tel:+49301234'));
  equal(linkFrom('ann@example.com'), sure('mailto:ann@example.com'));
  equal(linkFrom('www.example.com/a'), sure('https://www.example.com/a'));
});

test('a bare domain may be a file name, so it is not sure', () => {
  equal(linkFrom('example.com'), { url: 'https://example.com', sure: false });
  equal(linkFrom('example.com/a@b:c'), { url: 'https://example.com/a@b:c', sure: false });
  equal(linkFrom('report.pdf'), { url: 'https://report.pdf', sure: false });
});

test('what is no address is no link', () => {
  const none = ['', 'Hamburg', 'a letter.from Ann', '12.50', 'ann@home', '@ann', 'https://', 'mailto:',
    'javascript:alert(1)', 'java\nscript:alert(1)', 'file:///etc/passwd', 'id:01a0', 'notes/a.md'];
  equal(none.map(linkFrom), none.map(() => null));
});
