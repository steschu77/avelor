import { equal, test } from './harness.js';
import { vault } from './vault.js';
import { keepAliases } from '../../static/model/entities.js';
import { circleOfLabels, importOf, labelsOfNews, reviewOf, tickedFirst, waitingCount } from '../../static/model/contacts-import.js';
import { phoneKey } from '../../static/model/people.js';

const contact = (id, title, fields = {}) => ({ id, kind: 'contact', title, contact: { type: 'person', ...fields } });
const google = (resource, title, contact = {}, more = {}) => ({
  resource, etag: `e-${resource}`, title, contact: { type: 'person', ...contact }, text: '', labels: [], e164: {},
  birthday_without_year: false, in_vault: null, ...more,
});
const read = (...people) => ({ read: '2026-12-23T08:00:00Z', labels: [], people, circles: {}, no_label: null });
const titles = rows => rows.map(row => row.person.title);
const found = review => review.matches.map(row => [row.person.title, row.doc.doc_id, row.by]);

const INGRID = contact('ingrid', 'Ingrid Brenner', { circle: 'close', email: ['ingrid@example.net'], phone: ['+49 40 555 0129'], birthday: '1956-02-29' });
const GUS = contact('gus', 'Gus Pappas', { phone: [{ value: '+1-555-0111', label: 'work' }] });
const DOM = contact('dom', 'Dom Castellano', { email: ['dom@example.com'] });
const KIMS = [contact('kim1', 'Kim', { email: ['kim@example.com'] }), contact('kim2', 'kim ', { email: ['kim@example.com'] })];

test('a phone is its digits, with a + for its country code by + or 00', () => {
  equal(['0049 40 555-0129', '+49 (40) 5550129', '040 5550129', ' ', null].map(phoneKey), ['+49405550129', '+49405550129', '0405550129', null, null]);
});

test("Google's contacts are found by an earlier import, an email, a phone, and a name only offered", () => {
  vault(INGRID, GUS, DOM, ...KIMS, contact('lisa', 'Lisa Yahnek'));
  const review = reviewOf(read(
    google('people/d1', 'Dominic C', { email: ['other@example.com'] }, { in_vault: 'dom' }),
    google('people/c1', 'Ingrid B.', { email: [' Ingrid@Example.NET '] }),
    google('people/c2', 'Gus', { phone: ['555 0111'] }, { e164: { '555 0111': '+15550111' } }),
    google('people/c3', 'Kim', { email: ['kim@example.com'] }),
    google('people/c4', 'lisa yahnek ', { email: ['lisa@example.com'] }),
    google('people/c5', 'Hilde Wagner'),
  ));
  equal(found(review), [['Dominic C', 'dom', 'google'], ['Gus', 'gus', 'phone'], ['Ingrid B.', 'ingrid', 'email'], ['lisa yahnek ', 'lisa', 'name']]);
  equal(titles(review.news), ['Hilde Wagner', 'Kim']);
  equal([...review.matches, ...review.news].map(tickedFirst), [true, true, true, false, true, true]);
});

test('a phone written without its country code is found by its E.164 form, and adds nothing', () => {
  vault(INGRID);
  const ingrid = google('people/c1', 'Ingrid Brenner', { phone: ['040 5550129'] }, { e164: { '040 5550129': '+49405550129' } });
  const [match] = reviewOf(read(ingrid)).matches;
  equal([match.by, match.key, match.same, tickedFirst(match)], ['phone', '040 5550129', true, false]);
});

test("Google's contacts sharing an email or a phone are one, the one imported before kept", () => {
  vault(GUS);
  const review = reviewOf(read(
    google('people/g1', 'Gus P', { email: ['gus@garage.example'] }),
    google('people/g2', 'Gus', { phone: ['+1 555 0111'], email: ['GUS@garage.example'] }, { in_vault: 'gus', labels: ['Work'] }),
    google('people/g3', 'Gus 3', { phone: ['+1-555-0111'], called: 'Gus' }, { labels: ['Garage', 'Work'], text: 'Mechanic' }),
    google('people/x', ''),
  ));
  const [row] = review.matches;
  equal([row.person.resource, row.by, titles(review.news)], ['people/g2', 'google', []]);
  equal(row.person.contact, { type: 'person', phone: ['+1 555 0111'], email: ['GUS@garage.example'], called: 'Gus' });
  equal([row.person.labels, row.person.text, row.person.twins.map(twin => twin.title)], [['Work', 'Garage'], 'Mechanic', ['Gus P', 'Gus 3']]);
  equal([review.twins.map(person => person.title), review.nameless.map(person => person.resource)], [['Gus'], ['people/x']]);
});

test('a match lists what Google adds and where it says otherwise; one the same as the vault comes last', () => {
  vault(INGRID, DOM, contact('maya', 'Maya Yahnek', { org: '@kg', email: ['maya@example.org'] }), { id: 'kg', kind: 'contact', title: 'Little Sprouts', contact: { type: 'org' } });
  const review = reviewOf(read(
    google('people/c1', 'Ingrid Brenner', {
      email: ['ingrid@example.net', { value: 'oma@example.net', label: 'home' }], phone: ['0049 40 555 0129'],
      called: 'Oma', birthday: '1956-02-28', address: ['Elbchaussee 1, 22763 Hamburg'],
    }),
    google('people/d1', 'dom castellano', { email: ['dom@example.com'] }),
    google('people/m1', 'Maya Yahnek', { email: ['maya@example.org'], org: 'little sprouts', role: 'Teacher' }),
  ));
  equal(review.matches.map(row => row.doc.title), ['Ingrid Brenner', 'Maya Yahnek', 'Dom Castellano']);
  const [ingrid, maya, dom] = review.matches;
  equal(ingrid.adds, [
    { field: 'email', entry: { value: 'oma@example.net', label: 'home' } },
    { field: 'address', entry: 'Elbchaussee 1, 22763 Hamburg' },
    { field: 'called', value: 'Oma' },
  ]);
  equal(ingrid.differs, [{ field: 'birthday', vault: '1956-02-29', google: '1956-02-28' }]);
  equal([maya.adds, maya.differs, dom.same], [[{ field: 'role', value: 'Teacher' }], [], true]);
});

test("Google's photo goes with a new contact and a match without one; a match with one keeps its own", () => {
  vault(DOM, { ...GUS, contact: { ...GUS.contact, photo: 'Gus.jpg' } });
  const url = id => `https://lh3.googleusercontent.com/${id}`;
  const review = reviewOf(read(
    google('people/c2', 'Dom Castellano', { email: ['dom@example.com'] }, { photo: url('dom') }),
    google('people/c3', 'Gus Pappas', { phone: ['+1-555-0111'] }, { photo: url('gus') }),
    google('people/c4', 'Hilde Wagner', {}, { photo: url('hilde') }),
    google('people/c5', 'Kevin'),
  ));
  equal(review.matches.map(row => [row.doc.doc_id, row.adds, row.same]), [['dom', [{ field: 'photo' }], false], ['gus', [], true]]);
  const choice = { circles: {}, ticked: () => true, circle: () => 'known', google: () => new Set() };
  const sent = importOf('acc', review, [], choice);
  equal(sent.create.map(item => [item.title, item.photo]), [['Hilde Wagner', url('hilde')], ['Kevin', undefined]]);
  equal(sent.merge.map(item => [item.id, item.add, item.photo]), [['dom', {}, url('dom')], ['gus', {}, undefined]]);
});

test("of Google's twins, the one with a photo gives it", () => {
  vault();
  const review = reviewOf(read(
    google('people/c1', 'Kim', { email: ['kim@example.com'] }),
    google('people/c2', 'Kim K', { email: ['kim@example.com'] }, { photo: 'https://lh3.googleusercontent.com/kim' }),
  ));
  equal(review.news.map(row => row.person.photo), ['https://lh3.googleusercontent.com/kim']);
});

test("a new contact's circle is the closest of its labels', or the one without a label", () => {
  const circles = { Family: 'close', Work: 'other' };
  equal([
    circleOfLabels(['Work', 'Family'], circles, 'other'), circleOfLabels(['Work'], circles), circleOfLabels(['School'], circles),
    circleOfLabels([], circles, 'other'), circleOfLabels([], circles, null),
  ], ['close', 'other', 'known', 'other', 'known']);
});

test("the import sends the ticked rows: the new with their circles, the merges with what is added and Google's picks", () => {
  vault(INGRID);
  const review = reviewOf(read(
    google('people/c1', 'Ingrid Brenner-Wagner', { email: ['ingrid@example.net'], phone: ['+49 170 1234'], called: 'Oma', birthday: '1956-02-28' }, { text: 'Note' }),
    google('people/c7', 'Hilde Wagner', { called: 'Tante Hilde' }, { labels: ['Family'], text: "Oma's sister" }),
    google('people/c8', 'Springfield Vet', { type: 'org' }),
    google('people/c9', 'Kevin'),
  ));
  equal(labelsOfNews(review), [{ label: 'Family', n: 1 }, { label: null, n: 2 }]);
  const choice = {
    circles: { Family: 'close' },
    noLabel: 'other',
    ticked: row => row.person.resource !== 'people/c9',
    circle: row => circleOfLabels(row.person.labels, { Family: 'close' }, 'other'),
    google: () => new Set(['title']),
  };
  equal(importOf('acc', review, ['Family', 'School'], choice), {
    account: 'acc',
    circles: { Family: 'close', School: 'known' },
    no_label: 'other',
    create: [
      { resource: 'people/c7', etag: 'e-people/c7', title: 'Hilde Wagner', contact: { type: 'person', called: 'Tante Hilde', circle: 'close' }, text: "Oma's sister" },
      { resource: 'people/c8', etag: 'e-people/c8', title: 'Springfield Vet', contact: { type: 'org', circle: 'other' }, text: '' },
    ],
    merge: [{
      id: 'ingrid', resource: 'people/c1', etag: 'e-people/c1', title: 'Ingrid Brenner-Wagner',
      add: { phone: ['+49 170 1234'], called: 'Oma' }, text: 'Note',
    }],
    seen: { 'people/c1': 'e-people/c1', 'people/c7': 'e-people/c7', 'people/c8': 'e-people/c8', 'people/c9': 'e-people/c9' },
    unlink: [],
    trash: [],
  });
});

test('a contact waits until its version was reviewed, and only with something for the vault', () => {
  vault(INGRID, GUS, DOM);
  const review = reviewOf(read(
    google('people/c1', 'Ingrid Brenner', { email: ['ingrid@example.net'], called: 'Oma' }, { seen: true }),
    google('people/c2', 'Gus Pappas', { phone: ['+1-555-0111'], called: 'Gus' }),
    google('people/d1', 'Dom Castellano', { email: ['dom@example.com'] }),
    google('people/c7', 'Hilde Wagner', {}, { seen: true }),
    google('people/c8', 'Kevin'),
    google('people/c9', 'Kev', { email: ['kev@example.com'] }, { seen: true }),
    google('people/c10', 'Kevin K', { email: ['kev@example.com'] }),
  ));
  const waiting = rows => rows.map(row => [row.person.title, row.waits, tickedFirst(row)]);
  equal(waiting(review.matches), [['Gus Pappas', true, true], ['Ingrid Brenner', false, false], ['Dom Castellano', false, false]]);
  equal(waiting(review.news), [['Hilde Wagner', false, false], ['Kev', true, true], ['Kevin', true, true]]);
  const gone = [{ id: 'dom', title: 'Dom Castellano' }];
  const [gus, ingrid] = review.matches.map(row => row.person);
  equal(waitingCount({ ...read(gus, ingrid), gone }), 2, 'Gus, and Dom deleted in Google');
});

test('a contact deleted in Google is kept without its link unless ticked; one Google matches or merged away is not', () => {
  vault(INGRID, GUS, DOM, contact('maya', 'Maya Yahnek', { email: ['maya@example.org'] }));
  keepAliases('gus', { contact: { merged: ['gus-old'] } });
  const gone = [{ id: 'dom', title: 'Dom Castellano' }, { id: 'ingrid', title: 'Ingrid Brenner' }, { id: 'maya', title: 'Maya Yahnek' }, { id: 'gus-old', title: 'Gus' }];
  const review = reviewOf({ ...read(google('people/m2', 'Maya Y', { email: ['maya@example.org'] })), gone });
  equal(review.gone.map(row => [row.doc.doc_id, tickedFirst(row)]), [['dom', false], ['ingrid', false]]);
  const choice = { circles: {}, ticked: row => row.doc?.doc_id === 'ingrid', circle: () => 'known', google: () => new Set() };
  const request = importOf('acc', review, [], choice);
  equal([request.unlink, request.trash, request.merge.map(merge => merge.id)], [['dom'], ['ingrid'], []]);
});
