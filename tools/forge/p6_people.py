"""Tasks, contacts, records and lists (story.md §5.4–§5.6)."""

from core import ContactLink, ItemLink, Ref

VCF = 'contacts_old_phone.vcf'


def build(f):
    # -- tasks ---------------------------------------------------------------------
    def task(key, title, when, status, body, *, assignee='Alexander Yahnek', due=None,
             linked=None, threads=(), projects=(), tags=(), source=None, id=None):
        """status: its status, or ('done', when it was)."""
        status, done = status if isinstance(status, tuple) else (status, None)
        t = {'status': status}
        if assignee:
            t['assignee'] = assignee
        if due:
            t['due'] = f.d(due)
        if done:
            t['done'] = f.t(done)
        roles = {'task': t}
        if threads:
            roles['message'] = {'threads': [Ref(x) for x in threads]}
        return f.ent(key, 'Tasks', title, f.t(when), source or f.created(), roles, body,
                     projects=projects, tags=tags, linked=linked, id=id)

    task('tsk:idcard', 'Renew ID card', '2026-08-27 13:40', ('done', '2026-10-05 09:50'),
         'The Registration Office asks me to renew my ID card.\n\n'
         '- [x] Book an appointment (online or by phone, (123) 456-7890)\n'
         '- [x] Get a recent passport-sized photograph\n'
         '- [x] Go to the appointment with the current ID card and the photo\n'
         '- [x] Pick up the new ID card',
         due='2026-09-20', linked='msg:idletter', threads=['thd:id'], projects=['prj:adult'],
         tags=['authority'], id='01a04372-eb80-782e-8563-b0e46f733871')
    task('tsk:title', "Find Eleanor's title", '2026-09-01 21:00', ('done', '2026-09-05 13:12'),
         "It's in the shoebox. Somewhere.\n\n- [x] Photograph the whole shoebox\n"
         '- [x] Search for "title"\n- [x] Peel it off the pizza coupon',
         due='2026-09-10', linked='doc:title', projects=['prj:eleanor'], tags=['eleanor'])
    task('tsk:sell', 'Sell Eleanor before closing', '2026-08-15 08:00', ('done', '2026-10-12 11:05'),
         'The bank needs $45,000 on October 15. The House fund has $19,700.\n\n'
         '- [x] Ad\n- [x] Test drive\n- [x] Bill of sale\n- [x] Money in the House fund',
         due='2026-10-14', linked='doc:billofsale', projects=['prj:eleanor', 'prj:pit'],
         tags=['eleanor'])
    task('tsk:insurance', "Cancel Eleanor's insurance", '2026-10-10 16:00', ('done', '2026-10-14 09:10'),
         'Steady Hands Insurance, policy for the Mustang. Refund pro rata.', due='2026-10-14',
         linked='rec:eleanor',
         projects=['prj:eleanor'], tags=['eleanor'])
    task('tsk:slip', 'Sign the field-trip permission slip', '2026-10-19 19:35', ('done', '2026-10-21 08:03'),
         'Due Tuesday. Signed Wednesday. Lisa: "DAD."', due='2026-10-20', linked='doc:slip',
         projects=['prj:lisa'], tags=['school'])
    task('tsk:resign', 'Hand in the resignation', '2026-10-22 08:10', ('done', '2026-10-23 08:00'),
         '- [x] Write it\n- [x] Let Maya read it\n- [x] Remove the P.S. (Maya did)\n- [x] Send it',
         due='2026-10-23', linked='doc:resignation', projects=['prj:job'])
    task('tsk:raccoons', 'Call pest control about the attic (raccoons, NOT ghosts)',
         '2026-11-03 07:16', ('done', '2026-11-12 09:20'),
         '[From the chat about the inspection](id:{{cvn:inspection}}): finding 31 is most likely raccoons.\n\n'
         '- [x] Call Critter Busters\n- [x] Keep Lisa out of the attic',
         due='2026-11-12', linked='doc:inspection', threads=['thd:raccoon'],
         projects=['prj:pit'], source=f.ai())
    task('tsk:unpack', 'Unpack boxes', '2026-11-01 10:00', 'in-progress',
         '- [x] Kitchen\n- [x] Lisa\'s room (she did it herself, "no cap")\n'
         '- [x] Living room\n- [ ] Box 51 of 52\n- [ ] Box 52 (labelled "IMPORTANT??")\n'
         '- [ ] Garage ("for the next car". Maya: "no")',
         projects=['prj:pit'])
    task('tsk:address', 'Change of address everywhere', '2026-10-25 20:00', ('done', '2026-11-27 20:00'),
         'See the list. All done except Oma, who wrote the old address on her baggage form.',
         assignee='Maya Yahnek', due='2026-11-30', linked='lst:address', projects=['prj:adult'])
    task('tsk:couch', 'Follow up on the couch claim', '2026-11-06 08:50', ('done', '2026-12-02 19:15'),
         'Pivot! says it was "already like that". Sent [Exhibits A and B](id:{{eml:exhibit}}).\n\n'
         'Ross came on Dec 2 and screwed the halves together at a right angle. "It\'s a '
         'sectional now." Claim closed.',
         due='2026-11-20', linked='eml:pivotresolved', projects=['prj:pit'])
    task('tsk:deposit', 'Dispute the deposit deductions', '2026-11-09 18:10', ('done', '2026-11-23 10:10'),
         '$375 kept: $300 for six nail holes, $75 for one light bulb. [Letter sent Nov 10](id:{{eml:dispute}}).\n\n'
         'All $375 back on Nov 23. $75 of it went back to them on Nov 30 (the suitcase).',
         due='2026-11-24', linked='msg:depositstatement', projects=['prj:pit', 'prj:adult'])
    task('tsk:microchip', "Register Pickles' microchip", '2026-10-28 18:20', ('done', '2026-11-18 19:55'),
         'Microchip 985141000012345. The vet says: register it with our address. The NEW '
         'address.\n\nFirst try: "Pickles: the goodest boy". The registry doesn\'t take colons '
         'either. Second try: "Pickles the goodest boy".', assignee='Lisa Yahnek',
         due='2026-11-20', linked='rec:pickles', projects=['prj:lisa'], tags=['pickles'])
    task('tsk:turkey', 'Buy the Thanksgiving turkey', '2026-11-08 21:05', ('done', '2026-11-23 19:20'),
         'For 4 people and Oma (Oma counts as 2). Not from Speedy Mart.\n\n'
         "Bought Nov 23. Didn't fit the oven. Oma bought a goose.", due='2026-11-24')
    task('tsk:highschool', 'High school application', '2026-11-02 19:00', 'in-progress',
         '- [x] Essay (draft 3, "not about the volcano")\n- [x] Science fair certificate\n'
         '- [x] Report card\n- [ ] Parent signature (DAD, on time this time)',
         assignee='Lisa Yahnek', due='2027-01-15', projects=['prj:lisa'], tags=['school'])
    task('tsk:nextcar', 'Find the next project car', '2026-11-13 22:30', 'in-progress',
         'Maya says "after Christmas". The Scottsdale auction is January 16.\n\n'
         'Gus says: "so January 2nd". Oma says February 2nd. See the list.\n\nToday is '
         'January 2nd.', linked='lst:afterxmas')
    task('tsk:airpump', 'Fix the air pump at Speedy Mart', '2026-11-15 10:25', ('done', '2026-11-15 10:45'),
         'Out of order since 2014. A loose wire and a dead fuse. 20 minutes.\n\n'
         'Free coffee for life.', linked='doc:airpump', projects=['prj:volt'])
    task('tsk:suitcase', "Pick up Oma's suitcase at Shady Pines", '2026-11-28 16:30', ('done', '2026-11-30 18:00'),
         'At Shady Pines. Of course it is at Shady Pines.', due='2026-11-30',
         linked='eml:shadysuitcase', threads=['thd:suitcase'], projects=['prj:oma'],
         tags=['oma'])
    task('tsk:rebook', "Rebook Oma's flight", '2026-12-05 06:30', ('done', '2026-12-17 08:25'),
         '- [x] [Dec 17](id:{{eml:rebook1}}) (snow in Hamburg)\n- [x] [Jan 2](id:{{eml:rebook2}}) (strike)', assignee='Maya Yahnek',
         due='2026-12-07', linked='eml:cancel1', projects=['prj:oma'], tags=['oma'])
    task('tsk:extinguisher', 'Buy a fire extinguisher', '2026-12-19 10:40', ('done', '2026-12-19 12:00'),
         "Oma's candles are real. So is the tree.", due='2026-12-19', linked='rec:insurance',
         projects=['prj:pit'])
    task('tsk:record', "Beat Rita's record", '2026-12-01 18:00', ('done', '2026-12-23 19:35'),
         '46 minutes.\n\n- Dec 4: 47\n- Dec 11: 47\n- Dec 18: 47\n- Dec 23: **45:58**',
         linked='eml:record', projects=['prj:job'])
    task('tsk:stapler', 'Return the red stapler', '2026-11-27 17:00', 'todo',
         'Bill wants it back.', due='2026-11-27', linked='eml:exit', projects=['prj:job'])

    # Summer with Oma 2027
    summer = dict(projects=['prj:summer'], tags=['travel'])
    task('tsk:lisapass', "Apply for Lisa's first passport", '2026-11-28 10:00', 'todo',
         'Both parents, her birth certificate, a photo.\n\n'
         'Lisa: "my first passport photo will be iconic."',
         assignee='Maya Yahnek', due='2027-03-15', **summer)
    task('tsk:mayapass', "Renew Maya's passport", '2026-11-28 10:05', 'todo',
         'It expires on September 2, 2027. Germany wants three months after the trip.',
         assignee='Maya Yahnek', due='2027-04-01', **summer)
    task('tsk:train', 'Book the train Hamburg → Berlin', '2026-11-28 10:10', 'todo',
         'Thursday the 15th, in the morning.', due='2027-06-01', linked='evt:train', **summer)
    task('tsk:reichstag', 'Register for the Reichstag dome', '2026-12-02 20:00', ('done', '2026-12-02 20:10'),
         'Registered online: three visitors, Friday the 16th, 18:00.', due='2026-12-15',
         linked='evt:reichstag',
         **summer)

    # -- contacts --------------------------------------------------------------------
    def contact(key, title, kind, *, circle=None, called=None, org=None, role=None,
                email=(), phone=(), address=(), birthday=None, iban=None, body='',
                source=None, when='2026-09-06 11:00', tags=(), papers=()):
        """papers: the ID documents the contact holds, each its fields in the
        order the app writes them, an id of its own made from `key`."""
        c = {'type': kind}
        for name, value in (('circle', circle), ('called', called), ('org', org), ('role', role)):
            if value:
                c[name] = value
        if email:
            c['email'] = list(email)
        if phone:
            c['phone'] = list(phone)
        if address:
            c['address'] = list(address)
        if birthday:
            c['birthday'] = birthday
        if iban:
            c['iban'] = iban
        roles = {'contact': c}
        if papers:
            roles['id-documents'] = [
                {'id': f.sub_id(f'{key}:{paper["type"]}', f.t(when)), **paper} for paper in papers]
        return f.ent(key, 'Contacts', title, f.t(when), source or f.created(), roles,
                     body, tags=tags)

    def labeled(value, label):
        return {'value': value, 'label': label}

    imp = f.imported(VCF)
    home = '1313 Mockingbird Lane, Springfield 12345'
    contact('cnt:alex', 'Alexander Yahnek', 'person', circle='household', called='Alex',
            org='Cogsworth Classic Restoration', role='restoration mechanic',
            email=['alex@example.com', labeled('mustang67@example.net', 'old')],
            phone=[labeled('+1-555-0167', 'mobile')], address=[home],
            birthday='1991-03-14', source=imp, body='Me. Mechanic. Not a filer.',
            papers=[
                {'type': 'id-card', 'number': 'L01X00T47', 'country': 'US',
                 'issued': f.d('2026-10-05'), 'expiry': f.d('2036-10-04'),
                 'issued-by': 'Registration Office Springfield',
                 'linked-to': [Ref('tsk:idcard'), Ref('msg:pickup')]},
                {'type': 'passport', 'number': 'C4X9K2L7P', 'country': 'US',
                 'issued': f.d('2021-05-01'), 'expiry': f.d('2031-04-30'),
                 'issued-by': 'Springfield Passport Agency', 'is-biometric': True},
                {'type': 'driving-license', 'number': 'Y135-1671-0314', 'country': 'US',
                 'issued': f.d('2021-03-15'), 'expiry': f.d('2029-03-14'),
                 'issued-by': 'Motor Vehicle Office', 'vehicle-categories': ['C']},
            ])
    contact('cnt:maya', 'Maya Yahnek', 'person', circle='household', called='Maya',
            email=['maya93@example.org'],
            phone=['+1-555-0193'], address=[home], birthday='1993-06-02', source=imp,
            body='Nurse at Little Sprouts Kindergarten. Runs the Family calendar. Always right.',
            papers=[
                {'type': 'passport', 'number': 'C7M2R5Q1T', 'country': 'US',
                 'issued': f.d('2017-09-03'), 'expiry': f.d('2027-09-02'),
                 'issued-by': 'Springfield Passport Agency',
                 'linked-to': [Ref('doc:mayapass'), Ref('tsk:mayapass')]},
            ])
    contact('cnt:lisa', 'Lisa Yahnek', 'person', circle='household', called='Lisa',
            email=['lisa.yahnek@example.org'],
            phone=['+1-555-0113'], address=[home], birthday='2012-11-07', source=imp,
            body='8th grade, Springfield Middle School. Wants the big room.')
    contact('cnt:oma', 'Ingrid Brenner', 'person', circle='close', called='Oma',
            email=['ingrid.brenner@example.net'],
            address=['Musterstraße 12, 20095 Hamburg, Germany'], birthday='1956-02-29',
            iban='DE89 3704 0044 0532 0130 00', source=imp, tags=['oma'],
            body='Oma. [Maya](id:{{cnt:maya}})\'s mother. 70, or "seventeen and a half".\n\n'
                 'Thanksgiving: lands November 24, 15:40, Springfield Regional Airport '
                 '(HF 228).\n\nHome: HF 229 (her birthday). ~~Dec 5~~, ~~Dec 17~~, Jan 2.')
    contact('cnt:dom', 'Dom Castellano', 'person', called='Dom',
            email=['dom.castellano@example.com'],
            phone=['+1-555-0108'], when='2026-09-28 19:30', tags=['eleanor'],
            body='Bought [Eleanor](id:{{rec:eleanor}}). Paid in full, cried a little (me, not Dom).')
    contact('cnt:gus', 'Gus Pappas', 'person', circle='close', called='Gus',
            phone=['+1-555-0111'], source=imp,
            body='Mechanic friend. Signal only. Answers everything with "F".')
    contact('cnt:warranty', "DON'T ANSWER — car warranty", 'org', circle='other',
            email=['notices@warranty-center.example'], phone=['+1-555-0100'],
            source=imp, tags=['sus'], body='Calls about the extended warranty of a car from 1967.')
    contact('cnt:rita', 'Rita Cogsworth', 'person', org='Cogsworth Classic Restoration', role='owner',
            email=['rita@cogsworth-restoration.example'], phone=[labeled('+1-555-0150', 'work')],
            address=[labeled('12 Gear Street, Springfield 12345', 'work')],
            when='2026-10-06 10:30', body='My new boss. Carburetor record: 46 minutes.')
    contact('cnt:bill', 'Bill Lundberg', 'person', org='Springfield Power Station',
            role='supervisor, motor pool',
            email=['b.lundberg@springfield-power.example'], when='2026-09-06 11:05',
            body='Has a memo for everything.')
    contact('cnt:school', 'Springfield Middle School', 'org',
            address=['800 School Lane, Springfield 12345'], when='2026-09-02 07:55', tags=['school'],
            body="Lisa's school. No volcanoes indoors.")
    contact('cnt:keating', 'John Keating', 'person', called='Mr. Keating',
            org=ContactLink('cnt:school'), role='science teacher',
            email=['keating@sms.springfield.example'], phone=[labeled('+1-555-0122', 'work')],
            when='2026-09-02 08:00', tags=['school'],
            body="Lisa's science teacher. Still mentions the volcano incident.")
    contact('cnt:pivot', 'Pivot! Movers', 'org', email=['claims@pivot-movers.example',
            labeled('bookings@pivot-movers.example', 'bookings')], phone=['+1-555-0177'],
            when='2026-10-08 10:05', body='They get it around the corner. Mostly.')
    contact('cnt:ross', 'Ross', 'person', org=ContactLink('cnt:pivot'), role='crew lead',
            when='2026-10-31 08:10', body='PIVOT!')
    contact('cnt:shady', 'Shady Pines Properties', 'org',
            email=['office@shadypines.example'], phone=['+1-555-0185'],
            address=['400 Pine Street, Springfield 12345'], when='2025-02-20 10:00',
            body='Old landlord. Property manager: Mrs. Petrillo. $50 per nail hole.')
    contact('cnt:critters', 'Critter Busters', 'org', email=['ray@critterbusters.example'],
            phone=['+1-555-0128'], when='2026-11-03 07:30',
            body='Ray. Removes raccoons. Does not remove ghosts.')
    contact('cnt:plumbing', 'Brothers Plumbing', 'org',
            email=['service@brothers-plumbing.example'], phone=['+1-555-0199'],
            when='2026-10-16 07:20', body='Your leak is in another castle.')
    contact('cnt:diesel', 'Earl "Diesel" Mahoney', 'person', called='Diesel',
            phone=['+1-555-0147'],
            address=['Speedy Mart, 88 Depot Road, Springfield 12345'], when='2026-11-15 10:45',
            body="Owns Speedy Mart. [Drives electric](id:{{rec:pickup}}). You didn't hear it from me.")
    contact('cnt:hanseflug', 'Hanseflug', 'org', email=['service@hanseflug.example'],
            when='2026-11-05 20:00', tags=['oma'],
            body="Oma's airline. Cancels for snow, and for strikes.")

    # -- records -----------------------------------------------------------------------
    # A field's '@<id>' names an item: whose it is, what it is about.
    def record(key, title, when, fields, *, projects=(), tags=()):
        return f.ent(key, 'Records', title, f.t(when), f.created(), {'record': {}}, fmt='yaml',
                     projects=projects, tags=tags, extra=fields)

    record('rec:eleanor', 'Eleanor — 1967 Ford Mustang Fastback', '2015-06-13 10:00',
           {'make': 'Ford', 'model': 'Mustang Fastback', 'year': 1967, 'color': 'Highland Green',
            'engine': '289 V8', 'vin': '7F02C112358', 'plate': 'ELNR 67',
            'bought': f.d('2015-06-13'), 'bought-for': 1967, 'sold-to': ContactLink('cnt:dom'),
            'sold': f.d('2026-10-10'), 'price': 48500},
           projects=['prj:eleanor', 'prj:resto'], tags=['eleanor'])
    record('rec:insurance', 'Home insurance — 1313 Mockingbird Lane', '2026-10-14 17:00',
           {'insurer': 'Steady Hands Insurance', 'insured': ItemLink('rec:house'),
            'holders': [ContactLink('cnt:alex'), ContactLink('cnt:maya')], 'policy': 'SH-1313-0031',
            'start': f.d('2026-10-15'), 'premium': 1236,
            'note': 'raccoons: not covered; candles on trees: not covered'},
           projects=['prj:pit', 'prj:adult'])
    record('rec:house', '1313 Mockingbird Lane', '2026-10-15 12:00',
           {'address': home, 'built': 1924, 'bedrooms': 3, 'baths': 1.5,
            'owners': [ContactLink('cnt:alex'), ContactLink('cnt:maya')],
            'bought': f.d('2026-10-15'), 'bought-for': 289000,
            'mortgage': ItemLink('rcp:mortgage'), 'note': 'with character'},
           projects=['prj:pit'])
    record('rec:pickup', "Diesel's pickup", '2026-12-03 21:40',
           {'owner': ContactLink('cnt:diesel'), 'drive': 'electric', 'parked': 'behind the car wash',
            'charged-from': "the slushie machine's outlet",
            '12v-battery': 'replaced 2026-12-05 by Alex (47 minutes)'},
           projects=['prj:volt'])

    # Pickles. The edge overlay (forge.py) replaces this file with the version
    # Lisa broke in Notepad.
    record('rec:pickles', 'Pickles', '2026-10-24 12:30',
           {'name': 'Pickles', 'species': 'dog', 'breed': 'Beagle mix (mostly snack)',
            'microchip': '985141000012345', 'registered': f.d('2026-11-18'),
            'registry': 'Found Paws', 'owner': ContactLink('cnt:alex'),
            'adopted': f.d('2026-10-24')},
           projects=['prj:lisa'], tags=['pickles'])

    # -- lists -------------------------------------------------------------------------
    def lst(key, title, when, items, projects=()):
        return f.ent(key, 'Lists', title, f.t(when), f.created(), {'list': {'items': items}},
                     fmt='yaml', projects=projects)

    lst('lst:address', 'Change of address', '2026-10-25 20:00',
        ['First Bank of Springfield', 'Power Station HR', 'Cogsworth HR',
         'Motor Vehicle Office', 'Steady Hands Insurance', 'Springfield Middle School',
         'Springfield Vet Clinic', "Oma (she'll write to the old address anyway)",
         'the car warranty people (no)'], projects=['prj:adult'])
    lst('lst:survival', 'Moving day survival kit', '2026-10-29 21:00',
        ['coffee', 'donuts (3 dozen)', 'toilet paper', 'chargers', "Pickles' leash",
         'the box cutter', 'the box the box cutter is in (labelled!)'], projects=['prj:pit'])
    lst('lst:shoebox', 'Things in the shoebox that are not Eleanor\'s title', '2026-09-05 14:05',
        ['a pizza coupon (2009)', 'a fortune cookie slip', 'a parking ticket (2014, paid?)',
         "Lisa's first tooth", 'the warranty card of a toaster we no longer own',
         "the shoebox's own receipt"], projects=['prj:eleanor'])
    lst('lst:afterxmas', 'After Christmas', '2026-12-26 10:15',
        ['Dec 26, 00:01 (Alex)', 'January 2nd (Gus)', 'February 2nd, Lichtmess (Oma)',
         'whatever Oma says (Maya)'], projects=['prj:oma'])
    lst('lst:packing', 'Packing list, Hamburg', '2026-12-29 19:00',
        ['passports (see the tasks)', 'plug adapters, 230 volts', 'not the air fryer',
         'rain jackets: it is Hamburg', 'sunscreen: it might not be', "Oma's Christmas presents",
         'the good camera', "Lisa's charger, Lisa's other charger", 'a 7/16 wrench (Rita)',
         'Lebkuchen money'], projects=['prj:summer'])
    lst('lst:suitcase', "Oma's suitcase (the one that arrived)", '2026-11-24 21:00',
        ['Lebkuchen, 3 kg (2.5 kg after Pickles)', 'mustard', 'dark bread', 'an Advent wreath',
         'a cuckoo clock for the new house', 'a Christmas pyramid',
         'Mettwurst (taken at customs by a beagle)'], projects=['prj:oma'])
