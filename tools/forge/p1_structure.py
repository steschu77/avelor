"""Accounts and watches (ids only), topics, threads, calendars."""

from core import ContactLink, ItemLink, Ref

MONEY_PIT = """## The plan

Close on **Oct 15**, move on **Oct 31**, find out what finding 31 is.

| Room | Who | Notes |
| --- | --- | --- |
| Big bedroom | Alex & Maya | see history, Lisa |
| Small bedroom | Lisa | "temporary" (Lisa) |
| Attic | raccoons | until Nov 12 |
| Garage | the next car | Maya: "No." |

- [x] [Close on the house](id:{{doc:closing}})
- [x] Move in
- [ ] Unpack box 38 of 52
- [ ] Fix the stair railing ([finding 12](id:{{doc:inspection}}))

> Finding 31: Unexplained noises in the attic at night. Recommend an evaluation by a wildlife specialist.
>
> — Plain Truth Home Inspections

[The listing](https://homes.example/1313-mockingbird-lane)

![Floor plan](money-pit-floorplan.svg)

---

When the deposit comes back (an idea for scripting, not a real API yet):

```python
@on.transaction(sender="Shady Pines Properties")
def deposit_back(tx, vault):
    if tx.amount >= 1150:
        vault.task("Dispute the deposit deductions").status = "done"
        vault.notify("Maya", "We got the whole deposit back. Told you.")
```
"""

ELEANOR = """Sell her to someone who deserves her.

## Before the sale

- [x] Find [the title](id:{{doc:title}}) (Shoebox Day, Sep 5)
- [x] [Ad on ClassicWheels](id:{{web:ad}})
- [x] [Test drive](id:{{evt:testdrive}})
- [x] [Bill of sale](id:{{doc:billofsale}}), title transfer
- [x] Cancel the insurance

## Rules

- No lowballers.
- No jet skis.
- She is not a Shelby. Nobody says she is a Shelby.
"""

JOB = """Mission accepted. This project will not self-destruct.

| Where | Status |
| --- | --- |
| Fast Lane Auto | ghosted |
| DreamJobz | scam ("we're like a family here") |
| Cogsworth Classic Restoration | **[hired](id:{{doc:offer}})**, started Dec 1 |

Carburetor clock, Fridays at four: 47, 47, 47. Christmas party: **45:58**.
"""

LISA = """pls don't read this dad

- science fair: 2nd place (the five-second rule is a lie)
- exams Dec 14–18
- high school application by Jan 15
- Pickles!!!
"""

ADULT = """Paperwork. The final boss.

The [ID card](id:{{thd:id}}), the [insurance](id:{{rec:insurance}}), the [change of address](id:{{lst:address}}), and whatever the car warranty people want.
"""

EURO = """Paris, Prague, Hamburg (Oma). Lisa's verdict: "mid".
"""

RESTO = """11 years, 4 states, 1 very patient wife.

| Year | Milestone |
| --- | --- |
| 2015 | Bought as a rusted shell for $1,967 |
| 2017 | Engine rebuilt (the 289) |
| 2019 | Highland Green paint |
| 2021 | Interior, finally |
| 2026 | Sold to [Dom](id:{{cnt:dom}}). Take care of her. |
"""

OMA = """[Oma](id:{{cnt:oma}}) is coming for Thanksgiving. Then Oma is staying.

| Flight | Date | What happened |
| --- | --- | --- |
| HF 228 | Nov 24 | landed. [One suitcase](id:{{thd:suitcase}}) didn't. |
| HF 229 | Dec 5 | [cancelled](id:{{eml:cancel1}}): snow in Hamburg |
| HF 229 | Dec 17 | [cancelled](id:{{eml:cancel2}}): strike |
| HF 229 | Jan 2 | Gus was right |

Beagles 2, Oma 0.
"""

VOLT = """The first rule of Volt Club: you don't talk about Volt Club. (Lisa)

Speedy Mart, behind the car wash, after dark.

| Date | Fixed |
| --- | --- |
| Nov 15 | the air pump (out of order since 2014) |
| Nov 18 | the ice machine |
| Nov 21 | the car wash |
| Dec 5 | [Diesel's pickup](id:{{tpc:pickup}}): the 12-volt battery, 47 minutes |
| Dec 12 | an electric minivan at pump 4 |
| Dec 27 | Rita's mother's scooter (don't tell anyone) |
"""

SUMMER = """Ten days in July: Oma in Hamburg, then three days in Berlin. Lisa wants to see the miniature railway.

Oma, at Thanksgiving: "Next summer you come to me."
"""

ISLE = """Moose, wolves, a ferry, no Wi-Fi.

Lisa: "I will not survive." Maya: "You will."
"""

HOUSE = """1924, three bedrooms, one and a half baths, one attic.

What it costs is in [The Money Pit](id:{{tpc:pit}}).
"""

CAR = """Eleven years, and she started first time on the day she left.

[The restoration](id:{{tpc:resto}}), [the sale](id:{{tpc:eleanor}}).
"""

PICKUP = """Electric. You didn't see it here. (Diesel)
"""

THING = """it literally says Thing.

found in the attic, in a box. it's a hand. the raccoon guys never mentioned it.

- mom: "Is it a tool or a pet?" me: "yes."
- oma: "Ach, ein eiskaltes Händchen." she shakes it every morning
- serial number: it won't hold still
"""

FAMILY_CAL = 'c_9f2e4b7a1d3c5e8f0a6b2d4c@group.calendar.google.com'
SCHOOL_CAL = 'c_5a1e7c3b9d2f4e6a8b0c1d3e@group.calendar.google.com'
WORK_CAL = 'c_7b3d9e1f5a2c4b6d8e0f1a3c@group.calendar.google.com'
FAMILY = [ContactLink('cnt:alex'), ContactLink('cnt:maya'), ContactLink('cnt:lisa')]


def build(f):
    # Accounts and watches belong to the vault's .avelor/, but are written to
    # the configuration folder (p9), to be copied in by hand.
    f.fixed_id('acc:alex', '01a0c342-0940-7d5a-b215-6123a44c9144')
    f.new_id('acc:mustang', f.t('2026-09-14 21:30'))
    f.new_id('acc:lisa', f.t('2026-09-01 19:10'))
    for provider, when in [('anthropic', '2026-08-12 20:00'), ('openai', '2026-08-12 20:05'),
                           ('gemini', '2026-09-05 12:40'), ('ollama', '2026-09-04 22:15'),
                           ('mistral', '2026-08-12 20:10')]:
        f.new_id('ai:' + provider, f.t(when))
    # 'bank' is the checking account's statements watch, 'housefund' the
    # House fund's.
    for watch, when in [('shoebox', '2026-09-05 12:50'), ('downloads', '2026-08-21 19:30'),
                        ('bank', '2026-09-02 20:00'), ('housefund', '2026-10-12 20:00')]:
        f.new_id('watch:' + watch, f.t(when))

    c = f.created()
    # A blueprint of its own: what the house needs, and the deposit back.
    pit = {'facts': {'address': '1313 Mockingbird Lane'},
           'documents': [
               {'name': 'inspection report', 'type': 'report', 'by': [Ref('doc:inspection')]},
               {'name': 'closing disclosure', 'type': 'contract', 'by': [Ref('doc:closing')]},
               {'name': 'home insurance policy', 'type': 'policy'}],
           'payments': [{'name': 'deposit back', 'amount': 1150.0,
                         'from': 'Shady Pines Properties', 'due': f.d('2026-11-24'),
                         'for': Ref('msg:depositstatement')}],
           'checks': ['documents', 'payments', 'deadlines']}
    f.ent('tpc:pit', 'Topics', 'The Money Pit', f.t('2026-08-14 18:30'), c,
          {'topic': pit}, MONEY_PIT, starred=True)
    f.ent('tpc:eleanor', 'Topics', 'Operation Eleanor', f.t('2026-09-05 19:00'), c,
          {'topic': {}}, ELEANOR)
    f.ent('tpc:job', 'Topics', 'Mission: Employable', f.t('2026-09-29 20:00'), c,
          {'topic': {}}, JOB)
    f.ent('tpc:lisa', 'Topics', 'Lisa vs. 8th Grade', f.t('2026-09-01 16:00'), c,
          {'topic': {}}, LISA)
    f.ent('tpc:adult', 'Topics', 'Adulting (Hard Mode)', f.t('2026-08-27 13:45'), c,
          {'topic': {}}, ADULT)
    f.ent('tpc:euro', 'Topics', 'Eurotrip 2025', f.t('2025-06-20 09:00'), c,
          {'topic': {}}, EURO, archived=True)
    f.ent('tpc:resto', 'Topics', 'Eleanor Restoration 2015–2026', f.t('2015-06-13 10:00'), c,
          {'topic': {}}, RESTO, archived=True)
    f.ent('tpc:oma', 'Topics', 'Planes, Trains & Oma', f.t('2026-11-08 20:30'), c,
          {'topic': {}}, OMA)
    f.ent('tpc:volt', 'Topics', 'Volt Club', f.t('2026-11-15 11:00'), c,
          {'topic': {}}, VOLT)
    # The trips: one booked as far as Hanseflug and a hotel go, one
    # sketched while its days are open.
    trip_checks = ['budget', 'deadlines', 'nights', 'journeys', 'tickets', 'id-documents']
    f.ent('tpc:summer', 'Topics', 'Summer with Oma 2027', f.t('2026-11-26 21:00'), c,
          {'topic': {
              'blueprint': 'travel',
              'facts': {'days': {'from': f.d('2027-07-08'), 'to': f.d('2027-07-18')},
                        'home': 'Springfield', 'travelers': FAMILY,
                        'calendar': Ref('cal:family'), 'budget': 6000},
              'payments': [{'name': 'Hotel Spreeblick', 'amount': 428.0,
                            'to': 'Hotel Spreeblick', 'due': f.d('2027-07-15'),
                            'for': Ref('evt:spreeblick')}],
              'checks': trip_checks, 'labels': ['travel']}},
          SUMMER)
    f.ent('tpc:isle', 'Topics', 'Isle Royale 2028', f.t('2026-12-28 20:30'), c,
          {'topic': {
              'blueprint': 'travel',
              'facts': {'home': 'Springfield', 'travelers': FAMILY,
                        'calendar': Ref('cal:family')},
              'sketch': {
                  'window': {'from': f.d('2028-08-01'), 'to': f.d('2028-08-31')},
                  'nights': '4-5',
                  'stops': [{'place': 'Duluth', 'nights': 1, 'by': 'car'},
                            {'place': 'Isle Royale', 'nights': 3, 'note': 'the lodge, or a tent',
                             'by': ['car', 'ferry']}],
                  'back': {'by': ['ferry', 'car']}},
              'lanes': [
                  {'name': "Lisa's school", 'calendar': Ref('cal:school'), 'counts': 'only'},
                  {'event': Ref('evt:folkfest'), 'counts': 'reason'},
                  {'name': "Pickles' sitter",
                   'spans': [{'from': f.d('2028-08-01'), 'to': f.d('2028-08-05'), 'counts': 'cant',
                              'note': "Diesel's fishing trip"}]}],
              'checks': trip_checks, 'labels': ['travel']}},
          ISLE)

    # Things: a topic each, kept while projects about them come and go.
    def thing(key, title, when, blueprint, facts, body, *, owner=(), ended=None, **kw):
        block = {'blueprint': blueprint}
        if owner:
            block['owner'] = [ContactLink(c) for c in owner]
        if ended:
            block['ended'] = {'on': f.d(ended[0]), 'as': ended[1]}
        f.ent(key, 'Topics', title, f.t(when), c,
              {'topic': {**block, 'facts': facts, 'checks': ['deadlines']}}, body,
              archived=bool(ended), **kw)

    thing('tpc:car', 'Eleanor — 1967 Ford Mustang Fastback', '2015-06-13 10:30', 'car',
          {'plate': 'ELNR 67', 'vin': '7F02C112358', 'make': 'Ford', 'bought': f.d('2015-06-13'),
           'bought-for': 1967, 'model': 'Mustang Fastback', 'year': 1967, 'color': 'Highland Green',
           'engine': '289 V8', 'sold-to': ContactLink('cnt:dom'), 'sold-for': 48500},
          CAR, ended=('2026-10-10', 'sold'), tags=['eleanor'])
    thing('tpc:house', '1313 Mockingbird Lane', '2026-10-15 12:00', 'home',
          {'address': '1313 Mockingbird Lane, Springfield 12345', 'bought': f.d('2026-10-15'),
           'bought-for': 289000, 'built': '1924', 'bedrooms': 3, 'baths': 1.5,
           'mortgage': ItemLink('rcp:mortgage'), 'note': 'with character'},
          HOUSE, owner=['cnt:alex', 'cnt:maya'])
    # Pure YAML: the edge overlay (forge.py) replaces this file with the
    # version Lisa broke in Notepad.
    thing('tpc:pickles', 'Pickles', '2026-10-24 12:30', 'pet',
          {'species': 'dog', 'breed': 'Beagle mix (mostly snack)', 'adopted': f.d('2026-10-24'),
           'microchip': '985141000012345', 'registered': f.d('2026-11-18'), 'registry': 'Found Paws'},
          None, owner=['cnt:alex'], tags=['pickles'], fmt='yaml')
    thing('tpc:pickup', "Diesel's pickup", '2026-12-03 21:40', 'car',
          {'drive': 'electric', 'parked': 'behind the car wash',
           'charged-from': "the slushie machine's outlet",
           '12v-battery': 'replaced 2026-12-05 by Alex (47 minutes)'},
          PICKUP, owner=['cnt:diesel'])
    thing('tpc:thing', 'Thing', '2026-12-20 15:20', 'thing',
          {'species': 'hand (right)', 'fingers': 5, 'found': '2026-12-20, in the attic',
           'food': 'one AA battery', 'tricks': 'fetches the mail, points at raccoons'},
          THING, owner=['cnt:lisa'])
    f.raw_file('Topics/money-pit-floorplan.svg', FLOORPLAN)

    # a thread has no topics of its own: they are its members'
    th = {'thread': {}}
    f.ent('thd:id', 'Threads', 'ID Card Renewal', f.t('2026-09-21 09:15'), c, th, fmt='yaml',
          id='01a0c33f-4a20-7269-bc56-cf275a720bc1')
    f.ent('thd:dom', 'Threads', 'Eleanor — Dom', f.t('2026-09-28 19:10'), c, th, fmt='yaml')
    f.ent('thd:cogs', 'Threads', 'Cogsworth application', f.t('2026-10-06 10:20'), c, th,
          fmt='yaml')
    f.ent('thd:plant', 'Threads', 'Leaving the plant', f.t('2026-10-23 12:00'), c, th,
          fmt='yaml')
    f.ent('thd:couch', 'Threads', 'Couch vs. Stairs', f.t('2026-11-02 21:15'), c, th,
          fmt='yaml')
    f.ent('thd:deposit', 'Threads', 'Shady Pines deposit', f.t('2026-11-09 18:00'), c, th,
          fmt='yaml')
    f.ent('thd:raccoon', 'Threads', 'Raccoon situation', f.t('2026-11-12 10:00'), c, th,
          fmt='yaml')
    f.ent('thd:flight', 'Threads', "Oma's flight home", f.t('2026-12-05 06:20'), c, th,
          fmt='yaml')
    f.ent('thd:suitcase', 'Threads', "Oma's suitcase", f.t('2026-11-24 22:40'), c, th,
          fmt='yaml')
    f.ent('thd:volt', 'Threads', 'Volt Club', f.t('2026-12-13 20:00'), c, th, fmt='yaml')

    def sync_token(key):
        r = f.rng('tok:' + key)
        return 'C' + ''.join(r.choice('ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789')
                             for _ in range(31)) + '='

    f.ent('cal:personal', 'Calendar', 'Personal', f.t('2026-01-05 08:00'),
          f.remote('acc:alex', ('calendar-id', 'alex@example.com'),
                   ('sync-token', sync_token('personal')), ('time-min', f.t('2025-08-10 00:00'))),
          {'calendar': {'color': '#3B82F6', 'tz': 'America/Chicago'}}, fmt='yaml',
          id='019b8d2b-8c00-727b-a796-76832265bdf8')
    f.ent('cal:family', 'Calendar', 'Family', f.t('2026-08-10 21:00'),
          f.remote('acc:alex', ('calendar-id', FAMILY_CAL),
                   ('sync-token', sync_token('family')), ('time-min', f.t('2025-08-10 00:00'))),
          {'calendar': {'color': '#10B981'}}, fmt='yaml')
    f.ent('cal:school', 'Calendar', 'Springfield Middle School — 8B', f.t('2026-09-01 19:12'),
          f.remote('acc:lisa', ('calendar-id', SCHOOL_CAL),
                   ('sync-token', sync_token('school')), ('time-min', f.t('2025-09-01 00:00'))),
          {'calendar': {'color': '#F59E0B'}}, fmt='yaml')
    f.ent('cal:work', 'Calendar', 'Work', f.t('2026-12-01 07:30'),
          f.remote('acc:alex', ('calendar-id', WORK_CAL),
                   ('sync-token', sync_token('work')), ('time-min', f.t('2025-12-01 00:00'))),
          {'calendar': {'color': '#8B5CF6', 'work-of': ContactLink('cnt:alex')}}, fmt='yaml')
    f.ent('cal:bins', 'Calendar', 'Bin Day', f.t('2026-11-03 20:30'),
          f.imported('bins_2026-2027.ics'),
          {'calendar': {'color': '#6B7280', 'tz': 'America/Chicago'}}, fmt='yaml')


FLOORPLAN = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 480 320" font-family="Segoe UI, sans-serif" font-size="13">
  <rect width="480" height="320" fill="#fdfaf3"/>
  <g fill="none" stroke="#3a3a3a" stroke-width="3">
    <rect x="20" y="20" width="440" height="280"/>
    <line x1="260" y1="20" x2="260" y2="300"/>
    <line x1="20" y1="170" x2="260" y2="170"/>
    <line x1="260" y1="130" x2="460" y2="130"/>
    <line x1="360" y1="130" x2="360" y2="300"/>
  </g>
  <g fill="#3a3a3a">
    <text x="40" y="60" font-weight="600">Big bedroom</text>
    <text x="40" y="80">Alex &amp; Maya (not Lisa)</text>
    <text x="40" y="210" font-weight="600">Kitchen</text>
    <text x="40" y="230">pipe fixed Oct 16</text>
    <text x="280" y="60" font-weight="600">Small bedroom</text>
    <text x="280" y="80">Lisa ("temporary")</text>
    <text x="280" y="170" font-weight="600">Stairs</text>
    <text x="280" y="190">PIVOT!</text>
    <text x="375" y="170" font-weight="600">Garage</text>
    <text x="375" y="190">Maya: "No."</text>
    <text x="180" y="315" font-size="11">1313 Mockingbird Lane · not to scale</text>
  </g>
</svg>
"""
