//! A folder that isn't a vault yet looked through before it is opened
//! (ui.md#your-notes): what is in it, and what the import would make of its
//! notes. It is read as the indexing reads it, and nothing is written.

use std::collections::{HashMap, HashSet};
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};

use av_utils::error::{Error, Result};
use serde::Serialize;

use super::indexing::{Found, IndexControl, Met, Walk, walk_until};
use super::{parse_file, read_file};
use crate::document::{Document, FileFormat};

// ----------------------------------------------------------------------------
/// What a folder holds. A file is in one of `notes`, `refused`, `own`, `yaml`
/// and `others`.
#[derive(Debug, Default, Serialize)]
pub struct Survey {
    /// The markdown files the import takes.
    notes: Vec<Note>,
    /// Those it can't.
    refused: Vec<Refused>,
    /// How many folders both are in, the surveyed one not counted.
    folders: usize,
    /// The files that are Avelor's.
    own: Listed,
    /// The YAML files that aren't.
    yaml: Listed,
    /// The files Avelor doesn't read, and their endings, the most frequent
    /// first.
    others: Listed,
    kinds: Vec<String>,
    /// The folders that can't be read.
    unread: Listed,
}

// ----------------------------------------------------------------------------
/// A note the import takes, all of them named: the page leaves out those the
/// user doesn't want.
#[derive(Debug, Serialize)]
pub struct Note {
    /// Its path in the folder, as its entity has it once the folder is open.
    path: String,
    /// The keys on top that stay, and those the import drops.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    keys: Vec<String>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    drops: Vec<String>,
    /// Whether it was Avelor's before, and lost its block.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    own: bool,
    /// The `[[links]]` in it.
    #[serde(skip_serializing_if = "Option::is_none")]
    links: Option<NonZeroUsize>,
}

// ----------------------------------------------------------------------------
/// A note the import can't take.
#[derive(Debug, Serialize)]
pub struct Refused {
    path: String,
    /// What is wrong with it; none for a read-only file.
    #[serde(skip_serializing_if = "Option::is_none")]
    why: Option<String>,
}

// ----------------------------------------------------------------------------
/// How many files there are, and the first of them: a home folder holds
/// hundreds of thousands.
#[derive(Debug, Default, Serialize)]
pub struct Listed {
    n: usize,
    first: Vec<String>,
}

impl Listed {
    const FIRST: usize = 200;

    // ------------------------------------------------------------------------
    fn add(&mut self, path: &Path) {
        self.n += 1;
        if self.first.len() < Self::FIRST {
            self.first.push(path.to_string_lossy().into_owned());
        }
    }
}

// ----------------------------------------------------------------------------
/// How far a survey is: the notes found so far, and how many of them are
/// read, none while there may be more to find.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct Surveyed {
    pub found: usize,
    pub read: usize,
}

// ----------------------------------------------------------------------------
/// Look through the folder `root`. `on_progress`, asked at every file,
/// answers `Stop` to end it: `Error::Cancelled`.
pub fn survey(
    root: &Path,
    mut on_progress: impl FnMut(Surveyed) -> IndexControl,
) -> Result<Survey> {
    let mut at = Surveyed { found: 0, read: 0 };
    let mut others = Listed::default();
    let mut kinds = Tally::default();
    let walked = walk_until(root, &mut |met| {
        match met {
            Met::File(FileFormat::Markdown) => at.found += 1,
            Met::File(FileFormat::YAML) | Met::Folder => {}
            Met::Other(path) => {
                others.add(path);
                kinds.add(&ending(path));
            }
        }
        on_progress(at)
    });
    let Some(Walk { files, failed, .. }) = walked else {
        return Err(Error::Cancelled);
    };
    if failed.iter().any(|(path, _)| path == root) {
        return Err(Error::FileRead {
            path: root.to_path_buf(),
        });
    }

    let mut unread = Listed::default();
    for (path, _) in &failed {
        unread.add(path.strip_prefix(root).unwrap_or(path));
    }
    let mut count = Count::default();
    for file in files {
        let markdown = file.format == FileFormat::Markdown;
        count.add(file);
        at.read += usize::from(markdown);
        if matches!(on_progress(at), IndexControl::Stop) {
            return Err(Error::Cancelled);
        }
    }
    Ok(Survey {
        folders: count.folders.len(),
        others,
        kinds: kinds.most_first(),
        unread,
        ..count.survey
    })
}

// ----------------------------------------------------------------------------
/// The ending of `path` in lower case, empty without one.
fn ending(path: &Path) -> String {
    let ending = path.extension().unwrap_or_default();
    ending.to_string_lossy().to_lowercase()
}

// ----------------------------------------------------------------------------
/// How often each name came.
#[derive(Default)]
struct Tally(HashMap<String, usize>);

impl Tally {
    // ------------------------------------------------------------------------
    fn add(&mut self, name: &str) {
        match self.0.get_mut(name) {
            Some(n) => *n += 1,
            None => {
                self.0.insert(name.to_string(), 1);
            }
        }
    }

    // ------------------------------------------------------------------------
    /// The names, the most frequent first, without the empty one.
    fn most_first(self) -> Vec<String> {
        let mut names: Vec<_> = self.0.into_iter().collect();
        names.sort_by(|(a, n), (b, m)| m.cmp(n).then_with(|| a.cmp(b)));
        let names = names.into_iter().map(|(name, _)| name);
        names.filter(|name| !name.is_empty()).collect()
    }
}

// ----------------------------------------------------------------------------
/// A survey while the files are read.
#[derive(Default)]
struct Count {
    survey: Survey,
    folders: HashSet<PathBuf>,
}

impl Count {
    // ------------------------------------------------------------------------
    /// Read the file `found` and count it.
    fn add(&mut self, found: Found) {
        let Found {
            path,
            local,
            readonly,
            format,
            ..
        } = found;
        let name = local.to_string_lossy().into_owned();
        let doc = if local.to_str().is_none() {
            Err("its name isn't valid Unicode".to_string())
        } else {
            read_file(&path)
                .map(|file| parse_file(path, local.clone(), readonly, format, file).doc)
                .map_err(|e| e.to_string())
        };
        // Avelor's own, unless its block can't be read.
        if let Ok(doc) = &doc
            && !doc.is_foreign()
            && doc.error().is_none()
        {
            return self.survey.own.add(&local);
        }
        if format != FileFormat::Markdown {
            return self.survey.yaml.add(&local);
        }
        if let Some(folder) = local.parent().filter(|it| !it.as_os_str().is_empty()) {
            self.folders.insert(folder.to_path_buf());
        }
        let taken = match doc {
            Ok(doc) => taken(&doc, readonly),
            Err(why) => Err(Some(why)),
        };
        match taken {
            Ok(note) => self.survey.notes.push(Note { path: name, ..note }),
            Err(why) => self.survey.refused.push(Refused { path: name, why }),
        }
    }
}

// ----------------------------------------------------------------------------
/// What the import makes of the note `doc`, its path left empty, or why it
/// can't take it, as `Refused` has it.
fn taken(doc: &Document, readonly: bool) -> std::result::Result<Note, Option<String>> {
    let adoption = doc
        .adoption()
        .ok_or_else(|| doc.error().map(|e| e.to_string()))?
        .map_err(Some)?;
    if readonly {
        return Err(None);
    }
    Ok(Note {
        path: String::new(),
        keys: adoption.keeps,
        drops: adoption.drops,
        own: adoption.own,
        links: NonZeroUsize::new(wiki_links(doc.content())),
    })
}

// ----------------------------------------------------------------------------
/// How many `[[links]]` are in `text`: each on one line, and no space after
/// its brackets, as a shell's test has one.
fn wiki_links(text: &str) -> usize {
    let after = text.split("[[").skip(1);
    after
        .filter(|rest| {
            let line = rest.lines().next().unwrap_or_default();
            !line.starts_with([' ', ']']) && line.contains("]]")
        })
        .count()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::time::SystemTime;

    use av_utils::id::Id;

    use super::*;
    use crate::vault::{Changes, Index, SaveOutcome};

    const FILES: [(&str, &str); 12] = [
        (
            "Home/Lease.md",
            "---\ntags: [home]\ncreated: 2025-04-02 # mine\n---\nSee [[Internet]].\n",
        ),
        (
            "Home/Internet.md",
            "---\nemail: me@x.com\ntags: home\n---\n![[a.png]] and [[Lease|it]]\n",
        ),
        (
            "Soup.md",
            "---\nemail: me@x.com\ntask: no\ndate: November\n---\n`[[ -f x ]]` [[\n]]\n",
        ),
        ("Plain.md", "Text\n"),
        ("Lost.md", "---\ntitle: Lost\nvia: file\n---\nText\n"),
        ("Bad.md", "---\na: b: c\n---\nText\n"),
        (
            "Own.md",
            "---\ntitle: Own\navelor:\n  id: 01a06d07-2b70-708c-9c71-7ddfaa46c0f5\n---\nText\n",
        ),
        ("data.yaml", "a: 1\n"),
        ("Home/plan.PDF", "x"),
        ("scan.pdf", "x"),
        ("LICENSE", "x"),
        (".obsidian/app.md", "x"),
    ];

    // ------------------------------------------------------------------------
    fn folder(files: &[(&str, &str)]) -> PathBuf {
        let root = std::env::temp_dir().join(format!("av-vault-survey-{}", Id::generate()));
        fs::create_dir_all(&root).unwrap();
        for (name, text) in files {
            fs::create_dir_all(root.join(name).parent().unwrap()).unwrap();
            fs::write(root.join(name), text).unwrap();
        }
        root
    }

    // ------------------------------------------------------------------------
    /// Every file and folder in `root`, with when it changed.
    fn stamps(root: &Path, found: &mut BTreeMap<PathBuf, SystemTime>) {
        for entry in fs::read_dir(root).unwrap() {
            let path = entry.unwrap().path();
            found.insert(path.clone(), path.metadata().unwrap().modified().unwrap());
            if path.is_dir() {
                stamps(&path, found);
            }
        }
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_folder_is_counted_and_left_as_it_is() {
        let root = folder(&FILES);
        let (mut before, mut after) = (BTreeMap::new(), BTreeMap::new());
        stamps(&root, &mut before);
        let mut told = Vec::new();
        let found = survey(&root, |at| {
            told.push(at);
            IndexControl::Continue
        });
        stamps(&root, &mut after);
        assert_eq!(before, after);

        let mut found = found.unwrap();
        let refused = std::mem::take(&mut found.refused);
        let [Refused { path, why }] = &refused[..] else {
            panic!("{refused:?}");
        };
        assert!(path == "Bad.md" && why.is_some());
        let want = "\
notes:
- path: Home/Internet.md\n  keys:\n  - tags\n  drops:\n  - email\n  links: 2
- path: Home/Lease.md\n  keys:\n  - tags\n  - created\n  links: 1
- path: Lost.md\n  keys:\n  - title\n  - via\n  own: true
- path: Plain.md
- path: Soup.md\n  drops:\n  - email\n  - task\n  - date
refused: []\nfolders: 1
own:\n  n: 1\n  first:\n  - Own.md
yaml:\n  n: 1\n  first:\n  - data.yaml
others:\n  n: 3\n  first:\n  - Home/plan.PDF\n  - LICENSE\n  - scan.pdf
kinds:\n- pdf\nunread:\n  n: 0\n  first: []\n";
        let found = serde_yaml_ng::to_string(&found).unwrap();
        assert_eq!(found.replace('\\', "/"), want);
        // Found first, then read.
        assert_eq!(told.last(), Some(&Surveyed { found: 7, read: 7 }));
        let begun = told.iter().position(|at| at.read > 0).unwrap();
        assert!(told[begun..].iter().all(|at| at.found == 7));
        fs::remove_dir_all(root).unwrap();
    }

    // ------------------------------------------------------------------------
    /// What is said before is what the import then does, to the notes of the
    /// same paths.
    #[test]
    fn the_import_takes_the_notes_named() {
        let root = folder(&FILES);
        let found = survey(&root, |_| IndexControl::Continue).unwrap();
        let mut index = Index::build(&root);
        let foreign = index.all().iter().filter(|entry| {
            entry.doc().is_foreign() && entry.doc().format() == FileFormat::Markdown
        });
        let all: Vec<(Id, String)> = foreign
            .map(|entry| (entry.doc().id(), entry.local().display().to_string()))
            .collect();
        assert_eq!(all.len(), found.notes.len() + found.refused.len());
        let mut changes = Changes::default();
        let imported = all.iter().filter(|(id, _)| {
            let made = index.import_note(id, &mut changes);
            matches!(made, Ok(SaveOutcome::Saved))
        });
        let mut imported: Vec<&str> = imported.map(|(_, path)| &path[..]).collect();
        imported.sort_unstable();
        let named: Vec<&str> = found.notes.iter().map(|note| &note.path[..]).collect();
        assert_eq!(imported, named);
        fs::remove_dir_all(root).unwrap();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_long_list_ends() {
        let mut files = Listed::default();
        (0..=Listed::FIRST).for_each(|i| files.add(Path::new(&i.to_string())));
        assert_eq!((files.n, files.first.len()), (201, 200));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_survey_ends_where_it_is_stopped() {
        let root = folder(&FILES);
        for last in [1, 9, 14] {
            let mut asked = 0;
            let found = survey(&root, |_| {
                asked += 1;
                if asked < last {
                    IndexControl::Continue
                } else {
                    IndexControl::Stop
                }
            });
            assert!(matches!(found, Err(Error::Cancelled)));
            assert_eq!(asked, last);
        }
        fs::remove_dir_all(root).unwrap();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_folder_that_is_gone_is_an_error() {
        let found = survey(Path::new("/no/such/folder"), |_| IndexControl::Continue);
        assert!(matches!(found, Err(Error::FileRead { .. })));
    }
}
