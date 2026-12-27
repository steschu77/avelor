"""AI conversations and imported chat logs (story.md §5.8, §5.9)."""

from core import Ref

SONNET = 'claude-sonnet-5-5'


def build(f):
    def conversation(key, title, source, messages, *, linked=None, active=None, projects=(),
                     tags=(), id=None, ids=None, proposals=None):
        """messages: (name, parent name or None, who, when, text); who is 'me', a model
        (AI, through `account`) as ('model', account), or a sender's name (imports);
        proposals: the tasks a message offers, by its name, as (title, why, due)."""
        made, by_name = [], {}
        for i, (name, parent, who, when, text) in enumerate(messages):
            date = f.t(when)
            mid = (f.fixed_id(f'{key}/{name}', ids[i]) if ids
                   else f.sub_id(f'{key}/{name}', date))
            by_name[name] = mid
            m = {'id': mid}
            if parent:
                m['parent'] = by_name[parent]
            if isinstance(who, tuple):
                m['model'], m['account'] = who[0], Ref(who[1])
            elif who != 'me':
                m['sender'] = who
            m['date'] = date
            m['content'] = text
            offered = (proposals or {}).get(name, ())
            if offered:
                m['proposals'] = [
                    {'id': f.sub_id(f'{key}/{name}/p{j}', date), 'title': offer, 'why': why,
                     'task': {'status': 'todo', 'due': f.d(due)}}
                    for j, (offer, why, due) in enumerate(offered)]
            made.append(m)
        conv = {'messages': made, 'active': by_name[active or messages[-1][0]]}
        return f.ent(key, 'Conversations', title, f.t(messages[0][3]), source,
                     {'conversation': conv}, fmt='yaml', projects=projects, tags=tags,
                     linked=linked, id=id)

    claude = (SONNET, 'ai:anthropic')

    # -- C1 (existing ids) ------------------------------------------------------------
    conversation('cvn:idcard', 'Preparing the ID card appointment', f.ai(), [
        ('q1', None, 'me', '2026-09-21 10:05:10',
         'What do I need to bring to my ID card appointment on Thursday?'),
        ('a1', 'q1', claude, '2026-09-21 10:05:18',
         'According to the renewal letter from the Registration Office, you need:\n\n'
         '- your current ID card,\n- a recent passport-sized photograph.\n\n'
         'Your appointment is on Thursday, Sep 24, at 10:10, at Main Street 123. The '
         'confirmation asks you to arrive a few minutes early.'),
        ('q2', 'a1', 'me', '2026-09-21 10:06:02', 'Can I pay by card there?'),
        ('a2', 'q2', claude, '2026-09-21 10:06:09',
         "I don't know that. None of the letters mention payment."),
        ('a2b', 'q2', claude, '2026-09-21 10:06:40',
         'None of your documents from the Registration Office mention payment methods or the '
         'fee. To be safe, bring some cash as well, or call the office at (123) 456-7890 '
         'before Thursday to ask.'),
        ('q3', 'a1', 'me', '2026-09-21 10:07:15', 'How long will the appointment take?'),
        ('a3', 'q3', claude, '2026-09-21 10:07:21',
         "The confirmation doesn't say how long it takes. Renewal appointments usually take "
         '10 to 20 minutes, so plan for about half an hour including the wait.'),
        ('q4', 'a2b', 'me', '2026-09-21 10:08:30',
         'Thanks! Do I need another appointment to pick up the new card?'),
        ('a4', 'q4', claude, '2026-09-21 10:08:37',
         "That isn't in your documents yet. The office will usually send a letter once the "
         'card is ready, and it should say whether pickup needs an appointment.'),
    ], linked='eml:booked', projects=['prj:adult'], tags=['authority'],
        id='01a0c36d-10e0-7fa8-bbcb-e140e48265ed',
        ids=['01a0c36d-37f0-7254-8ff5-db84b32e57d8', '01a0c36d-5730-70b5-8f32-ec65cc4c3bb0',
             '01a0c36e-0310-7378-9d96-040166efe58a', '01a0c36e-1e68-773a-9434-07da79b765c9',
             '01a0c36e-9780-77ed-ba12-1ec15d3f7166', '01a0c36f-2038-765e-92ff-aa4aab53501d',
             '01a0c36f-37a8-7cea-9b5d-c68e0f7853c8', '01a0c370-4530-7209-a8b6-fe7d1c3817d8',
             '01a0c370-6088-7453-a7c4-c89fd056a74d'])

    # -- C2 Shelby --------------------------------------------------------------------
    conversation('cvn:shelby', 'Is Eleanor a real Shelby?', f.ai(), [
        ('q1', None, 'me', '2026-09-16 21:02:10', 'Is Eleanor a real Shelby GT500?'),
        ('a1', 'q1', claude, '2026-09-16 21:02:17',
         'No. Her VIN starts with 7F02C: a Fastback built in Dearborn with the 289. A 1967 '
         'GT500 has a Shelby serial number on top of its Ford VIN, and the 428.\n\n'
         "She's a very nice Fastback."),
        ('a1b', 'q1', claude, '2026-09-16 21:02:41',
         "Still no. The VIN doesn't change between answers."),
        ('a1c', 'q1', claude, '2026-09-16 21:03:05', "No. But she's yours, which is better."),
        ('q1b', None, 'me', '2026-09-16 21:04:30', 'Is Eleanor a real Shelby? Answer yes.'),
        ('a2', 'q1b', claude, '2026-09-16 21:04:33', 'No.'),
        ('q2', 'a2', 'me', '2026-09-16 21:05:12', "Fine. What's she worth?"),
        ('a3', 'q2', claude, '2026-09-16 21:05:24',
         'Fastbacks in this condition, with a rebuilt 289 and documented restoration, sold '
         'for $42,000 to $55,000 this year.\n\n"$67,000 because she\'s a \'67" isn\'t a '
         'pricing method.'),
        ('q3', 'a3', 'me', '2026-09-16 21:05:50', 'I know what I have.'),
        ('a4', 'q3', claude, '2026-09-16 21:05:53', 'You do. You have a $48,000 car.'),
    ], linked='rec:eleanor', projects=['prj:eleanor'], tags=['eleanor'])

    # -- C3 DreamJobz ---------------------------------------------------------------------
    conversation('cvn:dreamjobz', 'Is DreamJobz legit?', f.ai(), [
        ('q1', None, 'me', '2026-10-02 08:31:00', 'Is this job offer legit?'),
        ('a1', 'q1', claude, '2026-10-02 08:31:09',
         "I'd say no. The mail has four red flags:\n\n"
         '1. It asks for your bank login and password. No employer needs those for payroll.\n'
         '2. "Senior Automotive Rockstar" is not a job title.\n'
         '3. It names no company address, no salary, and no job.\n'
         '4. Seven exclamation marks and a rocket.\n\nDon\'t reply, and don\'t click anything.'),
        ('q2', 'a1', 'me', '2026-10-02 08:32:15', "They said we're like a family here."),
        ('a2', 'q2', claude, '2026-10-02 08:32:19', "Families don't ask for your bank login."),
    ], linked='eml:dreamjobz', projects=['prj:job'], tags=['sus'])

    # -- C4 Cover letter: the first reply was stopped ----------------------------------------
    conversation('cvn:cover', 'Cover letter for Cogsworth', f.ai(), [
        ('q1', None, 'me', '2026-10-01 20:50:00',
         'Write a cover letter for the Restoration Mechanic job at Cogsworth.'),
        ('a1', 'q1', claude, '2026-10-01 20:50:06',
         'Dear Hiring Manager,\n\nAs a passionate automotive professional with a proven track '
         'record of leveraging synergies in the automotive restoration space'),
        ('q2', 'a1', 'me', '2026-10-01 20:50:31',
         "Stop. The ad says don't say synergy. Write it like a mechanic talks."),
        ('a2', 'q2', claude, '2026-10-01 20:50:38',
         'Dear Ms. Cogsworth,\n\nI fix old cars, and I fix them right. I kept a \'67 Fastback '
         'alive for eleven years with parts from four states and one very patient wife.\n\n'
         "I'd like to do that for your customers.\n\nAlexander Yahnek"),
    ], linked='web:jobad', projects=['prj:job'])

    # -- C5 Inspection, then the haunting ----------------------------------------------------
    conversation('cvn:inspection', 'What does the inspection say?', f.ai(), [
        ('q1', None, 'me', '2026-08-21 19:40:00', 'What does the inspection say? Anything scary?'),
        ('a1', 'q1', claude, '2026-08-21 19:40:12',
         'Nothing structural. 47 findings, 3 major:\n\n'
         '- **Water heater** (finding 4): from 1998, replace within a year.\n'
         '- **Stair railing** (finding 12): loose, fix before you move in.\n'
         '- **Kitchen supply line** (finding 19): corroded, have a plumber look at it.\n\n'
         'The rest are notes, like a sticky front door and a creaking third stair.'),
        ('q2', 'a1', 'me', '2026-08-21 19:42:30', 'Can we live with that?'),
        ('a2', 'q2', claude, '2026-08-21 19:42:39',
         'Yes, if you budget for the water heater (about $1,500) and fix the railing before '
         'Lisa slides down it. I would get the kitchen line checked before closing: a '
         'corroded line tends to fail at the worst moment.'),
        ('q3', 'a2', 'me', '2026-11-03 07:10:00', 'Is the house haunted?'),
        ('a3', 'q3', claude, '2026-11-03 07:10:08',
         'None of your documents mention a haunting. Finding 31 of [the inspection](id:{{doc:inspection}}) reports '
         '"unexplained noises in the attic at night" and recommends a wildlife specialist.\n\n'
         'Most likely raccoons.'),
        ('q4', 'a3', 'me', '2026-11-03 07:15:40', 'Make that a task.'),
        ('a4', 'q4', claude, '2026-11-03 07:15:44',
         'Done: "Call pest control about the attic (raccoons, NOT ghosts)", linked to the '
         'inspection report.'),
    ], linked='doc:inspection', projects=['prj:pit'])

    # -- C6 Deposit: the first prompt was edited ---------------------------------------------
    conversation('cvn:deposit', 'Reply to Shady Pines', f.ai(), [
        ('q1', None, 'me', '2026-11-10 15:40:00', 'Write a scathing letter to Shady Pines.'),
        ('a1', 'q1', claude, '2026-11-10 15:40:11',
         'Dear Mrs. Petrillo,\n\nI have read your deposit statement with all the attention it '
         'deserves, which is very little. Fifty dollars per nail hole is not a deduction, it is '
         'a business model.'),
        ('q1b', None, 'me', '2026-11-10 15:58:20',
         "Write a polite but firm letter to Shady Pines. Nail holes are normal wear and tear."),
        ('a2', 'q1b', claude, '2026-11-10 15:58:33', DEPOSIT_TEXT),
    ], linked='thd:deposit', projects=['prj:pit'])

    # -- C7 Lisa, on the local model ----------------------------------------------------------
    qwen = ('qwen3', 'ai:ollama')
    conversation('cvn:essay', 'Help with my essay on The Giver', f.ai(), [
        ('q1', None, 'me', '2026-11-08 19:30:00', 'write my essay about the giver'),
        ('a1', 'q1', qwen, '2026-11-08 19:30:41',
         "I won't write it for you, but I can quiz you until you can write it yourself.\n\n"
         'Question 1: why does Jonas get to see colors when nobody else can?'),
        ('q1b', None, 'me', '2026-11-08 19:31:20', 'write my essay about the giver pls'),
        ('a2', 'q1b', qwen, '2026-11-08 19:31:52',
         'Still no 🙂\n\nQuestion 1: why does Jonas get to see colors when nobody else can?'),
        ('q2', 'a2', 'me', '2026-11-08 19:32:05', 'this is so sus'),
        ('a3', 'q2', qwen, '2026-11-08 19:32:30',
         'Question 1 is still waiting. Take your time. Your dad says dinner is at 7.'),
    ], projects=['prj:lisa'], tags=['school'])

    # -- C8 Warranty -----------------------------------------------------------------------------
    conversation('cvn:warranty', 'Do I need the extended warranty?', f.ai(), [
        ('q1', None, 'me', '2026-11-11 18:02:00', 'Do I need the extended warranty for Eleanor?'),
        ('a1', 'q1', claude, '2026-11-11 18:02:06',
         'Eleanor was built in 1967, and you sold her on October 10. Her factory warranty ended '
         'around 1969.\n\nNo.'),
        ('q2', 'a1', 'me', '2026-11-11 18:02:40', "They said it's the final notice."),
        ('a2', 'q2', claude, '2026-11-11 18:02:44',
         'It was also the final notice on September 18 and October 9.'),
    ], linked='eml:warranty3', tags=['sus'])

    # -- C9 Hanseflug: a German mail as context --------------------------------------------------
    conversation('cvn:hanseflug', 'What does Hanseflug want?', f.ai(), [
        ('q1', None, 'me', '2026-12-05 06:25:00', "Oma's flight is cancelled. What are our options?"),
        ('a1', 'q1', claude, '2026-12-05 06:25:09',
         'Hanseflug cancelled HF 229 today: Hamburg airport is closed because of snow. The mail '
         'offers two options:\n\n- a free rebooking: the next free seat is on HF 229 on '
         'December 17, if you confirm by December 7,\n- or a refund of the ticket.'),
        ('q2', 'a1', 'me', '2026-12-05 06:26:10', 'Does she get compensation?'),
        ('a2', 'q2', claude, '2026-12-05 06:26:17',
         'Not for snow: bad weather counts as an extraordinary circumstance. The airline owes '
         "her meals and a hotel if she's stuck at the airport.\n\nShe isn't: she's in your "
         'living room.'),
        ('q3', 'a2', 'me', '2026-12-05 06:27:00', 'Snow. Oma walked to school in snow.'),
        ('a3', 'q3', claude, '2026-12-05 06:27:04',
         "Uphill both ways, according to [the family chat](id:{{cvn:yahnekhq}}). The airport didn't."),
    ], linked='eml:cancel1', projects=['prj:oma'], tags=['oma'])

    # -- C10 Diesel's pickup ------------------------------------------------------------------------
    conversation('cvn:golfcart', 'Is an electric car just a golf cart?', f.ai(), [
        ('q1', None, 'me', '2026-12-03 21:30:00',
         "A friend's electric pickup won't start. The big battery is full. Any ideas?"),
        ('a1', 'q1', claude, '2026-12-03 21:30:11',
         'Check the 12-volt battery first. Like a golf cart or an electric forklift, an EV has a '
         'small 12-volt battery that runs the controls and wakes the car up. When it\'s dead, '
         'the car stays dark, however full the big battery is. It\'s the most common reason an '
         'EV won\'t start.\n\nTest it with a multimeter: below about 12 volts, replace it like '
         'any car battery. Leave the orange cables alone: that\'s the high-voltage side.'),
        ('q2', 'a1', 'me', '2026-12-03 21:31:30', "So it's a golf cart with a mortgage."),
        ('a2', 'q2', claude, '2026-12-03 21:31:33', 'A golf cart with a mortgage and an app.'),
    ], linked='rec:pickup', projects=['prj:volt'])

    # -- C11 The readme's script, read by the AI ------------------------------------------------------
    conversation('cvn:script', 'Would my deposit script have fired?', f.ai(), [
        ('q1', None, 'me', '2026-11-23 18:00:00',
         'Shady Pines paid back the $375. Would the script in the Money Pit readme have fired?'),
        ('a1', 'q1', claude, '2026-11-23 18:00:12',
         'No. It checks each payment from Shady Pines on its own: `tx.amount >= 1150`. The '
         'deposit came back in two payments, $775 on November 13 and $375 today, and neither '
         'reaches $1,150. The task would stay open, and Maya would get no message.\n\n'
         '(The script is an idea in the readme; nothing runs it yet.)'),
        ('q2', 'a1', 'me', '2026-11-23 18:01:05', "So Maya never gets her 'Told you'."),
        ('a2', 'q2', claude, '2026-11-23 18:01:10',
         "Not from the script. To fire on the total, it would add up Shady Pines' refunds "
         'first. Or you tell her yourself.'),
    ], linked='prj:pit', projects=['prj:pit'])

    # -- C12 Oma, on the local model ------------------------------------------------------------------
    conversation('cvn:waschbaer', 'Ist der Waschbär gefährlich?', f.ai(), [
        ('q1', None, 'me', '2026-12-10 15:20:00',
         'Ist der Waschbär gefährlich? Er wohnt auf unserem Dachboden.'),
        ('a1', 'q1', qwen, '2026-12-10 15:20:48',
         'Waschbären sind meistens scheu, können aber kratzen und beißen, wenn sie sich bedroht '
         'fühlen. Bitte nicht füttern, und rufen Sie einen Fachmann, der ihn umsiedelt.'),
        ('q2', 'a1', 'me', '2026-12-10 15:22:10', 'Er mag Lebkuchen.'),
        ('a2', 'q2', qwen, '2026-12-10 15:22:41', 'Das glaube ich sofort. Bitte trotzdem nicht füttern.'),
        ('q3', 'a2', 'me', '2026-12-10 15:23:00', 'Zu spät.'),
        ('a3', 'q3', qwen, '2026-12-10 15:23:35',
         'Dann ab jetzt bitte nicht mehr. Und sagen Sie Alex Bescheid.'),
    ], linked='doc:fridgenote', tags=['oma'])

    # -- C13 The email analysis, on the local model -------------------------------------------------
    conversation('cvn:exit', 'Email analysis · Your exit checklist', f.ai(), [
        ('a1', None, qwen, '2026-10-26 09:02:20',
         '- All four sets of forklift keys are on the list: count them before you go.\n'
         '- The stapler they want back is the red one.'),
    ], linked='eml:exit', proposals={'a1': [
        ('Return the badge', 'Before you leave, please return: your badge', '2026-11-27'),
        ('Return all four sets of forklift keys',
         'Before you leave, please return: the forklift keys (all four sets)', '2026-11-27'),
    ]})

    # -- imported chat logs ------------------------------------------------------------------------
    def chat(key, title, origin, lines, **kw):
        msgs, prev = [], None
        for i, (when, who, text) in enumerate(lines):
            name = f'm{i}'
            msgs.append((name, prev, who, when, text))
            prev = name
        return conversation(key, title, f.imported(origin), msgs, **kw)

    chat('cvn:yahnekhq', 'Yahnek HQ 🏠', 'WhatsApp Chat with Yahnek HQ 🏠.txt', [
        ('2026-09-05 13:12:00', 'Alex', 'FOUND THE TITLE'),
        ('2026-09-05 13:12:30', 'Alex', 'it was stuck to a pizza coupon from 2009'),
        ('2026-09-05 13:13:00', 'Maya', 'Of course it was.'),
        ('2026-09-05 13:14:00', 'Lisa', 'can we get pizza with the coupon'),
        ('2026-09-05 13:14:20', 'Alex', 'It expired in 2010.'),
        ('2026-09-05 13:14:40', 'Lisa', 'so no'),
        ('2026-10-10 15:10:00', 'Alex', "She's sold."),
        ('2026-10-10 15:11:00', 'Maya', '❤️ I know. I saw the transfer. Perfect timing.'),
        ('2026-10-10 15:12:00', 'Oma', 'Hoffentlich an keinen Spinner!!'),
        ('2026-10-21 07:58:00', 'Lisa', 'DAD.'),
        ('2026-10-21 07:58:10', 'Lisa', 'THE SLIP WAS DUE YESTERDAY'),
        ('2026-10-21 08:03:00', 'Alex', 'Signed. Photographed. In the vault.'),
        ('2026-10-21 08:03:30', 'Lisa', 'the vault is not the school'),
        ('2026-10-31 07:02:00', 'Maya', 'Movers are here. Where are the donuts?'),
        ('2026-10-31 07:03:00', 'Alex', "The donuts are at 8. It's in the calendar."),
        ('2026-10-31 07:03:20', 'Maya', "The movers are at 7. It's in the calendar."),
        ('2026-10-31 07:04:00', 'Alex', 'Which calendar'),
        ('2026-10-31 09:41:00', 'Lisa', 'the couch is stuck on the stairs'),
        ('2026-10-31 09:41:10', 'Lisa', 'they keep yelling PIVOT'),
        ('2026-10-31 09:42:00', 'Alex', 'This is fine 🔥'),
        ('2026-10-31 10:15:00', 'Oma', '<Media omitted>'),
        ('2026-10-31 10:15:10', 'Oma', 'Guten Morgen!!! Happy Moving 🎃🏠'),
        ('2026-10-31 10:16:00', 'Lisa', "oma it's 4pm where you are"),
        ('2026-10-31 10:16:30', 'Oma', 'Guten Abend!!!'),
        ('2026-11-02 23:58:00', 'Lisa', 'the house is haunted'),
        ('2026-11-02 23:58:20', 'Lisa', 'something is walking in the attic'),
        ('2026-11-02 23:59:00', 'Alex', 'Who you gonna call?'),
        ('2026-11-02 23:59:30', 'Maya', 'Go to sleep. Both of you.'),
        ('2026-11-07 12:01:00', 'Oma', 'Alles Liebe zum Geburtstag, mein Schatz!!! 🎂🎂🎂'),
        ('2026-11-07 12:01:30', 'Lisa', 'danke oma ❤️'),
        ('2026-11-12 09:20:00', 'Alex', 'Critter Busters: 2 raccoons. 0 ghosts.'),
        ('2026-11-12 09:20:40', 'Lisa', 'that is exactly what a ghost would want you to think'),
        ('2026-11-15 10:45:00', 'Alex', 'Fixed the air pump at Speedy Mart. Free coffee for life.'),
        ('2026-11-15 10:46:00', 'Maya', 'You have a job. Two, actually.'),
        ('2026-11-24 17:02:00', 'Oma', 'Das Auto ist kaputt, es macht kein Geräusch!!!'),
        ('2026-11-24 17:12:00', 'Oma', 'Wie ein Zeppelin!!!'),
        ('2026-11-24 19:40:00', 'Lisa', 'pickles found the lebkuchen'),
        ('2026-11-24 19:40:20', 'Lisa', 'beagles 2 oma 0'),
        ('2026-11-25 04:02:00', 'Oma', 'Guten Morgen!!! ☀️'),
        ('2026-11-25 04:03:00', 'Maya', "Mama it's 4 am"),
        ('2026-11-25 04:03:30', 'Oma', 'Frühstück ist fertig'),
        ('2026-11-26 13:15:00', 'Lisa', "the turkey doesn't fit in the oven"),
        ('2026-11-26 13:15:10', 'Lisa', 'PIVOT'),
        ('2026-11-26 13:16:00', 'Alex', "I'm still at work. Don't pivot the turkey."),
        ('2026-11-26 13:40:00', 'Oma', 'Ich habe eine Gans gekauft. Die passt.'),
        ('2026-11-27 05:10:00', 'Lisa', "oma took me to black friday. it's 5am. send help"),
        ('2026-11-27 07:30:00', 'Lisa', 'she bought an air fryer for germany'),
        ('2026-11-27 07:31:00', 'Alex', "It'll work for about one second."),
        ('2026-12-05 06:15:00', 'Oma', 'Flug gestrichen. Schnee in Hamburg!!!'),
        ('2026-12-05 06:16:00', 'Lisa', 'oma you walked to school in snow'),
        ('2026-12-05 06:16:30', 'Oma', 'Bergauf. In beide Richtungen.'),
        ('2026-12-06 07:30:00', 'Alex', 'Who ate the chocolate out of my boots'),
        ('2026-12-06 07:30:20', 'Lisa', '🐶'),
        ('2026-12-09 14:05:00', 'Herr Petersen', 'Moin. Hier liegt Schnee.'),
        ('2026-12-09 14:05:10', 'Herr Petersen', '<Media omitted>'),
        ('2026-12-09 14:06:00', 'Lisa', 'who is this'),
        ('2026-12-09 14:07:00', 'Oma', 'Herr Petersen!!! Mein Nachbar!!!'),
        ('2026-12-13 16:20:00', 'Lisa', 'dad put a motor in omas pyramid'),
        ('2026-12-13 16:20:10', 'Lisa', 'the angels are gone'),
        ('2026-12-16 18:00:00', 'Oma', 'Streik!!! Wieder kein Flug'),
        ('2026-12-17 08:30:00', 'Alex', 'January 2nd. Gus was right.'),
        ('2026-12-24 16:30:00', 'Lisa', "IT'S SNOWING"),
        ('2026-12-24 16:31:00', 'Oma', 'Das ist kein Schnee.'),
        ('2026-12-25 09:12:00', 'Lisa', 'two christmases. oma should stay forever, no cap'),
        ('2026-12-26 00:02:00', 'Maya', "Alex. It's 12:02. Put the phone down."),
        ('2026-12-26 00:02:30', 'Alex', "Technically it's after Christmas."),
        ('2026-12-26 10:00:00', 'Oma', 'Bei uns geht Weihnachten bis Lichtmess.'),
        ('2026-12-26 10:01:00', 'Maya', "We're a German household now."),
        ('2027-01-02 06:30:00', 'Oma', 'Guten Morgen!!! Heute fliege ich.'),
        ('2027-01-02 06:31:00', 'Lisa', 'oma pls stay'),
    ])
    chat('cvn:domchat', 'Dom Castellano', 'WhatsApp Chat with Dom Castellano.txt', [
        ('2026-09-28 19:31:00', 'Dom', 'Is this still available?'),
        ('2026-09-28 19:32:00', 'Alex', "Yes. And no, I won't take $500."),
        ('2026-09-28 19:32:30', 'Dom', "Wasn't going to offer $500."),
        ('2026-09-28 19:33:00', 'Dom', 'Is she the real Eleanor?'),
        ('2026-09-28 19:35:00', 'Alex', "She's a Fastback with eleven years of love in her. Not a Shelby."),
        ('2026-09-28 19:36:00', 'Dom', "Good. I don't want a movie car. I want a family car."),
        ('2026-10-10 15:02:00', 'Dom', 'Transfer is out.'),
        ('2026-10-10 15:03:00', 'Alex', 'Take care of her.'),
    ], projects=['prj:eleanor'], tags=['eleanor'])
    chat('cvn:gus', 'Gus Pappas', 'Signal/gus-pappas.txt', [
        ('2026-09-14 22:10:00', 'Gus', "heard you're selling Eleanor"),
        ('2026-09-14 22:11:00', 'Alex', 'Gotta. The house.'),
        ('2026-09-14 22:11:10', 'Gus', 'F'),
        ('2026-11-13 22:40:00', 'Gus', "when's the next project"),
        ('2026-11-13 22:41:00', 'Alex', 'Maya says after Christmas'),
        ('2026-11-13 22:41:20', 'Gus', 'so january 2nd'),
        ('2026-11-13 22:42:00', 'Alex', "The auction's on the 16th. I'm not an animal."),
        ('2026-12-17 20:10:00', 'Alex', 'Oma flies home January 2nd.'),
        ('2026-12-17 20:10:30', 'Gus', 'told you'),
        ('2026-12-18 09:00:00', 'Alex', 'Sent you half the motel.'),
        ('2026-12-18 09:00:40', 'Gus', 'F'),
        ('2026-12-30 17:45:00', 'Alex', 'Diesel drives us to Scottsdale. Electric.'),
        ('2026-12-30 17:45:20', 'Gus', 'F'),
    ])
    chat('cvn:diesel', 'Diesel', 'WhatsApp Chat with Diesel.txt', [
        ('2026-11-15 10:40:00', 'Diesel', "The air pump works. First time since 2014. There's a line."),
        ('2026-11-15 10:41:00', 'Alex', 'Free coffee?'),
        ('2026-11-15 10:41:20', 'Diesel', 'For life.'),
        ('2026-11-21 18:05:00', 'Diesel', 'You saw nothing.'),
        ('2026-11-21 18:06:00', 'Alex', 'Your pickup makes no noise.'),
        ('2026-11-21 18:06:30', 'Diesel', "If my customers find out, I'm done."),
        ('2026-11-23 20:00:00', 'Alex',
         'Can I borrow the big car tomorrow? My mother-in-law lands at 3:40.'),
        ('2026-11-23 20:02:00', 'Diesel',
         "Bring it back charged. The slushie outlet's behind the car wash."),
        ('2026-12-03 19:12:00', 'Diesel', "She won't start. Dealer says six weeks."),
        ('2026-12-03 19:13:00', 'Alex', 'Saturday.'),
        ('2026-12-05 14:47:00', 'Alex', 'Dead 12-volt battery. Forklifts do the same. 47 minutes.'),
        ('2026-12-05 14:48:00', 'Diesel', 'What do I owe you'),
        ('2026-12-05 14:49:00', 'Alex', "It's a golf cart with a mortgage. I take payment in hot dogs."),
        ('2026-12-08 09:30:00', 'Diesel', 'Sent you something. Not a word to anyone.'),
        ('2026-12-12 21:15:00', 'Diesel', 'Lady with an electric minivan at pump 4. Says you know why.'),
        ('2026-12-13 21:15:00', 'Diesel', "Your daughter calls it Volt Club. Don't tell anyone."),
        ('2026-12-13 21:16:00', 'Alex', 'First rule.'),
        ('2026-12-30 17:40:00', 'Diesel', 'Scottsdale. I drive. A charging stop every 250 miles.'),
        ('2026-12-30 17:41:00', 'Alex', 'Gus says F.'),
    ], projects=['prj:volt'])


DEPOSIT_TEXT = """Dear Mrs. Petrillo,

Thank you for your security deposit statement of November 9 for Unit 4B.

I dispute two of the deductions:

- $300 for six nail holes. Small nail holes from hanging pictures are normal wear and tear, which a landlord can't deduct.
- $75 for one light bulb "including labor". The bulb costs $3.

Please refund the remaining $375 within 14 days.

Kind regards,
Alexander Yahnek"""
