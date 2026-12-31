import { equal, posted, test } from './harness.js';
import { addLink, joinTopic, leaveTopic, removeLink, setLabels, setTitle } from '../../static/model/structure.js';
import { vault } from './vault.js';

// What `edit` sends the host: the step's group and the args, of `edit_entities`.
const sent = edit => {
  const from = posted.length;
  edit();
  return posted.slice(from).map(({ cmd, args, step }) => (cmd === 'edit_entities' ? [args, step] : cmd));
};
const one = (id, change, step = undefined) => [[{ ids: [id], change }, step]];
const topic = id => ({ id, kind: 'topic', title: id });

test('a title, labels, a link and a topic are each one change of the entity', () => {
  vault({ id: 'a', kind: 'document', title: 'A', topics: ['p'] }, topic('p'), topic('q'));
  equal(sent(() => setTitle('a', 'B')), one('a', { title: 'B' }));
  equal(sent(() => setLabels('a', ['x'])), one('a', { labels: ['x'] }));
  equal(sent(() => addLink('a', 'q')), one('a', { link: { add: 'q' } }));
  equal(sent(() => removeLink('a', 'q')), one('a', { link: { remove: 'q' } }));
  equal(sent(() => joinTopic('a', 'q')), one('a', { topic: { join: 'q' } }));
  equal(sent(() => leaveTopic('a', 'p')), one('a', { topic: { leave: 'p' } }));
  equal(sent(() => { joinTopic('a', 'p'); leaveTopic('a', 'q'); }), []);
});
