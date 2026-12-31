//! The watch on folders: GIO's monitors, one per folder, as they don't reach
//! into subfolders.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::gio::prelude::*;
use gtk::gio::{Cancellable, File, FileMonitor, FileMonitorFlags};

// ----------------------------------------------------------------------------
/// Calls `ring` when something in one of its folders changes.
pub struct FolderWatch {
    ring: Rc<dyn Fn()>,
    monitors: HashMap<PathBuf, FileMonitor>,
}

impl FolderWatch {
    // ------------------------------------------------------------------------
    /// Watches no folder yet. `ring` is called on this thread, by its main
    /// loop.
    pub fn new(ring: impl Fn() + 'static) -> Self {
        Self {
            ring: Rc::new(ring),
            monitors: HashMap::new(),
        }
    }

    // ------------------------------------------------------------------------
    /// Watch exactly `folders`; whether one of them wasn't watched before. What happens to a name starting with a dot
    /// doesn't ring: the vault's files have none, but the app's temporary
    /// files do.
    pub fn set(&mut self, folders: Vec<PathBuf>) -> bool {
        let folders: HashSet<PathBuf> = folders.into_iter().collect();
        self.monitors.retain(|folder, monitor| {
            let stays = folders.contains(folder);
            if !stays {
                monitor.cancel();
            }
            stays
        });
        let (mut added, mut failed) = (false, None);
        for folder in folders {
            if self.monitors.contains_key(&folder) {
                continue;
            }
            let file = File::for_path(&folder);
            let monitor = file.monitor_directory(FileMonitorFlags::NONE, Cancellable::NONE);
            match monitor {
                Ok(monitor) => {
                    let ring = Rc::clone(&self.ring);
                    monitor.connect_changed(move |_, file, other, _| {
                        if [Some(file), other].into_iter().flatten().any(is_seen) {
                            ring();
                        }
                    });
                    self.monitors.insert(folder, monitor);
                    added = true;
                }
                Err(err) => failed = Some((folder, err)),
            }
        }
        if let Some((folder, err)) = failed {
            log::warn!("Folders can't be watched, as {folder:?}: {err}");
        }
        added
    }
}

// ----------------------------------------------------------------------------
fn is_seen(file: &File) -> bool {
    let name = file.basename().unwrap_or_default();
    !name.to_string_lossy().starts_with('.')
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::fs;
    use std::time::{Duration, Instant};

    use gtk::glib;

    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn a_change_in_a_watched_folder_rings() {
        let dir = std::env::temp_dir().join(format!("avelor-watch-{}", std::process::id()));
        fs::create_dir_all(dir.join("Notes")).unwrap();
        let context = glib::MainContext::new();
        let rung = Rc::new(Cell::new(false));
        // Whether it rings within `ms`.
        let rings = |ms| {
            let deadline = Instant::now() + Duration::from_millis(ms);
            rung.set(false);
            while !rung.get() && Instant::now() < deadline {
                context.iteration(false);
                std::thread::sleep(Duration::from_millis(5));
            }
            rung.get()
        };
        context
            .with_thread_default(|| {
                let ring = Rc::clone(&rung);
                let mut watch = FolderWatch::new(move || ring.set(true));
                assert!(watch.set(vec![dir.join("Notes")]));
                assert!(!watch.set(vec![dir.join("Notes")]), "no new one");
                fs::write(dir.join("Notes/.n.tmp"), "").unwrap();
                assert!(!rings(300), "a temporary file");
                fs::rename(dir.join("Notes/.n.tmp"), dir.join("Notes/n.md")).unwrap();
                assert!(rings(5000), "a file that came");
                rings(1500);
                fs::remove_file(dir.join("Notes/n.md")).unwrap();
                assert!(rings(5000), "a file that went");
                watch.set(Vec::new());
                rings(1500);
                fs::write(dir.join("Notes/m.md"), "").unwrap();
                assert!(!rings(300), "watched no more");
            })
            .unwrap();
        fs::remove_dir_all(&dir).unwrap();
    }
}
