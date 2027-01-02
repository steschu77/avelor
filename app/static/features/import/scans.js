// Import scans (import.md#import-scans; api.md#scans): the import of a folder
// watch, images or PDFs, opened by the Import button of its source or of its
// pane (the `watch.import` action), or of a folder picked for once
// (`import.images`, `import.pdfs`, import.md#files), and rendered into the expanded vault area
// while its op is "scans"; Esc and Ctrl+Enter through `registerVaultPage`.
// Built as it opens, then filled on a change.

import { keyedList, newEl, oncePerFrame, placeChildren, pressable, setAria } from '../../core/dom.js';
import { rpcCall, rpcOn } from '../../core/rpc.js';
import { TIME_FORMAT, compareText, fileSize, pageDate, parseDate } from '../../core/format.js';
import { registerAction, shortcutText } from '../../core/actions.js';
import { parts, t, textOf } from '../../core/text.js';
import { canRun, store } from '../../model/state.js';
import { entities, topicsFor, vaultSettings, watchSourceKey, watches } from '../../model/entities.js';
import { checkButton, setCheck } from '../../ui/check.js';
import { armedButton } from '../../ui/confirm.js';
import { IMPORT_ICON, iconEl } from '../../ui/icons.js';
import { penButton } from '../../ui/field.js';
import { clearDropMark, dropTarget } from '../../ui/dropzone.js';
import { informResult } from '../../ui/statusbar.js';
import {
  closeVaultArea, openVaultOp, registerVaultPage, replaceVaultPage,
} from '../../ui/page.js';
import {
  aiFix, aiMissingHint, aiModelOf, aiModelPicker,
} from '../workspace/models.js';
import { bringIn } from '../whose.js';
import { watchName, watchType } from '../workspace/folders.js';

const SCAN_GROUP_MS = 2 * 60 * 1000; // pages taken this close are one document
const SCAN_STRIP = 3; // thumbnails a document's strip shows at once
const SCAN_READ_ICON = '#i-book-open';
const SCAN_SPLIT_ICON = '#i-cut';
const SCAN_LIST_ICON = '#i-arrow-sync';
const SCAN_BEFORE_ICON = '#i-chevron-left';
const SCAN_AFTER_ICON = '#i-chevron-right';

let scan = null; // the page's state, see openScanImport
// The folders picked in this vault: id -> as the `watch` event has a watch.
const pickedFolders = new Map();

// The watch or picked folder imported from.
function scanWatch() {
  return pickedFolders.get(scan.watch) ?? watches.get(scan.watch);
}

// ----------------------------------------------------------------------------
// opening and closing

// Open the page for `watch_id` and list its files. The page of the same
// watch keeps its documents, as they were arranged.
function openScanImport(watch_id) {
  if (scan?.watch !== watch_id) {
    scan = {
      watch: watch_id,
      listing: false, // while `scan_list` is being answered
      listed: null, // when the files were listed
      listError: null,
      // file -> { file, size, taken, in_vault, read: { words, title,
      // encrypted } | null, status: 'queued' | 'reading' | 'failed' | null,
      // words, error, again, unread }: `again` while a file in the vault is
      // read again, to replace its text; `unread` once it is to be imported
      // without its text
      files: new Map(),
      showInVault: false, // the files in the vault listed too
      // [{ key, title (as typed), pages: [file], checked, error }]
      docs: [],
      nextDoc: 1,
      job: null, // the job reading this watch's files, which Stop ends
      error: null, // a refused read, import or open
      importing: false, // while `scan_import` is being answered
      dragging: null, // the page being dragged; rendering waits for the drop
      current: null, // the file shown large in "Files in folder"
      // `file|size|modified` -> { url, img }: a file's preview once the host
      // sent it (`url` empty: none), its <img> made once
      previews: new Map(),
    };
  }
  openVaultOp('scans', scanType()?.page.title ?? t('import.scans_title'));
  scanList();
}

registerVaultPage('scans', {
  close: closeVaultArea,
  submit: () => {
    if (scan) scanImport(scan.docs.filter(doc => doc.checked));
  },
});
registerAction({ id: 'watch.import', title: t('scans.import_from_folder'), run: openScanImport });
for (const [type, title] of [['images', t('import.images')], ['pdf', t('import.pdfs')]]) {
  registerAction({
    id: `import.${type}`, group: 'get', title, icon: IMPORT_ICON, page: true, when: () => canRun('scan_list'),
    run: () => bringIn(() => importFolder(type)),
  });
}

// Pick a folder and import its files of the watch type `type`, as a new watch
// of that type would take them.
function importFolder(type) {
  const { patterns } = watchType(type);
  const args = { title: t('import.pick_folder'), type, patterns, ...(type === 'images' && { collect: 'together' }) };
  rpcCall('scan_folder', args).then(({ watch }) => {
    if (!watch) return;
    pickedFolders.set(watch.id, watch);
    openScanImport(watch.id);
  });
}

// ----------------------------------------------------------------------------
// host answers and events

// The files as listed (`scan_list`'s answer) replace the ones shown; a
// failed read stays shown until the file is read again.
function onScanFiles(listing) {
  scan.listing = false;
  scan.listError = null;
  scan.listed = parseDate(listing.listed);
  scan.job = listing.job;
  const files = new Map();
  for (const f of listing.files) {
    const before = scan.files.get(f.file);
    const failed = !f.status && before?.status === 'failed';
    files.set(f.file, {
      file: f.file,
      size: f.size,
      taken: parseDate(f.taken),
      modified: f.modified,
      in_vault: f.in_vault,
      read: before?.again ? before.read : f.read,
      again: !!before?.again && !!f.in_vault,
      unread: !!before?.unread,
      status: f.status ?? (failed ? 'failed' : null),
      words: before?.words ?? 0,
      error: failed ? before.error : null,
    });
  }
  scan.files = files;
  scanArrange();
  scanRequestPreviews();
  scheduleRenderScans();
}

// A file's preview: a JPEG `data:` URL, or empty if it has none.
rpcOn('scan_preview', ({ watch, file, url }) => {
  const f = scan?.watch === watch ? scan.files.get(file) : null;
  if (!f) return;
  scan.previews.set(scanPreviewKey(f), { url, img: null });
  scheduleRenderScans();
});

// Where a file stands in a read: queued, reading (with the words so far),
// read, failed, or stopped.
rpcOn('scan_page', page => {
  const f = scan?.watch === page.watch ? scan.files.get(page.file) : null;
  if (!f) return;
  if (page.status === 'read') {
    const read = { words: page.words, title: page.title, encrypted: !!page.encrypted };
    Object.assign(f, { read, status: null, error: null });
    scanArrange();
  } else if (page.status === 'failed') {
    Object.assign(f, { status: 'failed', error: textOf(page.error) });
  } else if (page.status === 'stopped') {
    f.status = null;
  } else {
    Object.assign(f, { status: page.status, words: page.words ?? 0, error: null });
  }
  scheduleRenderScans();
});

// Imported documents (`scan_import`'s answer) leave the page, their files
// now in the vault, and the status bar tells them (`tellImported`); a
// document that failed stays, with its error.
function onScanImported(reply) {
  tellImported(reply.imported);
  for (const { files, id } of reply.imported) {
    for (const file of files) {
      const f = scanFile(file);
      if (f) Object.assign(f, { in_vault: id, again: false });
    }
  }
  for (const { files, error } of reply.failed) {
    const doc = scan.docs.find(d =>
      d.pages.length === files.length && d.pages.every((page, i) => page === files[i]));
    if (doc) doc.error = textOf(error);
  }
  scanArrange();
  scheduleRenderScans();
}

// What an import wrote, until its x: "Imported from Shoebox \u00b7 4 documents",
// one shown where it lives, more as the watch's entries.
function tellImported(imported) {
  if (!imported.length) return;
  const watch = scanWatch();
  const source = pickedFolders.has(scan.watch) ? 'files' : watchSourceKey(scan.watch);
  const text = [t('scans.imported_from', { watch: watch ? watchName(watch) : '' }),
    t('types.count_documents', { n: imported.length })].join(' \u00b7 ');
  informResult(text, imported.length === 1 ? { entity: imported[0].id } : { source });
}

// ----------------------------------------------------------------------------
// files and documents

// The type of the watch imported from (`watchType`).
function scanType() {
  return watchType(scanWatch()?.type);
}

function scanFile(file) {
  return scan.files.get(file);
}

// A page that belongs in a document: read, or to be imported without its
// text, and not in the vault yet; or read again to replace its document's
// text.
function scanReady(f) {
  return f?.in_vault ? !!f.read && !!f.again : !!f?.read || !!f?.unread;
}

// Being read, or waiting for it.
function scanBusy(f) {
  return f?.status === 'queued' || f?.status === 'reading';
}

// The files Files lists, by when they were taken: those not in the vault,
// read or not -- a read leaves the list as it was, so the documents under
// it hold still --, and with `showInVault` those in the vault.
function scanListed() {
  return [...scan.files.values()].filter(f => !f.in_vault || scan.showInVault).sort(scanByTaken);
}

// The files to read, by when they were taken: those not read and not in the
// vault, and with `showInVault` those in the vault not read again.
function scanUnread() {
  const toRead = f => (f.in_vault ? scan.showInVault && !(f.again && f.read) : !f.read);
  return [...scan.files.values()].filter(toRead).sort(scanByTaken);
}

// The document in the vault `doc` replaces: its pages', read again.
function scanDocReplaces(doc) {
  return scanFile(doc.pages[0])?.in_vault ?? null;
}

// Whether importing waits: for the vault being read (the host refuses it
// then), or for the import under way.
function scanImportBlocked() {
  return !canRun('scan_import') || scan.importing;
}

// Whether reading waits: for a model that works, where the watch needs one
// to read.
function scanReadBlocked() {
  return !!scanSetup().problem && !scanType()?.read.optional;
}

// The file shown large: the one chosen, else the first of `listed`.
function scanCurrent(listed = scanListed()) {
  return listed.find(f => f.file === scan.current) ?? listed[0];
}

function scanByTaken(a, b) {
  return a.taken - b.taken || compareText(a.file, b.file);
}

function scanNewDoc(pages) {
  return { key: scan.nextDoc++, title: '', pages, checked: true, error: null };
}

// Keep the documents in step with the files: pages that are gone, imported
// or no longer read leave their documents, and read pages that are in none
// are placed. What the user arranged stays.
function scanArrange() {
  for (const doc of scan.docs) doc.pages = doc.pages.filter(page => scanReady(scanFile(page)));
  scan.docs = scan.docs.filter(doc => doc.pages.length);
  const placed = new Set(scan.docs.flatMap(doc => doc.pages));
  const fresh = [...scan.files.values()].filter(f => scanReady(f) && !placed.has(f.file));
  for (const f of fresh.sort(scanByTaken)) scanPlace(f);
}

// Place the read page `f`: with an images watch's Collect "together", into
// the document that has a page taken within two minutes of it, before its
// first page taken later; otherwise into a document of its own. Documents
// go by the time of their first page.
function scanPlace(f) {
  const together = !!scanType()?.read.collect
    && (scanWatch()?.collect ?? 'together') === 'together';
  // A page read again joins only the pages of its own document.
  const near = page => scanFile(page).in_vault === f.in_vault
    && Math.abs(scanFile(page).taken - f.taken) <= SCAN_GROUP_MS;
  const doc = together && scan.docs.find(d => d.pages.some(near));
  if (doc) {
    const later = doc.pages.findIndex(page => scanFile(page).taken > f.taken);
    doc.pages.splice(later < 0 ? doc.pages.length : later, 0, f.file);
    return;
  }
  scan.docs.push(scanNewDoc([f.file]));
  scan.docs.sort((a, b) => scanFile(a.pages[0]).taken - scanFile(b.pages[0]).taken);
}

// What names the document while no title is typed (vault.md#titles): its
// first page's, else the file's name; of one it replaces, that one's.
function scanDocName(doc) {
  const replaces = scanDocReplaces(doc);
  if (replaces) return entities.get(replaces)?.title ?? scanStem(doc.pages[0]);
  return scanFile(doc.pages[0])?.read?.title || scanStem(doc.pages[0]);
}

function scanStem(file) {
  return file.split(/[\\/]/).pop().replace(/\.[^.]*$/, '');
}

// ----------------------------------------------------------------------------
// previews

// The key of `f`'s preview: a changed file needs a new one.
function scanPreviewKey(f) {
  return `${f.file}|${f.size}|${f.modified}`;
}

// Ask for the previews the page lacks: the file shown large first, then
// the documents' pages, then the other files not in the vault. A PDF has
// none yet.
function scanRequestPreviews() {
  if (!scanType()?.read.previews) return;
  const order = [scanCurrent()?.file, ...scan.docs.flatMap(doc => doc.pages), ...scan.files.keys()];
  const files = [...new Set(order)].filter(file => {
    const f = file && scanFile(file);
    return f && !f.in_vault && !scan.previews.has(scanPreviewKey(f));
  });
  if (files.length) rpcCall('scan_previews', { watch: scan.watch, files });
}

// The <img> of `f`'s preview, or null while there is none. It is made once,
// so it isn't decoded again.
function scanPreviewImg(f) {
  const preview = scan.previews.get(scanPreviewKey(f));
  if (!preview?.url) return null;
  if (!preview.img) {
    preview.img = newEl('img', 'scan-preview__img');
    preview.img.alt = '';
    preview.img.draggable = false;
    preview.img.src = preview.url;
  }
  return preview.img;
}

// Fill `box` with `f`'s preview, striped until it came, `after` following
// it; a double-click on the box opens the file in its default app.
function fillPreviewBox(box, f, title, after = []) {
  const img = scanPreviewImg(f);
  const none = scan.previews.get(scanPreviewKey(f))?.url === '';
  box.title = `${title} \u00b7 ${none ? t('scans.no_preview') : t('scans.double_click')}`;
  placeChildren(box, [...(img ? [img] : []), ...after]);
}

// ----------------------------------------------------------------------------
// actions: each answer is dropped if the page was opened for another watch
// meanwhile (`scan` is no longer the state that asked)

// While the vault is being read the list waits for its end (below).
function scanList() {
  const s = scan;
  s.listing = true;
  scheduleRenderScans();
  if (!canRun('scan_list')) return;
  rpcCall('scan_list', { watch: s.watch }, { channel: 'scan_list' }).then(listing => {
    if (scan === s) onScanFiles(listing);
  }, e => {
    if (e.code === 'superseded' || scan !== s) return;
    s.listing = false;
    s.listError = e.message;
    scheduleRenderScans();
  });
}

// The vault's model for reading, or what keeps it from reading
// (`aiModelOf`).
function scanSetup() {
  return aiModelOf(scanReadModel());
}

// The vault's model for reading, or null.
function scanReadModel() {
  return vaultSettings().reading.model ?? null;
}

// Pick the vault's model for reading.
function scanPickModel(choice) {
  const s = scan;
  rpcCall('set_vault_settings', { reading: { ...vaultSettings().reading, model: choice } }).catch(e => {
    if (scan !== s) return;
    s.error = e.message;
    scheduleRenderScans();
  });
}

// Read `files` with the OCR model; `again` reads files read before too, as
// do files in the vault, read again to replace their documents' text.
function scanRead(files, again = false) {
  if (scanReadBlocked() || !files.length) return;
  const s = scan;
  s.error = null;
  for (const f of files.map(scanFile).filter(f => f?.in_vault)) {
    Object.assign(f, { again: true, read: null });
    again = true;
  }
  scanArrange();
  const args = { watch: s.watch, files, again };
  rpcCall('scan_read', args).then(({ job }) => {
    if (scan === s) s.job = job;
  }, e => {
    if (scan !== s) return;
    s.error = e.message;
    scheduleRenderScans();
  });
}

// Import the files not read without their text: they join the documents.
function scanSkipReading() {
  for (const f of scanSkippable()) f.unread = true;
  scanArrange();
  scheduleRenderScans();
}

function scanSkippable() {
  return scanReadable().filter(f => !f.in_vault && !f.unread);
}

// Stop the read: the file being read and those waiting report `stopped`.
// A job that ended meanwhile needs no stop.
function scanStop() {
  if (!scan.job) return;
  rpcCall('cancel_job', { id: scan.job }).catch(e => {
    if (e.code !== 'not_found') throw e;
  });
}

// Open `file` in its default app; a refusal shows on the page.
function scanOpen(file) {
  const s = scan;
  rpcCall('scan_open', { watch: s.watch, file }).catch(e => {
    if (scan !== s) return;
    s.error = e.message;
    scheduleRenderScans();
  });
}

// Import `docs`, leaving out those with a page being read.
function scanImport(docs) {
  const ready = docs.filter(doc => !doc.pages.some(page => scanBusy(scanFile(page))));
  if (!ready.length || scanImportBlocked()) return;
  for (const doc of ready) doc.error = null;
  const s = scan;
  s.error = null;
  s.importing = true;
  const args = {
    watch: s.watch,
    docs: ready.map(doc => ({
      title: doc.title, files: doc.pages, replace: scanDocReplaces(doc) ?? undefined,
      unread: doc.pages.some(page => !scanFile(page).read) || undefined,
    })),
    topics: pickedFolders.has(s.watch) ? topicsFor('') : [],
  };
  rpcCall('scan_import', args).then(reply => {
    if (scan === s) onScanImported(reply);
  }, e => {
    if (scan === s) s.error = e.message;
  }).finally(() => {
    s.importing = false;
    scheduleRenderScans();
  });
  scheduleRenderScans();
}

// Move the page `file` into `doc`, before its page `before` (none: at its
// end); or, with no `doc`, into a document of its own after the one it
// left.
function scanMove(file, doc, before = null) {
  const from = scan.docs.find(d => d.pages.includes(file));
  if (!from || before === file) return;
  from.pages.splice(from.pages.indexOf(file), 1);
  if (doc) {
    const at = before ? doc.pages.indexOf(before) : -1;
    doc.pages.splice(at < 0 ? doc.pages.length : at, 0, file);
  } else {
    scan.docs.splice(scan.docs.indexOf(from) + 1, 0, scanNewDoc([file]));
  }
  scan.docs = scan.docs.filter(d => d.pages.length);
  scheduleRenderScans();
}

// One document per page: the first page keeps the document.
function scanSplit(doc) {
  const [first, ...rest] = doc.pages;
  doc.pages = [first];
  scan.docs.splice(scan.docs.indexOf(doc) + 1, 0, ...rest.map(page => scanNewDoc([page])));
  scheduleRenderScans();
}

// ----------------------------------------------------------------------------
// drag and drop: a page row is dragged onto a page (it goes before it), a
// document's head (it goes to its end), or the zone for a document of its
// own. The page isn't rendered during a drag, which would end it.

function scanDragStart(e, file) {
  scan.dragging = file;
  e.dataTransfer.effectAllowed = 'move';
  e.dataTransfer.setData('text/plain', file);
  e.currentTarget.classList.add('is-dragged');
  els.docs.list.classList.add('is-dragging');
}

function scanDragEnd(e) {
  clearDropMark();
  e.currentTarget.classList.remove('is-dragged');
  els.docs.list.classList.remove('is-dragging');
  if (!scan) return;
  scan.dragging = null;
  scheduleRenderScans();
}

// Make `el` a drop target: `onDrop(file)` gets the dragged page.
function scanDropTarget(el, onDrop) {
  dropTarget(el, {
    over: () => (scan?.dragging ? { el } : null),
    drop: () => {
      const file = scan.dragging;
      scan.dragging = null;
      onDrop(file);
    },
    effect: 'move',
  });
}

// The document the page `file` is in now, and those before and after it.
function scanDocOf(file) {
  const at = scan.docs.findIndex(doc => doc.pages.includes(file));
  return { doc: scan.docs[at], prev: scan.docs[at - 1], next: scan.docs[at + 1] };
}

// ----------------------------------------------------------------------------
// rendering: the page built for each opening (`of`, its state), its parts
// filled on a change; the file rows kept by file, the documents by key with
// their title box, the page rows by file (a page moved takes its row along)

const scheduleRenderScans = oncePerFrame(renderScans);
const els = {};

function renderScans() {
  if (!scan || scan.dragging || store.getState().vault_op !== 'scans') return;
  const watch = scanWatch();
  if (!watch) return;
  const opening = els.of !== scan || !els.page.isConnected;
  if (opening) buildScans();
  fillScanHead(watch);
  placeChildren(els.page, [els.head, els.blurb, fillScanFiles(), fillScanRead(),
    ...(scan.docs.length ? [fillScanDocs(), fillScanImport()] : [])]);
  if (opening) replaceVaultPage(els.page);
}

function buildScans() {
  els.of = scan;
  els.fileRows = keyedList(({ f }) => f.file, scanFileRow);
  // made again if `arranges` changed
  els.docRows = keyedList(({ doc, arranges }) => `${doc.key}\n${arranges}`, scanDocRow);
  els.pageRows = keyedList(({ file, arranges }) => `${file}\n${arranges}`, scanPageRow);
  els.page = newEl('div', 'page');
  els.head = newEl('div', 'page-head');
  els.title = newEl('span', 'page-title');
  els.where = newEl('span', 'mono mono--small scans__where');
  els.head.append(els.title, els.where);
  els.blurb = newEl('div', 'page-text');
  buildScanFiles();
  buildScanRead();
  buildScanDocs();
  buildScanImport();
}

function fillScanHead(watch) {
  const type = scanType();
  const patterns = watch.patterns.length ? watch.patterns.join(' ') : t('watch.no_file_types');
  els.title.textContent = type.page.title;
  els.where.textContent = `${watch.folder} \u00b7 ${patterns}`;
  const together = (watch.collect ?? 'together') === 'together';
  const blurb = type.page.blurb ?? (together ? t('scans.blurb_together') : t('scans.blurb_single'));
  els.blurb.textContent = `${blurb} ${t('scans.nothing_written')}`;
}

// Its steps, numbered as Fetch email's sections are. Files, the first: the
// files not in the vault, each with a Read button, where its read stands,
// or what it read to.
function buildScanFiles() {
  const f = els.files = {};
  f.part = newEl('section', 'scans__part');
  f.head = newEl('div', 'section-head', t('scans.section.files'));
  f.note = newEl('span', 'section-head__note');
  // the check that lists the files in the vault too, to read them again
  f.show = newEl('label', 'scans__show');
  f.showCheck = checkButton(() => {
    scan.showInVault = !scan.showInVault;
    scheduleRenderScans();
  });
  f.showLabel = newEl('span', 'label');
  f.show.append(f.showCheck, f.showLabel);
  f.again = newEl('button', 'tool');
  f.again.append(iconEl(SCAN_LIST_ICON));
  f.again.type = 'button';
  f.again.title = t('scans.list_again');
  f.again.addEventListener('click', () => scanList());
  f.listError = newEl('div', 'error-note');
  f.columns = newEl('div', 'list-row scans__file scans__file--head label');
  f.columnDate = newEl('span');
  f.columns.append(newEl('span', '', t('props.file')), f.columnDate, newEl('span', '', t('scans.size')), newEl('span'));
  f.list = newEl('div', 'scans__files');
  // the file selected, large
  f.figure = newEl('figure', 'scans__preview');
  f.preview = newEl('span', 'scan-preview scan-preview--large');
  f.preview.addEventListener('dblclick', () => {
    const current = scanCurrent();
    if (current) scanOpen(current.file);
  });
  f.name = newEl('span', 'mono mono--small import__file');
  f.taken = newEl('span', 'meta');
  f.figure.append(f.preview, f.name, f.taken);
  f.box = newEl('div', 'scans__unread');
  f.box.append(f.list, f.figure);
  f.empty = newEl('div', 'page-text scans__empty');
}

function fillScanFiles() {
  const f = els.files;
  const files = [...scan.files.values()];
  const listed = scanListed();
  const inVault = files.filter(file => file.in_vault).length;
  const fresh = scanUnread().filter(file => !file.in_vault).length;
  // The files kept from before stay shown while the list waits.
  f.note.textContent = !canRun('scan_list') ? t('scans.waiting')
    : !scan.listed ? t('scans.listing')
    : [t('scans.to_read', { n: fresh }), inVault && t('email.in_vault_n', { n: inVault }),
      t('scans.listed_at', { time: TIME_FORMAT.format(scan.listed) })]
      .filter(Boolean).join(' \u00b7 ');
  setCheck(f.showCheck, scan.showInVault, scan.showInVault ? t('scans.hide_in_vault') : t('scans.list_in_vault'));
  f.showLabel.textContent = t('scans.show_in_vault', { n: inVault });
  f.again.disabled = scan.listing;
  placeChildren(f.head, [f.note, ...(inVault ? [f.show] : []), f.again]);
  f.listError.textContent = scan.listError ?? '';

  let body = [];
  if (listed.length) {
    const blocked = scanReadBlocked();
    const current = scanCurrent(listed);
    f.columnDate.textContent = scanType().page.date;
    placeChildren(f.list, [f.columns, ...els.fileRows(listed.map(file => ({ f: file, blocked, current: file === current })))]);
    fillScanFigure(current);
    body = [f.box];
  } else if (scan.listed) {
    f.empty.textContent = files.length ? t('scans.all_in_vault') : t('scans.none_match');
    body = [f.empty];
  }
  placeChildren(f.part, [f.head, ...(scan.listError ? [f.listError] : []), ...body]);
  return f.part;
}

// Read the text, the second step: Read for the files not read yet -- none
// with nothing to read -- or, while the read's model can't, what is missing
// as its button (`aiFix`); Stop while reading, and the model it reads with.
function buildScanRead() {
  const r = els.read = { hint: [], hintOf: null };
  r.part = newEl('section', 'scans__part');
  r.head = newEl('div', 'section-head', t('scans.section.read'));
  r.foot = newEl('div', 'scans__foot');
  r.fix = newEl('button', 'btn btn--primary');
  r.fix.type = 'button';
  r.fix.addEventListener('click', ev => {
    const fix = scanReadFix();
    if (!fix) return;
    if (fix.menu) ev.stopPropagation();
    fix.run(r.fix);
  });
  r.readAllText = document.createTextNode('');
  r.readAll = newEl('button', 'btn btn--primary');
  r.readAll.type = 'button';
  r.readAll.append(iconEl(SCAN_READ_ICON), r.readAllText);
  r.readAll.addEventListener('click', () => scanRead(scanReadable().map(f => f.file)));
  r.skip = newEl('button', 'btn', t('scans.skip_reading'));
  r.skip.type = 'button';
  r.skip.addEventListener('click', scanSkipReading);
  r.stop = newEl('button', 'btn', t('scans.stop_reading'));
  r.stop.type = 'button';
  r.stop.addEventListener('click', scanStop);
  r.picker = newEl('button');
  r.by = newEl('span', 'note');
  r.by.append(...parts('scans.read_by', { picker: r.picker }));
  r.error = newEl('div', 'error-note');
}

function scanReadable() {
  return scanUnread().filter(f => !scanBusy(f));
}

function scanReadFix() {
  const ai = scanSetup();
  return scanReadable().length && ai.problem && !scanType()?.read.optional
    ? aiFix(ai, scanReadModel(), scanPickModel) : null;
}

function fillScanRead() {
  const r = els.read;
  const ai = scanSetup();
  const readable = scanReadable();
  const fix = scanReadFix();
  const foot = [];
  if (fix) {
    r.fix.textContent = fix.label;
    foot.push(r.fix);
  } else if (readable.length) {
    r.readAllText.textContent = readable.length === 1 ? t('scans.read_one') : t('scans.read_all', { n: readable.length });
    r.readAll.disabled = scanReadBlocked();
    foot.push(r.readAll);
  }
  if (scanSkippable().length) foot.push(r.skip);
  if ([...scan.files.values()].some(scanBusy)) foot.push(r.stop);
  aiModelPicker(scanReadModel(), scanPickModel, { button: r.picker });
  foot.push(r.by);
  if (ai.problem) foot.push(...scanHint(ai, !fix));
  placeChildren(r.foot, foot);
  r.error.textContent = scan.error ?? '';
  placeChildren(r.part, [r.head, r.foot, ...(scan.error ? [r.error] : [])]);
  return r.part;
}

// What the read's model lacks (`aiMissingHint`), kept while it says the
// same.
function scanHint(ai, open) {
  const r = els.read;
  const hint = aiMissingHint(ai, scanType()?.read.what ?? t('feature.ocr'), { open });
  const of = JSON.stringify([ai.account?.id ?? null, hint.map(el => el.outerHTML)]);
  if (r.hintOf !== of) {
    r.hintOf = of;
    r.hint = hint;
  }
  return r.hint;
}

// A file of Files: its name, when it was taken, its size, and Read, where
// its read stands, or what it read to; its error under it.
function scanFileRow({ f: { file } }) {
  const row = pressable(newEl('div', 'list-row scans__file'));
  row.addEventListener('click', () => {
    scan.current = file;
    scheduleRenderScans();
  });
  const name = newEl('span', 'mono mono--small import__file', file);
  name.title = file;
  const read = newEl('button', 'icon-btn icon-btn--quiet scans__read');
  read.append(iconEl(SCAN_READ_ICON));
  read.type = 'button';
  read.addEventListener('click', () => scanRead([file]));
  const kept = {
    row, name, read, date: newEl('span', 'meta'), size: newEl('span', 'meta'),
    status: newEl('span', 'meta scans__status'), error: newEl('div', 'error-note'),
  };
  return { fill: item => fillScanFile(kept, item) };
}

// Its row, and its error under it.
function fillScanFile(kept, { f, blocked, current }) {
  kept.row.classList.toggle('scans__file--in-vault', !!f.in_vault);
  setAria(kept.row, 'aria-current', current);
  kept.date.textContent = pageDate(f.taken, true);
  kept.size.textContent = fileSize(f.size);
  const busy = scanBusy(f);
  const ready = !busy && !!f.read && scanReady(f);
  if (busy) {
    kept.status.textContent = f.status === 'reading' ? t('scans.reading_words', { n: f.words }) : t('scans.queued');
  } else if (ready) {
    kept.status.textContent = scanWords(f);
  } else {
    kept.read.title = f.in_vault
      ? t('scans.read_again_in_vault')
      : f.status === 'failed' ? t('scans.read_again') : t('watch.label.read');
    kept.read.disabled = blocked;
  }
  placeChildren(kept.row, [kept.name, kept.date, kept.size, busy || ready ? kept.status : kept.read]);
  kept.error.textContent = f.error ?? '';
  return f.error ? [kept.row, kept.error] : [kept.row];
}

function fillScanFigure(f) {
  const { preview, name, taken } = els.files;
  fillPreviewBox(preview, f, f.file);
  name.textContent = f.file;
  name.title = f.file;
  taken.textContent = scanType().page.dated(pageDate(f.taken, true));
}

// Check, the third step: the documents of the read pages.
function buildScanDocs() {
  const d = els.docs = {};
  d.part = newEl('section', 'scans__part');
  d.head = newEl('div', 'section-head', t('scans.section.check'));
  d.note = newEl('span', 'section-head__note');
  d.head.append(d.note);
  d.select = newEl('div', 'select-bar');
  d.buttons = [[t('email.select.all'), true], [t('email.select.none'), false]].map(([label, checked]) => {
    const button = newEl('button', '', label);
    button.type = 'button';
    button.addEventListener('click', () => {
      for (const doc of scan.docs) doc.checked = checked;
      scheduleRenderScans();
    });
    return button;
  });
  d.arrange = newEl('span', 'select-bar__note', t('scans.drag_to_arrange'));
  d.list = newEl('div', 'import__docs');
  d.zone = newEl('div', 'label scans__newdoc', t('scans.drop_new_doc'));
  scanDropTarget(d.zone, file => scanMove(file, null));
  d.part.append(d.head, d.select, d.list);
}

function fillScanDocs() {
  const d = els.docs;
  const pages = scan.docs.reduce((n, doc) => n + doc.pages.length, 0);
  d.note.textContent = `${t('types.count_documents', { n: scan.docs.length })} \u00b7 ${t('scans.pages', { n: pages })}`;
  const arranges = !!scanType()?.read.collect;
  placeChildren(d.select, [...d.buttons, ...(arranges ? [d.arrange] : [])]);
  // the pages' rows of all documents at once, so a page moved to another
  // document keeps its row
  const rows = els.pageRows(scan.docs.flatMap((doc, index) => doc.pages.map((file, i) => ({ doc, index, file, i, arranges }))));
  const docs = els.docRows(scan.docs.map(doc => ({ doc, arranges, pages: rows.splice(0, doc.pages.length) })));
  placeChildren(d.list, [...docs, ...(arranges ? [d.zone] : [])]);
  return d.part;
}

// Import, the fourth step: the ticked documents into the vault.
function buildScanImport() {
  const i = els.import = { button: null, armedFor: null };
  i.part = newEl('section', 'scans__part');
  i.foot = newEl('div', 'scans__foot');
  i.label = document.createTextNode('');
  i.meta = newEl('span', 'meta');
  i.replacing = newEl('div', 'note scans__warning');
  i.part.append(newEl('div', 'section-head', t('scans.section.import')), i.foot);
}

function fillScanImport() {
  const i = els.import;
  const checked = scan.docs.filter(doc => doc.checked);
  const replacing = checked.filter(scanDocReplaces);
  // Replacing texts takes a second click; another set to replace asks again,
  // on a button made for it.
  const armedFor = replacing.map(doc => doc.key).join(' ');
  if (!i.button || i.armedFor !== armedFor) {
    i.armedFor = armedFor;
    i.button = newEl('button', 'btn btn--primary');
    i.button.type = 'button';
    i.button.append(iconEl(IMPORT_ICON), i.label);
    const run = () => scanImport(scan.docs.filter(doc => doc.checked));
    if (replacing.length) {
      i.button.classList.add('btn--danger');
      armedButton(i.button, t('scans.replace_again', { n: replacing.length }), run);
    } else {
      i.button.addEventListener('click', run);
    }
  }
  i.label.textContent = checked.length === scan.docs.length
    ? t('scans.import_all', { n: checked.length })
    : t('scans.import_n', { n: checked.length });
  i.button.disabled = !checked.length || scanImportBlocked();
  i.meta.textContent = scan.importing ? t('scans.importing') : !canRun('scan_import') ? t('scans.waiting') : shortcutText('Ctrl+Enter');
  i.replacing.textContent = t('scans.replacing', { n: replacing.length });
  placeChildren(i.foot, [i.button, i.meta, ...(replacing.length ? [i.replacing] : [])]);
  return i.part;
}

// A document to import; one of a watch whose pages are arranged
// (`arranges`) has Split, and its pages move. Its title box is kept with it.
function scanDocRow({ doc, arranges }) {
  const k = buildScanDoc(doc, arranges);
  return { el: k.row, fill: ({ pages }) => fillScanDoc(k, doc, pages, arranges) };
}

function buildScanDoc(doc, arranges) {
  const k = { importOne: null, armed: null };
  k.row = newEl('div', 'list-row import__doc');
  k.check = checkButton(() => {
    doc.checked = !doc.checked;
    scheduleRenderScans();
  });
  k.head = newEl('div', 'import__doc-head');
  if (arranges) scanDropTarget(k.head, file => scanMove(file, doc));
  const titleLine = newEl('div', 'import__title-line');
  const title = k.title = newEl('input', 'import__title');
  title.title = t('scans.proposed_title');
  title.spellcheck = false;
  // what names the document is there to edit, and stored only if changed
  title.addEventListener('focus', () => {
    if (!doc.title) title.value = scanDocName(doc);
  });
  title.addEventListener('blur', () => { title.value = doc.title; });
  title.addEventListener('input', () => {
    doc.title = title.value;
  });
  // Enter leaves it, as the other pen fields (ui.md#the-pen); Ctrl+Enter
  // imports
  title.addEventListener('keydown', e => {
    if (e.key !== 'Enter' || e.ctrlKey || e.isComposing) return;
    e.preventDefault();
    title.blur();
  });
  // its pen right after it (ui.md#the-pen), as a click into it does
  titleLine.append(title, penButton(t('scans.proposed_title'), () => {
    title.focus();
    title.select();
  }));
  k.meta = newEl('span', 'meta');
  const titleBox = newEl('div', 'import__doc-title');
  titleBox.append(titleLine, k.meta);
  k.read = scanButton(SCAN_READ_ICON, t('watch.label.read'), '', false, () => scanRead(doc.pages, true));
  k.split = arranges ? scanButton(SCAN_SPLIT_ICON, t('scans.split'), '', false, () => scanSplit(doc)) : null;
  k.acts = newEl('div', 'import__acts');
  k.head.append(titleBox, k.acts);
  k.error = newEl('div', 'error-note');
  k.strip = buildScanStrip(doc);
  k.pages = newEl('div', 'import__pages');
  k.body = newEl('div', 'import__doc-body');
  k.body.append(k.strip.el, k.pages);
  k.main = newEl('div', 'import__doc-main');
  k.row.append(k.check, k.main);
  return k;
}

function fillScanDoc(k, doc, pages, arranges) {
  const replaces = scanDocReplaces(doc);
  k.row.classList.toggle('import__doc--replace', !!replaces);
  setCheck(k.check, doc.checked, doc.checked ? t('scans.leave_out') : t('scans.include'));
  k.title.placeholder = scanDocName(doc);
  if (document.activeElement !== k.title && k.title.value !== doc.title) k.title.value = doc.title;

  const first = scanFile(doc.pages[0]);
  const size = !arranges ? scanWords(first) : t('scans.pages', { n: doc.pages.length });
  const replacedTitle = replaces && entities.get(replaces)?.title;
  const replaced = !replaces ? '' : ` \u00b7 ${replacedTitle ? t('scans.replaces', { title: replacedTitle }) : t('scans.replaces_its')}`;
  k.meta.textContent = `${size} \u00b7 ${pageDate(first.taken)}${replaced}`;

  const n = doc.pages.length;
  const busy = doc.pages.some(page => scanBusy(scanFile(page)));
  k.read.title = t('scans.read_pages_again', { n });
  k.read.disabled = busy || scanReadBlocked();
  if (k.split) {
    k.split.title = n > 1 ? t('scans.split_into', { n }) : t('scans.nothing_to_split');
    k.split.disabled = n < 2;
  }
  // replacing its document's text takes a second click, on a button made
  // for it
  if (!k.importOne || k.armed !== !!replaces) {
    k.armed = !!replaces;
    k.importOne = scanButton(IMPORT_ICON, t('watch.import'), '', false, replaces ? null : () => scanImport([doc]));
    if (replaces) {
      k.importOne.classList.add('btn--danger');
      armedButton(k.importOne, t('scans.replace_one_again'), () => scanImport([doc]));
    }
  }
  if (!k.importOne.hasAttribute('data-armed')) {
    k.importOne.title = canRun('scan_import') ? t('scans.import_as', { title: doc.title || scanDocName(doc) }) : t('vault.being_read');
  }
  k.importOne.disabled = busy || scanImportBlocked();
  placeChildren(k.acts, [k.read, ...(k.split ? [k.split] : []), k.importOne]);

  k.error.textContent = doc.error ?? '';
  fillScanStrip(k.strip, doc);
  placeChildren(k.pages, pages);
  const fileErrors = doc.pages.map(scanFile).filter(f => f.error).map(f => newEl('div', 'error-note', `${f.file}: ${f.error}`));
  placeChildren(k.main, [k.head, ...(doc.error ? [k.error] : []), k.body, ...fileErrors]);
}

// A page of the document `doc` (the `index`th): its number, file and words;
// where pages are arranged (`arranges`), the buttons that move a first or
// last page to the document before or after, and the row is dragged to move
// it anywhere. What its listeners need, they find when they run.
function scanPageRow({ file, arranges }) {
  const k = {};
  k.row = pressable(newEl('div', 'list-row import__page'));
  k.row.addEventListener('click', () => {
    const of = scanDocOf(file).doc;
    if (!of) return;
    of.current = file;
    scheduleRenderScans();
  });
  k.no = newEl('span', 'mono mono--small import__page-no');
  k.status = newEl('span', 'meta');
  k.row.append(k.no, newEl('span', 'mono mono--small import__file', file), k.status);
  if (arranges) {
    k.row.draggable = true;
    k.row.addEventListener('dragstart', e => scanDragStart(e, file));
    k.row.addEventListener('dragend', scanDragEnd);
    scanDropTarget(k.row, dragged => {
      const of = scanDocOf(file).doc;
      if (of) scanMove(dragged, of, file);
    });
    k.before = scanPageButton(SCAN_BEFORE_ICON, '', false, () => {
      const { prev } = scanDocOf(file);
      if (prev) scanMove(file, prev);
    });
    k.after = scanPageButton(SCAN_AFTER_ICON, '', false, () => {
      const { next } = scanDocOf(file);
      if (next) scanMove(file, next, next.pages[0]);
    });
    k.row.append(k.before, k.after);
  }
  return { el: k.row, fill: item => fillScanPage(k, item) };
}

function fillScanPage(k, { doc, index, file, i, arranges }) {
  const f = scanFile(file);
  setAria(k.row, 'aria-current', file === scanDocCurrent(doc));
  k.row.title = `${file} \u00b7 ${scanType().page.dated(pageDate(f.taken, true))}${arranges ? ` \u00b7 ${t('scans.drag_to_move')}` : ''}`;
  k.no.textContent = String(i + 1);
  let status = scanWords(f);
  if (f.status === 'reading') status = t('scans.reading_words', { n: f.words });
  else if (f.status === 'queued') status = t('scans.queued');
  else if (f.status === 'failed') status = t('scans.failed_with', { status });
  k.status.textContent = status;
  if (!arranges) return;

  const prev = scan.docs[index - 1];
  const next = scan.docs[index + 1];
  const first = i === 0;
  const last = i === doc.pages.length - 1;
  k.before.title = !first ? t('scans.only_first_joins') : prev ? t('scans.merge_before') : t('scans.no_doc_before');
  k.before.disabled = !(first && prev);
  k.after.title = !last ? t('scans.only_last_joins') : next ? t('scans.merge_after') : t('scans.no_doc_after');
  k.after.disabled = !(last && next);
}

// What the file `f` read to: its words, or that it is encrypted; or that it
// isn't read.
function scanWords(f) {
  if (!f.read) return t('scans.not_read_yet');
  return f.read.encrypted ? t('scans.encrypted') : t('scans.words', { n: f.read.words });
}

// The document's current page: the one chosen, else its first.
function scanDocCurrent(doc) {
  return doc.pages.includes(doc.current) ? doc.current : doc.pages[0];
}

// The thumbnails of up to three pages around the current one, with arrows
// to the others; a click makes a page current, a double-click opens it.
function buildScanStrip(doc) {
  const s = { thumbs: keyedList(({ file }) => file, scanThumb) };
  s.el = newEl('div', 'scan-strip');
  s.pages = newEl('div', 'scan-strip__pages');
  const step = by => () => {
    const to = doc.pages.indexOf(scanDocCurrent(doc)) + by;
    if (to < 0 || to >= doc.pages.length) return;
    doc.current = doc.pages[to];
    scheduleRenderScans();
  };
  s.before = scanPageButton(SCAN_BEFORE_ICON, t('scans.page_before'), false, step(-1));
  s.after = scanPageButton(SCAN_AFTER_ICON, t('scans.page_after'), false, step(1));
  s.where = newEl('span', 'meta');
  s.nav = newEl('div', 'scan-strip__nav');
  s.nav.append(s.before, s.where, s.after);
  s.el.append(s.pages);
  return s;
}

function fillScanStrip(s, doc) {
  const current = scanDocCurrent(doc);
  const at = doc.pages.indexOf(current);
  const n = doc.pages.length;
  const start = Math.min(Math.max(0, at - 1), Math.max(0, n - SCAN_STRIP));
  const shown = doc.pages.slice(start, start + SCAN_STRIP);
  placeChildren(s.pages, s.thumbs(shown.map((file, i) => ({ file, no: start + i + 1, current: file === current }))));
  if (n > SCAN_STRIP) {
    s.before.disabled = at < 1;
    s.after.disabled = at + 1 >= n;
    s.where.textContent = t('email.page_of', { from: start + 1, to: start + shown.length, n });
  }
  placeChildren(s.el, [s.pages, ...(n > SCAN_STRIP ? [s.nav] : [])]);
}

function scanThumb({ file }) {
  const el = newEl('button', 'scan-preview');
  el.type = 'button';
  el.addEventListener('dblclick', () => scanOpen(file));
  el.addEventListener('click', () => {
    const of = scanDocOf(file).doc;
    if (!of) return;
    of.current = file;
    scheduleRenderScans();
  });
  const noEl = newEl('span', 'scan-preview__no');
  const fill = ({ no, current }) => {
    noEl.textContent = String(no);
    fillPreviewBox(el, scanFile(file), t('scans.page_file', { no, file }), [noEl]);
    setAria(el, 'aria-current', current);
  };
  return { el, fill };
}

function scanButton(icon, label, title, disabled, onClick) {
  const button = newEl('button', 'btn');
  button.type = 'button';
  button.title = title;
  button.disabled = disabled;
  button.append(iconEl(icon), label);
  // Without `onClick`, the caller arms it (`armedButton`).
  if (onClick) button.addEventListener('click', onClick);
  return button;
}

function scanPageButton(icon, title, disabled, onClick) {
  const button = newEl('button', 'icon-btn icon-btn--quiet');
  button.append(iconEl(icon));
  button.type = 'button';
  button.title = title;
  button.disabled = disabled;
  button.addEventListener('click', onClick);
  return button;
}

// List once the vault is open, if the list waited for it.
store.subscribe(state => state.vault_state, vault_state => {
  if (vault_state === 'open' && scan?.listing) scanList();
  else scheduleRenderScans();
});

// Another vault knows none of the picked folders.
store.subscribe(state => state.vault_path, () => pickedFolders.clear());

// Re-render while shown when the op, the watch (its folder, patterns,
// Collect), the AI accounts or the vault's model for reading change. A removed watch takes
// its page along.
store.subscribe(
  [state => state.vault_op, state => state.vault_expanded, state => state.watches_rev, state => state.accounts_rev,
    state => state.settings_rev],
  ([vault_op]) => {
    if (scan && !scanWatch()) {
      scan = null;
      if (vault_op === 'scans') closeVaultArea();
      return;
    }
    scheduleRenderScans();
  });
