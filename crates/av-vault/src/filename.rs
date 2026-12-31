//! Generated filenames (vault.md#filenames): a presentation layer
//! over the frontmatter, `{YYYYMMDDThhmm}.{slug(name)}.{id4}.{type-id}.{ext}`.
//! Identity never depends on it -- that is the frontmatter `id`.

use av_utils::datetime::DateTime;

use crate::document::{Document, FileFormat};

// ----------------------------------------------------------------------------
const SLUG_LEN: usize = 20;

// ----------------------------------------------------------------------------
/// The generated filename for `doc`, from its `date` (now, if it has none),
/// `stored_name` (never the text, which would rename it as it is typed),
/// `id`, derived type, and file format.
pub(crate) fn generated_name(doc: &Document) -> String {
    let date = doc.date().unwrap_or_else(DateTime::now);
    name_with(&fn_date(&date), doc)
}

// ----------------------------------------------------------------------------
/// The name a file of `doc` called `name` takes after a save
/// (vault.md#filenames): its generated name, with `name`'s date part kept
/// if `doc` has no date, as its name would follow the clock. `None` if
/// `name` isn't a name generated for `doc`, or is the one already.
pub(crate) fn renamed(name: &str, doc: &Document) -> Option<String> {
    let (date, ext) = generated_parts(name, doc)?;
    if ext != doc.format().extension() {
        return None;
    }
    let date = doc.date().map_or_else(|| date.to_string(), |d| fn_date(&d));
    let new = name_with(&date, doc);
    (new != name).then_some(new)
}

// ----------------------------------------------------------------------------
/// The name of `doc`'s original called `file` once `doc`'s own file is
/// called `name` (vault.md#document): `name`'s stem with `file`'s own
/// ending, if both are named after `doc`. `None` if they aren't, or `file`
/// has that name already.
pub(crate) fn original_renamed(file: &str, doc: &Document, name: &str) -> Option<String> {
    let (_, ending) = generated_parts(file, doc)?;
    let (_, ext) = generated_parts(name, doc)?;
    let stem = name.strip_suffix(ext)?.strip_suffix('.')?;
    let new = format!("{stem}.{ending}");
    (new != file).then_some(new)
}

// ----------------------------------------------------------------------------
fn name_with(date: &str, doc: &Document) -> String {
    format!(
        "{date}.{}.{}.{}.{}",
        slug(doc.stored_name()),
        id4(doc),
        doc.kind().type_id(),
        doc.format().extension()
    )
}

// ----------------------------------------------------------------------------
/// The date part of `name` and what follows its type, if `name` has a
/// generated name's parts and `doc`'s `id4`.
fn generated_parts<'a>(name: &'a str, doc: &Document) -> Option<(&'a str, &'a str)> {
    let mut parts = name.splitn(5, '.');
    let (date, _slug, id, _type, rest) = (
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
        parts.next()?,
    );
    let is_date = date.len() == 13
        && date.bytes().enumerate().all(|(i, b)| match i {
            8 => b == b'T',
            _ => b.is_ascii_digit(),
        });
    (is_date && id == id4(doc)).then_some((date, rest))
}

// ----------------------------------------------------------------------------
/// Whether `stem`, a file's name without its extension, has the parts of a
/// generated one: a date, a slug, an `id4` and a type.
pub(crate) fn is_generated(stem: &str) -> bool {
    let parts: Vec<&str> = stem.split('.').collect();
    let [date, _slug, id, type_id] = parts[..] else {
        return false;
    };
    let digits = |text: &str| text.bytes().all(|b| b.is_ascii_digit());
    let dated = date.split_once('T').is_some_and(|(day, time)| {
        (day.len(), time.len()) == (8, 4) && digits(day) && digits(time)
    });
    dated
        && id.len() == 4
        && id.bytes().all(|b| b.is_ascii_hexdigit())
        && type_id.len() == 3
        && type_id.bytes().all(|b| b.is_ascii_lowercase())
}

// ----------------------------------------------------------------------------
fn id4(doc: &Document) -> String {
    let id = doc.id().to_string();
    id[id.len() - 4..].to_string()
}

// ----------------------------------------------------------------------------
/// The name of `doc`'s original (vault.md#document): its generated name
/// with the original's extension `ext` in place of its own, so the two sort
/// together. An extension the index reads gets `.txt` after it, so the file
/// is never taken for an entity; one that isn't a short ASCII word is `bin`.
pub(crate) fn original_name(doc: &Document, ext: &str) -> String {
    let name = generated_name(doc);
    let stem = name
        .rsplit_once('.')
        .map_or(name.as_str(), |(stem, _)| stem);
    let ext = ext.to_ascii_lowercase();
    match ext.as_str() {
        _ if FileFormat::of_extension(&ext).is_some() => format!("{stem}.{ext}.txt"),
        _ if ext.is_empty() || ext.len() > 8 || !ext.bytes().all(|b| b.is_ascii_alphanumeric()) => {
            format!("{stem}.bin")
        }
        _ => format!("{stem}.{ext}"),
    }
}

// ----------------------------------------------------------------------------
/// Lowercased, ASCII-folded, every other run of characters (spaces, dots,
/// punctuation) collapsed to one `-`, truncated to [`SLUG_LEN`]. Never
/// empty and never contains a dot, so a generated name always has five
/// segments.
pub(crate) fn slug(title: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for c in title.chars().flat_map(char::to_lowercase) {
        let folded = fold(c);
        if folded.is_empty() {
            dash = !out.is_empty();
            continue;
        }
        for f in folded.chars() {
            if out.len() == SLUG_LEN {
                break;
            }
            if dash {
                out.push('-');
                dash = false;
                if out.len() == SLUG_LEN {
                    break;
                }
            }
            out.push(f);
        }
    }
    let out = out.trim_end_matches('-');
    if out.is_empty() {
        "untitled".to_string()
    } else {
        out.to_string()
    }
}

// ----------------------------------------------------------------------------
/// A readable folder name for `title` (e.g. a calendar's events folder):
/// the title as is, with characters Windows doesn't allow in names
/// replaced by `-`, dots and spaces trimmed at both ends (the vault's walk
/// skips a name starting with a dot), and a `-` after a name Windows keeps
/// for a device (`CON`, `NUL`, …); [`slug`] if nothing is left.
pub fn folder_name(title: &str) -> String {
    let name: String = title
        .trim()
        .chars()
        .map(|c| match c {
            '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*' => '-',
            c if c.is_control() => '-',
            c => c,
        })
        .collect();
    let name = name.trim_matches(['.', ' ']);
    if name.trim_matches(['-', '.', ' ']).is_empty() {
        return slug(title);
    }
    let stem = name.split('.').next().unwrap_or(name);
    if DEVICES.contains(&stem.to_ascii_lowercase().as_str()) {
        return format!("{stem}-{}", &name[stem.len()..]);
    }
    name.to_string()
}

/// The names Windows keeps for devices, whatever follows a dot.
const DEVICES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8",
    "com9", "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

// ----------------------------------------------------------------------------
/// One lowercase character as ASCII slug characters; empty for a separator.
fn fold(c: char) -> &'static str {
    const ALNUM: &str = "abcdefghijklmnopqrstuvwxyz0123456789";
    if c.is_ascii_alphanumeric() {
        let i = ALNUM.find(c).unwrap_or(0);
        return &ALNUM[i..i + 1];
    }
    match c {
        'ä' | 'æ' => "ae",
        'ö' | 'ø' | 'œ' => "oe",
        'ü' => "ue",
        'ß' => "ss",
        'à' | 'á' | 'â' | 'ã' | 'å' | 'ā' => "a",
        'ç' | 'ć' | 'č' => "c",
        'è' | 'é' | 'ê' | 'ë' | 'ē' | 'ę' => "e",
        'ì' | 'í' | 'î' | 'ï' => "i",
        'ñ' | 'ń' => "n",
        'ò' | 'ó' | 'ô' | 'õ' => "o",
        'ù' | 'ú' | 'û' => "u",
        'ý' | 'ÿ' => "y",
        'š' | 'ś' => "s",
        'ž' | 'ź' | 'ż' => "z",
        'ł' => "l",
        _ => "",
    }
}

// ----------------------------------------------------------------------------
/// The `YYYYMMDDThhmm` filename prefix (vault.md#filenames):
/// to the minute, `T0000` for a date without a time.
fn fn_date(d: &DateTime) -> String {
    let (year, month, day) = d.date.to_ymd();
    let month: i32 = month.into();
    let (hour, minute, _) = d.time.map(|t| t.to_hms()).unwrap_or((0, 0, 0));
    format!("{year:04}{month:02}{day:02}T{hour:02}{minute:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn slugs_fold_collapse_and_truncate() {
        assert_eq!(slug("ID Card Renewal"), "id-card-renewal");
        assert_eq!(slug("Meißen.Report"), "meissen-report");
        assert_eq!(slug("  Über -- straße!  "), "ueber-strasse");
        assert_eq!(
            slug("Preparing the ID card appointment"),
            "preparing-the-id-car"
        );
        assert_eq!(
            slug("abcdefghijklmnopqrs tuv"),
            "abcdefghijklmnopqrs",
            "no trailing dash"
        );
        assert_eq!(slug("???"), "untitled");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn folder_names_stay_readable() {
        assert_eq!(folder_name("Personal"), "Personal");
        assert_eq!(folder_name("alex@example.com"), "alex@example.com");
        assert_eq!(
            folder_name(" Feiertage in Deutschland "),
            "Feiertage in Deutschland"
        );
        assert_eq!(folder_name("Work: Team/Ops"), "Work- Team-Ops");
        assert_eq!(folder_name("Trailing..."), "Trailing");
        assert_eq!(folder_name("???"), "untitled");
        assert_eq!(folder_name(""), "untitled");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn folder_names_are_neither_hidden_nor_devices() {
        assert_eq!(folder_name(".Family"), "Family");
        assert_eq!(folder_name(". Family"), "Family");
        assert_eq!(folder_name("CON"), "CON-");
        assert_eq!(folder_name("nul"), "nul-");
        assert_eq!(folder_name("com1.backup"), "com1-.backup");
        assert_eq!(folder_name("Console"), "Console");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn names_follow_the_vault_formula() {
        let text = "avelor:\n  id: 01a0c33f-4a20-7269-bc56-cf275a720bc1\nvia: created\nthread: {}\ntitle: \"ID Card Renewal\"\ndate: 2026-09-21T09:15:00Z\n";
        let doc = Document::load(text.into(), FileFormat::YAML);
        assert_eq!(
            generated_name(&doc),
            "20260921T0915.id-card-renewal.0bc1.thd.yaml"
        );

        let text = "---\navelor:\n  id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5\ntask: {}\ntitle: Renew\ndate: 2026-08-27\n---\n";
        let doc = Document::load(text.into(), FileFormat::Markdown);
        assert_eq!(generated_name(&doc), "20260827T0000.renew.c0f5.tsk.md");

        let text = "---\navelor:\n  id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5\ndocument: {}\ndate: 2026-08-27\n---\nMilk\n";
        let doc = Document::load(text.into(), FileFormat::Markdown);
        assert_eq!(
            generated_name(&doc),
            "20260827T0000.untitled.c0f5.doc.md",
            "never after its text"
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_generated_name_follows_its_entity() {
        let text = "---\navelor:\n  id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5\ntask: {}\ntitle: Renew\ndate: 2026-08-27\n---\n";
        let doc = Document::load(text.into(), FileFormat::Markdown);
        let renamed = |name| renamed(name, &doc);
        assert_eq!(renamed("20260827T0000.renew.c0f5.tsk.md"), None);
        assert_eq!(
            renamed("20260101T0900.old-title.c0f5.doc.md").as_deref(),
            Some("20260827T0000.renew.c0f5.tsk.md")
        );
        for name in [
            "Renew.md",
            "20260827T0000.renew.ffff.tsk.md",
            "20260827T0000.renew.c0f5.tsk.yml",
            "2026-08-27.renew.c0f5.tsk.md",
        ] {
            assert_eq!(renamed(name), None, "{name}: not generated for it");
        }

        let text = "---\navelor:\n  id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5\ntask: {}\ntitle: Renew\n---\n";
        let undated = Document::load(text.into(), FileFormat::Markdown);
        assert_eq!(
            super::renamed("20250101T1200.old.c0f5.tsk.md", &undated).as_deref(),
            Some("20250101T1200.renew.c0f5.tsk.md")
        );
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_original_follows_its_documents_name() {
        let text = "---\navelor:\n  id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5\ndocument: {}\ntitle: Rechnung\n---\n";
        let doc = Document::load(text.into(), FileFormat::Markdown);
        let name = "20261012T0930.rechnung.c0f5.doc.md";
        let follows = |file| original_renamed(file, &doc, name);
        assert_eq!(
            follows("20261012T0900.scan.c0f5.doc.pdf").as_deref(),
            Some("20261012T0930.rechnung.c0f5.doc.pdf")
        );
        assert_eq!(
            follows("20261012T0900.scan.c0f5.doc.md.txt").as_deref(),
            Some("20261012T0930.rechnung.c0f5.doc.md.txt")
        );
        assert_eq!(follows("20261012T0930.rechnung.c0f5.doc.pdf"), None);
        assert_eq!(follows("Rechnung.pdf"), None, "named by hand");
        let by_hand = original_renamed("20261012T0900.scan.c0f5.doc.pdf", &doc, "Rechnung.md");
        assert_eq!(by_hand, None, "its document named by hand");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_original_is_named_after_its_document() {
        let text = "---\navelor:\n  id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5\ndocument: {}\ntitle: Rechnung\ndate: 2026-10-12T09:30:00Z\n---\n";
        let doc = Document::load(text.into(), FileFormat::Markdown);
        let name = |ext| original_name(&doc, ext);
        assert_eq!(name("PDF"), "20261012T0930.rechnung.c0f5.doc.pdf");
        assert_eq!(name("md"), "20261012T0930.rechnung.c0f5.doc.md.txt");
        assert_eq!(name("yml"), "20261012T0930.rechnung.c0f5.doc.yml.txt");
        assert_eq!(name(""), "20261012T0930.rechnung.c0f5.doc.bin");
        assert_eq!(name("p f"), "20261012T0930.rechnung.c0f5.doc.bin");
        assert_eq!(name("toolongext"), "20261012T0930.rechnung.c0f5.doc.bin");
    }
}
