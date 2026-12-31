import { equal, posted, test } from './harness.js';
import { joinProjectLocal, leaveProjectLocal, setLabelsLocal, setLinkLocal, setTitleLocal } from '../../static/model/structure.js';
import { vault } from './vault.js';

// What `edit` sends the host: the step's group and the args, of `edit_entities`.
const sent = edit => {
  const from = posted.length;
  edit();
  return posted.slice(from).map(({ cmd, args, step }) => (cmd === 'edit_entities' ? [args, step] : cmd));
};
const one = (id, change, step = undefined) => [[{ ids: [id], change }, step]];
const project = id => ({ id, kind: 'project', title: id });

test('a title, labels, a link and a project are each one change of the entity', () => {
  vault({ id: 'a', kind: 'document', title: 'A', projects: ['p'] }, project('p'), project('q'));
  equal(sent(() => setTitleLocal('a', 'B')), one('a', { title: 'B' }));
  equal(sent(() => setLabelsLocal('a', ['x'])), one('a', { labels: ['x'] }));
  equal(sent(() => setLinkLocal('a', 'q', 'link:1')), one('a', { link: 'q' }, 'link:1'));
  equal(sent(() => setLinkLocal('a', null)), one('a', { link: null }));
  equal(sent(() => joinProjectLocal('a', 'q')), one('a', { project: { join: 'q' } }));
  equal(sent(() => leaveProjectLocal('a', 'p')), one('a', { project: { leave: 'p' } }));
  equal(sent(() => { joinProjectLocal('a', 'p'); leaveProjectLocal('a', 'q'); }), []);
});
