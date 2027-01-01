"""Mails fetched from the two Google accounts (story.md §5.2, §5.10)."""

from core import Ref
from pdf import pdf

ALEX = 'Alexander Yahnek <alex@example.com>'
MUSTANG = 'Alex Yahnek <mustang67@example.net>'
MAYA = 'Maya Yahnek <maya93@example.org>'
RITA = 'Rita Cogsworth <rita@cogsworth-restoration.example>'
PIVOT = 'Pivot! Movers <claims@pivot-movers.example>'
SHADY = 'Shady Pines Properties <office@shadypines.example>'
OMA = 'Ingrid Brenner <ingrid.brenner@example.net>'
CLASSIC = 'ClassicWheels <noreply@classicwheels.example>'
WARRANTY = 'Vehicle Services Dept. <notices@warranty-center.example>'
HANSE = 'Hanseflug <service@hanseflug.example>'
LISA = 'Lisa Yahnek <lisa.yahnek@example.org>'
BILL = 'Bill Lundberg <b.lundberg@springfield-power.example>'
DOM = 'Dom Castellano <dom.castellano@example.com>'
CRITTERS = 'Critter Busters <ray@critterbusters.example>'
KEATING = 'Mr. Keating <keating@sms.springfield.example>'
VET = 'Springfield Vet Clinic <office@springfield-vet.example>'
FOUNDPAWS = 'Found Paws Microchip Registry <noreply@foundpaws.example>'
SPREEBLICK = 'Hotel Spreeblick <reservierung@hotel-spreeblick.example>'
FERNBAHN = 'Fernbahn <tickets@fernbahn.example>'

HANSE_CONF = """# Booking confirmation X7K2PL

Thank you for flying Hanseflug. Your trip, for Alexander, Maya and Lisa Yahnek:

| Flight | From | To | Departs | Arrives |
| --- | --- | --- | --- | --- |
| HF 229 | Springfield | Frankfurt | Thu 08.07.2027 18:05 | Fri 09.07. 09:20 |
| HF 1104 | Frankfurt | Hamburg | Fri 09.07. 10:15 | 11:20 |
| HF 228 | Berlin | Springfield | Sun 18.07. 11:25 | 14:10 |

Seats 23A–C. Two bags of 23 kg per passenger.

Check-in opens 30 hours before departure.

Hanseflug. Moin!"""

RELATIVES = [OMA.replace('Ingrid Brenner', 'Ingrid'), ALEX, MAYA,
             LISA, 'Heinz Brenner <heinz.b@example.net>',
             'Gisela Brenner <gisela1951@example.net>', 'Uwe Brenner <uwe.brenner@example.net>',
             'Petra Lindqvist <petra.l@example.net>', 'Klaus Meyer <klausi@example.net>',
             'Renate Meyer <renate.meyer@example.net>', 'Jens Brenner <jens.b@example.net>',
             'Sabine Kowalski <sabine.k@example.net>', 'Tante Hilde <hilde.w@example.net>',
             'Onkel Rolf <rolf.w@example.net>', 'Karin Fischer <karin.f@example.net>',
             'Bernd Fischer <bernd.f@example.net>', 'Monika Schulz <moni.schulz@example.net>',
             'Dieter Schulz <dieter.s@example.net>', 'Ursula Becker <uschi.b@example.net>',
             'Pfarrer Albrecht <pfarramt@example.net>', 'Frau Jansen (Nachbarin) <jansen@example.net>',
             'Kegelclub Alle Neune <kegelclub@example.net>', 'Doris Hartmann <doris.h@example.net>']


def build(f):
    def mail(key, account, subject, when, frm, to, body, *, cc=(), bcc=(), threads=(),
             topics=(), tags=(), starred=None, id=None, msgid=None, answers=None,
             linked=None, files=()):
        """answers: the mail it replies to, one written above; files: what is
        attached, each as (its name, its bytes)."""
        date = f.t(when)
        domain = (frm.split('@')[1].rstrip('>') if '@' in frm else 'example.com')
        msgid = msgid or f.message_id(key, date, domain)
        props = [('message-id', msgid), ('gmail-id', f.gmail_id(key, date))]
        roles = {'email': {'subject': subject, 'from': frm, 'to': list(to)}}
        if cc:
            roles['email']['cc'] = list(cc)
        if bcc:
            roles['email']['bcc'] = list(bcc)
        above = replied[answers] if answers else []
        if above:
            roles['email']['in-reply-to'] = above[-1]
            roles['email']['references'] = above
        replied[key] = above + [msgid]
        if threads:
            roles['message'] = {'threads': [Ref(t) for t in threads]}
        f.ent(key, 'Email', None, date, f.remote(account, *props), roles, body,
              topics=topics, tags=tags, starred=starred, id=id, linked=linked)
        for name, data in files:
            f.ent(f'{key}/{name}', 'Attachments', None, date,
                  f.remote(account, *props), {'document': {}}, attached=key, original=(name, data))

    replied = {}  # by mail, the message ids of its replies' `references`

    a, m = 'acc:alex', 'acc:mustang'

    # -- T1 ID card (existing) -------------------------------------------------
    mail('eml:idrequest', a, 'ID Card Renewal', '2026-09-21 09:15', ALEX,
         ['Registration Office Springfield <registration@springfield.example>'],
         'Dear sir/madam,\n\nI need to renew my ID card. Could you tell me how to book an '
         'appointment and what I need to bring?\n\nYour sincerely,  \nAlexander Yahnek',
         threads=['thd:id'], topics=['tpc:adult'], tags=['authority'],
         id='01a0c33f-4a20-74d4-bcd3-7cf22e58f379',
         msgid='<20260921091500.f379@example.com>')
    mail('eml:idreply', a, 'ID Card Renewal', '2026-09-21 09:18',
         'Registration Office Springfield <registration@springfield.example>', [ALEX],
         'Dear Mr. Yahnek,\n\nFor an ID card application, an appointment is required. Please '
         'use our booking system at https://www.springfield.example/appointments to select a '
         'suitable date and time.\n\nPlease bring your current ID card and a current biometric '
         'passport photo.\n\nRegards,  \nRegistration Office Springfield',
         threads=['thd:id'], topics=['tpc:adult'], tags=['authority'],
         id='01a0c342-0940-7ad5-b11e-91446123a44c', answers='eml:idrequest',
         msgid='<20260921091800.a44c@springfield.example>')
    mail('eml:booked', a, 'Appointment booked', '2026-09-21 09:29',
         'Springfield Booking System <booking@springfield.example>', [ALEX],
         '# Booking confirmation\n\nDear Mr. Yahnek,\n\nYour appointment is confirmed for:\n\n'
         '- Thursday, Sep 24, at 10:10,\n- at the Registration Office Springfield, Main Street '
         '123, 12345 Springfield.\n\nPlease arrive a few minutes early.\n\nRegards,  \n'
         'Springfield Registration Office',
         threads=['thd:id'], topics=['tpc:adult'], tags=['authority'],
         id='01a0c34c-1b60-7b34-b197-750699eb1136',
         msgid='<20260921092900.1136@springfield.example>')

    # -- House ---------------------------------------------------------------------
    mail('eml:mortgage', a, 'Your mortgage is approved', '2026-09-03 10:12',
         'First Bank of Springfield <mortgages@firstbank-springfield.example>', [ALEX],
         'Dear Mr. and Mrs. Yahnek,\n\nCongratulations! Your mortgage for 1313 Mockingbird Lane '
         'is approved: $244,000 over 30 years.\n\nAt closing on October 15 we need the down '
         'payment of $45,000 in full. Please make sure the funds are available two business '
         'days before.\n\nKind regards,  \nFirst Bank of Springfield, Mortgage Team\n\n'
         '[www.firstbank-springfield.example](https://www.firstbank-springfield.example)',
         cc=[MAYA], topics=['tpc:pit'])
    mail('eml:powerlight', a, 'Welcome to your new home!', '2026-10-30 09:00',
         'Springfield Power & Light <hello@springfield-power-light.example>', [ALEX],
         'Hi Alexander,\n\nYour electricity at 1313 Mockingbird Lane is on from October 30. '
         'Your first bill comes in November.\n\nTip of the month: an old house loses most of its '
         'heat through the attic.\n\nSpringfield Power & Light', topics=['tpc:pit'])

    # -- Eleanor: ClassicWheels, lowballers, warranty ----------------------------------
    lowballers = [
        ('2026-09-15 20:11', 'Mike R.', 'Is this still available?'),
        ('2026-09-16 07:02', 'Brenda K.', 'Is this still available?'),
        ('2026-09-17 23:48', 'JetSkiDave', "$500 and my cousin's jet ski? It runs. The jet ski, I mean."),
        ('2026-09-19 12:30', 'Kyle', 'Is this still available?'),
        ('2026-09-22 18:05', 'MinivanMom', 'Would you trade for a 2009 minivan? It has a DVD player.'),
        ('2026-09-27 09:14', 'Gary T.', "Is this still available? What's your lowest price?"),
    ]
    for i, (when, who, text) in enumerate(lowballers):
        mail(f'eml:lowball{i}', m, 'New message about your listing: 1967 Ford Mustang Fastback',
             when, CLASSIC, [MUSTANG],
             f'{who} writes:\n\n> {text}\n\nReply on ClassicWheels: '
             'https://classicwheels.example/messages\n\nYou are receiving this because you '
             'listed a vehicle on ClassicWheels.',
             topics=['tpc:eleanor'], tags=['eleanor'])
    mail('eml:iknow', m, "Re: $500 and my cousin's jet ski?", '2026-09-17 23:59', MUSTANG,
         ['JetSkiDave <reply-4471@classicwheels.example>'], 'I know what I have.',
         answers='eml:lowball2',
         topics=['tpc:eleanor', 'tpc:car'], tags=['eleanor'])
    for key, when, subject in [
            ('eml:warranty1', '2026-09-18 10:00', "FINAL NOTICE: Your vehicle's extended warranty"),
            ('eml:warranty2', '2026-10-09 10:00', "FINAL FINAL NOTICE: Your vehicle's extended warranty"),
            ('eml:warranty3', '2026-11-11 10:00',
             "ABSOLUTELY FINAL NOTICE: Your 1967 Ford Mustang's extended warranty")]:
        mail(key, m, subject, when, WARRANTY, [MUSTANG],
             "We've been trying to reach you about your car's extended warranty.\n\nOur records "
             'show your factory warranty has expired or is about to expire. Call 1-555-0100 '
             'today to avoid a lapse in coverage.\n\nThis is your final notice.',
             tags=['sus'])
    mail('eml:dom1', m, 'Re: 1967 Mustang Fastback — is she the real Eleanor?',
         '2026-09-28 19:04', DOM, [MUSTANG],
         'Hi Alex,\n\nIs she still available? Before you answer: I don\'t want to offer $500, '
         'and I don\'t have a jet ski.\n\nOne question. Is she the real Eleanor? Because I don\'t '
         'want a movie car. I want a family car. My dad had a \'67 Fastback, I learned to drive '
         'in it.\n\nCould I see her on Saturday?\n\nDom',
         threads=['thd:dom'], topics=['tpc:eleanor', 'tpc:car'], tags=['eleanor'])
    mail('eml:dom2', a, "She's home.", '2026-10-14 20:15',
         DOM, [ALEX],
         'Alex,\n\nShe made it home. My kids already fight about who sits in the back.\n\nI\'ll '
         'send you a photo every year on October 10. Promise.\n\nDom\n\nAttached: '
         'eleanor-home.jpg',
         threads=['thd:dom'], topics=['tpc:eleanor', 'tpc:car'], tags=['eleanor'])

    # -- Mission: Employable ---------------------------------------------------------
    mail('eml:fastlane', a, "We'll be in touch.", '2026-09-30 18:20',
         'Fast Lane Auto <jobs@fastlane-auto.example>', [ALEX],
         'Thank you for applying to Fast Lane Auto. We\'ll be in touch.\n\nThis is an '
         'automatic message.', topics=['tpc:job'], tags=['waiting'])
    mail('eml:apply', a, 'Application: Restoration Mechanic', '2026-10-01 21:40', ALEX, [RITA],
         'Dear Ms. Cogsworth,\n\nI fix old cars, and I fix them right. I kept a \'67 Fastback '
         'alive for eleven years with parts from four states and one very patient wife.\n\n'
         'I\'d like to do that for your customers. My résumé is attached.\n\nAlexander Yahnek  \n'
         '+1-555-0167\n\nAttached: alexander-yahnek-resume.pdf',
         files=[('alexander-yahnek-resume.pdf', pdf(RESUME))],
         threads=['thd:cogs'], topics=['tpc:job'])
    mail('eml:autoreply', a, 'Thanks for your application!', '2026-10-01 21:40',
         'Cogsworth Classic Restoration <jobs@cogsworth-restoration.example>', [ALEX],
         'Thanks for your application! Rita reads every one herself, usually on Sundays, '
         'usually with coffee.\n\nCogsworth Classic Restoration  \nWe restore time.', answers='eml:apply',
         threads=['thd:cogs'], topics=['tpc:job'])
    mail('eml:dreamjobz', a, 'Exciting opportunity!!! 🚀', '2026-10-02 08:13',
         'Brad (Talent Ninja) <brad@dreamjobz.example>', [ALEX],
         'Hi Alexander!!!\n\nWe saw your profile and LOVE it!!! We have an exciting opportunity '
         'for a Senior Automotive Rockstar!!! 🚀\n\nWe\'re like a family here.\n\nTo set up '
         'payroll, please reply with your bank login and password.\n\nBrad  \nTalent Ninja, '
         'DreamJobz', topics=['tpc:job'], tags=['sus'])
    mail('eml:invite', a, 'Interview invitation', '2026-10-06 10:02', RITA, [ALEX],
         'Hi Alexander,\n\nLiked your letter. Short ones are rare.\n\nCome by on Tuesday, '
         'October 13, at 2 pm. There is a skills test: you rebuild a four-barrel carburetor '
         'while I watch. Bring your own 7/16 wrench.\n\nRita', answers='eml:apply',
         threads=['thd:cogs'], topics=['tpc:job'])
    mail('eml:skills', a, 'Skills test', '2026-10-13 18:30', RITA, [ALEX],
         '47 minutes. My record is 46.\n\nYou\'ll hear from me next week.\n\nRita',
         threads=['thd:cogs'], topics=['tpc:job'])
    mail('eml:accept', a, 'Re: Offer — Restoration Mechanic', '2026-10-22 08:05', ALEX, [RITA],
         'Yes.\n\nAlso: yes.\n\nAlex', threads=['thd:cogs'], topics=['tpc:job'])
    mail('eml:bill', a, 'Re: Resignation', '2026-10-23 11:47',
         BILL, [ALEX],
         'Alex,\n\nYeahhh... if you could go ahead and work through Thanksgiving, that\'d be '
         'great.\n\nAlso, did you get the memo about the TPS reports?\n\nBill',
         threads=['thd:plant'], topics=['tpc:job'])
    mail('eml:exit', a, 'Your exit checklist', '2026-10-26 09:00',
         'Power Station HR <hr@springfield-power.example>', [ALEX],
         'Hello Alexander,\n\nYour last day is Friday, November 27. Before you leave, please '
         'return:\n\n- your badge\n- the forklift keys (all four sets)\n- the red stapler\n\n'
         'We wish you all the best.\n\nPower Station HR',
         threads=['thd:plant'], topics=['tpc:job'])

    # -- Couch vs. Stairs --------------------------------------------------------------
    mail('eml:pivotbooked', a, 'Booking confirmed: Oct 31, 08:00', '2026-10-19 14:22',
         'Pivot! Movers <bookings@pivot-movers.example>', [ALEX],
         'Hi Alexander,\n\nYour move is booked: Saturday, October 31. Your crew arrives at 08:00.'
         '\n\nCrew: 3 movers, 1 truck. Crew lead: Ross.\n\nDeposit received: $250.00\n\n'
         'Pivot! Movers  \nWe get it around the corner.', linked='doc:quote',
         threads=['thd:couch'], topics=['tpc:pit'])
    mail('eml:claim', a, 'Damage claim: sofa', '2026-11-02 21:10', ALEX, [PIVOT],
         'Hello,\n\nOn Saturday your crew moved our sofa up the stairs at 1313 Mockingbird Lane. '
         'It used to be one couch. It is now two couches.\n\nYour crew lead yelled "pivot" '
         'about forty times. I counted from the twelfth.\n\nI\'d like to file a damage claim. '
         'Photos are attached.\n\nAlexander Yahnek\n\nAttached: couch-1.jpg, couch-2.jpg',
         cc=[MAYA], threads=['thd:couch'], topics=['tpc:pit'])
    mail('eml:pivotreply', a, 'Re: Damage claim: sofa', '2026-11-05 11:30', PIVOT, [ALEX],
         'Dear Mr. Yahnek,\n\nThank you for your message. Our crew reports that the sofa was '
         'already "like that".\n\nAlso, the crew yelled "pivot" as per our training.\n\nWe have '
         'closed your claim.\n\nPivot! Movers, Customer Care', answers='eml:claim',
         threads=['thd:couch'], topics=['tpc:pit'], tags=['waiting'])
    mail('eml:exhibit', a, 'Re: Re: Damage claim: sofa', '2026-11-06 08:45', ALEX, [PIVOT],
         'Hello,\n\nExhibit A: the sofa on October 30, in one piece (photo 1).\n\nExhibit B: '
         'the sofa on October 31, in two pieces (photo 2).\n\nPlease reopen the claim.\n\n'
         'Alexander Yahnek\n\nAttached: exhibit-a.jpg, exhibit-b.jpg', answers='eml:pivotreply',
         threads=['thd:couch'], topics=['tpc:pit'], tags=['waiting'])

    # -- Deposit, raccoons ---------------------------------------------------------------
    mail('eml:dispute', a, 'Security deposit: deductions disputed', '2026-11-10 16:20', ALEX,
         [SHADY], DISPUTE, cc=[MAYA],
         bcc=["Springfield Tenants' Union <help@springfield-tenants.example>"],
         threads=['thd:deposit'], topics=['tpc:pit', 'tpc:adult'], tags=['waiting'])
    mail('eml:critters', a, 'Who you gonna call? Your appointment on Nov 12', '2026-11-04 13:05',
         CRITTERS, [ALEX],
         'Hi Alexander,\n\nWho you gonna call? You called us. Good choice.\n\nYour appointment: '
         'Thursday, November 12, 8:00 am, attic inspection and humane removal.\n\nPlease note: '
         'we remove animals. We do not remove ghosts.\n\nRay  \nCritter Busters',
         threads=['thd:raccoon'], topics=['tpc:pit'])

    # -- Family and school ---------------------------------------------------------------
    mail('eml:chain', a, 'FW: FW: FW: WICHTIG!!! Wenn du das nicht an 10 Leute schickst…',
         '2026-10-18 06:12', OMA, RELATIVES,
         'Ihr Lieben,\n\ndas habe ich von Gisela bekommen, ich weiß nicht ob es stimmt aber '
         'sicher ist sicher!!!\n\n> WICHTIG!!! Wenn du diese Nachricht nicht an 10 Leute '
         'schickst, hast du 7 Jahre lang Pech beim Einparken!!! Das ist KEIN Scherz!!! Meiner '
         'Cousine ist das passiert!!!\n\nGanz liebe Grüße an alle,  \nEure Ingrid 🌻',
         tags=['oma'])
    mail('eml:omapls', a, 'Re: FW: FW: FW: WICHTIG!!! Wenn du das nicht an 10 Leute schickst…',
         '2026-10-18 07:30', LISA, RELATIVES, 'oma pls', answers='eml:chain',
         tags=['oma'])
    mail('eml:lebkuchen', a, 'Lebkuchen für Lisa', '2026-11-01 09:20', OMA,
         [ALEX, MAYA, LISA],
         'Meine Lieben,\n\nzum Geburtstag von Lisa schicke ich euch mein Lebkuchen-Rezept. '
         'Diesmal abgetippt, weil Alex meine Schrift nicht lesen kann (der Computer konnte '
         'es!).\n\nIch lande am 24. November um 15:40. Holt mich mit dem großen Auto ab.\n\n'
         'Eure Oma\n\nAttached: Lebkuchen-Rezept.pdf',
         files=[('Lebkuchen-Rezept.pdf', pdf(REZEPT))],
         starred=True, tags=['oma'])
    mail('eml:slips', a, 'Field trip Oct 29: permission slips due Tuesday', '2026-10-19 17:10',
         KEATING, [ALEX, MAYA],
         'Dear parents,\n\nOur field trip to the Springfield Science Museum is on Thursday, '
         'October 29. Signed permission slips are due on Tuesday, October 20. No slip, no bus.'
         '\n\nCarpe diem,  \nJohn Keating, Science, 8B',
         topics=['tpc:lisa'], tags=['school'])
    mail('eml:fair', a, 'Science fair results', '2026-10-22 21:00',
         KEATING, [ALEX, MAYA],
         'Dear Mr. and Mrs. Yahnek,\n\nCongratulations: Lisa\'s project "Does the five-second '
         'rule hold up?" won second place. Her answer (it doesn\'t) was very well argued, and '
         'nothing exploded, which after last year I count as a personal win.\n\nCarpe diem,  \n'
         'John Keating', topics=['tpc:lisa'], tags=['school'])
    mail('eml:registryfail', a, 'Registration failed', '2026-11-18 19:40', FOUNDPAWS, [ALEX],
         'Hello,\n\nWe could not register microchip 985141000012345. The pet name "Pickles: the '
         'goodest boy" contains a character we don\'t accept (:).\n\nPlease use letters, '
         'numbers and spaces.\n\nFound Paws Microchip Registry',
         topics=['tpc:lisa', 'tpc:pickles'], tags=['pickles'])
    mail('eml:registryok', a, 'Registration complete: Pickles the goodest boy',
         '2026-11-18 19:52', FOUNDPAWS, [ALEX],
         'Hello,\n\nMicrochip 985141000012345 is now registered.\n\n| | |\n| --- | --- |\n'
         '| Pet | Pickles the goodest boy |\n| Owner | Alexander Yahnek |\n'
         '| Address | 1313 Mockingbird Lane, Springfield 12345 |\n\nFound Paws Microchip Registry',
         topics=['tpc:lisa', 'tpc:pickles'], tags=['pickles'])
    mail('eml:keating2', a, 'Thank you for coming', '2026-11-20 08:10', KEATING, [ALEX, MAYA],
         'Dear Mr. and Mrs. Yahnek,\n\nThank you for coming yesterday. Lisa is doing very well, '
         'and her application for the STEM track has my full support.\n\nFor the record: we '
         'don\'t talk about the volcano.\n\nCarpe diem,  \nJohn Keating',
         topics=['tpc:lisa'], tags=['school'])

    # -- Summer with Oma 2027 ------------------------------------------------------------------
    trip = dict(topics=['tpc:summer'], tags=['travel'])
    mail('eml:hanseconf', a, 'Hanseflug: Ihre Buchungsbestätigung', '2026-11-27 21:14', HANSE,
         [ALEX], HANSE_CONF, **trip)
    mail('eml:spreeblick', a, 'Hotel Spreeblick: Ihre Reservierung', '2026-11-29 16:02',
         SPREEBLICK, [ALEX],
         'Dear Mr. Yahnek,\n\nthank you for your reservation:\n\n'
         '- Thu 15.07.2027 to Sat 17.07.2027, 2 nights\n'
         '- one family room, 2 adults, 1 child\n'
         '- €428.00, payable on arrival\n'
         '- check-in from 15:00, check-out until 11:00\n\n'
         'We look forward to welcoming you on the Spree.\n\nHotel Spreeblick, Berlin', **trip)
    mail('eml:fernbahn', a, 'Ihre Fahrkarte: FB 1025 Hamburg → Berlin', '2026-11-30 21:30',
         FERNBAHN, [ALEX],
         'Your ticket\n\n- Thu 15.07.2027, Hamburg Hbf 09:46 → Berlin Hbf 11:31, FB 1025\n'
         '- 2 adults, 1 child, car 7, seats 61–63\n\n'
         'Show this mail or the attached ticket on the train.\n\nFernbahn. Gute Fahrt!',
         files=[('Fahrkarte-FB1025.pdf', pdf(TICKET))], **trip)
    mail('eml:hf228change', a, 'Flugzeitenänderung: HF 228 am 18.07.2027', '2026-12-18 07:52',
         HANSE, [ALEX],
         'Dear passenger,\n\ndue to a schedule change, your flight HF 228 Berlin → Springfield '
         'on 18.07.2027 now departs at 13:40 instead of 11:25 and arrives at 16:25.\n\n'
         'Booking X7K2PL. No action is needed.\n\nHanseflug', linked='evt:hf228', **trip)

    # -- Acts IV and V: the couch, the deposit, the plant ------------------------------------
    mail('eml:couchfollow', a, 'Re: Re: Re: Damage claim: sofa', '2026-11-20 09:00', ALEX,
         [PIVOT],
         'Hello,\n\nFollowing up on my claim of November 2. The couch is still two couches.\n\n'
         'Alexander Yahnek', answers='eml:exhibit', threads=['thd:couch'], topics=['tpc:pit'])
    mail('eml:pivotross', a, 'Re: Re: Re: Damage claim: sofa', '2026-11-23 14:00', PIVOT, [ALEX],
         'Dear Mr. Yahnek,\n\nWe have reopened your claim. Ross will come by on Wednesday, '
         'December 2, at 5:30 pm. Ross says he knows exactly what to do.\n\nPivot! Movers, '
         'Customer Care', answers='eml:couchfollow', threads=['thd:couch'], topics=['tpc:pit'])
    mail('eml:pivotresolved', a, 'Claim resolved: your sofa', '2026-12-02 19:10', PIVOT, [ALEX],
         'Dear Mr. Yahnek,\n\nRoss reports that your sofa is now a sectional. Sectionals are '
         'very popular this year.\n\nNo charge. We have closed your claim.\n\nPivot! Movers, '
         'Customer Care  \nWe get it around the corner.',
         threads=['thd:couch'], topics=['tpc:pit'])
    mail('eml:shadyrefund', a, 'Re: Security deposit: deductions disputed', '2026-11-23 10:05',
         SHADY, [ALEX],
         'Dear Mr. Yahnek,\n\nAfter review, we have refunded the remaining $375.00 to your '
         'account today.\n\nPlease note that light bulbs remain the tenant\'s responsibility.\n\n'
         'Regards,  \nMrs. Petrillo, Property Manager', answers='eml:dispute',
         threads=['thd:deposit'], topics=['tpc:pit', 'tpc:adult'])
    mail('eml:stapler', a, 'About that stapler', '2026-12-04 10:30', BILL, [ALEX],
         'Alex,\n\nYeahhh... I\'m gonna need you to go ahead and bring back that red stapler. '
         'That\'d be great.\n\nBill', threads=['thd:plant'], topics=['tpc:job'])

    # -- Planes, Trains & Oma ------------------------------------------------------------------
    mail('eml:bagdelay', a, 'WG: Ihr Gepäck: Verspätung / Your baggage is delayed',
         '2026-11-24 22:30', OMA, [ALEX],
         'Alex bitte kümmern!!! Mein Koffer ist in Chicago oder so.\n\nOma\n\n'
         '> Sehr geehrte Frau Brenner,\n>\n> Ihr Gepäckstück (Aktenzeichen HF-04471) wurde '
         'nicht mit Ihrem Flug HF 228 befördert. Wir liefern es an die Adresse aus Ihrer '
         'Verlustmeldung:\n>\n> 400 Pine Street, Unit 4B, Springfield 12345\n>\n'
         '> Ihr Hanseflug-Gepäckservice',
         threads=['thd:suitcase'], topics=['tpc:oma'], tags=['oma'])
    mail('eml:bagdelivered', a, 'WG: Ihr Gepäck wurde zugestellt / Your baggage has been delivered',
         '2026-11-28 16:20', OMA, [ALEX],
         'Wer ist Petrillo???\n\nOma\n\n> Sehr geehrte Frau Brenner,\n>\n> Ihr Gepäckstück '
         '(Aktenzeichen HF-04471) wurde zugestellt.\n>\n> Zugestellt an: 400 Pine Street, Unit '
         '4B, Springfield 12345  \n> Empfangen von: Petrillo\n>\n> Ihr Hanseflug-Gepäckservice',
         threads=['thd:suitcase'], topics=['tpc:oma'], tags=['oma'])
    mail('eml:shadysuitcase', a, "Your guest's suitcase", '2026-11-30 09:15', SHADY, [ALEX],
         'Dear Mr. Yahnek,\n\nA suitcase addressed to Unit 4B was delivered to our office on '
         'November 28. As you no longer live here, we have stored it for you.\n\nStorage fee: '
         '$75.00, including labor.\n\nOffice hours: 9 am to 6 pm.\n\nRegards,  \nMrs. Petrillo, '
         'Property Manager', threads=['thd:suitcase'], topics=['tpc:oma'], tags=['oma'])
    mail('eml:cancel1', a, 'Annullierung Ihres Fluges HF 229 am 5. Dezember', '2026-12-05 06:10',
         HANSE, [ALEX],
         'Sehr geehrter Herr Yahnek,\n\nleider müssen wir den Flug HF 229 von Springfield nach '
         'Hamburg am 5. Dezember annullieren (Reisende: Ingrid Brenner).\n\nGrund: Wegen starken '
         'Schneefalls ist der Flughafen Hamburg geschlossen.\n\nWir buchen Sie gern kostenlos '
         'um. Der nächste freie Platz: HF 229 am 17. Dezember. Bitte bestätigen Sie bis zum '
         '7. Dezember, oder beantragen Sie eine Erstattung.\n\nWir bitten um Ihr Verständnis.'
         '\n\nMit freundlichen Grüßen  \nIhr Hanseflug-Team',
         threads=['thd:flight'], topics=['tpc:oma'], tags=['oma'])
    mail('eml:rebook1', a, 'Umbuchungsbestätigung: HF 229 am 17. Dezember', '2026-12-07 09:40',
         HANSE, [ALEX], REBOOKED.format(date='17. Dezember', extra=''),
         threads=['thd:flight'], topics=['tpc:oma'], tags=['oma'])
    mail('eml:cancel2', a, 'Streik: Annullierung Ihres Fluges HF 229 am 17. Dezember',
         '2026-12-16 17:30', HANSE, [ALEX],
         'Sehr geehrter Herr Yahnek,\n\nwegen eines Streiks an den deutschen Flughäfen müssen '
         'wir den Flug HF 229 am 17. Dezember annullieren (Reisende: Ingrid Brenner).\n\nDer '
         'nächste freie Platz: HF 229 am 2. Januar. Bitte bestätigen Sie bis zum 18. Dezember.'
         '\n\nWir bitten erneut um Ihr Verständnis.\n\nMit freundlichen Grüßen  \n'
         'Ihr Hanseflug-Team', threads=['thd:flight'], topics=['tpc:oma'], tags=['oma'])
    mail('eml:rebook2', a, 'Umbuchungsbestätigung: HF 229 am 2. Januar', '2026-12-17 08:20',
         HANSE, [ALEX], REBOOKED.format(date='2. Januar', extra='Frohe Festtage!\n\n'),
         threads=['thd:flight'], topics=['tpc:oma'], tags=['oma'])
    mail('eml:kindergarten', a, "FW: Concerns about Friday's story time", '2026-12-14 20:05',
         MAYA, [ALEX],
         'My mother. 😐\n\n> Dear Maya,\n>\n> Several parents have asked about Friday\'s story '
         'time. We were delighted to welcome Mrs. Brenner, and the children loved her accent.'
         '\n>\n> Next year, perhaps a story in which nobody is put in an oven.\n>\n'
         '> Warm regards,  \n> Mrs. Dalrymple, Little Sprouts Kindergarten',
         topics=['tpc:oma'], tags=['oma'])

    # -- Cogsworth, Volt Club, raccoons, Eleanor -----------------------------------------------
    mail('eml:welcome', a, 'Welcome aboard', '2026-12-01 07:45', RITA, [ALEX],
         'Hi Alex,\n\nCoffee is in the back. Your bench is the one by the window.\n\nFridays at '
         'four: the carburetor clock. You try until you beat 46 minutes.\n\nRita',
         topics=['tpc:job'])
    mail('eml:rita1', a, 'Volt Club', '2026-12-16 18:20', RITA, [ALEX],
         'Alex,\n\nA customer tells me my new mechanic fixes electric cars behind a gas '
         'station.\n\nOver my dead carburetor.\n\nRita', threads=['thd:volt'],
         topics=['tpc:volt'])
    mail('eml:rita2', a, "My mother's scooter", '2026-12-22 07:55', RITA, [ALEX],
         'Alex,\n\nMy mother has an electric scooter. It beeps and won\'t go.\n\nCould you look '
         'at it? Don\'t tell anyone I asked.\n\nRita', threads=['thd:volt'],
         topics=['tpc:volt'])
    mail('eml:record', a, '45:58', '2026-12-23 19:30', RITA, [ALEX],
         '45:58.\n\nMerry Christmas. Don\'t get used to it. Again in January.\n\nRita',
         topics=['tpc:job'])
    mail('eml:critters2', a, 'Who you gonna call? Again.', '2026-12-11 08:30', CRITTERS, [ALEX],
         'Hi Alexander,\n\nWho you gonna call? Us. Again.\n\nYour appointment: Tuesday, December '
         '15, 8:00 am, attic, humane removal of one (1) raccoon.\n\nPlease don\'t feed the '
         'raccoon. Especially not cookies.\n\nRay  \nCritter Busters',
         threads=['thd:raccoon'], topics=['tpc:pit'])
    mail('eml:vet', a, 'Your appointment request', '2026-12-22 09:15', VET, [ALEX],
         'Hello,\n\nThank you for your message.\n\nWe can see Pickles on Monday at 5:30 pm. We '
         'don\'t treat hands.\n\nSpringfield Vet Clinic',
         topics=['tpc:pickles', 'tpc:thing'], tags=['pickles'])
    mail('eml:domxmas', a, 'Merry Christmas from Eleanor', '2026-12-24 11:00', DOM, [ALEX],
         'Alex,\n\nShe started at minus five this morning. First try. The kids put a bow on '
         'her.\n\nMerry Christmas to you and yours.\n\nDom\n\nAttached: eleanor-xmas.jpg',
         threads=['thd:dom'], topics=['tpc:eleanor', 'tpc:car'], tags=['eleanor'])
    mail('eml:warranty4', m, 'ALLERLETZTE MAHNUNG: Die erweiterte Garantie Ihres Fahrzeugs',
         '2026-12-30 10:00', WARRANTY, [MUSTANG],
         'Wir haben versucht, Sie wegen der erweiterten Garantie Ihres Fahrzeugs zu '
         'erreichen.\n\nUnseren Unterlagen zufolge ist Ihre Werksgarantie abgelaufen oder läuft '
         'bald ab. Rufen Sie noch heute 1-555-0100 an.\n\nDies ist Ihre letzte Mahnung.',
         tags=['sus'])


RESUME = """ALEXANDER YAHNEK
alex@example.com, +1-555-0167

WORK
2015 - today   Springfield Power Station, motor pool: mechanic
               Forklifts, golf carts, anything with a battery or a leak

OF MY OWN
2015 - 2026    1967 Ford Mustang Fastback, from a rusted shell
               Engine 2017, paint 2019, interior 2021

SKILLS
Carburetors, by ear. Own wrenches.
"""

REZEPT = """OMAS LEBKUCHEN

500 g Honig
250 g Zucker
1 kg Mehl
2 Eier
Lebkuchengewürz, viel

Honig und Zucker erwärmen, den Rest unterrühren, über Nacht ruhen lassen.
Bei 180 °C 15 Minuten backen. Nicht zu dunkel, Alex!
"""

TICKET = """FERNBAHN
Fahrkarte / Ticket

FB 1025
Do 15.07.2027   Hamburg Hbf  09:46
                Berlin Hbf   11:31

2 Erwachsene, 1 Kind
Wagen 7, Plätze 61-63

Gute Fahrt!
"""

REBOOKED = """Sehr geehrter Herr Yahnek,

Ihre Umbuchung ist bestätigt.

| Flug | Datum | Ab | An |
| --- | --- | --- | --- |
| HF 229 | {date} | Springfield 11:05 | Hamburg 08:40 (+1) |

Reisende: Ingrid Brenner

{extra}Gute Reise wünscht
Ihr Hanseflug-Team
"""


DISPUTE = """Dear Mrs. Petrillo,

Thank you for your security deposit statement of November 9 for Unit 4B.

I dispute two of the deductions:

- $300 for six nail holes. Small nail holes from hanging pictures are normal wear and tear, which a landlord can't deduct.
- $75 for one light bulb "including labor". The bulb costs $3.

Please refund the remaining $375 within 14 days.

Kind regards,
Alexander Yahnek
"""
