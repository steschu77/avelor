import { equal, posted, test } from './harness.js';
import { joinProject, leaveProject, setLabels, setLink, setTitle } from '../../static/model/structure.js';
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
  equal(sent(() => setTitle('a', 'B')), one('a', { title: 'B' }));
  equal(sent(() => setLabels('a', ['x'])), one('a', { labels: ['x'] }));
  equal(sent(() => setLink('a', 'q', 'link:1')), one('a', { link: 'q' }, 'link:1'));
  equal(sent(() => setLink('a', null)), one('a', { link: null }));
  equal(sent(() => joinProject('a', 'q')), one('a', { project: { join: 'q' } }));
  equal(sent(() => leaveProject('a', 'p')), one('a', { project: { leave: 'p' } }));
  equal(sent(() => { joinProject('a', 'p'); leaveProject('a', 'q'); }), []);
});
