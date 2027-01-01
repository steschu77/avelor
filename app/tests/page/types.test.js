import { equal, test } from './harness.js';
import { vault } from './vault.js';
import { ownTypes, typeName, typesOf } from '../../static/model/types.js';

const at = (kind, more = {}) => ({ id: kind, kind, title: '', ...more });

test('the types of an entity: its kind, its own, a task its states', () => {
  const late = new Date(2020, 0, 1);
  equal(typesOf(at('document', { type: 'Bill' })), ['documents', 'type:bill']);
  equal(typesOf(at('document', { type: 'note' })), ['notes']);
  equal([typesOf(at('email')), typesOf(at('statement')), typesOf(at('calendar'))], [['email'], ['bank'], ['events']]);
  equal(typesOf(at('task', { task: { status: 'waiting' }, due: late })), ['tasks', 'task:waiting', 'task:open', 'task:overdue']);
  equal(typesOf(at('task', { task: { status: 'done' }, due: late })), ['tasks', 'task:done']);
  equal(typesOf(at('task', { task: {} })), ['tasks', 'task:todo', 'task:open']);
});

test("the vault's own types, each once, by name", () => {
  vault(at('document', { type: 'contract' }), { ...at('document', { type: 'Bill' }), id: 'b' }, { ...at('email', { type: 'bill' }), id: 'm' }, { ...at('document', { type: 'note' }), id: 'n' });
  equal(ownTypes(), ['type:bill', 'type:contract']);
});

test('the name of a type', () => {
  equal(['type:bill', 'type:\u00e4rzte', 'email', 'task:open'].map(typeName), ['Bill', '\u00c4rzte', 'types.email', 'types.task_open']);
});
