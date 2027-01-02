//! Importing the vault's files that aren't Avelor's yet (`import.md#notes`):
//! what the page is told about one, `import_note` and `import_notes`, and the
//! backup it can make first.

use std::fs::{self, File};
use std::io::{BufWriter, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use av_utils::cancel::Cancel;
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::id::Id;
use av_utils::zip;
use av_vault::document::Document;
use av_vault::vault::{FileStep, SaveOutcome};
use serde::Serialize;
use serde_json::json;

use crate::app::App;
use crate::edits::{answer, named};
use crate::jobs::JobKind;
use crate::protocol::Req;
use crate::sys;
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// What the import would make of a file not imported yet, for its card.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
pub struct ImportMeta {
    /// The keys it drops.
    drops: Vec<String>,
    /// Whether the file was Avelor's before, and lost its block.
    own: bool,
    /// Why it can't be imported.
    #[serde(skip_serializing_if = "Option::is_none")]
    refused: Option<String>,
}

impl ImportMeta {
    // ------------------------------------------------------------------------
    /// Of `doc`; `None` for an entity or a broken file.
    pub fn of(doc: &Document) -> Option<Self> {
        Some(match doc.adoption()? {
            Ok(adoption) => ImportMeta {
                drops: adoption.drops,
                own: adoption.own,
                refused: None,
            },
            Err(why) => ImportMeta {
                refused: Some(why),
                ..Default::default()
            },
        })
    }
}

// ----------------------------------------------------------------------------
/// `import_note {id}`: import the file where it is, as a step to undo.
pub fn import_note(app: &mut App, req: Req, id: Id) {
    let step = Text::new("undo.import_note").arg("title", named(app, &id));
    let result = app.step(&req, step, |index, changes| index.import_note(&id, changes));
    answer(app, req, result, Some(id));
}

// ----------------------------------------------------------------------------
/// The import of many files; stopped, it ends after the one under way.
static IMPORT: JobKind = JobKind {
    name: "Note import",
    vault_bound: true,
    stop: Some(|_, _| {}),
    resume: None,
};

/// How long files are written before the window has its turn.
/// One file at a time in the tests, which stop it in between.
const SLICE: Duration = Duration::from_millis(if cfg!(test) { 0 } else { 40 });

// ----------------------------------------------------------------------------
/// An import of many files under way.
struct NoteImport {
    req: Req,
    left: std::vec::IntoIter<Id>,
    total: usize,
    imported: usize,
    failed: usize,
    /// What it wrote, one step once it ends.
    steps: Vec<FileStep>,
    /// The name of the backup made first.
    backup: Option<String>,
}

// ----------------------------------------------------------------------------
/// `import_notes {ids, backup?}`: import each file where it is, as a job and
/// one step to undo; with `backup` they are first copied into a ZIP file
/// beside the vault, and none is imported if that fails. Answers `{imported,
/// failed, backup?}`, how many and the ZIP file's name, once it ends; a
/// stopped one keeps what it imported.
pub fn import_notes(app: &mut App, req: Req, ids: Vec<Id>, backup: bool) {
    let copied = if backup {
        to_copy(app, &ids)
    } else {
        Vec::new()
    };
    let total = ids.len();
    let job = app.start_job(&IMPORT, Text::new("notes.importing"), total);
    let import = NoteImport {
        req,
        left: ids.into_iter(),
        total,
        imported: 0,
        failed: 0,
        steps: Vec::new(),
        backup: None,
    };
    if copied.is_empty() {
        return go_on(app, job, import);
    }
    app.set_job_waiting(job, Some(Text::new("notes.backing_up")));
    let root = app.vault.root().unwrap_or(Path::new("")).to_path_buf();
    let day = app.today().date;
    app.run_job(
        job,
        move |cancel| back_up(&root, &day.as_iso8601(), &copied, cancel),
        move |app, made| backed_up(app, job, import, made),
    );
}

// ----------------------------------------------------------------------------
/// Import the files once their backup is `made`, or end the job `job`.
fn backed_up(app: &mut App, job: Id, mut import: NoteImport, made: Result<PathBuf>) {
    match made {
        // Stopped as the last file was copied.
        Ok(path) if app.job_stopping(job) => {
            let _ = fs::remove_file(path); // best effort
            finish(app, job, import);
        }
        Ok(path) => {
            import.backup = path.file_name().map(|name| name.to_string_lossy().into());
            app.set_job_waiting(job, None);
            go_on(app, job, import);
        }
        Err(Error::Cancelled) => finish(app, job, import),
        Err(e) => {
            app.end_job(job, vec![Text::new("notes.no_backup")]);
            import.req.save_failed(e, Text::new("notes.backup_failed"));
        }
    }
}

// ----------------------------------------------------------------------------
/// The files of `ids` the import writes: where each is, and its name in the
/// backup.
fn to_copy(app: &App, ids: &[Id]) -> Vec<(PathBuf, String)> {
    let index = app.vault.index();
    let entries = ids.iter().filter_map(|id| index.exact(id));
    entries
        .filter(|entry| entry.doc().adoption().is_some_and(|made| made.is_ok()))
        .map(|entry| {
            let parts = entry.local().iter().map(|part| part.to_string_lossy());
            let name = parts.collect::<Vec<_>>().join("/");
            (entry.path().to_path_buf(), name)
        })
        .collect()
}

// ----------------------------------------------------------------------------
/// Copy `files` into a new ZIP file beside the folder `root`, never in it,
/// where every note would be there twice; answers where it is. One that can't
/// be finished is removed.
fn back_up(
    root: &Path,
    day: &str,
    files: &[(PathBuf, String)],
    cancel: &Cancel,
) -> Result<PathBuf> {
    let (Some(beside), Some(folder)) = (root.parent(), root.file_name()) else {
        return Err(Error::InvalidPath {
            path: root.to_path_buf(),
        });
    };
    let name = Text::new("notes.backup_file")
        .arg("folder", folder.to_string_lossy())
        .arg("date", day)
        .render();
    let (path, file) = new_file(beside, &name)?;
    let copied = copy_into(file, files, cancel);
    if copied.is_err() {
        let _ = fs::remove_file(&path); // best effort
    }
    copied.map(|()| path)
}

// ----------------------------------------------------------------------------
/// A new file `{name}.zip` in `folder`, or `{name} 2.zip` and so on if that
/// is taken.
fn new_file(folder: &Path, name: &str) -> Result<(PathBuf, File)> {
    let mut n = 1;
    loop {
        let path = folder.join(match n {
            1 => format!("{name}.zip"),
            _ => format!("{name} {n}.zip"),
        });
        match File::create_new(&path) {
            Ok(file) => return Ok((path, file)),
            Err(e) if e.kind() == ErrorKind::AlreadyExists => n += 1,
            Err(err) => return Err(Error::FileWrite { path, err }),
        }
    }
}

// ----------------------------------------------------------------------------
/// Write `files` into the ZIP file `file` and flush it to disk. One that is
/// gone is left out, as the import leaves it out too.
fn copy_into(file: File, files: &[(PathBuf, String)], cancel: &Cancel) -> Result<()> {
    let mut zip = zip::Writer::new(BufWriter::new(file));
    for (path, name) in files {
        if cancel.is_cancelled() {
            return Err(Error::Cancelled);
        }
        let bytes = match fs::read(path) {
            Ok(bytes) => bytes,
            Err(e) if e.kind() == ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        let modified = fs::metadata(path)?.modified()?;
        let modified = DateTime::from_system_time(modified);
        let local = modified.plus_seconds(sys::utc_offset(modified.as_unix()));
        zip.add(name, local, &bytes)?;
    }
    let file = zip.finish()?.into_inner().map_err(|e| e.into_error())?;
    Ok(file.sync_all()?)
}

// ----------------------------------------------------------------------------
/// Import the next files for a `SLICE`, then the rest after the window's
/// turn; or end the job `job` if none is left or it was stopped.
fn go_on(app: &mut App, job: Id, mut import: NoteImport) {
    let begun = Instant::now();
    loop {
        let next = import.left.next().filter(|_| !app.job_stopping(job));
        let Some(id) = next else {
            return finish(app, job, import);
        };
        let written = app.edit(|index, changes| {
            let written = index.import_note(&id, changes);
            import.steps.append(&mut changes.files);
            written
        });
        match written {
            Ok(SaveOutcome::Saved) => import.imported += 1,
            other => {
                log::info!("Note import {job}: {id} not imported: {other:?}");
                import.failed += 1;
            }
        }
        if begun.elapsed() >= SLICE {
            break;
        }
    }
    app.update_job(job, import.total - import.left.len(), import.total);
    app.run_job(job, |_| (), move |app, ()| go_on(app, job, import));
}

// ----------------------------------------------------------------------------
fn finish(app: &mut App, job: Id, import: NoteImport) {
    let NoteImport {
        req,
        imported,
        failed,
        steps,
        backup,
        ..
    } = import;
    app.keep_step(
        &req,
        Text::new("undo.import_notes").arg("n", imported),
        steps,
    );
    let mut summary = vec![Text::new("count.files").arg("n", imported)];
    if failed > 0 {
        summary.push(Text::new("notes.failed").arg("n", failed));
    }
    app.end_job_with(job, summary, None);
    let mut answer = json!({ "imported": imported, "failed": failed });
    if let Some(backup) = backup {
        answer["backup"] = backup.into();
    }
    req.ok(answer);
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::testing::{Harness, parse, reply, shown};

    // ------------------------------------------------------------------------
    /// The last `entity` event of `sent`.
    fn entity(sent: &[Value]) -> &Value {
        let mut entities = sent.iter().filter(|m| m["ev"] == "entity");
        &entities.next_back().expect("an entity")["data"]
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_file_is_imported_on_its_card_and_undone() {
        let text = "---\nproject: Kitchen\nemail: me@x.com # mine\n---\nMilk\n";
        let files = [("Shopping.md".to_string(), text.to_string())];
        let mut h = Harness::with_vault("notes-import", &files);
        let opened = parse(&h.reopen());
        let meta = entity(&opened);
        assert_eq!(
            (&meta["title"], &meta["imported"]),
            (&json!("Shopping"), &json!(false))
        );
        assert_eq!(meta["import"], json!({ "drops": ["email"], "own": false }));

        let id = meta["id"].clone();
        let sent = h.call("import_note", json!({ "id": id }));
        assert_eq!(sent.last().unwrap()["ok"]["id"], id);
        let meta = entity(&sent);
        assert_eq!((&meta["id"], &meta["writable"]), (&id, &json!(true)));
        assert!(meta.get("imported").is_none() && meta.get("import").is_none());
        let path = h.vault().join("Shopping.md");
        let imported = std::fs::read_to_string(&path).unwrap();
        let front = "---\ntitle: Shopping\nproject: Kitchen\nvia: file\navelor:\n";
        assert!(imported.starts_with(front), "{imported}");

        let sent = h.call("undo", json!({}));
        assert_eq!(entity(&sent)["imported"], false);
        assert_eq!(std::fs::read_to_string(&path).unwrap(), text);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_file_that_cant_be_read_says_why() {
        let files = [(
            "Bad.md".to_string(),
            "---\na: b: c\n---\nText\n".to_string(),
        )];
        let mut h = Harness::with_vault("notes-refused", &files);
        let opened = parse(&h.reopen());
        let meta = entity(&opened);
        assert!(meta["import"]["refused"].is_string(), "{meta}");
        let sent = h.call("import_note", json!({ "id": meta["id"] }));
        assert!(sent.last().unwrap()["err"].is_object(), "{sent:?}");
    }

    // ------------------------------------------------------------------------
    /// The ids of the files not imported yet.
    fn foreign(h: &Harness) -> Vec<String> {
        let index = h.app.vault.index();
        let all = index.all().iter().map(|entry| entry.doc());
        all.filter(|doc| doc.is_foreign())
            .map(|doc| doc.id().to_string())
            .collect()
    }

    // ------------------------------------------------------------------------
    #[test]
    fn many_files_are_one_job_and_one_step() {
        let mut files: Vec<(String, String)> = (0..30)
            .map(|i| {
                (
                    format!("Old/{i}.md"),
                    format!("---\nn: {i} # mine\n---\nText\n"),
                )
            })
            .collect();
        files.push(("Old/bad.md".into(), "---\na: b: c\n---\n".into()));
        let mut h = Harness::with_vault("notes-many", &files);
        h.reopen();
        let before = h.files();
        let ids = foreign(&h);
        assert_eq!(ids.len(), 31);

        let mut sent = h.call("import_notes", json!({ "ids": ids }));
        if !sent.iter().any(|m| m["re"] == 1) {
            sent.extend(parse(
                &h.wait_for(|sent| parse(sent).iter().any(|m| m["re"] == 1)),
            ));
        }
        let reply = sent.iter().find(|m| m["re"] == 1).unwrap();
        assert_eq!(reply["ok"], json!({ "imported": 30, "failed": 1 }));
        assert_eq!(foreign(&h).len(), 1);

        h.call("undo", json!({}));
        assert_eq!(h.files(), before);
        assert_eq!(foreign(&h).len(), 31);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_stopped_import_keeps_what_it_did() {
        let files: Vec<(String, String)> = (0..3)
            .map(|i| (format!("{i}.md"), "Text\n".to_string()))
            .collect();
        let mut h = Harness::with_vault("notes-stopped", &files);
        h.reopen();
        let ids = foreign(&h);
        h.take();
        let mut tell = |id: u32, cmd: &str, args: Value| {
            h.app
                .on_web_message(json!({ "id": id, "cmd": cmd, "args": args }).to_string());
            parse(&h.take())
        };
        let sent = tell(1, "import_notes", json!({ "ids": ids }));
        let job = sent.iter().find(|m| m["ev"] == "job").unwrap()["data"]["id"].clone();
        tell(2, "cancel_job", json!({ "id": job }));
        let sent = h.wait_for(|sent| parse(sent).iter().any(|m| m["re"] == 1));
        let sent = parse(&sent);
        let reply = sent.iter().find(|m| m["re"] == 1).unwrap();
        assert_eq!(reply["ok"], json!({ "imported": 1, "failed": 0 }));
        assert_eq!(foreign(&h).len(), 2);
        h.call("undo", json!({}));
        assert_eq!(foreign(&h).len(), 3);
    }

    // ------------------------------------------------------------------------
    /// The ZIP files beside the vault, by their names.
    fn backups(h: &Harness) -> Vec<String> {
        let beside = std::fs::read_dir(h.vault().parent().unwrap()).unwrap();
        let names = beside.map(|file| file.unwrap().file_name().to_string_lossy().to_string());
        let mut names: Vec<_> = names.filter(|name| name.ends_with(".zip")).collect();
        names.sort();
        names
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_backup_holds_the_files_as_they_were() {
        let texts = [
            "---\nn: 1 # mine\n---\nOne\n",
            "\u{feff}Two\r\n",
            "---\na: b: c\n---\n",
        ];
        let names = ["Old/1.md", "T\u{fc}r.md", "bad.md"];
        let files: Vec<_> = names.into_iter().zip(texts).collect();
        let mut h = Harness::with_vault("notes-backup", &files);
        h.reopen();
        let before = h.files();
        let ids = foreign(&h);
        let folder = h.vault().file_name().unwrap().to_string_lossy().to_string();
        let name = format!("{folder} backup {}", h.app.today().date.as_iso8601());

        let sent = h.call_waiting("import_notes", json!({ "ids": ids, "backup": true }));
        let backup = format!("{name}.zip");
        assert_eq!(
            reply(&sent)["ok"],
            json!({ "imported": 2, "failed": 1, "backup": backup })
        );
        assert_eq!(backups(&h), [backup.as_str()]);
        let zip = std::fs::read(h.vault().with_file_name(&backup)).unwrap();
        let holds = |i: usize| {
            let stored = format!("{}{}", names[i], texts[i]);
            zip.windows(stored.len()).any(|at| at == stored.as_bytes())
        };
        assert_eq!([0, 1, 2].map(holds), [true, true, false]);

        // The next one takes the next name.
        h.call("undo", json!({}));
        assert_eq!(h.files(), before);
        let sent = h.call_waiting("import_notes", json!({ "ids": ids, "backup": true }));
        assert_eq!(reply(&sent)["ok"]["backup"], format!("{name} 2.zip"));
        assert_eq!(backups(&h).len(), 2);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn without_its_backup_nothing_is_imported() {
        let files = [("1.md", "One\n"), ("2.md", "Two\n")];
        let mut h = Harness::with_vault("notes-no-backup", &files);
        h.reopen();
        let ids = foreign(&h);
        // Nothing that could be copied.
        std::fs::remove_file(h.vault().join("2.md")).unwrap();
        std::fs::create_dir(h.vault().join("2.md")).unwrap();
        let before = h.files();

        let sent = h.call_waiting("import_notes", json!({ "ids": ids, "backup": true }));
        let text = &reply(&sent)["err"]["text"];
        assert!(shown(text).starts_with("The backup couldn"), "{sent:?}");
        assert_eq!(h.files(), before);
        assert_eq!((backups(&h).len(), foreign(&h).len()), (0, 2));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn stopped_in_its_backup_an_import_leaves_nothing() {
        let files: Vec<_> = (0..50).map(|i| (format!("{i}.md"), "Text\n")).collect();
        let mut h = Harness::with_vault("notes-backup-stopped", &files);
        h.reopen();
        let before = h.files();
        let ids = foreign(&h);
        h.take();
        let args = json!({ "ids": ids, "backup": true });
        let request = json!({ "id": 1, "cmd": "import_notes", "args": args });
        h.app.on_web_message(request.to_string());
        let sent = parse(&h.take());
        let job = &sent.iter().find(|m| m["ev"] == "job").unwrap()["data"]["id"];
        let request = json!({ "id": 2, "cmd": "cancel_job", "args": { "id": job } });
        h.app.on_web_message(request.to_string());
        let sent = h.wait_for(|sent| parse(sent).iter().any(|m| m["re"] == 1));
        let sent = parse(&sent);
        let reply = sent.iter().find(|m| m["re"] == 1).unwrap();
        assert_eq!(reply["ok"], json!({ "imported": 0, "failed": 0 }));
        assert_eq!(h.files(), before);
        assert!(backups(&h).is_empty());
    }
}
