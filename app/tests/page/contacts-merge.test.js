import { equal, test } from './harness.js';
import { vault } from './vault.js';
import { candidatesOf, mergeOf, mergeReviewOf } from '../../static/model/contacts-merge.js';
import { entities, entityById, keepAliases, me, parseContact } from '../../static/model/entities.js';
import { contactOf } from '../../static/model/people.js';
import { store } from '../../static/model/state.js';

const contact = (id, title, fields = {}, more = {}) => ({
  id, kind: 'contact', title, writable: true, contact: { type: 'person', ...fields }, ...more,
});
const IBAN = 'DE02 1203 0000 0000 2020 51';
const GARAGE = contact('garage', "Gus's Garage", { type: 'org' });
const GUS = contact('gus', 'Gus Pappas', { circle: 'close', phone: ['+1-555-0111'], org: '@garage' }, { projects: ['p1'], labels: ['cars'] });
const GUS_P = contact('gusp', 'Gus P', {
  email: ['gus@example.net'], phone: ['+1 555 0111'], called: 'Gus', org: '@garage', birthday: '1970-05-01', iban: IBAN,
}, { projects: ['p1', 'p2'], labels: ['cars', 'pets'], 'id-documents': [{ type: 'passport' }] });

test('the contacts one may merge with are of its type, those sharing an email or a phone first, then its name', () => {
  vault(GUS, GUS_P, GARAGE, contact('zed', 'Zed'), contact('gustav', 'gus pappas '), contact('ana', 'Ana'));
  const rows = candidatesOf(entities.get('gus')).map(row => [row.doc.doc_id, row.by, row.key ?? null]);
  equal(rows, [['gusp', 'phone', '+1 555 0111'], ['gustav', 'name', null], ['ana', null, null], ['zed', null, null]]);
});

test('a review lists what joins and where the two differ, an organization by its name', () => {
  vault(GUS, GUS_P, GARAGE);
  const review = mergeReviewOf(entities.get('gus'), entities.get('gusp'));
  equal(review.adds, [
    { field: 'email', entry: 'gus@example.net' }, { field: 'called', value: 'Gus' },
    { field: 'birthday', value: '1970-05-01' }, { field: 'iban', value: IBAN },
  ]);
  equal(review.differs, [
    { field: 'title', vault: 'Gus Pappas', google: 'Gus P' }, { field: 'circle', vault: 'close', google: 'known' },
  ]);
  equal([review.projects, review.labels, review.documents], [['p2'], ['pets'], 1]);
});

test("the request takes what joins and the other's values picked, an organization as written", () => {
  vault({ ...GUS, contact: { type: 'person', circle: 'close' } }, GUS_P, GARAGE);
  const [gus, other] = [entities.get('gus'), entities.get('gusp')];
  const review = mergeReviewOf(gus, other);
  equal(mergeOf(gus, other, review, new Set()), {
    keep: 'gus', other: 'gusp',
    take: { email: ['gus@example.net'], phone: ['+1 555 0111'], called: 'Gus', org: '@garage', birthday: '1970-05-01', iban: IBAN },
  });
  const picked = mergeOf(gus, other, review, new Set(['title', 'circle']));
  equal([picked.title, picked.take.circle], ['Gus P', 'known']);
});

test("the other's photo joins a contact without one, and is picked where both have one", () => {
  const photo = (doc, file) => ({ ...doc, contact: { ...doc.contact, photo: file } });
  vault(GUS, photo(GUS_P, 'Gus P.jpg'), GARAGE);
  let [gus, other] = [entities.get('gus'), entities.get('gusp')];
  let review = mergeReviewOf(gus, other);
  equal(review.adds.at(-1), { field: 'photo', value: other });
  equal(mergeOf(gus, other, review, new Set()).photo, true);

  vault(photo(GUS, 'Gus.jpg'), photo(GUS_P, 'Gus P.jpg'), GARAGE);
  [gus, other] = [entities.get('gus'), entities.get('gusp')];
  review = mergeReviewOf(gus, other);
  equal(review.differs.at(-1), { field: 'photo', vault: gus, google: other });
  equal([mergeOf(gus, other, review, new Set()).photo, mergeOf(gus, other, review, new Set(['photo'])).photo], [undefined, true]);
  equal(mergeReviewOf(other, entities.get('gus')).adds.some(add => add.field === 'photo'), false);
});

test("a merged contact's id finds the kept contact, unless an entity of its own has it", () => {
  vault(contact('gus', 'Gus Pappas', { merged: ['gusp', 'vet'] }), contact('vet', 'Springfield Vet Clinic', { type: 'org' }));
  equal([entityById('gusp')?.doc_id, entityById('vet')?.doc_id, entityById('gone')], ['gus', 'vet', undefined]);
  equal([parseContact('@gusp'), contactOf('@gusp')?.doc_id], [{ id: 'gus', name: 'Gus Pappas' }, 'gus']);
  store.setState({ me: ['gusp'] });
  equal(me(), 'gus');
  store.setState({ me: [] });

  keepAliases('gus', { contact: { merged: ['gustav'] } });
  entities.set('gus', { ...entities.get('gus'), contact: { merged: ['gustav'] } });
  equal([entityById('gusp'), entityById('gustav')?.doc_id], [undefined, 'gus']);
  keepAliases('gus', null);
  entities.delete('gus');
  equal(entityById('gustav'), undefined);
});
