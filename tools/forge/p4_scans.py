"""Scans from the Shoebox and Downloads watches, and the two existing
letters (story.md §5.10)."""

from core import ContactLink, Ref
from pdf import pdf


def build(f):
    def scan(key, watch, origin, title, when, genre, body, *, threads=(), sender=None,
             recipient=None, author=None, linked=None, topics=(), tags=(), id=None,
             readonly=False, document=True, bill=None, **kw):
        """bill: what it asks for, as (amount, number or None, due day or None)."""
        roles = {}
        if document:
            doc = {}
            if genre:
                doc['type'] = genre
            if author:
                doc['author'] = author
            roles['document'] = doc
        if threads or sender or recipient:
            msg = {}
            if threads:
                msg['threads'] = [Ref(t) for t in threads]
            if sender:
                msg['sender'] = sender
            if recipient:
                msg['recipient'] = recipient
            roles['message'] = msg
        if bill:
            amount, number, due = bill
            roles['bill'] = {**({'number': number} if number else {}), 'amount': amount,
                             **({'due': f.d(due)} if due else {})}
        return f.ent(key, 'Scans', title, f.t(when), f.scan(watch, origin), roles, body,
                     topics=topics, tags=tags, linked=linked, id=id, readonly=readonly, **kw)

    alex, shady, critters = (ContactLink(f'cnt:{c}') for c in ('alex', 'shady', 'critters'))
    pivot, plumbing = ContactLink('cnt:pivot'), ContactLink('cnt:plumbing')

    sb, dl = 'watch:shoebox', 'watch:downloads'

    # -- the two existing letters (scanned before the watch existed) ---------------
    scan('msg:idletter', None, ['scan_20260827T133609.jpg'], 'ID Card Renewal',
         '2026-08-27 13:36:09', None, ID_LETTER, threads=['thd:id'],
         sender='Registration Office Springfield', topics=['tpc:adult'], tags=['authority'],
         id='01a0436f-672c-7256-bc69-275a720bc1cf', document=False)
    scan('msg:pickup', None, ['scan_20261002T121045.jpg'], 'ID Card Pickup',
         '2026-10-02 12:12:20', None, PICKUP_LETTER, threads=['thd:id'],
         sender='Registration Office Springfield', topics=['tpc:adult'], tags=['authority'],
         id='01a0b9c0-9cf7-7894-bfba-8af0d992ccdd', document=False)

    # -- Shoebox Day, Sep 5 -------------------------------------------------------
    scan('msg:lease', sb, ['IMG_0412.jpg', 'IMG_0413.jpg', 'IMG_0414.jpg'],
         'Lease termination confirmation', '2026-08-28 09:00', 'letter', LEASE,
         threads=['thd:deposit'], sender=shady, recipient=alex, linked='doc:lease',
         topics=['tpc:pit', 'tpc:adult'])
    scan('doc:title', sb, ['IMG_0420.jpg'], 'Certificate of Title — 1967 Ford Mustang',
         '2015-06-20 10:00', 'certificate', TITLE, topics=['tpc:eleanor', 'tpc:resto', 'tpc:car'],
         tags=['eleanor'])
    scan('doc:coupon', sb, ['IMG_0421.jpg'], 'Two large pizzas for $9.99', '2009-03-01 12:00',
         'coupon', 'TWO LARGE PIZZAS FOR $9.99\n\nAny toppings. Pickup only.\n\n'
         'Valid until 12/31/2010. One coupon per order.', tags=['receipt'])
    scan('doc:toaster', sb, ['IMG_0425.jpg'], 'Toaster warranty card', '2016-02-11 12:00',
         'warranty', 'WARRANTY CARD\n\nModel: 2-slice toaster, chrome\n\nWarranty: 2 years from '
         'the date of purchase. Keep this card.\n\n(We no longer own this toaster.)')
    scan('doc:donutreceipt', sb, ['IMG_0433.jpg'], 'Big Dough Donuts receipt',
         '2026-08-30 08:12', 'receipt',
         'BIG DOUGH DONUTS  \n44 Main Street, Springfield\n\n| Item | Price |\n| --- | --- |\n'
         '| 6 glazed | $7.20 |\n| Coffee, large | $2.40 |\n| **Total** | **$9.60** |\n\n'
         'Thank you! Dough-n\'t be a stranger.', tags=['receipt'])
    scan('doc:omaletter', sb, ['IMG_0440.jpg', 'IMG_0441.jpg'], 'Liebe Familie',
         '2026-08-20 16:00', 'letter', OMA_LETTER, author='Ingrid Brenner',
         sender=ContactLink('cnt:oma'), tags=['oma'])
    scan('doc:fortune', sb, ['IMG_0450.jpg'], 'What you seek is in a box', '2026-09-05 13:40',
         'note', 'What you seek is in a box.\n\nLucky numbers: 19, 67, 289')
    scan('doc:important', sb, ['IMG_0457.jpg'], 'IMPORTANT??', '2026-09-05 13:52', 'note',
         'IMPORTANT??')
    scan('doc:drawing', sb, ['IMG_4471.jpg'], 'NURS MAYA IS NISE', '2026-09-05 13:55',
         'drawing', 'NURS MAYA IS NISE\n\n(a drawing: Maya, a bandage, a very large sun)\n\n'
         '— Emma, 4, Little Sprouts Kindergarten')

    # -- later photos --------------------------------------------------------------
    scan('doc:slip', sb, ['IMG_0502.jpg'], 'Permission slip: Springfield Science Museum',
         '2026-10-19 19:30', 'form',
         'SPRINGFIELD MIDDLE SCHOOL, 8B\n\nField trip to the Springfield Science Museum, '
         'Thursday, October 29.\n\nI allow my child Lisa Yahnek to take part.\n\n'
         'Signed: A. Yahnek, October 21 (one day late)', topics=['tpc:lisa'],
         tags=['school'])
    scan('doc:billofsale', sb, ['IMG_0533.jpg', 'IMG_0534.jpg'],
         'Bill of sale — 1967 Ford Mustang Fastback', '2026-10-10 14:30', 'contract',
         BILL_OF_SALE, threads=['thd:dom'], topics=['tpc:eleanor', 'tpc:pit', 'tpc:car'],
         tags=['eleanor'])
    scan('msg:depositstatement', sb, ['IMG_0611.jpg'], 'Security deposit statement',
         '2026-11-09 11:00', 'statement', DEPOSIT, threads=['thd:deposit'],
         sender=shady, recipient=alex, linked='doc:lease', topics=['tpc:pit', 'tpc:adult'],
         tags=['waiting'])
    # What the deposit was paid for, photographed for the dispute.
    scan('doc:lease', sb, ['IMG_0612.jpg', 'IMG_0613.jpg'], 'Lease — Shady Pines, Unit 4B',
         '2025-02-20 16:00', 'contract', LEASE_1 + '\n' + LEASE_2, sender=shady, recipient=alex,
         topics=['tpc:adult'], original=('IMG_0612.pdf', pdf(LEASE_1, LEASE_2)),
         id_at=f.t('2026-11-10 15:30'))
    scan('doc:crittersinvoice', sb, ['IMG_0640.jpg'], 'Invoice — Critter Busters',
         '2026-11-12 09:10', 'bill',
         'CRITTER BUSTERS  \nInvoice 2026-1112\n\n| Service | Amount |\n| --- | --- |\n'
         '| Attic inspection | $45.00 |\n| Humane removal, 2 raccoons | $120.00 |\n'
         '| **Total** | **$165.00** |\n\n2 raccoons relocated. 0 ghosts found. Ghost removal '
         'not included.\n\nPaid by card. Thank you!',
         sender=critters, bill=(165.0, '2026-1112', None),
         threads=['thd:raccoon'], topics=['tpc:pit', 'tpc:house'], tags=['bill', 'paid'])

    # -- Acts IV and V -----------------------------------------------------------------
    scan('doc:airpump', sb, ['IMG_0652.jpg'], 'AIR $1.50 — OUT OF ORDER', '2026-11-15 10:20',
         'sign', 'AIR $1.50\n\nOUT OF ORDER\n\n(underneath, faded:) since 2014. sorry. — mgmt',
         threads=['thd:volt'], topics=['tpc:volt'])
    scan('doc:pir', sb, ['IMG_0671.jpg'], 'Property Irregularity Report — HF 228',
         '2026-11-24 18:40', 'form', PIR, threads=['thd:suitcase'], topics=['tpc:oma'],
         tags=['oma'])
    scan('doc:airfryer', sb, ['IMG_0688.jpg'], 'Black Friday receipt — air fryer',
         '2026-11-27 09:30', 'receipt',
         'VALUEWORLD  \nBlack Friday Doorbusters\n\n| Item | Price |\n| --- | --- |\n'
         '| Air fryer, 5.8 qt, 120 V | $49.99 |\n| **Total** | **$49.99** |\n\nPaid cash. Returns '
         'within 30 days with receipt.\n\n(in Alex\'s hand:) 120 V. Hamburg has 230. Return it.',
         topics=['tpc:oma'], tags=['receipt', 'oma'])
    scan('doc:farewell', sb, ['IMG_0702.jpg'], 'Farewell card — the motor pool', '2026-11-27 16:00',
         'card',
         'Good luck, Alex!\n\nHasta la vista, baby.\n\n— the motor pool (and the golf carts)\n\n'
         'Bring back the stapler. — Bill', threads=['thd:plant'], topics=['tpc:job'])
    scan('doc:storage', sb, ['IMG_0731.jpg'], 'Storage invoice — Shady Pines', '2026-11-30 18:00',
         'bill',
         'SHADY PINES PROPERTIES  \n400 Pine Street, Springfield 12345\n\n| Service | Amount |\n'
         '| --- | --- |\n| Storage of one (1) suitcase, Nov 28–30, including labor | $75.00 |\n'
         '| **Total** | **$75.00** |\n\nPaid by card. — Mrs. Petrillo',
         sender=shady, recipient=alex, bill=(75.0, None, None),
         threads=['thd:suitcase', 'thd:deposit'], topics=['tpc:oma', 'tpc:pit'],
         tags=['bill', 'paid'])
    scan('doc:fridgenote', sb, ['IMG_0760.jpg'], 'Alex, der Waschbär ist wieder da',
         '2026-12-10 07:15', 'note',
         'Alex,\n\nder Waschbär ist wieder da. Ich habe ihn Herr Waschbär genannt. Er mag '
         'Lebkuchen.\n\nOma', author='Ingrid Brenner', threads=['thd:raccoon'],
         topics=['tpc:pit'], tags=['oma'])
    scan('doc:crittersinvoice2', sb, ['IMG_0772.jpg'], 'Invoice — Critter Busters',
         '2026-12-15 09:10', 'bill',
         'CRITTER BUSTERS  \nInvoice 2026-1215\n\n| Service | Amount |\n| --- | --- |\n'
         '| Humane removal, 1 raccoon | $95.00 |\n| **Total** | **$95.00** |\n\n1 raccoon '
         'relocated. It had Lebkuchen. Please don\'t feed the raccoons.\n\nPaid by card. '
         'Thank you!', sender=critters, bill=(95.0, '2026-1215', None),
         threads=['thd:raccoon'], topics=['tpc:pit', 'tpc:house'], tags=['bill', 'paid'])
    scan('doc:thingbox', sb, ['IMG_0781.jpg'], 'The box from the attic', '2026-12-20 15:10',
         'photo', 'A small wooden box with a brass latch. Inside: a hand.\n\nOn the lid, '
         'scratched: "FEED WEEKLY".', topics=['tpc:thing'])
    scan('doc:thingreceipt', sb, ['IMG_0784.jpg'], 'Receipt — Speedy Mart', '2026-12-20 17:35',
         'receipt', 'SPEEDY MART\n\n| Item | Price |\n| --- | --- |\n| Batteries AA, 8-pack | $7.99 |\n'
         '| Work glove, right | $3.50 |\n| **Total** | **$11.49** |\n\nPaid in cash. No refunds on '
         'single gloves.', topics=['tpc:thing'], tags=['receipt'])
    # For her renewal, and for the trip: masked, as the contact's own ID documents are.
    scan('doc:mayapass', sb, ['IMG_0710.jpg', 'IMG_0711.jpg'], 'Passport — Maya Yahnek',
         '2026-11-28 10:20', 'passport', MAYA_PASS, linked='cnt:maya', topics=['tpc:summer'],
         tags=['travel'], original=('IMG_0710.pdf', pdf(MAYA_PASS, 'Signature of bearer: M. Yahnek')),
         classification='masked')

    # -- Downloads (PDF watch) -------------------------------------------------------
    scan('doc:inspection', dl, ['home_inspection_report.pdf'],
         'Home inspection report — 1313 Mockingbird Lane', '2026-08-20 16:30', 'report',
         INSPECTION, topics=['tpc:pit', 'tpc:house'])
    scan('doc:preapproval', dl, ['mortgage_preapproval.pdf'], 'Mortgage pre-approval',
         '2026-08-25 11:00', 'letter',
         'FIRST BANK OF SPRINGFIELD\n\nDear Mr. and Mrs. Yahnek,\n\nBased on the information you '
         'provided, you are pre-approved for a mortgage of up to $250,000.\n\nThis '
         'pre-approval is valid for 90 days.\n\nFirst Bank of Springfield, Mortgage Team',
         sender='First Bank of Springfield', recipient=alex, topics=['tpc:pit'])
    scan('doc:quote', dl, ['pivot_movers_quote.pdf'], 'Moving quote — Pivot! Movers',
         '2026-10-08 10:00', 'quote',
         'PIVOT! MOVERS  \nWe get it around the corner.\n\nQuote for Alexander Yahnek, '
         'Saturday, October 31\n\nFrom: Shady Pines Apartments, Unit 4B  \nTo: 1313 Mockingbird '
         'Lane\n\nIncludes: 3 movers, 1 truck, unlimited pivoting.\n\nTotal: $1,390.00 '
         '(deposit $250.00, due on booking)',
         sender=pivot, recipient=alex, threads=['thd:couch'], topics=['tpc:pit'])
    scan('doc:plumbing', dl, ['brothers_plumbing_invoice.pdf'], 'Invoice — Brothers Plumbing',
         '2026-10-16 09:05', 'bill',
         'BROTHERS PLUMBING  \nYour leak is in another castle.\n\nInvoice BP-2210, payable by '
         'October 30\n\n| Service | Amount |\n'
         '| --- | --- |\n| Emergency call-out, 7:30 am | $150.00 |\n| Burst pipe under the '
         'kitchen sink | $230.00 |\n| **Total** | **$380.00** |\n\nThank you for choosing '
         'the Brothers!', sender=plumbing, recipient=alex,
         bill=(380.0, 'BP-2210', '2026-10-30'), topics=['tpc:pit', 'tpc:house'], tags=['bill', 'paid'])
    scan('doc:closing', dl, ['closing_disclosure_SIGNED.pdf'], 'Closing disclosure (signed)',
         '2026-10-15 11:30', 'contract', CLOSING, topics=['tpc:pit', 'tpc:house'],
         readonly=True)
    scan('doc:offer', dl, ['cogsworth_offer_letter.pdf'], 'Offer letter — Restoration Mechanic',
         '2026-10-20 09:12', 'letter', OFFER, sender=ContactLink('cnt:rita'),
         recipient=alex, threads=['thd:cogs'], topics=['tpc:job'])
    scan('doc:adoption', dl, ['shelter_adoption_contract.pdf'], 'Adoption contract — Pickles',
         '2026-10-24 11:40', 'contract',
         'SPRINGFIELD ANIMAL SHELTER\n\nAdoption contract\n\n| | |\n| --- | --- |\n'
         '| Name | Pickles |\n| Breed | Beagle mix |\n| Age | about 2 years |\n'
         '| Microchip | 985141000012345 |\n| Adoption fee | $150.00 |\n\nAdopter: Alexander '
         'Yahnek. The adopter promises walks, vet visits, and no more than a reasonable '
         'number of treats.', topics=['tpc:lisa', 'tpc:pickles'], tags=['pickles'])
    scan('doc:vetinvoice', dl, ['vet_invoice_2026-10-28.pdf'], 'Invoice — Springfield Vet Clinic',
         '2026-10-28 18:05', 'bill',
         'SPRINGFIELD VET CLINIC\n\nInvoice 4471-1\n\nPatient: Pickles (dog, beagle mix)\n\n'
         '| Service | Amount |\n| --- | --- |\n| First checkup | $65.00 |\n| Heartworm test | $30.00 |\n'
         '| **Total** | **$95.00** |\n\nNotes: healthy, slightly overweight. Fewer treats.',
         sender='Springfield Vet Clinic', recipient=alex,
         bill=(95.0, '4471-1', None),
         topics=['tpc:lisa', 'tpc:pickles'], tags=['bill', 'paid', 'pickles'])
    scan('doc:pivotfinal', dl, ['pivot_movers_final_invoice.pdf'], 'Invoice — Pivot! Movers',
         '2026-10-31 15:30', 'bill',
         'PIVOT! MOVERS\n\nFinal invoice 1031-7, Saturday, October 31\n\nTotal $1,390.00, deposit '
         '$250.00 paid, due today: $1,140.00\n\nThank you for moving with Pivot!',
         sender=pivot, recipient=alex, linked='doc:quote', bill=(1140.0, '1031-7', '2026-10-31'),
         topics=['tpc:pit'], tags=['bill', 'paid'])
    scan('doc:vetinvoice2', dl, ['vet_invoice_2026-12-07.pdf'], 'Invoice — Springfield Vet Clinic',
         '2026-12-07 18:10', 'bill',
         'SPRINGFIELD VET CLINIC\n\nInvoice 4471-2\n\nPatient: Pickles (dog, beagle mix)\n\n'
         '| Service | Amount |\n| --- | --- |\n| Emergency visit: chocolate (from a boot) | $95.00 |\n'
         '| Treatment | $50.00 |\n| **Total** | **$145.00** |\n\nNotes: fine. No more chocolate '
         'in boots.', sender='Springfield Vet Clinic', recipient=alex,
         bill=(145.0, '4471-2', None), topics=['tpc:lisa', 'tpc:pickles'], tags=['bill', 'paid', 'pickles'])


PIR = """HANSEFLUG — PROPERTY IRREGULARITY REPORT

| | |
| --- | --- |
| File | HF-04471 |
| Flight | HF 228, Hamburg – Springfield, Nov 24 |
| Passenger | Ingrid Brenner |
| Bag | black suitcase, red ribbon on the handle |
| Contents | clothes, Sachen |
| Delivery address | 400 Pine Street, Unit 4B, Springfield 12345 |

(The delivery address is in Oma's handwriting.)
"""

ID_LETTER = """Dear Mr. Yahnek,

Our records indicate that your ID card is due for renewal. To book an appointment, please visit our online booking system at [www.springfield.example/appointments](https://www.springfield.example/appointments) or call our office at (123) 456-7890.

When you come for your appointment, please bring the following documents:

- Your current ID card
- A recent passport-sized photograph

If you have any questions or need assistance, please do not hesitate to contact us.

Regards,
Springfield Registration Office
"""

PICKUP_LETTER = """Dear Mr. Yahnek,

Your ID card is ready for pickup. Please visit our office at the following address:

Springfield Registration Office
Main Street 123
12345 Springfield

There is no appointment required for pickup. Our office hours are Monday to Friday, 9:00 AM to 5:00 PM.

Bring this letter and your current ID card for verification.

Regards,
Springfield Registration Office
"""

LEASE = """SHADY PINES PROPERTIES
400 Pine Street, Springfield 12345

Dear Mr. and Mrs. Yahnek,

We confirm the end of your lease for Unit 4B on October 31, 2026.

Please return all keys on move-out day. We will inspect the unit within three days and return your security deposit of $1,150.00, minus any deductions, within 14 days of the inspection.

Please note: nail holes, light bulbs and general cleanliness are inspected carefully.

Regards,
Mrs. Petrillo, Property Manager
"""

LEASE_1 = """SHADY PINES PROPERTIES
400 Pine Street, Springfield 12345

LEASE

Unit 4B, from March 1, 2025

Tenants: Alexander Yahnek, Maya Yahnek

1. Rent: $1,150.00 a month, due on the 1st.
2. Security deposit: $1,150.00, returned within 14 days of the inspection.
"""

LEASE_2 = """3. Notice: 60 days, in writing.
4. Nail holes and light bulbs are looked at with great care.

Signed February 20, 2025

A. Yahnek, M. Yahnek
Mrs. Petrillo, Property Manager
"""

MAYA_PASS = """PASSPORT

Name: Maya Yahnek
Date of birth: June 2, 1993
Passport no.: C7M2R5Q1T
Issued: September 3, 2017
Expires: September 2, 2027
Authority: Springfield Passport Agency
"""

TITLE = """CERTIFICATE OF TITLE — MOTOR VEHICLE

| | |
| --- | --- |
| Year | 1967 |
| Make | Ford |
| Model | Mustang Fastback |
| VIN | 7F02C112358 |
| Color | Highland Green |
| Owner | Alexander Yahnek |

Issued June 20, 2015.
"""

OMA_LETTER = """Liebe Familie,

wie geht es euch? Hier in Hamburg regnet es, wie immer. Maya, Lisa schreibt mir, ihr kauft ein Haus! Mit einem Dachboden! Passt auf, auf Dachböden wohnen manchmal Tiere.

Für Lisa lege ich mein Lebkuchen-Rezept bei:

- 500 g Honig
- 250 g Zucker
- 1 kg Mehl
- 2 Eier
- Lebkuchengewürz, viel

Ich komme zu Thanksgiving! Was isst man da? Truthahn? Ich bringe Lebkuchen mit.

Eure Oma Ingrid

PS: Alex, verkauf das grüne Auto nicht an einen Spinner.
"""

BILL_OF_SALE = """BILL OF SALE — MOTOR VEHICLE

Seller: Alexander Yahnek, Springfield
Buyer: Dom Castellano, Springfield

| | |
| --- | --- |
| Vehicle | 1967 Ford Mustang Fastback |
| VIN | 7F02C112358 |
| Color | Highland Green |
| Odometer | 61,402 miles |
| Price | $48,500.00 |

The vehicle is sold as is. Payment received in full by bank transfer on October 10, 2026.

Signed: A. Yahnek, D. Castellano, October 10, 2026

Handwritten below: "Take care of her." — "I will."
"""

DEPOSIT = """SHADY PINES PROPERTIES

Security deposit statement, Unit 4B

| Item | Amount |
| --- | --- |
| Security deposit | $1,150.00 |
| Nail holes, 6 at $50.00 | −$300.00 |
| Light bulb, replaced (including labor) | −$75.00 |
| **Refund** | **$775.00** |

The refund will be sent by bank transfer.

Mrs. Petrillo, Property Manager
"""

INSPECTION = """PLAIN TRUTH HOME INSPECTIONS

Property: 1313 Mockingbird Lane, Springfield 12345, built 1924
Inspection date: August 20, 2026
Findings: 47 (3 major, 11 minor, 33 notes)

## Major findings

| # | Finding | Recommendation |
| --- | --- | --- |
| 4 | Water heater past its service life (1998) | Replace within 1 year |
| 12 | Stair railing loose | Repair before move-in |
| 19 | Kitchen supply line corroded | Have a plumber look at it |

## Selected notes

| # | Finding |
| --- | --- |
| 7 | Front door sticks in humid weather |
| 23 | Third stair creaks |
| 31 | Unexplained noises in the attic at night. Recommend an evaluation by a wildlife specialist. |
| 44 | Doorbell plays the first notes of a song nobody could identify |

The house is in fair condition for its age. It has character.
"""

CLOSING = """SPRINGFIELD TITLE & ESCROW

Closing disclosure, 1313 Mockingbird Lane

| | |
| --- | --- |
| Purchase price | $289,000.00 |
| Loan amount | $244,000.00 |
| Down payment | $45,000.00 |
| Loan term | 30 years |
| Closing date | October 15, 2026 |

Borrowers: Alexander Yahnek, Maya Yahnek

Signed October 15, 2026.
"""

OFFER = """COGSWORTH CLASSIC RESTORATION
12 Gear Street, Springfield 12345

Dear Alexander,

We are happy to offer you the position of Restoration Mechanic, starting Tuesday, December 1, 2026.

| | |
| --- | --- |
| Salary | $58,000 a year |
| Hours | Monday to Friday, 8:00 to 5:00 |
| Benefits | health insurance, 20 days of vacation, all the coffee you can drink |

Please let us know by October 23.

You were one minute short of my record. Nobody has come that close.

Rita Cogsworth
"""
