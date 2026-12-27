"""Calendar events (story.md §5.3)."""

from core import Ref as f_ref, folder_name
from p1_structure import FAMILY_CAL, SCHOOL_CAL, WORK_CAL

CALS = {
    'cal:personal': ('Personal', 'acc:alex', 'alex@example.com'),
    'cal:family': ('Family', 'acc:alex', FAMILY_CAL),
    'cal:school': ('Springfield Middle School — 8B', 'acc:lisa', SCHOOL_CAL),
    'cal:work': ('Work', 'acc:alex', WORK_CAL),
    'cal:bins': ('Bin Day', None, None),
}


def build(f):
    def event(key, cal, title, start, end=None, *, allday=False, tz=None, end_tz=None, rrule=(),
              location=None, status='confirmed', attendees=(), exceptions=(), trip=None,
              linked=None, body='', projects=(), tags=(), threads=(), source=None, id=None,
              pushed=False):
        """trip: a trip's or a work day's fields (type, by, from, to, place,
        booking, work), in that order; end_tz: the end's own zone."""
        cal_title, account, cal_id = CALS[cal]
        if allday:
            s, e = f.d(start), f.d(end)
        else:
            s, e = f.t(start, tz), f.t(end, end_tz or tz)
        ev = {'calendar': f_ref(cal), 'status': status, 'start': s, 'end': e}
        if tz:
            ev['tz'] = tz
        if end_tz and end_tz != tz:
            ev['end-tz'] = end_tz
        if rrule:
            ev['schedule'] = list(rrule)
        if location:
            ev['location'] = location
        if attendees:
            ev['guests'] = list(attendees)
        if exceptions:
            # (original, start, end): an occurrence moved in Google
            ev['exceptions'] = [{'original': f.t(o, tz), 'start': f.t(s, tz), 'end': f.t(e, tz)}
                                for o, s, e in exceptions]
        ev.update(trip or {})
        roles = {'event': ev}
        if threads:
            roles['message'] = {'threads': [f_ref(t) for t in threads]}
        if source is None:
            if account:
                gid = None if pushed else f.google_event_id(key)
                props = [('event-id', gid), ('calendar-id', cal_id), ('etag', f.etag(key))]
                source = ('remote', {'account': f_ref(account), 'remote': props})
            else:
                source = f.imported('bins_2026-2027.ics')
        eid = f.ent(key, f'Calendar/{folder_name(cal_title)}', title, s, source, roles, body,
                    projects=projects, tags=tags, linked=linked, id=id)
        if source[0] == 'remote':
            # pushed events get the Google id the app derives from their own id
            props = source[1]['remote']
            if props[0][1] is None:
                props[0] = ('event-id', eid.replace('-', ''))
            source[1]['remote'] = [dict([p]) for p in props]
        return eid

    # -- Personal ------------------------------------------------------------
    event('evt:idcard', 'cal:personal', 'ID card appointment', '2026-09-24 10:10',
          '2026-09-24 10:30',
          location='Registration Office Springfield, Main Street 123, 12345 Springfield',
          attendees=['Alexander Yahnek <alex@example.com>'], linked='eml:booked',
          threads=['thd:id'], projects=['prj:adult'], tags=['authority'],
          id='01a0c34d-05c0-7f67-898e-c8e57b167a3d',
          body='Renewal of the ID card. Please arrive a few minutes early.\n\nBring:\n\n'
               '- the current ID card\n- a recent passport-sized photograph')
    event('evt:pickup', 'cal:personal', 'Pick up ID card', '2026-10-05 09:30',
          '2026-10-05 09:45',
          location='Registration Office Springfield, Main Street 123, 12345 Springfield',
          linked='msg:pickup', projects=['prj:adult'], tags=['authority'],
          body='No appointment needed, says the letter. Made one anyway.\n\n'
               'Bring the letter and the old ID card.')
    event('evt:oilchange', 'cal:personal', "Eleanor's last oil change", '2026-09-12 10:00',
          '2026-09-12 11:00', location='Springfield Self Storage, Unit 12, 77 Depot Road',
          projects=['prj:eleanor'], tags=['eleanor'],
          body='Last oil change before the sale. 10W-40, the good stuff.\n\n'
               '(Deleted it in the vault on Oct 11. It came back. She won\'t leave.)')
    event('evt:testdrive', 'cal:personal', 'Test drive with Dom', '2026-10-03 11:00',
          '2026-10-03 12:00', location='Springfield Self Storage, Unit 12, 77 Depot Road',
          attendees=['Dom Castellano <dom.castellano@example.com>',
                     'Alexander Yahnek <alex@example.com>'],
          threads=['thd:dom'], projects=['prj:eleanor'], tags=['eleanor'],
          body='Bring the title. Bring the binder with the receipts. Don\'t cry.')
    event('evt:dmv', 'cal:personal', 'Title transfer at the Motor Vehicle Office',
          '2026-10-12 09:00', '2026-10-12 09:45',
          location='Springfield Motor Vehicle Office, 40 Licence Lane',
          threads=['thd:dom'], projects=['prj:eleanor'],
          body='Dom brings the bill of sale, I bring the title. Plates stay with me.')
    event('evt:interview', 'cal:personal', 'Interview + skills test at Cogsworth',
          '2026-10-13 14:00', '2026-10-13 16:00',
          location='Cogsworth Classic Restoration, 12 Gear Street',
          attendees=['Rita Cogsworth <rita@cogsworth-restoration.example>',
                     'Alexander Yahnek <alex@example.com>'],
          threads=['thd:cogs'], projects=['prj:job'],
          body='Bring your own 7/16 wrench.\n\nSkills test: rebuild a four-barrel carburetor. '
               'Record to beat: 46 minutes.')
    event('evt:closing', 'cal:personal', 'Closing — 1313 Mockingbird Lane', '2026-10-15 10:00',
          '2026-10-15 11:30', location='Springfield Title & Escrow, 5 Bank Plaza',
          attendees=['Maya Yahnek <maya93@example.org>',
                     'Tom Bradley <tom@springfield-homes.example>',
                     'Escrow Office <escrow@springfield-title.example>',
                     'Alexander Yahnek <alex@example.com>'],
          linked='doc:closing', projects=['prj:pit'],
          body='Bring: the ID (the new one!), the cashier\'s check, Maya, a pen that works.')
    event('evt:plumber', 'cal:personal', 'Brothers Plumbing (emergency)', '2026-10-16 07:30',
          '2026-10-16 09:00', location='1313 Mockingbird Lane, Springfield 12345',
          linked='doc:plumbing', projects=['prj:pit'], pushed=True,
          body='Burst pipe under the kitchen sink. First morning with the keys.\n\n'
               'Made in the vault at 6:58, in Google by 7:00.')
    event('evt:moveout', 'cal:personal', 'Move-out inspection, Unit 4B', '2026-11-02 10:00',
          '2026-11-02 10:45', location='Shady Pines Apartments, Unit 4B, 400 Pine Street',
          attendees=['Mrs. Petrillo <office@shadypines.example>',
                     'Alexander Yahnek <alex@example.com>'],
          threads=['thd:deposit'], projects=['prj:pit', 'prj:adult'],
          body='Bring the camera. Photograph every wall. Every. Wall.')
    event('evt:shift', 'cal:personal', 'Thanksgiving shift', '2026-11-26 06:00',
          '2026-11-26 12:00', location='Springfield Power Station, motor pool',
          threads=['thd:plant'], projects=['prj:job'],
          body='Bill: "if you could go ahead and work through Thanksgiving".\n\n'
               'Home by 12:30. Oma has the kitchen.')
    event('evt:lastday', 'cal:personal', 'Last day at the Power Station', '2026-11-27',
          '2026-11-28', allday=True, threads=['thd:plant'], projects=['prj:job'],
          body='Return the badge, the forklift keys and the stapler.')
    event('evt:suitcase', 'cal:personal', "Pick up Oma's suitcase", '2026-11-30 17:30',
          '2026-11-30 18:00', location='Shady Pines Apartments, office, 400 Pine Street',
          threads=['thd:suitcase'], projects=['prj:oma'], tags=['oma'],
          body='Office hours 9 to 6. Bring the card: $75 storage, "including labor".')
    event('evt:firstday', 'cal:personal', 'First day at Cogsworth', '2026-12-01 08:00',
          '2026-12-01 17:00', location='Cogsworth Classic Restoration, 12 Gear Street',
          projects=['prj:job'], body='Bring the good wrenches. Leave the stapler.')
    event('evt:pickup12v', 'cal:personal', "Diesel's pickup", '2026-12-05 13:00',
          '2026-12-05 14:00', location='Speedy Mart, 88 Depot Road, behind the car wash',
          linked='rec:pickup', threads=['thd:volt'], projects=['prj:volt'],
          body='Bring the multimeter and a 12-volt battery. Park in front, not behind.')
    event('evt:xmasparty', 'cal:personal', 'Cogsworth Christmas party', '2026-12-23 16:00',
          '2026-12-23 19:00', location='Cogsworth Classic Restoration, 12 Gear Street',
          attendees=['Rita Cogsworth <rita@cogsworth-restoration.example>'],
          projects=['prj:job'], body='Carburetor clock at 5. Record to beat: 46 minutes.')
    event('evt:roadtrip', 'cal:personal', 'Road trip to Scottsdale', '2027-01-15', '2027-01-18',
          allday=True, projects=['prj:volt'],
          body='Diesel drives. Gus has the motel. A charging stop every 250 miles.')
    event('evt:auction', 'cal:personal', 'Scottsdale Classic Car Auction', '2027-01-16 10:00',
          '2027-01-16 18:00', tz='America/Phoenix', location='Scottsdale, Arizona',
          body='Just looking.\n\n(Maya: "after Christmas". Gus: "so January 2nd".)')

    # -- Family ----------------------------------------------------------------
    event('evt:openhouse', 'cal:family', 'Open house — 22 Elm Street', '2026-08-09 14:00',
          '2026-08-09 15:00', status='cancelled', location='22 Elm Street, Springfield 12345',
          projects=['prj:pit'], body='Cancelled: Maya found 1313 Mockingbird Lane.')
    event('evt:adoption', 'cal:family', 'Pickles adoption', '2026-10-24 11:00',
          '2026-10-24 12:00', location='Springfield Animal Shelter, 3 Kennel Road',
          linked='doc:adoption', projects=['prj:lisa'], tags=['pickles'],
          body='Lisa picks. (Lisa has already picked. His name is Pickles.)')
    event('evt:vet', 'cal:family', "Vet: Pickles' first checkup", '2026-10-28 17:30',
          '2026-10-28 18:00', location='Springfield Vet Clinic, 9 Elm Street',
          linked='doc:vetinvoice', projects=['prj:lisa'], tags=['pickles'])
    event('evt:internet', 'cal:family', 'Internet install', '2026-10-30 08:00',
          '2026-10-30 17:00', location='1313 Mockingbird Lane, Springfield 12345',
          projects=['prj:pit'],
          body="They'll be there between 8 and 5.\n\nThey came at 4:55.")
    event('evt:moving', 'cal:family', 'Moving day', '2026-10-31', '2026-11-01', allday=True,
          threads=['thd:couch', 'thd:deposit'], projects=['prj:pit'],
          body="Halloween. Of course it's Halloween.")
    event('evt:movers', 'cal:family', 'Movers arrive', '2026-10-31 07:00', '2026-10-31 15:00',
          location='Shady Pines Apartments, Unit 4B, 400 Pine Street',
          threads=['thd:couch'], projects=['prj:pit'],
          body='Pivot! Movers, crew of 3. Ross is the crew lead.\n\n**DONUTS?**')
    event('evt:movers-conflict', 'cal:family', 'Movers arrive', '2026-10-31 08:00',
          '2026-10-31 15:00', location='Shady Pines Apartments, Unit 4B, 400 Pine Street',
          threads=['thd:couch'], projects=['prj:pit'], tags=['conflict'], pushed=True,
          body='Pivot! Movers, crew of 3. Ross is the crew lead.\n\n'
               'Bring donuts (3 dozen). Maya says 2. Maya is wrong.')
    event('evt:heartworm', 'cal:family', 'Heartworm pill — Pickles', '2026-11-01',
          '2026-11-02', allday=True, rrule=['RRULE:FREQ=MONTHLY;BYMONTHDAY=1'],
          projects=['prj:lisa'], tags=['pickles'],
          body='Hide it in cheese. He knows. Hide it anyway.')
    event('evt:soccer', 'cal:family', 'Lisa — soccer practice', '2026-09-01 16:30',
          '2026-09-01 18:00', tz='America/Chicago',
          rrule=['RRULE:FREQ=WEEKLY;BYDAY=TU,TH;UNTIL=' + f.rfc('2026-12-17 23:59:59') + 'Z',
                 f'EXDATE;TZID=America/Chicago:{f.rfc("2026-11-26 16:30")}'],
          location='Springfield Middle School, field 2', projects=['prj:lisa'],
          exceptions=[('2026-11-17 16:30', '2026-11-18 16:30', '2026-11-18 18:00')],
          body='Shin guards. Water. The left shoe (it is always the left shoe).')
    event('evt:lisabday', 'cal:family', "Lisa's birthday", '2026-11-07', '2026-11-08',
          allday=True, rrule=['RRULE:FREQ=YEARLY'], projects=['prj:lisa'],
          body='14! Pizza at Slice of Heaven. Call with Oma at noon.')
    event('evt:omacall', 'cal:family', 'Video call with Oma', '2026-11-07 19:00',
          '2026-11-07 19:30', tz='Europe/Berlin', projects=['prj:lisa'], tags=['oma'],
          body='Noon for us, 7 pm for Oma. She will still say "Guten Morgen".')
    event('evt:critters', 'cal:family', 'Critter Busters: attic', '2026-11-12 08:00',
          '2026-11-12 09:00', location='1313 Mockingbird Lane, Springfield 12345',
          linked='doc:crittersinvoice', threads=['thd:raccoon'], projects=['prj:pit'],
          body='Ray from Critter Busters. Lisa wants to watch. Lisa is not allowed in the attic.')
    event('evt:omalands', 'cal:family', 'Oma lands', '2026-11-24 15:40', '2026-11-24 16:30',
          location='Springfield Regional Airport, arrivals', projects=['prj:oma'], tags=['oma'],
          body="Bring the big car.\n\n(We don't have the big car anymore.)\n\n"
               "(Borrowed Diesel's.)")
    event('evt:thanks', 'cal:family', 'Thanksgiving', '2026-11-26', '2026-11-27', allday=True,
          body='Turkey: Alex. Not from Speedy Mart. (Maya)\n\nGoose: Oma. Oven: one.')
    event('evt:ross', 'cal:family', 'Ross fixes the couch', '2026-12-02 17:30',
          '2026-12-02 18:30', location='1313 Mockingbird Lane, Springfield 12345',
          threads=['thd:couch'], projects=['prj:pit'],
          body='Pivot! says Ross knows exactly what to do. That is what worries me.')
    event('evt:nikolaus', 'cal:family', 'Nikolaus', '2026-12-06', '2026-12-07', allday=True,
          projects=['prj:oma'], tags=['oma'],
          body='Boots out by the door the night before. Clean ones. (Oma)')
    event('evt:vet2', 'cal:family', 'Vet: Pickles vs. Nikolaus', '2026-12-07 17:30',
          '2026-12-07 18:15', location='Springfield Vet Clinic, 9 Elm Street',
          linked='doc:vetinvoice2', projects=['prj:lisa'], tags=['pickles'],
          body="He ate the chocolate out of Alex's boot. Not the boot.")
    event('evt:kindergarten', 'cal:family', 'Kindergarten Christmas party', '2026-12-11 15:00',
          '2026-12-11 16:30', location='Little Sprouts Kindergarten, 3 Daisy Lane',
          projects=['prj:oma'], tags=['oma'],
          body='Oma reads a story. Maya: "a short one, Mama".')
    event('evt:critters2', 'cal:family', 'Critter Busters: Herr Waschbär', '2026-12-15 08:00',
          '2026-12-15 09:00', location='1313 Mockingbird Lane, Springfield 12345',
          linked='doc:crittersinvoice2', threads=['thd:raccoon'], projects=['prj:pit'],
          body='Ray again. Oma wants to say goodbye to him. Him meaning the raccoon.')
    event('evt:heiligabend', 'cal:family', 'Heiligabend', '2026-12-24 18:00', '2026-12-24 21:00',
          projects=['prj:oma'], tags=['oma'], body="Presents, Oma's way. Candles: real.")
    event('evt:xmas', 'cal:family', 'Christmas morning', '2026-12-25 08:00', '2026-12-25 10:00',
          projects=['prj:oma'], body='Presents, our way. Lisa: "two christmases. no cap."')
    event('evt:afterxmas', 'cal:family', 'After Christmas', '2027-02-02', '2027-02-03',
          allday=True, projects=['prj:oma'], tags=['oma'], body='Lichtmess. Ask Oma.')
    event('evt:afterxmas-conflict', 'cal:family', 'After Christmas', '2026-12-26', '2026-12-27',
          allday=True, projects=['prj:oma'], tags=['oma', 'conflict'], pushed=True,
          body='Christmas is the 25th. The 26th is after.')
    event('evt:omaflies', 'cal:family', 'Oma flies home', '2027-01-02 11:05', '2027-01-02 12:00',
          location='Springfield Regional Airport, departures', threads=['thd:flight'],
          projects=['prj:oma'], tags=['oma'],
          body='HF 229 to Hamburg.\n\n~~Dec 5~~ snow. ~~Dec 17~~ strike. Jan 2: Gus was right.')

    # -- Summer with Oma 2027 (Family, made in the vault) ------------------------
    # Booked: the flights on one booking, Oma's, the hotel, the activities.
    # Held: the train. Not covered: the night of the 17th.
    chi, ber = 'America/Chicago', 'Europe/Berlin'
    summer = dict(projects=['prj:summer'], tags=['travel'], pushed=True)
    event('evt:hf229', 'cal:family', 'HF 229 Springfield → Frankfurt', '2027-07-08 18:05',
          '2027-07-09 09:20', tz=chi, end_tz=ber, location='Springfield Regional Airport',
          trip={'type': 'journey', 'by': 'flight', 'from': 'Springfield',
                'to': 'Frankfurt', 'booking': 'X7K2PL'},
          linked='eml:hanseconf', **summer,
          body='Overnight. Lisa has the window, Maya the aisle, Alex the middle seat.')
    event('evt:hf1104', 'cal:family', 'HF 1104 Frankfurt → Hamburg', '2027-07-09 10:15',
          '2027-07-09 11:20', tz=ber, location='Frankfurt Airport',
          trip={'type': 'journey', 'by': 'flight', 'from': 'Frankfurt', 'to': 'Hamburg',
                'booking': 'X7K2PL'},
          linked='eml:hanseconf', **summer,
          body='55 minutes to change, with passport control between.')
    event('evt:atoma', 'cal:family', "At Oma's", '2027-07-09', '2027-07-15', allday=True,
          location='Musterstraße 12, 20095 Hamburg', trip={'type': 'stay', 'place': 'Hamburg'},
          **summer, body="Lisa's room is Oma's sewing room. The cuckoo clock keeps Hamburg time "
                         "for once.")
    event('evt:wunderland', 'cal:family', 'Miniaturbahn Speicherstadt', '2027-07-10 10:30',
          '2027-07-10 13:30', tz=ber, location='Speicherstadt, Hamburg',
          trip={'type': 'activity', 'place': 'Hamburg'}, **summer,
          body='3 tickets. Lisa: the airport first. Alex: the cars.')
    event('evt:train', 'cal:family', 'Train Hamburg → Berlin', '2027-07-15', '2027-07-16',
          allday=True, status='tentative',
          trip={'type': 'journey', 'by': 'train', 'from': 'Hamburg', 'to': 'Berlin'},
          **summer, body='About 1 h 45 min. Morning, so the hotel is ready at three.')
    event('evt:spreeblick', 'cal:family', 'Hotel Spreeblick', '2027-07-15', '2027-07-17',
          allday=True, location='Spreeufer 7, 10178 Berlin',
          trip={'type': 'stay', 'place': 'Berlin'}, linked='eml:spreeblick', **summer,
          body='Check-in from 15:00. €428, paid on arrival.')
    event('evt:reichstag', 'cal:family', 'Reichstag dome', '2027-07-16 18:00',
          '2027-07-16 19:30', tz=ber, location='Platz der Republik 1, 11011 Berlin',
          trip={'type': 'activity', 'place': 'Berlin'}, **summer,
          body='Registered. Bring the passports. All of them.')
    event('evt:hf228', 'cal:family', 'HF 228 Berlin → Springfield', '2027-07-18 11:25',
          '2027-07-18 14:10', tz=ber, end_tz=chi, location='Berlin Airport',
          trip={'type': 'journey', 'by': 'flight', 'from': 'Berlin', 'to': 'Springfield',
                'booking': 'X7K2PL'},
          linked='eml:hanseconf', **summer, body="Oma's Christmas presents fly back with us.")

    # -- Isle Royale 2028: a reason to be in Duluth, a lane of its When ----------
    event('evt:folkfest', 'cal:family', 'Duluth folk festival', '2028-08-19', '2028-08-20',
          allday=True, location='Bayfront Park, Duluth',
          body='Maya: "If we are in Duluth anyway." Lisa: "We are not."')

    # -- Work (Alex's work calendar at Cogsworth) --------------------------------
    event('evt:off', 'cal:work', 'Off: Hamburg and Berlin', '2027-07-08', '2027-07-19',
          allday=True, status='tentative', trip={'work': 'off'}, projects=['prj:summer'],
          body='Asked Rita. Rita: "Bring me a carburetor from Hamburg."')
    event('evt:remote', 'cal:work', 'Working: the parts dealer in Hamburg', '2027-07-12',
          '2027-07-13', allday=True, trip={'work': 'remote'}, projects=['prj:summer'],
          body='Rita: "If you are in Hamburg anyway." A day of work, not of leave.')
    event('evt:shutdown', 'cal:work', 'Cogsworth closed', '2028-08-07', '2028-08-08',
          allday=True, trip={'work': 'off'},
          body='Rita: "One day a year the shop is quiet. Do not come in."')
    event('evt:inventory', 'cal:work', 'Working from home: the inventory', '2028-08-10',
          '2028-08-11', allday=True, trip={'work': 'remote'})
    event('evt:offsite', 'cal:work', 'Team offsite, Minneapolis', '2028-08-14', '2028-08-16',
          allday=True, body='Attendance is not optional. The donuts are.')

    # -- School (Lisa's account, read access) ------------------------------------
    event('evt:fair', 'cal:school', 'Science fair', '2026-10-22 18:00', '2026-10-22 20:00',
          location='Springfield Middle School, gym', projects=['prj:lisa'], tags=['school'],
          body='8th grade projects. Parents welcome.')
    event('evt:fieldtrip', 'cal:school', 'Field trip: Springfield Science Museum', '2026-10-29',
          '2026-10-30', allday=True, projects=['prj:lisa'], tags=['school'],
          body='Bus leaves 8:15. Signed permission slip required.')
    event('evt:ptc', 'cal:school', 'Parent-teacher conference', '2026-11-19 17:20',
          '2026-11-19 17:35', location='Springfield Middle School, room 204',
          projects=['prj:lisa'], tags=['school'],
          body="Mr. Keating, room 204.\n\nDON'T mention the volcano.")
    event('evt:exams', 'cal:school', 'Exams', '2026-12-14', '2026-12-19', allday=True,
          projects=['prj:lisa'], tags=['school'])
    event('evt:summer28', 'cal:school', 'Summer break', '2028-06-09', '2028-08-23', allday=True,
          tags=['school'], body='School starts Wednesday, August 23.')
    event('evt:winter', 'cal:school', 'Winter break', '2026-12-21', '2027-01-02', allday=True,
          tags=['school'])

    # -- Bin Day (imported .ics) -------------------------------------------------
    event('evt:bins', 'cal:bins', 'Bin day 🗑️', '2026-11-04 07:00', '2026-11-04 07:15',
          tz='America/Chicago', rrule=['RRULE:FREQ=WEEKLY;BYDAY=WE'],
          body='Bins out by 7. The raccoons know the schedule too.')
    event('evt:recycling', 'cal:bins', 'Recycling ♻️', '2026-11-04 07:00', '2026-11-04 07:15',
          tz='America/Chicago', rrule=['RRULE:FREQ=WEEKLY;INTERVAL=2;BYDAY=WE'],
          body='52 moving boxes. Flatten them first.')
