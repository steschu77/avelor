import { equal, test } from './harness.js';
import { vault } from './vault.js';
import { NO_TOPIC, entities } from '../../static/model/entities.js';
import { NO_FILTER, store } from '../../static/model/state.js';
import { wordsOf } from '../../static/core/match.js';
import { contactOf, entryText } from '../../static/model/named.js';
import { circleOf, contactFits, contactInScope, entriesOf, entriesOfContacts, peopleOf } from '../../static/model/people.js';

const contact = (id, title, fields = {}, more = {}) => ({ id, kind: 'contact', title, contact: { type: 'person', ...fields }, ...more });
const mail = (id, date, fields, more = {}) => ({ id, kind: 'document', title: id, date, email: fields, ...more });
const day = date => date && [date.getFullYear(), date.getMonth() + 1, date.getDate()];
const counts = (filter = NO_FILTER) => Object.fromEntries([...entriesOfContacts(filter)].map(([id, { n, latest }]) => [id, [n, day(latest)]]));
const shown = (filter, ...ids) => ids.filter(id => contactInScope(entities.get(id), { ...NO_FILTER, ...filter }));

const ANNA = contact('anna', 'Anna Berg', { email: ['anna@berg.de'], iban: 'DE12 3456' });
const BOB = contact('bob', 'Bob');
const KIMS = [contact('kim1', 'Kim'), contact('kim2', 'kim ')];

test('a ContactRef finds its contact by id, address or title', () => {
  vault(ANNA, BOB, ...KIMS);
  const found = ref => contactOf(ref)?.doc_id ?? null;
  equal(['@anna', 'anna berg ', 'Someone <Anna@Berg.de>', 'anna@berg.de', '@nobody', null].map(found), ['anna', 'anna', 'anna', 'anna', null, null]);
});

test('an address with a label finds its contact as one without', () => {
  vault(contact('carl', 'Carl', { email: ['carl@home.de', { value: 'carl@work.de', label: 'work' }] }));
  equal(['carl@home.de', 'Someone <carl@work.de>'].map(ref => contactOf(ref)?.doc_id), ['carl', 'carl']);
  equal(['carl@home.de', { value: 'carl@work.de', label: 'work' }, undefined].map(entryText), ['carl@home.de', 'carl@work.de', undefined]);
});

test('the words typed find a contact by name, what they are called, an email or a phone', () => {
  const gus = { title: 'Gustav Pappas', contact: { called: 'Gus', email: [{ value: 'gus@pappas.example', label: 'work' }], phone: ['+1 555 0111'] } };
  const fits = text => contactFits(wordsOf(text), gus);
  equal(['pappas gus', 'GUS', 'pappas.example', '0111', 'G\u00fastav', '', 'gus ingrid'].map(fits), [true, true, true, true, true, true, false]);
  equal(contactFits(wordsOf('ingrid'), { title: 'Ingrid' }), true);
});

test('in a mail the address decides, and a title two contacts share finds neither', () => {
  vault(ANNA, BOB, ...KIMS);
  equal([contactOf('Anna Berg <anna@elsewhere.de>'), contactOf('Kim')], [null, null]);
});

test("a contact's entries: by id, address, IBAN, link and title, each once", () => {
  vault(ANNA, BOB, ...KIMS,
    mail('m1', '2027-01-03', { from: 'Anna Berg <anna@berg.de>', to: ['Bob'], cc: ['anna@berg.de'] }),
    mail('m2', '2027-01-04', { from: 'Anna Berg <anna@elsewhere.de>' }),
    { id: 'task', kind: 'task', title: 'Call', date: '2027-01-05', task: { assignee: '@bob' } },
    { id: 'note', kind: 'note', title: 'About Anna', date: '2027-01-02', linked_to: ['anna'] },
    { id: 'kim', kind: 'document', title: 'From Kim', date: '2027-01-06', document: { author: 'Kim' } },
    {
      id: 's', kind: 'statement', title: 's', date: '2027-03-01', statement: {
        transactions: [
          { id: 't1', date: '2027-02-01', amount: -5, sender: 'Someone', iban: 'de123456' },
          { id: 't2', date: '2027-03-01', amount: 7, receiver: 'BOB' },
        ],
      },
    });
  equal(counts(), { anna: [3, [2027, 2, 1]], bob: [3, [2027, 3, 1]] });
});

test("a contact's entries as a list: the newest first, one without a date last, whatever is filtered", () => {
  vault(ANNA, BOB,
    mail('m1', '2027-01-03', { from: 'anna@berg.de' }),
    { id: 'task', kind: 'task', title: 'Call', date: null, task: { assignee: '@anna' } },
    { id: 's', kind: 'statement', title: 's', date: '2027-03-01', statement: { transactions: [{ id: 't1', date: '2027-02-01', amount: -5, iban: 'de123456' }] } },
    mail('m2', '2027-01-04', { from: 'Anna Berg <anna@berg.de>' }));
  const listed = () => entriesOf('anna').map(({ doc, transaction }) => transaction?.id ?? doc.doc_id);
  equal(listed(), ['t1', 'm2', 'm1', 'task']);
  store.setState({ filter: { ...NO_FILTER, topics: [NO_TOPIC], labels: ['x'] } });
  equal(listed(), ['t1', 'm2', 'm1', 'task']);
  store.setState({ filter: NO_FILTER });
  equal(entriesOf('bob'), []);
});

test("an organization's people: the persons whose organization names it, by name", () => {
  vault(contact('firm', 'Firm', { type: 'org' }), contact('sub', 'Sub', { type: 'org', org: 'Firm' }),
    contact('carl', 'Carl', { org: 'firm ' }), contact('amy', 'Amy', { org: '@firm' }), contact('dan', 'Dan', { org: 'Elsewhere' }), BOB);
  equal(peopleOf('firm').map(doc => doc.doc_id), ['amy', 'carl']);
});

test("a contact is in a topic's scope without one or in it, and counts the scope's entries", () => {
  vault(
    { id: 'p1', kind: 'topic', title: 'P1' }, { id: 'p2', kind: 'topic', title: 'P2' },
    contact('free', 'Free'), contact('in1', 'In One', {}, { topics: ['p1'] }), contact('in2', 'In Two', {}, { topics: ['p2'] }),
    { id: 'n1', kind: 'note', title: 'n1', date: '2027-01-01', linked_to: ['free'], topics: ['p1'] },
    { id: 'n2', kind: 'note', title: 'n2', date: '2027-01-02', linked_to: ['free'], topics: ['p2'] },
    { id: 'n3', kind: 'note', title: 'n3', date: '2027-01-03', linked_to: ['free'] });
  equal(shown({ topics: ['p1'] }, 'free', 'in1', 'in2'), ['free', 'in1']);
  equal(shown({ topics: ['p1', 'p2'] }, 'free', 'in1', 'in2'), ['free', 'in1', 'in2']);
  equal(shown({ topics: ['p1', NO_TOPIC] }, 'free', 'in1', 'in2'), ['free', 'in1']);
  equal(shown({ topics: [NO_TOPIC] }, 'free', 'in1', 'in2'), ['free']);
  equal(shown({}, 'free', 'in1', 'in2'), ['free', 'in1', 'in2']);
  equal([shown({ not_topics: ['p1'] }, 'free', 'in1', 'in2'), shown({ not_topics: [NO_TOPIC] }, 'free', 'in1')], [['free', 'in2'], ['free', 'in1']]);
  equal(counts({ ...NO_FILTER, not_topics: ['p1'] }), { free: [2, [2027, 1, 3]] });
  equal(counts({ ...NO_FILTER, topics: ['p1'] }), { free: [1, [2027, 1, 1]] });
  equal(counts({ ...NO_FILTER, topics: ['p1', NO_TOPIC] }), { free: [2, [2027, 1, 3]] });
  equal(counts(), { free: [3, [2027, 1, 3]] });
});

test('a contact without labels always shows, one with labels where it carries every label picked', () => {
  vault(contact('plain', 'Plain'), contact('family', 'Family', {}, { labels: ['family'] }));
  equal(shown({ labels: ['family'] }, 'plain', 'family'), ['plain', 'family']);
  equal(shown({ not_labels: ['family'] }, 'plain', 'family'), ['plain']);
  equal(shown({ labels: ['work'] }, 'plain', 'family'), ['plain']);
});

test('a contact without a circle is known', () => {
  equal([circleOf(BOB), circleOf(contact('x', 'X', { circle: 'close' }))], ['known', 'close']);
});
