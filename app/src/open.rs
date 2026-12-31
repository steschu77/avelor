//! What Avelor opens outside itself (`api.md#vault-cmds`): a link in its
//! default app, a document's original in the app for it, a file or a folder in
//! the file manager. Each opens once the handler has returned, as it may wait
//! in a modal loop.

use std::path::{Path, PathBuf};

use av_utils::error::Error;
use av_utils::id::Id;
use av_utils::url::{is_link, without_query};

use crate::app::App;
use crate::protocol::Req;
use crate::sys;
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// `open_url {url}` (`api.md#vault-cmds`), opened once the handler has
/// returned: `ShellExecuteW` may run a modal loop.
pub fn open_url(app: &mut App, req: Req, url: String) {
    if !is_link(&url) {
        let arg = format!("not a web, email or phone link: {url}");
        return req.err(Error::InvalidArgument { arg });
    }
    app.on_ui(
        {
            let url = url.clone();
            move |_| sys::open_url(&url)
        },
        move |_, opened| match opened {
            Ok(()) => req.ok(()),
            Err(e) => {
                log::warn!("Could not open {}: {e}", without_query(&url));
                req.fail(e, Text::new("open.url_failed").arg("url", url.as_str()));
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// The web view refused to leave the page for `url` (`Shell::on_refused`): a
/// link the page let through, clicked with the middle button or dropped onto
/// the window. A web, email or phone link opens in its default app as
/// `open_url` opens it; anything else (a dropped file, a `javascript:` link)
/// is only logged.
pub fn open_refused(app: &mut App, url: String) {
    if !is_link(&url) {
        let scheme = url.split_once(':').map_or("", |(scheme, _)| scheme);
        return log::warn!("Leaving the page refused: a {scheme}: address");
    }
    app.on_ui(
        {
            let url = url.clone();
            move |_| sys::open_url(&url)
        },
        move |_, opened| {
            if let Err(e) = opened {
                log::warn!("Could not open {}: {e}", without_query(&url));
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// `open_file {id}` (`api.md#vault-cmds`), opened once the handler has
/// returned, as `open_url`; only what [`may_open`] allows.
pub fn open_file(app: &mut App, req: Req, id: Id) {
    let index = app.vault.index();
    let Some(path) = index.original_path(&id).filter(|p| p.is_file()) else {
        return req.err(Error::NotFound);
    };
    let original = index.get(&id).and_then(|doc| doc.original());
    let name = match original.and_then(|o| o.name.clone()) {
        Some(name) => name,
        None => path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into(),
    };
    if !may_open(&path) {
        let arg = format!("a type the app doesn't open: {name}");
        let text = Text::new("open.other_type").arg("name", name.as_str());
        return req.fail(Error::InvalidArgument { arg }, text);
    }
    app.on_ui(
        {
            let path = path.clone();
            move |_| sys::open_path(&path)
        },
        move |_, opened| match opened {
            Ok(()) => req.ok(()),
            Err(e) => {
                log::warn!("Could not open {}: {e}", path.display());
                req.fail(e, Text::new("open.file_failed").arg("name", name.as_str()));
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// Whether the app opens the file at `path` in its default app: only a PDF
/// or an image, the types it takes in itself (the watches', the
/// attachments'). Any other could be a program, a script or a shortcut.
pub fn may_open(path: &Path) -> bool {
    const OPENED: [&str; 5] = ["pdf", "png", "jpg", "jpeg", "webp"];
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    OPENED.contains(&ext.to_ascii_lowercase().as_str())
}

// ----------------------------------------------------------------------------
/// `show_file {id}` (`api.md#vault-cmds`), shown once the handler has
/// returned, as `open_url`.
pub fn show_file(app: &mut App, req: Req, id: Id) {
    let index = app.vault.index();
    let Some(path) = index
        .entry(&id)
        .map(|entry| entry.path().to_path_buf())
        .filter(|p| p.is_file())
    else {
        return req.err(Error::NotFound);
    };
    app.on_ui(
        {
            let path = path.clone();
            move |_| sys::show_in_folder(&path)
        },
        move |_, shown| match shown {
            Ok(()) => req.ok(()),
            Err(e) => {
                log::warn!("Could not show {} in its folder: {e}", path.display());
                req.fail(e, Text::new("card.show_file_failed"));
            }
        },
    );
}

// ----------------------------------------------------------------------------
/// Show the folder `path` in the file manager once the handler has returned.
/// Answers `null`, or the shell's error with `failed`.
pub fn reveal(app: &mut App, req: Req, path: PathBuf, failed: Text) {
    app.on_ui(
        {
            let path = path.clone();
            move |_| sys::open_path(&path)
        },
        move |_, opened| match opened {
            Ok(()) => req.ok(()),
            Err(e) => {
                log::warn!("Could not show {} in its folder: {e}", path.display());
                req.fail(e, failed);
            }
        },
    );
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::testing::{Harness, shown};

    // ------------------------------------------------------------------------
    #[test]
    fn a_refused_navigation_opens_only_a_link() {
        let mut h = Harness::new("refused-navigation");
        open_refused(&mut h.app, "file:///C:/Users/a/bill.pdf".to_string());
        open_refused(&mut h.app, "javascript:alert(1)".to_string());
        assert!(h.ui.pop().is_none(), "nothing opened");
        open_refused(&mut h.app, "https://example.com/a".to_string());
        assert!(matches!(h.ui.pop(), Some(crate::app::UiTask::Modal(_))));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn only_an_original_that_is_a_pdf_or_an_image_is_opened() {
        let (setup, note, gone) = (Id::generate(), Id::generate(), Id::generate());
        let document = |id: Id, original: &str| {
            format!("---\ndocument:{original}\navelor:\n  id: {id}\n---\n")
        };
        let files = [
            (
                "A/setup.md",
                document(
                    setup,
                    "\n  original:\n    file: setup.EXE\n    name: Rechnung.exe",
                ),
            ),
            ("A/setup.EXE", "MZ".to_string()),
            ("A/note.md", document(note, " {}")),
            (
                "A/gone.md",
                document(gone, "\n  original:\n    file: gone.pdf"),
            ),
        ];
        let mut h = Harness::with_vault("open-file", &files);
        let sent = h.call("open_file", json!({ "id": setup }));
        let message = "Rechnung.exe isn't opened from the app: only PDFs and images are.";
        assert_eq!(sent[0]["err"]["code"], "invalid_argument");
        assert_eq!(shown(&sent[0]["err"]["text"]), message);
        for id in [note, gone, Id::generate()] {
            let sent = h.call("open_file", json!({ "id": id }));
            assert_eq!(sent[0]["err"]["code"], "not_found", "{id}");
        }
        for opened in ["bill.pdf", "a/Scan.JPG", "photo.jpeg", "p.png", "p.webp"] {
            assert!(may_open(Path::new(opened)), "{opened}");
        }
        for refused in ["setup.exe", "link.url", "a.docx", "t.csv", "README"] {
            assert!(!may_open(Path::new(refused)), "{refused}");
        }
    }
}
