"""Web clips, AI documents, documents made in the app, and the edge cases
(story.md §5.10, §5.11)."""

from core import Ref, dump, own, shortened, slug


def build(f):
    def doc(key, folder, title, when, source, genre, body, *, linked=None, threads=(),
            topics=(), tags=(), author=None, **kw):
        d = {}
        if genre:
            d['type'] = genre
        if author:
            d['author'] = author
        roles = {'document': d}
        if threads:
            roles['message'] = {'threads': [Ref(t) for t in threads]}
        return f.ent(key, folder, title, f.t(when), source, roles, body, topics=topics,
                     tags=tags, linked=linked, **kw)

    # -- web clips -------------------------------------------------------------------
    doc('web:ad', 'Clippings', '1967 Ford Mustang Fastback — Highland Green — $67,000',
        '2026-09-15 19:40', f.web('https://classicwheels.example/listing/67-fastback-eleanor'),
        'ad', AD, linked='rec:eleanor', topics=['tpc:eleanor'], tags=['eleanor'])
    doc('web:shelby', 'Clippings', 'How to spot a real Shelby GT500', '2026-09-16 20:50',
        f.web('https://mustang-forum.example/t/how-to-spot-a-real-shelby'), 'article', SHELBY,
        topics=['tpc:eleanor'], tags=['eleanor'])
    doc('web:listing', 'Clippings', 'Charming 1924 home with character', '2026-08-10 21:15',
        f.web('https://homes.example/1313-mockingbird-lane'), 'listing', LISTING, linked='rec:house',
        topics=['tpc:pit'])
    doc('web:jobad', 'Clippings', 'Now hiring: Restoration Mechanic', '2026-09-29 20:10',
        f.web('https://cogsworth-restoration.example/jobs/restoration-mechanic'), 'job ad',
        JOBAD, topics=['tpc:job'])
    doc('web:wear', 'Clippings', "Normal wear and tear: what landlords can't charge for",
        '2026-11-09 19:05', f.web('https://springfield-tenants.example/wear-and-tear'),
        'article', WEAR, threads=['thd:deposit'], topics=['tpc:pit'])

    # -- AI documents -----------------------------------------------------------------
    doc('ai:summary', 'Documents', 'Inspection summary', '2026-08-21 19:55', f.ai(), 'summary',
        SUMMARY, linked='doc:inspection', topics=['tpc:pit'])
    doc('ai:depositreply', 'Documents', 'Reply: security deposit deductions', '2026-11-10 16:05',
        f.ai(), 'letter', DEPOSIT_REPLY, linked='msg:depositstatement',
        threads=['thd:deposit'], topics=['tpc:pit', 'tpc:adult'])
    doc('ai:omareply', 'Documents', 'Quick reply: Liebe Oma', '2026-09-05 14:10', f.ai(), 'reply',
        'Liebe Oma,\n\ndanke für den Brief und das Lebkuchen-Rezept! Wir freuen uns sehr, dass '
        'du zu Thanksgiving kommst. Es gibt Truthahn.\n\nDas grüne Auto verkaufen wir an '
        'jemanden, der nett ist. Versprochen.\n\nAlles Liebe,  \nAlex, Maya und Lisa',
        linked='doc:omaletter', tags=['oma'])

    # -- dropped into the Inbox and adopted: renamed in place, never moved -----------------
    doc('doc:reportcard', 'Inbox', "Lisa's report card, Q1", '2026-11-06 17:30', ('file', {}),
        'report', REPORT_CARD, topics=['tpc:lisa'], tags=['school'],
        classification='sealed')

    # -- made in the app ----------------------------------------------------------------
    doc('doc:resignation', 'Documents', 'Resignation letter', '2026-10-23 07:30',
              f.created(), 'letter', RESIGNATION, threads=['thd:plant'], topics=['tpc:job'])
    doc('doc:packing', 'Documents', 'Packing plan', '2026-10-18 20:00', f.created(), 'note',
        PACKING, topics=['tpc:pit'])
    doc('doc:voltrules', 'Documents', 'Volt Club rules', '2026-12-13 20:30', f.created(), 'rules',
        VOLT_RULES, author='Lisa Yahnek', threads=['thd:volt'], topics=['tpc:volt'])

    # A copy made with Explorer: same id, hand name (the duplicate-id issue).
    copy = next(e for e in f.entities if e['key'] == 'doc:resignation')
    fields = dict(copy['fields'])
    f.raw_file('Documents/Resignation letter - Copy.md',
               '---\n' + dump(shortened(f.resolve(fields))) + '---\n' + RESIGNATION
               + '\nP.S. Hasta la vista, baby.\n')

    # The vault's readme: never renamed.
    f.ent('doc:readme', '', 'How this vault works', f.t('2026-09-06 10:00'), f.created(),
          {'document': {'type': 'note'}}, README, rename=False, filename='README.md')

    # Made by Maya in Obsidian: hand-named, CRLF, an unknown key.
    rid_l = f.new_id('doc:lebkuchen', f.t('2026-09-06 18:20'))
    text = ('---\n'
            "title: Oma's Lebkuchen\n"
            f"date: {f.t('2026-09-06 18:20')}\n"
            'tags:\n- oma\n- recipe\n'
            'linked-to: {{doc:omaletter}}\n'
            'aliases:\n- Lebkuchen\n'
            'document:\n  type: recipe\n'
            'via: created\n'
            f'avelor:\n  id: {rid_l}\n'
            '---\n' + LEBKUCHEN)
    f.raw_file("Recipes/Oma's Lebkuchen.md", text.replace('\n', '\r\n'))

    # Broken frontmatter: loads as a body, never rewritten.
    tid = f.new_id('doc:thanksgiving', f.t('2026-11-08 21:00'))
    f.raw_file('Documents/Thanksgiving menu.md',
               '---\n'
               'title: Thanksgiving: the sequel\n'
               f"date: {f.t('2026-11-08 21:00')}\n"
               'document:\n  type: note\n'
               'via: created\n'
               f'avelor:\n  id: {tid}\n'
               '---\n' + THANKSGIVING)

    # The first ad draft, deleted: in .trash/, at its path in the vault.
    did = f.new_id('doc:draft', f.t('2026-09-14 22:40'))
    date = f.t('2026-09-14 22:40')
    name = f"{f.parse(date).strftime('%Y%m%dT%H%M')}.{slug('Eleanor — $67,000 FIRM')}.{did[-4:]}.doc.md"
    f.raw_file(f'.trash/Documents/{name}',
               '---\n' + dump({'title': 'Eleanor — $67,000 FIRM', 'date': date,
                               'topics': f.ids['tpc:eleanor'], 'document': {'type': 'ad'},
                               **own(did, f.created())})
               + '---\n1967 Ford Mustang Fastback. $67,000 FIRM.\n\nNo lowballers. No trades. '
                 'No jet skis.\n\nI know what I have.\n')

    # The Inbox: no ids, no frontmatter.
    f.raw_file('Inbox/untitled.md',
               'open house 1313 mockingbird\n\n- roof ok?? ask\n- raccoons??\n'
               '- maya likes the kitchen\n- LISA WANTS THE BIG ROOM\n- garage fits 1 car + '
               'tools (tell maya: 2 cars)\n')
    f.raw_file('Inbox/packing list (2).md',
               '# Packing list\n\n- kitchen: 6 boxes\n- garage: 14 boxes (why)\n'
               '- lisa: 9 boxes, 1 of them is just plushies\n- the box cutter\n')
    f.raw_file('Inbox/lisa_room_demands.md',
               '# my room (the BIG one)\n\n1. the big room. non-negotiable\n'
               '2. purple wall\n3. pickles sleeps in my room\n4. no dad jokes in my room\n\n'
               'no cap\n')


REPORT_CARD = """SPRINGFIELD MIDDLE SCHOOL, 8B, first quarter

| Subject | Grade |
| --- | --- |
| Science | A |
| Math | A- |
| English | B+ |
| History | B |
| Physical education | A ("soccer counts") |

Mr. Keating: "Curious, careful, and no longer building volcanoes indoors."
"""

AD = """1967 Ford Mustang Fastback, Highland Green. Dearborn-built, 289 V8, 4-speed manual.

Restored over 11 years by a professional mechanic (me). Every receipt in a binder.

- Engine rebuilt 2017
- Paint 2019
- Interior 2021
- 61,402 miles

$67,000. Because she's a '67.

Serious buyers only. I know what I have.
"""

SHELBY = """**How to spot a real Shelby GT500**

1. Every real 1967 Shelby GT500 has a Shelby serial number, starting with 67400, on top of its Ford VIN.
2. The engine is the 428, not the 289.
3. The Ford VIN of a Shelby starts with 7R02S, not 7F02C.
4. If the seller says "trust me", it is not a Shelby.

Top comment: "Nice Fastbacks are great cars. Stop calling them Eleanor."
"""

LISTING = """**1313 Mockingbird Lane** · $289,000

Charming 1924 home with character. 3 bedrooms, 1.5 baths, original woodwork, large attic, detached garage.

Lovingly maintained by the same family for 40 years. Some updates needed. Quiet neighborhood, especially at night.
"""

JOBAD = """**Now hiring: Restoration Mechanic**

Cogsworth Classic Restoration restores American classics from 1955 to 1975.

You:

- know carburetors by ear
- own your wrenches
- don't say "synergy"

Send a short letter to rita@cogsworth-restoration.example. Short ones get read first.
"""

WEAR = """**Normal wear and tear: what landlords can't charge for**

A landlord may keep part of a security deposit for damage, but not for normal wear and tear.

Normal wear and tear includes:

- small nail holes from hanging pictures
- light bulbs that burned out
- faded paint and worn carpet in walking areas

Damage includes large holes, broken windows, and stains. If your landlord deducts for wear and tear, dispute it in writing within 14 days.

Springfield Tenants' Union
"""

SUMMARY = """47 findings, 3 of them major:

- **Water heater** (finding 4): from 1998, replace within a year.
- **Stair railing** (finding 12): loose, fix before move-in.
- **Kitchen supply line** (finding 19): corroded, have a plumber look at it.

Nothing structural. One odd note: [finding 31](id:{{doc:inspection}}), noises in the attic at night, with a recommendation for a wildlife specialist.
"""

DEPOSIT_REPLY = """Dear Mrs. Petrillo,

Thank you for your security deposit statement of November 9 for Unit 4B.

I dispute two of the deductions:

- $300 for six nail holes. Small nail holes from hanging pictures are normal wear and tear, which a landlord can't deduct.
- $75 for one light bulb "including labor". The bulb costs $3.

Please refund the remaining $375 within 14 days.

Kind regards,
Alexander Yahnek
"""

RESIGNATION = """Dear Mr. Lundberg,

I am resigning from my position in the motor pool of the Springfield Power Station. My last day will be Friday, November 27.

Thank you for eleven good years and four sets of forklift keys. I'll make sure the next mechanic knows which golf cart pulls to the left.

Sincerely,
Alexander Yahnek
"""

PACKING = """## Packing plan

| Room | Boxes | Who |
| --- | --- | --- |
| Kitchen | 6 | Maya |
| Living room | 8 | Alex |
| Lisa's room | 9 | Lisa (1 box is only plushies) |
| Garage | 14 | Alex (Maya: "why") |
| Everything else | 15 | everyone |

Label every box with the room **and** what's in it. The box cutter goes in the box marked BOX CUTTER, which is opened with a key.
"""

VOLT_RULES = """## Volt Club rules

1. You don't talk about Volt Club.
2. You DON'T talk about Volt Club.
3. If it makes no noise, it's not broken. (Oma asked.)
4. Orange cables: hands off. Dad's rule.
5. Payment in hot dogs is accepted.
6. Diesel drives electric. You didn't hear it from us.

no cap — Lisa
"""

README = """## How this vault works

1. Everything goes in the vault. Paper gets photographed, then filed in the shoebox's successor (the recycling bin).
2. The shoebox is retired.
3. Lisa, stop editing the house readme.
4. Maya's colours are law.

If you can't find something: search first, then ask Maya.
"""

LEBKUCHEN = """## Oma's Lebkuchen

Typed from Oma's letter of August 20 (the OCR read her handwriting, Alex couldn't).

- 500 g honey
- 250 g sugar
- 1 kg flour
- 2 eggs
- gingerbread spice, "viel" (a lot)

Warm the honey and sugar, stir in the rest, let it rest overnight. Bake at 180 °C for 15 minutes.

Oma's note: "Not too dark, Alex."
"""

THANKSGIVING = """- Turkey (NOT from Speedy Mart)
- Mashed potatoes
- Oma's Lebkuchen (she is bringing 3 kg)
- Pumpkin pie
- Pickles gets one (1) piece of turkey

Lisa's addition: dinner at 5, not at 4, because I have a stream
"""
