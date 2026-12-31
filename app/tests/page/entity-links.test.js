import { equal, test } from './harness.js';
import { attachmentsOf, heldLink, linksOf, parentTask, takesSubtasks } from '../../static/model/links.js';
import { entities } from '../../static/model/entities.js';
import { put, remove, vault } from './vault.js';

const doc = (id, to = [], date = '2026-12-01') => ({ id, kind: 'document', title: id, date, linked_to: [].concat(to), document: {} });
const from = id => linksOf(id).from;

test('a link shows on both sides', () => {
  vault(doc('a', 'b'), doc('b'), doc('c'));
  equal(linksOf('a'), { to: ['b'], from: [], items: [], subtasks: [], attachments: [] });
  equal(linksOf('b'), { to: [], from: ['a'], items: [], subtasks: [], attachments: [] });
  equal(linksOf('c'), { to: [], from: [], items: [], subtasks: [], attachments: [] });
  equal(linksOf('nowhere'), { to: [], from: [], items: [], subtasks: [], attachments: [] });
});

test('those that link to it come newest first, threads last', () => {
  vault({ id: 't', kind: 'thread', title: 'Mails', linked_to: ['a'] }, doc('a'),
    doc('old', 'a', '2026-01-01'), doc('new', 'a', '2026-11-01'), doc('mid', 'a', '2026-06-01'));
  equal(from('a'), ['new', 'mid', 'old', 't']);
  equal(linksOf('t').to, ['a']);
});

test('a link to a thread or a topic counts, one to nothing in the vault does not', () => {
  vault({ id: 't', kind: 'thread', title: 'Mails' }, { id: 'p', kind: 'topic', title: 'House' },
    doc('a', 't'), doc('b', 'p'), doc('c', 'gone'));
  equal(['a', 'b', 'c'].map(id => linksOf(id).to), [['t'], ['p'], []]);
  equal([from('t'), from('p')], [['a'], ['b']]);
});

test('an entity links to several, each shown from its side', () => {
  vault(doc('a', ['c', 'gone', 'b']), doc('b'), doc('c'));
  equal(linksOf('a').to, ['c', 'b']);
  equal([from('b'), from('c')], [['a'], ['a']]);
});

test('a subtask is one of its task, and no link', () => {
  const task = (id, of) => ({ id, kind: 'task', title: id, date: '2026-12-01', linked_to: [], task: { ...(of && { 'subtask-of': of }) } });
  vault(task('move'), task('van', 'move'), task('lost', 'gone'), doc('a'));
  equal(linksOf('move'), { to: [], from: [], items: [], subtasks: ['van'], attachments: [] });
  equal(['move', 'van', 'lost', 'a'].map(id => parentTask(entities.get(id))?.doc_id ?? null), [null, 'move', null, null]);
  equal(['move', 'van', 'lost', 'a'].map(id => takesSubtasks(entities.get(id))), [true, false, false, false]);
});

test('an attachment is its email\'s, and no link; a scan linked to it is a link', () => {
  const file = (id, email, to, date) => ({ ...doc(id, to, date), document: { ...(email && { 'attached-to': email }), original: { file: `${id}.pdf` } } });
  vault({ id: 'mail', kind: 'email', title: 'Bill', date: '2026-12-01', linked_to: [], email: {} }, doc('house'),
    file('old', 'mail', [], '2026-11-01'), file('new', 'mail', 'house', '2026-12-01'), file('scan', null, 'mail'), file('lost', 'gone'));
  const attached = id => attachmentsOf(id).map(doc => doc.doc_id);
  equal(attached('mail'), ['new', 'old']);
  equal(linksOf('mail').from, ['scan']);
  equal([linksOf('new').to, linksOf('old').to], [['house'], []]);
  equal([from('house'), attached('house')], [['new'], []]);
  equal(attached('lost'), []);
});

test('a transaction links its statement to what it names', () => {
  const transactions = [{ id: 'x', title: 'Rent', 'linked-to': 'a' }, { id: 'y', title: 'Food' }, { 'linked-to': ['a', 'b'] }];
  vault(doc('a'), { id: 's', kind: 'statement', title: 'March', date: '2026-12-01', statement: { transactions } });
  equal(linksOf('a').items, [{ doc_id: 's', transaction: 'x', title: 'Rent' }, { doc_id: 's', transaction: null, title: '' }]);
  equal(from('a'), []);
});

test('a link to a merged contact is one to the contact it was merged into', () => {
  vault({ id: 'ann', kind: 'contact', title: 'Ann', contact: { merged: ['annie'] } }, doc('a', 'annie'), doc('b', 'ann'));
  equal(linksOf('a').to, ['ann']);
  equal(from('ann'), ['a', 'b']);
  equal(from('annie'), []);
});

test('linked to a contact and one merged into it is one link', () => {
  vault({ id: 'ann', kind: 'contact', title: 'Ann', contact: { merged: ['annie'] } }, doc('a', ['annie', 'ann']), doc('b', 'annie'));
  equal(linksOf('a').to, ['ann']);
  equal(from('ann'), ['a', 'b']);
  equal(['a', 'b'].map(id => heldLink(id, 'ann')), ['annie', 'annie']);
});

test('a link changed, taken away or gone with its entity is followed', () => {
  vault(doc('a', 'b'), doc('b'), doc('c'));
  equal(from('b'), ['a']);
  put(doc('a', 'c'));
  equal([from('b'), from('c')], [[], ['a']]);
  put(doc('a'));
  equal(from('c'), []);
  put(doc('b', 'c'));
  equal(from('c'), ['b']);
  remove('b');
  equal(from('c'), []);
});

test('the vault is gone through once for all that ask', () => {
  vault(...Array.from({ length: 20 }, (_, i) => doc(`d${i}`, 'd0')));
  let walks = 0;
  const values = entities.values;
  entities.values = function () {
    walks++;
    return values.call(this);
  };
  try {
    for (let i = 0; i < 20; i++) linksOf(`d${i}`);
    equal(walks, 1);
  } finally {
    delete entities.values;
  }
});
