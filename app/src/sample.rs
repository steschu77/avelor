//! The sample vault, "Alex's papers" (`vault.md#sample`): a made-up vault the
//! exe carries (`app/sample`, written by `tools/forge`), opened as a copy the
//! user may change. It has a clock of its own, set to the day its story ends
//! on. It is the session's vault and never remembered, so the next start opens
//! the user's own.

use std::fs;
use std::path::{Path, PathBuf};

use av_store::catalog::Rows;
use av_utils::datetime::{Date, DateTime};
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_vault::schema::layout;
use serde::Deserialize;
use serde_json::json;

use crate::app::App;
use crate::protocol::Req;
use crate::sys::{self, Folders};
use crate::texts::Text;
use crate::vaults::{self, switch_vault_when_stopped};
use crate::{clock, embedded, me, outside, vault_settings};

pub(crate) mod ai;

/// The day its story ends on, 2027-01-02, as days since 1970.
const DAY: Date = Date::new(20_820);

/// Alex's contact: who the user is in it.
const ALEX: &str = "01a07772-b000-713b-8a40-dae23a1e74cd";

/// The files of `app/sample` (`build.rs`, `pack_sample`).
static PACKED: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/sample.z"));

// ----------------------------------------------------------------------------
/// The sample's state (`App::sample`).
#[derive(Default)]
pub struct Sample {
    /// The vault the command line named, if the sample took its place as the
    /// session's.
    from: Option<PathBuf>,
}

// ----------------------------------------------------------------------------
/// `{zone}`: this PC's time zone as the page names it, `Europe/Berlin`.
#[derive(Deserialize)]
pub struct Zone {
    zone: String,
}

impl Folders {
    // ------------------------------------------------------------------------
    /// The sample's copy, the vault.
    fn sample_copy(&self) -> PathBuf {
        self.sample.join("copy")
    }

    // ------------------------------------------------------------------------
    /// What the copy held before it was started over.
    fn sample_before(&self) -> PathBuf {
        self.sample.join("before")
    }
}

impl App {
    // ------------------------------------------------------------------------
    /// Whether the open vault is the sample.
    pub fn in_sample(&self) -> bool {
        self.vault.root() == Some(&*self.folders.sample_copy())
    }

    // ------------------------------------------------------------------------
    /// The day the sample's clock is set to, while it is open.
    pub fn sample_day(&self) -> Option<Date> {
        self.in_sample().then_some(DAY)
    }

    // ------------------------------------------------------------------------
    /// Whether the sample is open and the user has a vault to go back to
    /// (`leave_sample`).
    pub fn goes_back(&self) -> bool {
        self.in_sample() && (self.sample.from.is_some() || self.config.own_vault().is_some())
    }
}

// ----------------------------------------------------------------------------
/// `open_sample {zone}`: open the sample, its copy written first if there is
/// none. Answers `{path, me}`, the user being Alex in it.
pub fn open_sample(app: &mut App, req: Req, Zone { zone }: Zone) {
    if let Err(e) = check_zone(&zone) {
        return req.err(e);
    }
    let folders = app.folders.clone();
    app.run(
        move |_| make(&folders, &zone),
        |app, made| match made {
            Ok(()) => {
                open(app);
                req.ok(json!({ "path": app.folders.sample_copy(), "me": app.config.me() }));
            }
            Err(e) => req.save_failed(e, Text::new("sample.not_made")),
        },
    );
}

// ----------------------------------------------------------------------------
fn open(app: &mut App) {
    me::also(app, ALEX);
    let copy = app.folders.sample_copy();
    let before = app.config.set_session_vault(Some(copy.clone()));
    if before.as_deref() != Some(&*copy) {
        app.sample.from = before;
    }
    switch_vault_when_stopped(app, copy, Rows::Keep);
}

// ----------------------------------------------------------------------------
/// `leave_sample`: back to the vault one came from, the command line's or the
/// one remembered. Answers `{path}`; `not_found` without one.
pub fn leave_sample(app: &mut App, req: Req) {
    let from = app.sample.from.take();
    let Some(root) = from
        .clone()
        .or_else(|| app.config.own_vault().map(Path::to_path_buf))
    else {
        return req.err(Error::NotFound);
    };
    app.config.set_session_vault(from);
    switch_vault_when_stopped(app, root.clone(), Rows::Keep);
    req.ok(json!({ "path": root }));
}

// ----------------------------------------------------------------------------
/// `restart_sample {zone}`: the sample from the start, once the vault's work
/// has stopped; what the copy held is set aside until the next start, for
/// `undo_restart_sample`.
pub fn restart_sample(app: &mut App, req: Req, Zone { zone }: Zone) {
    if !app.in_sample() {
        return req.err(Error::NotFound);
    }
    if let Err(e) = check_zone(&zone) {
        return req.err(e);
    }
    let sample = app.folders.sample.clone();
    app.run(
        move |_| write_new(&sample, &zone),
        |app, written| match written {
            Ok(new) => {
                vaults::switch_vault_after(
                    app,
                    app.folders.sample_copy(),
                    Box::new(move |app| {
                        let (copy, before) = aside(app);
                        let _ = fs::remove_dir_all(&before);
                        let started = exchange(&copy, &new, &before);
                        let _ = fs::remove_dir_all(&new);
                        started.map_err(|e| failed(&e))
                    }),
                );
                req.ok(());
            }
            Err(e) => req.save_failed(e, Text::new("sample.not_made")),
        },
    );
}

// ----------------------------------------------------------------------------
/// `undo_restart_sample`: the copy as it was before it was started over, and
/// the other way round again. `not_found` once it is gone.
pub fn undo_restart_sample(app: &mut App, req: Req) {
    if !app.in_sample() || !app.folders.sample_before().is_dir() {
        return req.err(Error::NotFound);
    }
    vaults::switch_vault_after(
        app,
        app.folders.sample_copy(),
        Box::new(|app| {
            let (copy, before) = aside(app);
            let other = app.folders.sample.join(new_name());
            let undone = fs::rename(&before, &other)
                .map_err(Error::from)
                .and_then(|()| {
                    exchange(&copy, &other, &before).inspect_err(|_| {
                        let _ = fs::remove_dir(&before);
                        let _ = fs::rename(&other, &before);
                    })
                });
            let _ = fs::remove_dir(&other);
            undone.map_err(|e| failed(&e))
        }),
    );
    req.ok(());
}

// ----------------------------------------------------------------------------
/// The copy and where it is set aside, once nothing watches its folders any
/// more: Windows may keep a watched one where it is.
fn aside(app: &mut App) -> (PathBuf, PathBuf) {
    outside::vault_opened(app);
    (app.folders.sample_copy(), app.folders.sample_before())
}

// ----------------------------------------------------------------------------
fn failed(e: &Error) -> Text {
    log::warn!("The sample wasn't started over: {e}");
    Text::new("sample.not_restarted")
}

// ----------------------------------------------------------------------------
/// At the start: what a copy held before it was started over goes, and what
/// an interrupted write left.
pub fn tidy(folders: &Folders) {
    let copy = folders.sample_copy();
    for entry in fs::read_dir(&folders.sample)
        .into_iter()
        .flatten()
        .flatten()
    {
        if entry.path() != copy {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

// ----------------------------------------------------------------------------
/// A zone's name goes into YAML as it is.
fn check_zone(zone: &str) -> Result<()> {
    let fits = |c: char| c.is_ascii_alphanumeric() || "_+-/".contains(c);
    if zone.is_empty() || !zone.chars().all(fits) {
        return Err(Error::InvalidArgument { arg: "zone".into() });
    }
    Ok(())
}

// ----------------------------------------------------------------------------
/// The copy, written if there is none.
fn make(folders: &Folders, zone: &str) -> Result<()> {
    let copy = folders.sample_copy();
    let there = || copy.join(layout::VAULT_SETTINGS).is_file();
    if there() {
        return Ok(());
    }
    let new = write_new(&folders.sample, zone)?;
    if let Err(e) = fs::rename(&new, &copy) {
        let _ = fs::remove_dir_all(&new);
        // Another call may have been the first.
        if !there() {
            return Err(e.into());
        }
    }
    Ok(())
}

// ----------------------------------------------------------------------------
fn new_name() -> String {
    format!("new-{}", Id::generate())
}

// ----------------------------------------------------------------------------
/// Write the sample to a new folder in `dir`, its times in this PC's zone,
/// called `zone`.
fn write_new(dir: &Path, zone: &str) -> Result<PathBuf> {
    let new = dir.join(new_name());
    let written = placed(unpack(&embedded::bytes(PACKED)), zone, sys::utc_offset)
        .into_iter()
        .try_for_each(|(name, bytes)| {
            let path = new.join(name);
            fs::create_dir_all(path.parent().unwrap_or(&new))?;
            fs::write(path, bytes)
        })
        .map_err(Error::from)
        .and_then(|()| vault_settings::create(&new));
    written
        .inspect_err(|_| {
            let _ = fs::remove_dir_all(&new);
        })
        .map(|()| new)
}

// ----------------------------------------------------------------------------
/// Move what `copy` holds into `before`, which is made, and what `new` holds
/// into `copy`; on a failure everything goes back.
fn exchange(copy: &Path, new: &Path, before: &Path) -> Result<()> {
    fs::create_dir_all(before)?;
    move_all(copy, before)?;
    move_all(new, copy).inspect_err(|_| {
        let _ = move_all(before, copy);
    })
}

// ----------------------------------------------------------------------------
/// Move the entries of the folder `from` into `to`; on a failure those moved
/// go back.
fn move_all(from: &Path, to: &Path) -> Result<()> {
    let mut moved = Vec::new();
    for entry in fs::read_dir(from)? {
        let name = entry?.file_name();
        if let Err(e) = fs::rename(from.join(&name), to.join(&name)) {
            for name in moved {
                let _ = fs::rename(to.join(&name), from.join(&name));
            }
            return Err(e.into());
        }
        moved.push(name);
    }
    Ok(())
}

// ----------------------------------------------------------------------------
/// The packed files, each as `<length> <path>\n` and its bytes.
fn unpack(packed: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    let mut rest = packed;
    while let Some(end) = rest.iter().position(|&b| b == b'\n') {
        let head = String::from_utf8_lossy(&rest[..end]);
        let (len, path) = head.split_once(' ').expect("a packed file's head");
        let (bytes, next) = rest[end + 1..].split_at(len.parse().expect("its length"));
        files.push((path.to_string(), bytes.to_vec()));
        rest = next;
    }
    files
}

// ----------------------------------------------------------------------------
/// `files` with the story's wall times, which they write without a zone, as
/// the same times of day on this PC, whose zone is called `zone` and is
/// `offset` ahead of UTC at a unix time; a file named by its date (and the
/// original beside it) follows it.
fn placed(
    files: Vec<(String, Vec<u8>)>,
    zone: &str,
    offset: impl Fn(i64) -> i64,
) -> Vec<(String, Vec<u8>)> {
    let mut stems = Vec::new();
    let mut files: Vec<_> = files
        .into_iter()
        .map(|(path, bytes)| {
            if !(path.ends_with(".md") || path.ends_with(".yaml")) {
                return (path, bytes);
            }
            let text = String::from_utf8(bytes).expect("the sample's texts are UTF-8");
            let mut text = in_utc(&text, &offset)
                .replace("tz: local\n", &format!("tz: {zone}\n"))
                .replace("TZID=local:", &format!("TZID={zone}:"));
            let stem = path.rsplit_once('.').map_or("", |(stem, _)| stem);
            if let Some(new) = dated_stem(stem, &text) {
                let name = |stem: &str| format!("{}.", stem.rsplit('/').next().unwrap_or(stem));
                text = text.replace(&name(stem), &name(&new));
                stems.push((format!("{stem}."), format!("{new}.")));
            }
            (path, text.into_bytes())
        })
        .collect();
    for (path, _) in &mut files {
        let stem = stems.iter().find(|(old, _)| path.starts_with(old.as_str()));
        if let Some((old, new)) = stem {
            *path = path.replacen(old, new, 1);
        }
    }
    files
}

// ----------------------------------------------------------------------------
/// The path `stem` with the date of its entity's `text` in its name, if it is
/// named by another.
fn dated_stem(stem: &str, text: &str) -> Option<String> {
    const STAMP: usize = "20270102T0700".len();
    let (folder, name) = stem.rsplit_once('/')?;
    let (was, rest) = name.split_at_checked(STAMP)?;
    if !rest.starts_with('.') || was.as_bytes()[8] != b'T' {
        return None;
    }
    let date = text.lines().find_map(|line| line.strip_prefix("date: "))?;
    let date = DateTime::from_iso8601(date).ok()?.as_iso8601();
    let digits = date.replace(['-', ':'], "");
    let now = digits
        .get(..STAMP)
        .map_or_else(|| format!("{digits}T0000"), str::to_string);
    (now != was).then(|| format!("{folder}/{now}{rest}"))
}

// ----------------------------------------------------------------------------
/// `text` with each date-time without a zone, `2027-01-02T07:00:00`, in UTC.
fn in_utc(text: &str, offset: &impl Fn(i64) -> i64) -> String {
    const SHAPE: &[u8] = b"0000-00-00T00:00:00";
    let bytes = text.as_bytes();
    let fits = |at: usize| {
        let shaped = bytes[at..].len() >= SHAPE.len()
            && SHAPE.iter().zip(&bytes[at..]).all(|(s, b)| match s {
                b'0' => b.is_ascii_digit(),
                s => s == b,
            });
        let after = bytes.get(at + SHAPE.len());
        shaped && after.is_none_or(|b| b.is_ascii_whitespace())
    };
    let mut out = String::with_capacity(text.len());
    let mut from = 0;
    for (at, _) in text.match_indices(|c: char| c.is_ascii_digit()) {
        if at < from || !fits(at) {
            continue;
        }
        let end = at + SHAPE.len();
        if let Ok(local) = DateTime::from_iso8601(&text[at..end]) {
            out.push_str(&text[from..at]);
            out.push_str(&clock::utc_of(local, offset).as_iso8601());
            from = end;
        }
    }
    out.push_str(&text[from..]);
    out
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use av_vault::vault::{Entry, Index};
    use serde_json::Value;

    use super::*;
    use crate::testing::Harness;

    // ------------------------------------------------------------------------
    /// The sample written to `dir` for a zone `hours` ahead of UTC, and read.
    fn written(dir: &Path, zone: &str, hours: i64) -> Index {
        let files = placed(unpack(&embedded::bytes(PACKED)), zone, |_| hours * 3600);
        for (name, bytes) in files {
            let path = dir.join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, bytes).unwrap();
        }
        Index::build(dir)
    }

    // ------------------------------------------------------------------------
    fn titled<'a>(index: &'a Index, title: &str) -> &'a Entry {
        let found = |e: &&Entry| e.doc().shown_title() == title;
        index.all().iter().find(found).unwrap()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_storys_hours_are_every_pcs() {
        let h = Harness::new("sample-hours");
        for (zone, hours) in [("America/Chicago", -6), ("Europe/Berlin", 1)] {
            let dir = h.dir().join(zone);
            let index = written(&dir, zone, hours);
            let utc = |hour: i64| format!("2026-11-04T{:02}:00:00Z", hour - hours);

            // Made in the story's zone: 7:00 anywhere, in the PC's own zone.
            let bins = titled(&index, "Recycling ♻️").doc();
            let event = bins.roles().event.as_ref().unwrap();
            assert_eq!(event.start.unwrap().as_iso8601(), utc(7), "{zone}");
            assert_eq!(event.tz.as_deref(), Some(zone));
            let soccer = titled(&index, "Lisa — soccer practice");
            let text = fs::read_to_string(soccer.path()).unwrap();
            assert!(
                text.contains(&format!("TZID={zone}:20261126T163000")),
                "{text}"
            );

            // In a zone of its own: the same instant.
            let call = titled(&index, "Video call with Oma").doc();
            assert_eq!(call.date().unwrap().as_iso8601(), "2026-11-07T18:00:00Z");
        }
    }

    // ------------------------------------------------------------------------
    /// As `the_forged_vault_loads` (av-vault): each file reads, and is named
    /// as the app names it, so that a save renames none.
    #[test]
    fn the_sample_loads_and_its_files_are_named_by_their_dates() {
        let h = Harness::new("sample-loads");
        let index = written(h.dir(), "Asia/Tokyo", 9);
        assert!(index.broken().is_empty(), "{:?}", index.broken().len());
        let alex = index.get(&Id::parse(ALEX).unwrap()).unwrap();
        assert_eq!(alex.shown_title(), "Alexander Yahnek");
        for entry in index.all() {
            let name = entry.path().file_name().unwrap().to_str().unwrap();
            let doc = entry.doc();
            if let Some(date) = doc.date() {
                let stamp = date.as_iso8601().replace(['-', ':'], "");
                assert!(name.starts_with(&stamp[..8]), "{name}: {stamp}");
            }
            let original = doc
                .roles()
                .document
                .as_ref()
                .and_then(|d| d.original.as_ref());
            if let Some(file) = original.and_then(|original| original.file.as_deref()) {
                let path = entry.path().with_file_name(file);
                assert!(path.is_file(), "{}", path.display());
            }
            for to in doc.linked_to() {
                assert!(index.get(to).is_some(), "{name} links to {to}");
            }
        }
    }

    // ------------------------------------------------------------------------
    /// What the page's puzzles name (`model/puzzles.js`) is in the sample, and
    /// the words they have typed find it.
    #[test]
    fn the_puzzles_entries_are_in_the_sample() {
        let mut h = Harness::new("sample-puzzles");
        opened(&mut h);
        let puzzles = include_str!("../static/model/puzzles.js");
        let ids: Vec<&str> = puzzles.split('\'').filter(|s| s.len() == 36).collect();
        assert_eq!(ids.len(), 9);
        let index = h.app.vault.index();
        let statements: String = index
            .all()
            .iter()
            .filter(|e| e.doc().roles().statement.is_some())
            .map(|e| fs::read_to_string(e.path()).unwrap())
            .collect();
        for id in &ids {
            let entity = index.get(&Id::parse(id).unwrap()).is_some();
            assert!(
                entity || statements.contains(&format!("- id: {id}")),
                "{id}"
            );
        }

        // Ask on Eleanor's page opens the conversation linked to her.
        let id_of = |name: &str| {
            let (_, rest) = puzzles.split_once(&format!("const {name} = '")).unwrap();
            rest[..36].to_string()
        };
        let eleanor = Id::parse(&id_of("ELEANOR")).unwrap();
        let shelby = index.get(&Id::parse(&id_of("SHELBY")).unwrap()).unwrap();
        assert!(shelby.linked_to().contains(&eleanor));

        for (words, name) in [("title", "TITLE"), ("movers are here", "FAMILY")] {
            let sent = h.call_waiting("search", json!({ "text": words, "by": "filter" }));
            let reply = sent.iter().find(|m| m.get("re").is_some()).unwrap();
            let hits = reply["ok"]["hits"].as_array().unwrap();
            let id = id_of(name);
            assert!(hits.iter().any(|hit| hit["id"] == *id), "{words}: {hits:?}");
        }
    }

    // ------------------------------------------------------------------------
    /// The sample opened from `h`'s page; its `vault` event.
    fn opened(h: &mut Harness) -> Value {
        let sent = h.call_waiting("open_sample", json!({ "zone": "Europe/Berlin" }));
        vault_event(h, sent)
    }

    // ------------------------------------------------------------------------
    /// The `vault` event of the opening under way, the first of `sent` or of
    /// what follows.
    fn vault_event(h: &mut Harness, mut sent: Vec<Value>) -> Value {
        h.wait_indexed();
        sent.extend(crate::testing::parse(&h.take()));
        let event = sent.iter().find(|m| m["ev"] == "vault");
        event.unwrap_or_else(|| panic!("{sent:?}"))["data"].clone()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_sample_is_the_sessions_vault_and_left_for_ones_own() {
        let mut h = Harness::with_vault("sample-open", &[("a.md", "# A\n")]);
        let own = h.vault();
        let vault = opened(&mut h);
        let told = [&vault["sample"], &vault["back"], &vault["today"]];
        assert_eq!(told, [&json!(true), &json!(true), &json!("2027-01-02")]);
        assert_eq!(h.app.today().as_iso8601(), "2027-01-02");
        assert!(me::by(&h.app).is_some(), "Alex");

        // Opened again by a reload, not by the next start.
        assert_eq!(h.app.config.vault(), Some(&*h.app.folders.sample_copy()));
        let saved = crate::config::load_config(h.dir()).unwrap();
        assert_eq!(saved.vault(), Some(&*own));

        let sent = h.call("leave_sample", json!({}));
        assert_eq!(h.app.clock_day(), None);
        let vault = vault_event(&mut h, sent);
        let told = [&vault["sample"], &vault["back"], &vault["today"]];
        assert_eq!(told, [&json!(false), &json!(false), &json!(null)]);
        assert_eq!(h.app.vault.root(), Some(&*own));
        assert_eq!(h.app.config.vault(), Some(&*own));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn without_a_vault_of_ones_own_there_is_no_way_back() {
        let mut h = Harness::new("sample-first");
        assert_eq!(opened(&mut h)["back"], json!(false));
        let sent = h.call("leave_sample", json!({}));
        assert_eq!(sent[0]["err"]["code"], "not_found");
        let sent = h.call("open_sample", json!({ "zone": "a: b" }));
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_start_over_is_undone_and_gone_with_the_next_start() {
        let mut h = Harness::new("sample-restart");
        opened(&mut h);
        let folders = h.app.folders.clone();
        let note = folders.sample_copy().join("Documents/mine.md");
        let count = |h: &Harness| h.app.vault.index().all().len();
        let first = count(&h);
        fs::write(&note, "# Mine\n").unwrap();

        // What was changed is kept as the sample opens again.
        opened(&mut h);
        assert_eq!((note.is_file(), count(&h)), (true, first + 1));

        let sent = h.call_waiting("restart_sample", json!({ "zone": "Europe/Berlin" }));
        vault_event(&mut h, sent);
        assert_eq!((note.is_file(), count(&h)), (false, first));

        let sent = h.call("undo_restart_sample", json!({}));
        vault_event(&mut h, sent);
        assert_eq!((note.is_file(), count(&h)), (true, first + 1));

        tidy(&folders);
        let left: Vec<_> = fs::read_dir(&folders.sample).unwrap().collect();
        assert_eq!(left.len(), 1);
        let sent = h.call("undo_restart_sample", json!({}));
        assert_eq!(sent[0]["err"]["code"], "not_found");
        assert!(note.is_file());
    }
}
