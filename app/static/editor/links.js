// Links (editor.md#links): which open outside the app, and which URLs are
// safe to keep.

// Whether `url` may open outside the app: a web, email or phone link
// (editor.md#links), as the host's `is_link` has it, which `open_url` asks.
export function isLink(url) {
  return /^(https?:\/\/|mailto:|tel:)/i.test(url);
}

// `url` as the content keeps it, or null: relative, a link that opens or one
// into the vault (`id:`, vault.md#links-in-content) -- never `javascript:`.
// What a browser passes over in a URL goes, or it would hide the scheme.
export function safeUrl(url) {
  const clean = url.replace(/^[\0-\x20\s]+|[\0-\x20\s]+$|[\t\n\r]/g, '');
  const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(clean)?.[1].toLowerCase();
  return clean && (!scheme || scheme === 'id' || isLink(clean)) ? clean : null;
}

// The address `text` stands for, `{ url, sure }`, or null: a link that opens,
// an email address, or a web one without its scheme -- unless it starts
// with `www.` not `sure`, as a file's name looks the same (report.pdf).
export function linkFrom(text) {
  const typed = safeUrl(text);
  if (!typed || /\s/.test(typed)) return null;
  if (isLink(typed)) return /^[a-z]+:(\/\/)?$/i.test(typed) ? null : { url: typed, sure: true };
  if (/^[^@:/?#]+@[^@:/?#]+\.[^@:/?#.]+$/.test(typed)) return { url: `mailto:${typed}`, sure: true };
  if (!/^[^@:/?#.]+(\.[^@:/?#.]+)*\.[a-z]{2,}([/?#].*)?$/i.test(typed)) return null;
  return { url: `https://${typed}`, sure: /^www\./i.test(typed) };
}
