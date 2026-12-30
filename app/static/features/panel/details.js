// What a card shows of its event, task, email, document, bank account,
// statement or recurring payment (panel.md#cards):
// the details grid (`renderCardDetails`) with the contacts, the calendar
// and the account as chips that select what they name, a task's fields, a
// document's type, a trip event's fields (features/panel/trip-fields.js),
// a work calendar's event's Work and a record's own fields editable where
// the host can write them (`edit_entities`),
// a recurring payment's too (`set_recurring_payment`).

import { accEl } from '../../core/dom.js';
import { DATE_FORMAT, amountText, fileSize, money, parseAmount, parseDate } from '../../core/format.js';
import { TIME_FORMAT, isoInstant, localDay, relativeDay } from '../../core/format.js';
import { addedBy, entities, parseContact } from '../../model/entities.js';
import { TASK_STATUSES, googleKept, googleLocked, googleType, isGoogleTask, isOverdue, takesStatus } from '../../model/calendar.js';
import { addDays, sameDay } from '../../core/format.js';
import { parentTask } from '../../model/links.js';
import { t } from '../../core/text.js';
import { PERIODS, eventRuleOf, eventScheduleLines, scheduleLine, periodOf } from '../../model/schedule.js';
import {
    CATEGORIES, amountsOf, nextOccurrence, withAmount,
} from '../../model/bank.js';
import { editEntityLocal, setBankAccountLocal, setFieldsLocal, setRecurringPaymentLocal } from '../../model/structure.js';
import { LOCAL_ZONE, isTripEvent } from '../../model/trip.js';
import { contactField, editField, drawRows, fieldInput, nameFields } from '../../ui/field.js';
import { fileIcon, iconEl } from '../../ui/icons.js';
import { showMenu } from '../../ui/menu.js';
import { accSeg, keyedSeg } from '../../ui/segmented.js';
import { textListField } from '../../ui/text-list.js';
import { contactChip, dueTag, entityChip } from '../chips.js';
import { openOriginal } from '../selection.js';
import { classificationOf } from './classification.js';
import { contactFields } from './contact-fields.js';
import { calendarMenu, plainEventFields, statusField, taskListMenu } from './event-fields.js';
import { store } from '../../model/state.js';
import { eventScheduleField, eventScheduleText, scheduleField, scheduleText } from './schedule-field.js';
import { eventTypeField, meetsField, tripFields } from './trip-fields.js';

// ----------------------------------------------------------------------------
// What a card shows of its entity (features/panel/panel.js): `row`, a
// `.props` grid, filled with its kinds' rows in this order: an event's
// (`eventFields`, `occurrence`'s times on a day card), a task's
// (`taskFields`, or `taskText` while the host can't write it), an email's
// (`emailFields`), its date (any entity's but an event's, whose start it
// is: `dateField`), a document's author, its From and To (a message's too,
// `messageFields`) and type (a mail's type too) and the file it stands for
// (`originalField`), a contact's (`contactFields`), a list's items
// (`listFields`), a bank account's (`bankAccountFields`), a
// statement's (`statementFields`), a recurring payment's
// (`recurringPaymentFields`), a record's own fields (`recordFields`), and
// which models may read it where its own classification differs
// (`classificationRow`).
// A task's fields, the date, a document's author and type, a mail's type,
// a message's sender and recipient, an event's Work and a record's fields
// are editable while the host can write the entity (`taskFields`,
// `contactField`, `docTypeField`, `workField`). Rows without a value are
// left out; hidden for an entity with none of them. A document's, a mail's
// and a message's date, author, From, To and type show only filled: while
// empty they are behind + Field, a menu of their names (`OPTIONAL`), and
// one picked there shows, empty too, until the panel shows another entry.
//
// Drawn again on every entity change, but for the row that is typed in,
// which stays until it is left (`drawRows`, ui/field.js).
export function renderCardDetails(row, doc, occurrence = null) {
    const latest = () => entities.get(doc?.doc_id) ?? doc;
    const rows = [];
    const labels = new Map(); // how many rows a label has: a record's own field may be called as another row
    const add = (label, ...content) => {
        const dt = accEl('dt', 'label', label);
        const dd = accEl('dd');
        nameFields(label, content);
        dd.append(...content);
        labels.set(label, (labels.get(label) ?? 0) + 1);
        rows.push([`${label}\n${labels.get(label)}`, dt, dd]);
        return dt;
    };
    if (doc?.event && doc.date) eventFields(doc, add, occurrence);
    if (doc?.task && doc.writable) taskFields(doc, add);
    else if (doc?.task) taskText(doc, add);
    if (doc?.email) emailFields(doc, add);
    const shows = key => !OPTIONAL[key].empty(doc) || isPicked(doc, key);
    if (doc && !doc.event && (!isNaN(doc.date) || isPicked(doc, 'date'))) add(t('props.date'), doc.writable ? dateField(doc) : DATE_FORMAT.format(doc.date));
    if (doc?.kind === 'document' && doc.writable && shows('author')) add(t('props.author'), authorField(doc));
    else if (doc?.kind === 'document' && doc.document?.author) add(t('props.author'), contactChip(doc.document.author));
    if (takesPeople(doc)) messageFields(doc, add, shows);
    if (takesType(doc) && doc.writable && shows('type')) add(t('props.type'), docTypeField(doc));
    else if (takesType(doc) && doc.type) add(t('props.type'), doc.type);
    if (doc?.document?.original) add(t('props.file'), ...originalField(doc));
    if (doc?.contact) {
        contactFields(doc, add, {
            has: key => isPicked(doc, key),
            keep: key => keepRow(doc, key),
            pick: (key, focus) => pickRow(row, doc, key, focus, occurrence),
        });
    }
    if (doc?.list) listFields(doc, add);
    if (doc?.['bank-account']) bankAccountFields(doc, add);
    if (doc?.statement) statementFields(doc, add);
    if (doc?.['recurring-payment']) recurringPaymentFields(doc, add);
    if (doc?.kind === 'record') recordFields(doc, add);
    if (doc) classificationRow(doc, add);
    const empty = doc?.writable ? Object.keys(OPTIONAL).filter(key => OPTIONAL[key].empty(doc) && !isPicked(doc, key)) : [];
    if (empty.length) add('', addFieldButton(row, doc, empty, occurrence));
    const by = addedBy(doc);
    if (by) add(t('props.added_by'), known(by) ? contactChip(by) : t('contact.unknown'));
    drawRows(row, rows, () => renderCardDetails(row, latest(), occurrence));
    row.hidden = !rows.length;
}

// ----------------------------------------------------------------------------
// Which models may read it, where its own classification isn't what it
// would have without one (`classificationOf`): its name, what it means as
// the title; while the host can write it, a button with the card menu's
// choices.
function classificationRow(doc, add) {
    const { own, fallback, name, means, choices } = classificationOf(doc);
    if (!own || own === fallback) return;
    if (!doc.writable) {
        const value = accEl('span', '', name(own));
        value.title = means(own);
        add(t('class.which_models'), value);
        return;
    }
    const button = accEl('button', 'tool label', name(own));
    button.type = 'button';
    button.title = means(own);
    button.dataset.focusKey = 'classification';
    button.setAttribute('aria-haspopup', 'menu');
    button.addEventListener('click', ev => {
        ev.stopPropagation();
        showMenu(button, choices);
    });
    add(t('class.which_models'), button);
}

// ----------------------------------------------------------------------------
// The rows a document's, a mail's or a message's card shows only filled, in
// their order: whether one is empty (of the entity's it applies to), and
// its name in + Field's menu. Its editor's focus key is its key.
const OPTIONAL = {
    date: { empty: doc => doc?.kind === 'document' && isNaN(doc.date), label: t('props.date') },
    author: { empty: doc => doc?.kind === 'document' && !doc.document?.author, label: t('props.author') },
    sender: { empty: doc => takesPeople(doc) && !doc.message?.sender, label: t('props.from') },
    recipient: { empty: doc => takesPeople(doc) && !doc.message?.recipient, label: t('props.to') },
    type: { empty: doc => takesType(doc) && !doc.type, label: t('props.type') },
};

// The rows shown empty, by entity id, until the panel shows another entry:
// those picked from + Field or a contact's + Detail, and a contact's
// emptied on its card.
const picked = new Map();
store.subscribe([state => state.selected_entity, state => state.selected_thread], () => picked.clear());

const isPicked = (doc, key) => picked.get(doc?.doc_id)?.has(key) ?? false;

function keepRow(doc, key) {
    if (!picked.has(doc.doc_id)) picked.set(doc.doc_id, new Set());
    picked.get(doc.doc_id).add(key);
}

// Show the row `key` on the card drawn into `row` and focus its editor.
function pickRow(row, doc, key, focus, occurrence) {
    keepRow(doc, key);
    renderCardDetails(row, entities.get(doc.doc_id) ?? doc, occurrence);
    row.querySelector(`[data-focus-key="${focus}"]`)?.focus();
}

// + Field: a menu of the `keys` that are empty.
function addFieldButton(row, doc, keys, occurrence) {
    const button = accEl('button', 'tool label', t('props.add_field'));
    button.type = 'button';
    button.dataset.focusKey = 'field-add';
    button.setAttribute('aria-haspopup', 'menu');
    button.addEventListener('click', ev => {
        ev.stopPropagation();
        showMenu(button, keys.map(key => ({
            label: OPTIONAL[key].label,
            run: () => pickRow(row, doc, key, key, occurrence),
        })));
    });
    return button;
}

// ----------------------------------------------------------------------------
// An event's rows: its Type (`eventTypeField`), when it is (`occurrence`'s times
// on a day card, and where an exception moved it from), how it repeats and
// where, or a trip event's fields in their place (`tripFields`, but for a
// recurring event);
// then the guests, its calendar, in a work calendar whether it is a day off
// or a remote one (`workField`), a trip event's Meets, and a status other
// than confirmed, but a trip's, whose fields hold it.
function eventFields(doc, add, occurrence) {
    const { event } = doc;
    const trip = isTripEvent(doc) && !event.schedule?.length;
    const editable = !trip && doc.writable && !googleLocked(doc);
    const edit = change => editEntityLocal(doc.doc_id, { event: change });
    if (!trip && doc.writable) add(t('props.type'), eventTypeField(event, edit));
    if (trip) {
        tripFields(doc, add);
    } else if (editable) {
        // a recurring event's occurrence on a day card, then the series
        if (occurrence?.occurrence) add(t('props.when'), whenText(occurrence) + movedText(occurrence.exception, doc.all_day));
        plainEventFields(doc, add, edit);
        add(t('props.schedule'), ...scheduleRow(doc, edit));
    } else {
        const exception = occurrence?.exception;
        add(t('props.when'), whenText(occurrence ?? doc) + movedText(exception, doc.all_day));
        if (event.schedule?.length) add(t('props.schedule'), ...eventScheduleText(event.schedule));
        const location = exception?.location ?? event.location;
        if (location) add(t('props.where'), location);
    }
    if (event.guests?.length) add(t('props.guests'), ...event.guests.map(contactChip));
    const calendar = entities.get(event.calendar);
    const isNew = store.getState().selected_new === doc.doc_id;
    const move = doc.writable && !googleLocked(doc) && !isNew ? moveButton(doc, edit) : null;
    if (isNew) add(t('props.calendar'), calendarButton(doc, edit));
    else if (calendar) add(t('props.calendar'), entityChip(event.calendar, calendar.title || t('untitled')), ...accessText(doc, calendar), ...(move ? [move] : []));
    else if (move) add(t('props.calendar'), move);
    const work = calendar?.calendar?.['work-of'] || event.work ? workField(doc) : null;
    if (work) add(t('props.work'), ...work);
    const meets = trip ? meetsField(doc) : null;
    if (meets) add(t('props.meets'), ...meets);
    const status = { tentative: t('event.tentative'), cancelled: t('event.cancelled') }[event.status];
    if (editable && event.status !== 'cancelled') add(t('props.status'), statusField(event, edit));
    else if (status && !trip) add(t('props.status'), status);
}

// Whether the contact `ref` is a name, or an entity the vault still has.
function known(ref) {
    const { id, name } = parseContact(ref);
    return Boolean(id) || !name.startsWith('@');
}

// ----------------------------------------------------------------------------
// A new event's calendar, while its card isn't left yet (`selected_new`): a
// button naming it, or none, which opens the vault's calendars but those
// read-only in Google.
function calendarButton(doc, edit) {
    const btn = accEl('button', 'tool label', entities.get(doc.event.calendar)?.title || t('watch.none'));
    btn.type = 'button';
    btn.dataset.focusKey = 'calendar:pick';
    btn.addEventListener('click', () => calendarMenu(btn, doc.event.calendar ?? null,
        calendar => edit({ calendar }), undefined, { writable: true }));
    return btn;
}

// ----------------------------------------------------------------------------
// Move: a menu of the calendars the event may go to, as the host allows
// (`calendar::move_refused`): the other two-way ones of its calendar's
// Google account, or any two-way one for an event in none. None to go to,
// no button.
function moveButton(doc, edit) {
    const current = entities.get(doc.event.calendar);
    // Google moves a plain event only, not one Gmail made
    if ((current && current.access !== 'two-way') || googleType(doc)) return null;
    const account = current?.source?.remote?.account;
    const targets = [...entities.values()].filter(other => other.kind === 'calendar' && other.access === 'two-way'
        && other.doc_id !== current?.doc_id && (!current || other.source?.remote?.account === account));
    if (!targets.length) return null;
    const btn = accEl('button', 'tool label', t('event.move'));
    btn.type = 'button';
    btn.dataset.focusKey = 'calendar:move';
    btn.addEventListener('click', () => showMenu(btn, targets.map(other => ({
        label: other.title || t('untitled'), run: () => edit({ calendar: other.doc_id }),
    })), { head: t('event.move_head') }));
    return btn;
}

// ----------------------------------------------------------------------------
// A plain event's schedule (`eventScheduleField`), its new lines with the
// zone a timed event repeats in (`tz`, this PC's if it had none); one
// the field doesn't write, in words.
function scheduleRow(doc, edit) {
    const { event } = doc;
    const zone = doc.all_day ? null : event.tz ?? LOCAL_ZONE;
    const rule = eventRuleOf(event.schedule, doc.date, zone);
    if (!rule) return eventScheduleText(event.schedule);
    return [eventScheduleField(rule, {
        from: doc.date, key: 'schedule', bind: editField,
        onChange: next => {
            const lines = eventScheduleLines(next, doc.date, zone, doc.all_day);
            edit({ schedule: lines.length ? lines : null, ...(zone && !event.tz ? { tz: zone } : {}) });
        },
    })];
}

// ----------------------------------------------------------------------------
// What becomes of a change to a synced calendar's event in Google (its
// entity's `access`, api.md#events; read-only for a kind of event Google
// keeps as it is, `googleKept`), after the calendar's chip: a word, its
// tooltip saying what it means; and for one Gmail made, that a change
// replaces it.
const TASK_LIST_ACCESS = {
    'read-only': t('task.list_read_only_title'),
    'not-synced': t('task.list_not_synced_title'),
};
const CALENDAR_ACCESS = {
    'two-way': [t('event.calendar_two_way'), t('event.calendar_two_way_title')],
    'read-only': [t('event.calendar_read_only'), t('event.calendar_read_only_title')],
    'not-synced': [t('event.calendar_not_synced'), t('event.calendar_not_synced_title')],
};

function accessText(doc, calendar) {
    const [word, means] = googleKept(doc) ? [t('event.calendar_read_only'), t('event.kept_title')]
        : CALENDAR_ACCESS[calendar.access] ?? [];
    const texts = word ? [[word, means]] : [];
    // one Gmail made, which a change replaces in Google
    if (googleType(doc) === 'fromGmail') texts.push([t('event.from_gmail'), t('event.from_gmail_title')]);
    return texts.map(([text, title]) => {
        const el = accEl('span', 'meta', text);
        el.title = title;
        return el;
    });
}

// ----------------------------------------------------------------------------
// The task a subtask is one of, as a chip that selects it, and the task list
// of a task: picked from a menu until Google has the task, which it keeps in
// its list, and of a subtask, which goes with its parent; then as a chip, with
// what becomes of a change there. No row while the vault has no list.
function taskPlaceRows(doc, add) {
    const { task } = doc;
    const parent = parentTask(doc);
    if (parent) add(t('props.subtask_of'), entityChip(parent.doc_id, parent.title || t('untitled')));
    const list = entities.get(task.list);
    const access = list?.access ? [accEl('span', 'meta', CALENDAR_ACCESS[list.access][0])] : [];
    for (const el of access) el.title = TASK_LIST_ACCESS[list.access] ?? CALENDAR_ACCESS[list.access][1];
    if (doc.writable && !isGoogleTask(doc) && !task['subtask-of']) {
        const lists = [...entities.values()].some(other => other.kind === 'task-list');
        if (lists) add(t('props.list'), taskListButton(doc, list), ...access);
    } else if (list) {
        add(t('props.list'), entityChip(task.list, list.title || t('untitled')), ...access);
    }
}

// The task list `list` of the task `doc`, or None, as a button that opens the
// menu of those it can go into.
function taskListButton(doc, list) {
    const btn = accEl('button', 'tool label', list?.title || (list ? t('untitled') : t('watch.none')));
    btn.type = 'button';
    btn.dataset.focusKey = 'list:pick';
    btn.addEventListener('click', () => taskListMenu(btn, doc.task.list ?? null,
        picked => editEntityLocal(doc.doc_id, { task: { list: picked } })));
    return btn;
}

// ----------------------------------------------------------------------------
// A task's fields while the host can write it, each written by itself
// (`editEntityLocal`): the status buttons (an unknown status as text after
// them), the due date with when that is, the Overdue tag and an x to remove
// it, the assignee typed in (a contact of the vault shown by its name), and
// when it was done. One Google keeps as it is (`googleLocked`) has its due
// date as text, and no way into Done or out of it.
function taskFields(doc, add) {
    const { doc_id: id, task } = doc;
    const edit = change => editEntityLocal(id, { task: change });

    const statuses = TASK_STATUSES.map(([status, label]) =>
        [status, label, takesStatus(doc, status) ? {} : { disabled: true, title: t('task.list_read_only_title') }]);
    const seg = accSeg(t('props.status'), statuses, task.status, status => edit({ status }));
    keyedSeg(seg, TASK_STATUSES, 'status');
    const known = TASK_STATUSES.some(([status]) => status === task.status);
    add(t('props.status'), seg, ...(task.status && !known ? [accEl('span', 'meta', task.status)] : []));

    if (googleLocked(doc)) taskDueText(doc, add);
    else taskDueField(doc, add, edit);

    add(t('props.assignee'), contactField('assignee', task.assignee, t('task.nobody'), assignee => edit({ assignee })));
    taskPlaceRows(doc, add);

    if (!isNaN(doc.done)) add(t('props.done'), DATE_FORMAT.format(doc.done));
}

function taskDueField(doc, add, edit) {
    const { task } = doc;
    const hasDue = !isNaN(doc.due);
    const due = fieldInput('date', 'due', hasDue ? localDay(doc.due) : '', 'form-input props__date');
    editField(due, day => edit({ due: day ? dueOn(day, doc) : null }));
    const dueParts = [due];
    if (hasDue) {
        const at = task.due.length === 10 ? '' : `${TIME_FORMAT.format(doc.due)} \u00b7 `;
        dueParts.push(accEl('span', 'meta', at + relativeDay(doc.due)));
        if (isOverdue(doc)) dueParts.push(dueTag(t('task.overdue')));
        const clear = accEl('button', 'tool');
        clear.type = 'button';
        clear.append(iconEl('#i-dismiss'));
        clear.title = t('task.no_due');
        clear.dataset.focusKey = 'due:clear';
        clear.addEventListener('click', () => edit({ due: null }));
        dueParts.push(clear);
    }
    add(t('props.due'), ...dueParts);
}

// A task's due date as text; no row without one.
function taskDueText(doc, add) {
    if (isNaN(doc.due)) return;
    const date = doc.task.due.length === 10 ? DATE_FORMAT.format(doc.due)
        : `${DATE_FORMAT.format(doc.due)}, ${TIME_FORMAT.format(doc.due)}`;
    add(t('props.due'), `${date} \u00b7 ${relativeDay(doc.due)}`, ...(isOverdue(doc) ? [dueTag(t('task.overdue'))] : []));
}

// The due date `day` (yyyy-mm-dd) of the task `doc`, at the time of day its
// due date has, if it has one.
function dueOn(day, doc) {
    if (doc.task.due?.length === 10 || isNaN(doc.due)) return day;
    return sameTimeOn(day, doc.due);
}

// The instant on `day` (yyyy-mm-dd) at the time of day `date` has.
function sameTimeOn(day, date) {
    const [y, m, d] = day.split('-').map(Number);
    const at = new Date(date);
    at.setFullYear(y, m - 1, d);
    return isoInstant(at);
}

// ----------------------------------------------------------------------------
// An entity's date (vault.md#metadata), its day typed in: a scan's or a
// mail's wrong date corrected; its time of day, if it has one, kept.
function dateField(doc) {
    const input = fieldInput('date', 'date', doc.date ? localDay(doc.date) : '', 'form-input props__date');
    editField(input, day => {
        if (day) editEntityLocal(doc.doc_id, { date: doc.all_day || !doc.date ? day : sameTimeOn(day, doc.date) });
    });
    return input;
}

// ----------------------------------------------------------------------------
// A document's author (`document.author`, vault.md#document), a name until
// the vault's contacts are picked there.
function authorField(doc) {
    return contactField('author', doc.document?.author, t('contact.unknown'),
        author => setFieldsLocal(doc.doc_id, { 'document.author': author }));
}

// ----------------------------------------------------------------------------
// A task's fields as text, while the host can't write it.
function taskText(doc, add) {
    const { task } = doc;
    if (task.status) add(t('props.status'), Object.fromEntries(TASK_STATUSES)[task.status] ?? task.status);
    taskDueText(doc, add);
    if (task.assignee) add(t('props.assignee'), contactChip(task.assignee));
    taskPlaceRows(doc, add);
    if (!isNaN(doc.done)) add(t('props.done'), DATE_FORMAT.format(doc.done));
}

// ----------------------------------------------------------------------------
// An email's sender, whom it went to and its subject (written only once the
// title differs from it, vault.md#email): read only, as the mail came, each
// such row's label saying so.
const EMAIL_PEOPLE = [['to', t('props.to')], ['cc', t('props.cc')], ['bcc', t('props.bcc')]];

function emailFields(doc, add) {
    const { email } = doc;
    const asItCame = dt => { dt.title = t('email.as_it_came'); };
    if (email.from) asItCame(add(t('props.from'), contactChip(email.from)));
    for (const [key, label] of EMAIL_PEOPLE) {
        if (email[key]?.length) asItCame(add(label, ...email[key].map(contactChip)));
    }
    if (email.subject) asItCame(add(t('props.subject'), email.subject));
}

// ----------------------------------------------------------------------------
// The sender and recipient of a document or of a message that isn't a mail
// (vault.md#message: a letter, a document in a thread), as a document's
// author: typed in while the host can write it, the first one giving a
// document its message block; else as chips.
const MESSAGE_PEOPLE = [['sender', t('props.from')], ['recipient', t('props.to')]];
const takesPeople = doc => !doc?.email && (!!doc?.message || doc?.kind === 'document');

// `shows(key)`: whether a writable card shows the row (filled, or picked
// from + Field).
function messageFields(doc, add, shows) {
    for (const [key, label] of MESSAGE_PEOPLE) {
        const ref = doc.message?.[key];
        const write = value => setFieldsLocal(doc.doc_id, { [`message.${key}`]: value });
        if (doc.writable && shows(key)) add(label, contactField(key, ref, t('contact.unknown'), write));
        else if (ref) add(label, contactChip(ref));
    }
}

// ----------------------------------------------------------------------------
// An event's Work in a work calendar (`work`, vault.md#event), while the host
// can write it: Off or Remote, another value as text after them, and an x
// that makes it neither (a meeting, say), written by itself
// (`editEntityLocal`); else as text, none without a value.
const WORK_DAYS = [['off', t('work.off')], ['remote', t('work.remote')]];

function workField(doc) {
    const { doc_id: id, event } = doc;
    const words = Object.fromEntries(WORK_DAYS)[event.work];
    if (!doc.writable) return event.work ? [words ?? event.work] : null;
    const edit = work => editEntityLocal(id, { event: { work } });
    const seg = accSeg(t('props.work'), WORK_DAYS, event.work ?? null, edit);
    keyedSeg(seg, WORK_DAYS, 'work');
    const parts = [seg];
    if (event.work && !words) parts.push(accEl('span', 'meta', event.work));
    if (event.work) {
        const clear = accEl('button', 'tool');
        clear.type = 'button';
        clear.append(iconEl('#i-dismiss'));
        clear.title = t('work.neither');
        clear.dataset.focusKey = 'work:clear';
        clear.addEventListener('click', () => edit(null));
        parts.push(clear);
    }
    return parts;
}

// ----------------------------------------------------------------------------
// A document's type or a mail's (`document: {type}` beside its `email`
// block), typed in while the host can write it; the types the vault's
// documents and mails use are offered (`typeList`).
const takesType = doc => doc?.kind === 'document' || doc?.kind === 'email';

const typeList = accEl('datalist');
typeList.id = 'type-list';
document.body.append(typeList);

function docTypeField(doc) {
    const input = fieldInput('text', 'type', doc.type ?? '', 'form-input');
    input.placeholder = t('type.none');
    input.setAttribute('list', typeList.id);
    input.addEventListener('focus', () => {
        const used = new Set([...entities.values()].map(other => takesType(other) && other.type));
        used.delete(false);
        typeList.replaceChildren(...[...used].sort().map(type => {
            const option = accEl('option');
            option.value = type;
            return option;
        }));
    });
    editField(input, value => editEntityLocal(doc.doc_id, { type: value.trim() || null }));
    return input;
}

// ----------------------------------------------------------------------------
// A record's own fields (vault.md#record), a row each by its key: a value
// typed in (text, a number, yes or no) edited in place, empty removing it;
// a list or a map shown as it is; x removes it. + Field adds one, its name
// and its value typed in.
function recordFields(doc, add) {
    for (const [key, value] of Object.entries(doc.fields ?? {})) add(key, ...recordValue(doc, key, value));
    if (doc.writable) add('', newRecordField(doc));
}

function recordValue(doc, key, value) {
    const scalar = value === null || ['string', 'number', 'boolean'].includes(typeof value);
    if (!scalar) return [JSON.stringify(value)];
    if (!doc.writable) return [String(value ?? '')];
    const input = fieldInput('text', `field:${key}`, value == null ? '' : String(value), 'form-input');
    editField(input, typed => setFieldsLocal(doc.doc_id, { [key]: typedAs(typed.trim(), value) }));
    const remove = accEl('button', 'icon-btn icon-btn--quiet');
    remove.type = 'button';
    remove.title = t('record.remove_field', { key });
    remove.dataset.focusKey = `field-remove:${key}`;
    remove.append(iconEl('#i-dismiss'));
    remove.addEventListener('click', () => setFieldsLocal(doc.doc_id, { [key]: null }));
    return [input, remove];
}

// `text` as a field's value: none if empty, a number or yes/no as the value
// `before` was, else text.
function typedAs(text, before) {
    if (!text) return null;
    if (typeof before === 'number' && !isNaN(Number(text))) return Number(text);
    if (typeof before === 'boolean' && ['true', 'false'].includes(text)) return text === 'true';
    return text;
}

function newRecordField(doc) {
    const add = accEl('button', 'tool label', t('props.add_field'));
    add.type = 'button';
    add.dataset.focusKey = 'field-new';
    add.addEventListener('click', () => {
        const name = fieldInput('text', 'field-new:name', '', 'form-input');
        name.placeholder = t('record.field_name');
        nameFields(name.placeholder, [name]);
        const value = fieldInput('text', 'field-new:value', '', 'form-input');
        value.placeholder = t('record.field_value');
        nameFields(value.placeholder, [value]);
        const line = accEl('span', 'props__new-field');
        line.append(name, value);
        add.replaceWith(line);
        name.focus();
        const done = write => {
            const key = name.value.trim();
            line.replaceWith(add);
            if (write && key && !/[.\s]/.test(key) && value.value.trim()) {
                setFieldsLocal(doc.doc_id, { [key]: value.value.trim() });
            }
        };
        for (const input of [name, value]) {
            input.addEventListener('keydown', e => {
                e.stopPropagation();
                if (e.key === 'Enter') done(true);
                else if (e.key === 'Escape') done(false);
            });
        }
    });
    return add;
}

// ----------------------------------------------------------------------------
// A list's items (vault.md#list): while the host can write it, a list of
// texts (ui/text-list.js) written whole through `edit_entities`' `fields`
// (`list.items`); else one under the other.
function listFields(doc, add) {
    const items = doc.list.items ?? [];
    if (!doc.writable) {
        if (!items.length) return;
        const list = accEl('span', 'text-list');
        list.append(...items.map(item => accEl('span', '', item)));
        add(t('list.items'), list);
        return;
    }
    const write = values => setFieldsLocal(doc.doc_id, { 'list.items': values.length ? values : null });
    add(t('list.items'), textListField(t('list.item'), items, 'list-item', write, { placeholder: t('list.item') }));
}

// ----------------------------------------------------------------------------
// A bank account's bank, number, balance and holder: the bank, the number
// and the holder (as a document's author, `contactField`) typed in while the
// host can write it, each by itself (`set_bank_account`, an empty one
// removing it; while empty, + Add); the balance the statements'.
function bankAccountFields(doc, add) {
    const account = doc['bank-account'];
    const write = change => setBankAccountLocal(doc.doc_id, change);
    const text = (key, value) => {
        const input = fieldInput('text', key, value ?? '', 'form-input');
        input.placeholder = t('list.add');
        editField(input, next => write({ [key]: next.trim() }));
        return input;
    };
    if (doc.writable) {
        add(t('props.bank'), text('bank', account.bank));
        add(t('props.number'), text('number', account.number));
    } else {
        if (account.bank) add(t('props.bank'), account.bank);
        if (account.number) add(t('props.number'), account.number);
    }
    if (account.balance != null) add(t('props.balance'), money(account.balance, account.currency));
    if (doc.writable) add(t('props.holder'), contactField('holder', account.holder, t('contact.unknown'), holder => write({ holder: holder ?? '' })));
    else if (account.holder) add(t('props.holder'), contactChip(account.holder));
}

// ----------------------------------------------------------------------------
// A statement's account, its transactions and the balance it ends with
// (vault.md#statement).
function statementFields(doc, add) {
    const { statement } = doc;
    const holder = entities.get(statement.account);
    if (holder) add(t('props.account'), entityChip(statement.account, holder.title || t('untitled')));
    const transactions = statement.transactions ?? [];
    const pending = transactions.filter(transaction => transaction.status === 'pending').length;
    add(t('props.transactions'), String(transactions.length - pending) + (pending ? ` \u00b7 ${t('statement.pending', { n: pending })}` : ''));
    if (statement.balance != null) add(t('props.balance'), money(statement.balance, holder?.['bank-account']?.currency));
}

// ----------------------------------------------------------------------------
// A recurring payment's fields (vault.md#recurring): its account, then while
// the host can write it its party, schedule (a period and a week's days or
// its day, as `scheduleLine` writes them, `scheduleField`; another schedule
// in words), first and last day,
// current amount (since when, and the earlier ones), how far a transaction may
// vary and its category, each writing the whole role (`setRecurringPaymentLocal`);
// else as text. Then its next occurrence after the statements.
// The rule a recurring payment's schedule field gave last, by its id: the
// schedule written keeps a week's days or the day of the month, so another
// period and back would lose the other. Drawn while the schedule is still
// the one it writes.
const givenRules = new Map();

function recurringPaymentFields(doc, add) {
    const { doc_id: id, 'recurring-payment': recurring } = doc;
    const account = entities.get(recurring.account);
    if (account) {
        add(t('props.account'), entityChip(account.id, account.title || t('untitled')),
            accEl('span', 'meta', account['bank-account']?.number ?? ''));
    }
    const amounts = amountsOf(recurring);
    const current = amounts.at(-1);
    const day = text => DATE_FORMAT.format(parseDate(text));
    const earlier = amounts.slice(0, -1).reverse()
        .map(entry => t('recurring.amount_from', { amount: amountText(entry.amount), day: day(entry.from) })).join(', ');
    const sinceText = current && t('recurring.since', { day: day(current.from) })
        + (earlier ? ` \u00b7 ${t('recurring.before', { earlier })}` : '');
    const since = current ? [accEl('span', 'meta', sinceText)] : [];
    const schedule = periodOf(recurring.schedule);
    if (!doc.writable) {
        if (recurring.party) add(t('props.party'), contactChip(recurring.party));
        add(t('props.schedule'), scheduleText(recurring.schedule ?? []));
        if (recurring.from) add(t('props.from'), day(recurring.from));
        if (recurring.until) add(t('props.until'), day(recurring.until));
        if (current) add(t('props.amount'), amountText(current.amount), ' ', ...since);
        if (recurring.vary != null) add(t('props.varies'), amountText(recurring.vary));
        if (recurring.category) add(t('props.category'), recurring.category);
    } else {
        // the role as it is now with `change`, a key whose value is null left
        // out; the field outlives the render that made it
        const write = change => {
            const next = { ...(entities.get(id)?.['recurring-payment'] ?? recurring), ...change };
            for (const key of Object.keys(next)) if (next[key] == null) delete next[key];
            setRecurringPaymentLocal(id, next);
        };
        add(t('props.party'), contactField('party', recurring.party, t('recurring.party_placeholder'), party => write({ party })));

        if (schedule) {
            const from = parseDate(recurring.from) ?? new Date();
            const given = givenRules.get(id);
            add(t('props.schedule'), scheduleField(given && scheduleLine(given, from) === recurring.schedule[0] ? given : schedule, {
                periods: PERIODS, from, key: 'schedule', bind: editField,
                onChange: rule => {
                    givenRules.set(id, rule);
                    write({ schedule: [scheduleLine(rule, from)] });
                },
            }));
        } else {
            add(t('props.schedule'), scheduleText(recurring.schedule ?? []));
        }

        const from = fieldInput('date', 'from', recurring.from ? localDay(parseDate(recurring.from)) : '', 'form-input props__date');
        editField(from, value => { if (value) write({ from: value }); });
        add(t('props.from'), from);
        const until = fieldInput('date', 'until', recurring.until ? localDay(parseDate(recurring.until)) : '', 'form-input props__date');
        editField(until, value => write({ until: value || null }));
        add(t('props.until'), until, ...(recurring.until ? [] : [accEl('span', 'meta', t('recurring.open_ended'))]));

        const amount = fieldInput('text', 'amount', current ? amountText(current.amount) : '', 'form-input recurring-payment-amount');
        editField(amount, value => {
            const n = parseAmount(value);
            const day = localDay(parseDate(current?.from ?? recurring.from));
            if (n != null) write({ amounts: withAmount(recurring, day, n).amounts });
        });
        add(t('props.amount'), amount, ...since);

        const vary = fieldInput('text', 'vary', recurring.vary != null ? amountText(recurring.vary) : '', 'form-input recurring-payment-amount');
        vary.placeholder = amountText(0);
        editField(vary, value => {
            const n = value.trim() ? parseAmount(value) : null;
            if (n == null && value.trim()) return;
            write({ vary: n == null ? null : Math.abs(n) });
        });
        add(t('props.varies'), vary, accEl('span', 'meta', t('recurring.vary_note')));

        const category = fieldInput('text', 'category', recurring.category ?? '', 'form-input');
        category.placeholder = t('category.none');
        offerCategories(category);
        editField(category, value => write({ category: value.trim() || null }));
        add(t('props.category'), category);
    }
    const next = nextOccurrence(doc);
    if (next) add(t('props.next'), DATE_FORMAT.format(next), ' ', accEl('span', 'meta', t('recurring.after_statements')));
}

// `input` offers the categories of a recurring payment: the app's (`CATEGORIES`) and
// those the vault's recurring payments use.
const categoryList = accEl('datalist');
categoryList.id = 'category-list';
document.body.append(categoryList);

function offerCategories(input) {
    input.setAttribute('list', categoryList.id);
    input.addEventListener('focus', () => {
        const used = new Set(CATEGORIES);
        for (const other of entities.values()) if (other['recurring-payment']?.category) used.add(other['recurring-payment'].category);
        categoryList.replaceChildren(...[...used].sort().map(name => {
            const option = accEl('option');
            option.value = name;
            return option;
        }));
    });
}

// ----------------------------------------------------------------------------
// The file a document stands for (vault.md#document; an email's attachment):
// its type's icon, the name it came with, its size and whether it is an
// encrypted PDF, and Open, which opens it in its app (`openOriginal`).
function originalField(doc) {
    const original = doc.document.original;
    const name = original.name ?? original.file ?? '';
    const size = original.size != null ? ` \u00b7 ${fileSize(original.size)}` : '';
    const encrypted = original.encrypted ? ` \u00b7 ${t('file.encrypted')}` : '';
    const open = accEl('button', 'icon-btn icon-btn--quiet');
    open.type = 'button';
    open.title = t('file.open');
    open.dataset.focusKey = 'open-file';
    open.append(iconEl('#i-open'));
    open.addEventListener('click', () => openOriginal(doc.doc_id));
    return [iconEl(fileIcon(name)), `${name}${size}${encrypted}`, open];
}

// ----------------------------------------------------------------------------
// When `ev` is: all day, its date or "date - date" (`end` is the day after
// the last); else "date, 10:00 - 11:00", or with both dates across days.
function whenText(ev) {
    const date = d => DATE_FORMAT.format(d);
    const time = d => TIME_FORMAT.format(d);
    const start = ev.date;
    if (ev.all_day) {
        const days = ev.end ? Math.round((ev.end - start) / 864e5) : 1;
        return days > 1 ? `${date(start)} \u2013 ${date(addDays(start, days - 1))}` : date(start);
    }
    if (!ev.end) return `${date(start)}, ${time(start)}`;
    if (sameDay(start, ev.end)) return `${date(start)}, ${time(start)} \u2013 ${time(ev.end)}`;
    return `${date(start)} ${time(start)} \u2013 ${date(ev.end)} ${time(ev.end)}`;
}

// ----------------------------------------------------------------------------
// " - moved from" where an occurrence's `exception` moved it from: the
// time on the same day, else the day; empty if it wasn't moved.
function movedText(exception, allDay) {
    const { start, original } = exception ?? {};
    if (!start || start.getTime() === original.getTime()) return '';
    const from = !allDay && sameDay(start, original) ? TIME_FORMAT.format(original) : DATE_FORMAT.format(original);
    return ` \u00b7 ${t('event.moved_from', { from })}`;
}
