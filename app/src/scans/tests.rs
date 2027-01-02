use std::fs;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime};

use av_utils::base64::to_base64;
use av_utils::sha256::sha256_hex;
use av_vault::document::Document;
use av_vault::envelope::Source;
use av_vault::markdown::first_title;
use av_vault::schema::remote::{MESSAGE_ID, SHA256};
use serde_json::{Value, json};

use super::import::{ScanPage, scan_document};
use super::read::{PageEvent, PageStatus, ReadCounts, TITLE_LEN, readable};
use super::{files, *};
use crate::email::Keep;
use crate::feature_settings::WatchKind;
use crate::reader::{self, Kind};
use crate::testing::{
    FakeOllama, Harness, TestPage, encrypted, parse, pdf_of, reply, shape, shown, words,
};
use crate::texts::Text;
use crate::{ai, attachments};

const WATCH_ID: &str = "01a0e1cc-a24c-7490-82fe-e75669985b40";
const IMPORTED_ID: &str = "01a0e1cc-a24c-7490-82fe-e75669985b41";
const OLLAMA_ID: &str = "01a0e1cc-a24c-7490-82fe-e75669985b42";

// ----------------------------------------------------------------------------
/// A harness whose vault has an images watch on the folder `scans`
/// beside it, which holds `a.jpg`, `b.jpg` and `c.jpg`; `c.jpg` is in the
/// vault already. And that folder.
fn with_scans(name: &str) -> (Harness, PathBuf) {
    with_scans_and(name, &[])
}

// ----------------------------------------------------------------------------
/// The vault's settings: it reads with `m` of the Ollama account.
fn read_by_m() -> String {
    format!("reading:\n  model:\n    account: {OLLAMA_ID}\n    model: m\n")
}

// ----------------------------------------------------------------------------
/// The vault reads with `model` of the Ollama account.
fn read_by(model: &str) -> Value {
    json!({ "reading": { "model": { "account": OLLAMA_ID, "model": model } } })
}

// ----------------------------------------------------------------------------
/// `with_scans`, with the vault files `more` too (an AI account).
fn with_scans_and(name: &str, more: &[(&str, String)]) -> (Harness, PathBuf) {
    let mut h = Harness::new(name);
    let root = h.vault();
    let folder = root.with_file_name("scans");
    fs::create_dir_all(&folder).unwrap();
    for file in ["a.jpg", "b.jpg", "c.jpg"] {
        fs::write(folder.join(file), file).unwrap();
    }
    let watch = format!(
        "id: {WATCH_ID}\nfolder-watch:\n  type: images\n  folder: '{}'\n  patterns: ['*.jpg']\n",
        folder.display()
    );
    let imported = format!(
        "---\ntitle: Old\ndocument: {{}}\nvia:\n  scan:\n    watch: {WATCH_ID}\n    origin: c.jpg\navelor:\n  id: {IMPORTED_ID}\n---\nOld\n"
    );
    let files = [
        (".avelor/vault.yaml", read_by_m()),
        (".avelor/watches/watch_images.yaml", watch),
        ("Scans/old.md", imported),
    ];
    for (path, text) in files.into_iter().chain(more.iter().cloned()) {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    crate::vaults::switch_to(&mut h.app, root.clone());
    h.wait_indexed();
    h.take();
    (h, folder)
}

// ----------------------------------------------------------------------------
/// A harness whose vault has a PDF watch on the folder `pdfs` beside it,
/// reading with the Ollama account `account` if given (else with no
/// pick), which holds a bill with a text layer, a lease of two scanned
/// pages, an encrypted letter and a photo. And that folder.
fn with_pdf_watch(name: &str, account: Option<String>) -> (Harness, PathBuf) {
    let mut h = Harness::new(name);
    let root = h.vault();
    let folder = root.with_file_name("pdfs");
    fs::create_dir_all(&folder).unwrap();
    let bill = ["Stadtwerke Rechnung Nr. 4711", "Betrag: 42,00 EUR"];
    let letter = ["Kontoauszug Nr. 10 mit allen Buchungen des Monats"];
    let files = [
        ("bill.pdf", pdf_of(&[TestPage::Text(&bill)])),
        (
            "lease.pdf",
            pdf_of(&[
                TestPage::Scan(b"\xff\xd8 page one"),
                TestPage::Scan(b"\xff\xd8 page two"),
            ]),
        ),
        ("letter.pdf", encrypted(pdf_of(&[TestPage::Text(&letter)]))),
        ("photo.jpg", b"photo".to_vec()),
    ];
    for (file, bytes) in files {
        fs::write(folder.join(file), bytes).unwrap();
    }
    let watch = format!(
        "id: {WATCH_ID}\nfolder-watch:\n  type: pdf\n  folder: '{}'\n  patterns: ['*.pdf', '*.jpg']\n",
        folder.display()
    );
    let dir = root.join(".avelor/watches");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("watch_pdf.yaml"), watch).unwrap();
    if let Some(account) = account {
        let dir = root.join(".avelor/accounts");
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("ollama.yaml"), account).unwrap();
        fs::write(root.join(".avelor/vault.yaml"), read_by_m()).unwrap();
    }
    crate::vaults::switch_to(&mut h.app, root);
    h.wait_indexed();
    h.take();
    (h, folder)
}

// ----------------------------------------------------------------------------
/// Read `files` of the watch to the end: what the page got.
fn read_all(h: &mut Harness, files: &[&str]) -> Vec<Value> {
    let args = json!({ "watch": WATCH_ID, "files": files });
    let request = json!({ "id": 1, "cmd": "scan_read", "args": args });
    h.app.on_web_message(request.to_string());
    let ended = |t: &String| t.contains(r#""state":"done""#);
    parse(&h.wait_for(|sent| sent.iter().any(ended)))
}

// ----------------------------------------------------------------------------
/// The last `scan_page` of `file` in `sent`.
fn last_page<'a>(sent: &'a [Value], file: &str) -> &'a Value {
    let mut pages = sent.iter().filter(|m| m["ev"] == "scan_page");
    &pages.rfind(|m| m["data"]["file"] == file).unwrap()["data"]
}

// ----------------------------------------------------------------------------
/// Keep `text` as what the file `name` of `folder` read to.
fn read_page(h: &mut Harness, folder: &Path, name: &str, text: &str) {
    let file = FolderFile::read(folder, name).unwrap();
    let ocr = Ocr {
        stamp: file.stamp(),
        words: reader::word_count(text),
        title: first_title(text, TITLE_LEN),
        text: text.to_string(),
        encrypted: false,
        hash: sha256_hex(text.as_bytes()),
    };
    h.app.scans.cache.insert(file.path, ocr);
}

// ----------------------------------------------------------------------------
#[test]
fn pages_become_one_document() {
    let watch = Id::generate();
    let first = DateTime::from_system_time(SystemTime::UNIX_EPOCH + Duration::from_secs(1 << 30));
    let later = DateTime::from_system_time(SystemTime::UNIX_EPOCH + Duration::from_secs(1 << 31));
    let sub = Path::new("2026")
        .join("scan_0806.jpg")
        .to_string_lossy()
        .into_owned();
    let page = |text| ScanPage {
        file: &sub,
        taken: first,
        text: Some(text),
        encrypted: false,
        hash: "0a".to_string(),
    };
    let second = ScanPage {
        file: "scan_0807.jpg",
        taken: later,
        text: Some("Page two"),
        encrypted: false,
        hash: "0b".to_string(),
    };
    let pages = [page("# Bill"), second];

    let doc = scan_document(Some(watch), "  ", &[], &pages, DateTime::now());
    assert_eq!((doc.title(), doc.shown_title().as_ref()), ("", "Bill"));
    assert_eq!(doc.date(), Some(first));
    assert_eq!(doc.content(), "# Bill\n\nPage two\n");
    assert!(doc.roles().document.is_some());
    let Some(Source::Scan(scan)) = doc.source() else {
        panic!("{:?}", doc.source());
    };
    assert_eq!(scan.watch, Some(watch));
    assert_eq!(
        scan.origin.as_slice(),
        [sub.clone(), "scan_0807.jpg".into()]
    );

    let doc = scan_document(Some(watch), " Taxes ", &[], &pages, DateTime::now());
    assert_eq!(doc.title(), "Taxes", "the title given, trimmed");
    let doc = scan_document(Some(watch), "", &[], &[page("")], DateTime::now());
    assert_eq!(doc.title(), "");
    assert_eq!(doc.shown_title(), "scan_0806", "the first file's name");
}

// ----------------------------------------------------------------------------
#[test]
fn an_import_keeps_a_single_image_and_hands_its_documents_to_the_analysis() {
    let answer = r#"{"title": "Brief der Stadtwerke", "date": "2020-03-01", "type": "letter"}"#;
    let address = FakeOllama::new(&["m"]).replying(&[answer]).start();
    let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
    let (mut h, folder) = with_scans_and(
        "scan-import-analysis",
        &[(".avelor/accounts/ollama.yaml", account)],
    );
    fs::write(folder.join("d.jpg"), "d.jpg").unwrap();
    for (name, text) in [
        ("a.jpg", "Sehr geehrter Herr"),
        ("b.jpg", "Seite 1"),
        ("d.jpg", "Seite 2"),
    ] {
        read_page(&mut h, &folder, name, text);
    }
    let analysis = json!({ "auto": true, "model": { "account": OLLAMA_ID, "model": "m" } });
    h.call("set_vault_settings", json!({ "analysis": analysis }));
    let settings = json!({ "watch": WATCH_ID, "keep_original": true });
    h.call("set_watch", settings);
    let docs = json!([
        { "title": "", "files": ["a.jpg"] },
        { "title": "Mein Titel", "files": ["b.jpg", "d.jpg"] },
    ]);
    let import = json!({ "watch": WATCH_ID, "docs": docs });
    let done = |sent: &[String]| sent.iter().any(|m| m.contains(r#""state":"done""#));
    let sent = parse(&h.call_until("scan_import", import, done));
    assert_eq!(shape(&sent)[..4], ["entity", "entity", "job", "reply"]);
    assert_eq!(
        shown(&sent[2]["data"]["label"]),
        "Analysing scans \u{b7} scans"
    );
    // Where the analysis's title and date put them.
    let path = |i: usize| {
        let id = Id::parse(sent[i]["data"]["id"].as_str().unwrap()).unwrap();
        h.app.vault.index().entry(&id).unwrap().path().to_path_buf()
    };
    let (single, double) = (path(0), path(1));

    let text = fs::read_to_string(&single).unwrap();
    assert!(text.contains("title: Brief der Stadtwerke"), "{text}");
    assert!(
        text.contains("date: 2020-03-01T12:00:00Z") && text.contains("type: letter"),
        "{text}"
    );
    assert!(
        text.contains("name: a.jpg") && text.contains("origin: a.jpg"),
        "{text}"
    );
    let id = Id::parse(sent[0]["data"]["id"].as_str().unwrap()).unwrap();
    let original = h.app.vault.index().original_path(&id).unwrap();
    assert_eq!(
        fs::read(&original).unwrap(),
        b"a.jpg",
        "the image beside it"
    );
    assert!(folder.join("a.jpg").exists(), "the watch's file stays");

    let text = fs::read_to_string(&double).unwrap();
    assert!(
        text.contains("title: Mein Titel"),
        "the title given stays: {text}"
    );
    assert!(text.contains("type: letter"), "{text}");
    assert!(
        !text.contains("original:"),
        "pages that aren't JPEGs or PNGs keep none: {text}"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_pdf_watch_reads_text_layers_scans_by_page_and_imports_encrypted_pdfs() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m"])
        .answering_in_turn(&["Seite eins", "Seite zwei"])
        .recording(&requests)
        .start();
    let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
    let (mut h, folder) = with_pdf_watch("scan-pdf-watch", Some(account));
    let sent = read_all(
        &mut h,
        &["bill.pdf", "lease.pdf", "letter.pdf", "photo.jpg"],
    );

    let job = sent.iter().find(|m| m["ev"] == "job").unwrap();
    assert_eq!(shown(&job["data"]["label"]), "Reading PDFs \u{b7} pdfs");
    let bill = last_page(&sent, "bill.pdf");
    assert_eq!(bill["status"], "read");
    assert_eq!(bill["title"], "Stadtwerke Rechnung Nr. 4711");
    assert_eq!(last_page(&sent, "lease.pdf")["words"], 4);
    let letter = last_page(&sent, "letter.pdf");
    assert_eq!(
        (&letter["status"], &letter["encrypted"]),
        (&json!("read"), &json!(true))
    );
    let photo = last_page(&sent, "photo.jpg");
    assert_eq!(shown(&photo["error"]), "Only PDF files can be read.");
    assert_eq!(
        requests.lock().unwrap().len(),
        2,
        "a request per scanned page"
    );

    // Without Keep original, only the encrypted PDF keeps its file.
    let docs = json!([{ "files": ["bill.pdf"] }, { "files": ["letter.pdf"] }]);
    let sent = h.call("scan_import", json!({ "watch": WATCH_ID, "docs": docs }));
    assert_eq!(shape(&sent), ["entity", "entity", "reply"]);
    let path = |i: usize| h.vault().join(sent[i]["data"]["path"].as_str().unwrap());
    let text = fs::read_to_string(path(0)).unwrap();
    assert!(!text.contains("original:"), "{text}");
    assert!(text.contains("Stadtwerke Rechnung Nr. 4711"), "{text}");
    let text = fs::read_to_string(path(1)).unwrap();
    assert!(
        text.contains("encrypted: true") && text.contains("name: letter.pdf"),
        "{text}"
    );
    assert!(text.ends_with("---\n\n"), "no text: {text}");
    let id = Id::parse(sent[1]["data"]["id"].as_str().unwrap()).unwrap();
    let original = h.app.vault.index().original_path(&id).unwrap();
    assert_eq!(
        fs::read(original).unwrap(),
        fs::read(folder.join("letter.pdf")).unwrap()
    );

    // With it, a PDF keeps its file.
    h.call(
        "set_watch",
        json!({ "watch": WATCH_ID, "keep_original": true }),
    );
    let docs = json!([{ "files": ["lease.pdf"] }]);
    let sent = h.call("scan_import", json!({ "watch": WATCH_ID, "docs": docs }));
    let id = Id::parse(sent[0]["data"]["id"].as_str().unwrap()).unwrap();
    let original = h.app.vault.index().original_path(&id).unwrap();
    assert!(original.to_string_lossy().ends_with(".pdf"), "{original:?}");
    let text = fs::read_to_string(h.vault().join(sent[0]["data"]["path"].as_str().unwrap()));
    assert!(text.unwrap().ends_with("Seite eins\n\nSeite zwei\n"));
}

// ----------------------------------------------------------------------------
#[test]
fn without_a_model_a_pdf_watch_reads_text_layers_only() {
    let (mut h, _) = with_pdf_watch("scan-pdf-no-model", None);
    let sent = read_all(&mut h, &["bill.pdf", "lease.pdf"]);
    let reply = sent.iter().find(|m| m["re"] == 1).unwrap();
    assert!(reply["ok"]["job"].is_string(), "{reply}");
    assert_eq!(last_page(&sent, "bill.pdf")["status"], "read");
    let lease = last_page(&sent, "lease.pdf");
    assert_eq!(
        shown(&lease["error"]),
        "For the scanned pages, add an AI provider under AI models."
    );
}

// ----------------------------------------------------------------------------
#[test]
fn pages_read_again_replace_their_documents_text_only_whole() {
    let (mut h, folder) = with_scans("scan-replace");
    read_page(&mut h, &folder, "c.jpg", "# New text");
    read_page(&mut h, &folder, "a.jpg", "# A");
    let id = Id::parse(IMPORTED_ID).unwrap();

    let docs = json!([
        { "files": ["c.jpg"] },
        { "files": ["a.jpg", "c.jpg"], "replace": id },
    ]);
    let sent = h.call("scan_import", json!({ "watch": WATCH_ID, "docs": docs }));
    let failed: Vec<String> = sent[0]["ok"]["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| shown(&f["error"]))
        .collect();
    assert_eq!(
        failed,
        [
            "c.jpg is in the vault already.",
            "\u{201c}Old\u{201d} has other pages; read them all again and import them together.",
        ]
    );

    let docs = json!([{ "files": ["c.jpg"], "replace": id }]);
    let sent = h.call("scan_import", json!({ "watch": WATCH_ID, "docs": docs }));
    let reply = &reply(&sent)["ok"];
    assert_eq!(reply["imported"], json!([{ "files": ["c.jpg"], "id": id }]));
    let text = fs::read_to_string(h.vault().join("Scans/old.md")).unwrap();
    assert!(text.contains("title: Old"), "the title stays: {text}");
    assert!(text.ends_with("---\n# New text\n"), "{text}");

    let docs = json!([{ "title": "Neu", "files": ["c.jpg"], "replace": id }]);
    h.call("scan_import", json!({ "watch": WATCH_ID, "docs": docs }));
    let text = fs::read_to_string(h.vault().join("Scans/old.md")).unwrap();
    assert!(
        text.contains("title: Neu"),
        "a title given replaces it: {text}"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn import_waits_for_the_index() {
    let (mut h, folder) = with_scans("scan-import-indexing");
    read_page(&mut h, &folder, "a.jpg", "# A");
    let root = h.vault();
    h.app.run_indexing(root, Vec::new());
    let import = json!({ "watch": WATCH_ID, "docs": [{ "files": ["a.jpg"] }] });
    let sent = h.call("scan_import", import);
    // the indexing's events may come before the reply
    let refused = sent.iter().find(|m| m["re"] == 1).unwrap();
    let message = shown(&refused["err"]["text"]);
    assert!(
        message.starts_with("The vault is still being read"),
        "{sent:?}"
    );
    h.wait_indexed();
}

// ----------------------------------------------------------------------------
#[test]
fn an_analysis_without_a_working_pick_is_told_and_keeps_nothing_out() {
    let (mut h, folder) = with_scans("scan-analysis-no-pick");
    read_page(&mut h, &folder, "a.jpg", "# A");
    h.call(
        "set_vault_settings",
        json!({ "analysis": { "auto": true } }),
    );
    let import = json!({ "watch": WATCH_ID, "docs": [{ "files": ["a.jpg"] }] });
    let sent = h.call("scan_import", import);
    let notice = sent.iter().find(|m| m["ev"] == "notice").unwrap();
    let notice = shown(&notice["data"]["text"]);
    assert!(notice.contains("For the analysis, "), "{notice}");
    let index = h.app.vault.index();
    let origins = index.scan_origins(&Id::parse(WATCH_ID).unwrap());
    assert!(origins.contains_key("a.jpg"), "imported");
}

// ----------------------------------------------------------------------------
#[test]
fn a_watch_reads_the_files_of_its_type() {
    assert_eq!(readable(WatchKind::Images, "a.JPG"), Ok(Kind::Image));
    assert_eq!(readable(WatchKind::Pdf, "a.pdf"), Ok(Kind::Pdf));
    assert!(readable(WatchKind::Images, "a.pdf").is_err());
    assert_eq!(
        readable(WatchKind::Pdf, "a.jpg").map_err(|e| e.render()),
        Err("Only PDF files can be read.".to_string())
    );
}

// ----------------------------------------------------------------------------
/// A JPEG of a gray `width` x 100 frame, its headers only.
fn jpeg(width: u16) -> Vec<u8> {
    let mut out = vec![0xff, 0xd8, 0xff, 0xc0, 0, 11, 8, 0, 100];
    out.extend_from_slice(&width.to_be_bytes());
    out.extend_from_slice(&[1, 1, 0x11, 0, 0xff, 0xda, 0, 2, 0xff, 0xd9]);
    out
}

// ----------------------------------------------------------------------------
/// A gray PNG of one pixel.
fn png() -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let ihdr = [0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0];
    for (kind, body) in [
        (&b"IHDR"[..], ihdr.to_vec()),
        (b"IDAT", av_pdf::zlib_stored(&[0, 0x80])),
        (b"IEND", Vec::new()),
    ] {
        out.extend_from_slice(&(body.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(&body);
        out.extend_from_slice(&[0; 4]);
    }
    out
}

// ----------------------------------------------------------------------------
#[test]
fn a_document_of_several_images_keeps_them_as_one_pdf() {
    let (mut h, folder) = with_scans("scan-import-pdf-original");
    for (name, image) in [("x.jpg", jpeg(80)), ("y.jpg", jpeg(90)), ("z.png", png())] {
        fs::write(folder.join(name), image).unwrap();
        read_page(&mut h, &folder, name, "Seite");
    }
    h.call(
        "set_watch",
        json!({ "watch": WATCH_ID, "keep_original": true }),
    );
    let docs = json!([{ "files": ["x.jpg", "y.jpg", "z.png"] }]);
    let sent = h.call("scan_import", json!({ "watch": WATCH_ID, "docs": docs }));
    let id = Id::parse(sent[0]["data"]["id"].as_str().unwrap()).unwrap();
    let text = fs::read_to_string(h.vault().join(sent[0]["data"]["path"].as_str().unwrap()));
    assert!(text.unwrap().contains("name: x.pdf"));
    let original = h.app.vault.index().original_path(&id).unwrap();
    assert!(original.to_string_lossy().ends_with(".pdf"), "{original:?}");
    let pdf = fs::read(original).unwrap();
    let doc = av_pdf::Document::parse(&pdf).unwrap();
    assert_eq!(doc.page_count(), 3);
    assert_eq!(doc.page(1).unwrap().scan.unwrap().jpeg, jpeg(90));
    assert!(doc.page(2).unwrap().cover > 0.9, "the PNG's page");
}

// ----------------------------------------------------------------------------
#[test]
fn import_writes_read_pages_and_says_why_not_the_others() {
    let (mut h, folder) = with_scans("scan-import");
    read_page(&mut h, &folder, "a.jpg", "# Bill 4711\n\nPay now.");
    read_page(&mut h, &folder, "c.jpg", "# Old");
    let docs = json!([
        { "title": "", "files": ["a.jpg"] },
        { "title": "B", "files": ["b.jpg"] },
        { "files": ["c.jpg"] },
        { "files": [] },
    ]);
    let sent = h.call("scan_import", json!({ "watch": WATCH_ID, "docs": docs }));
    assert_eq!(shape(&sent), ["entity", "reply"]);
    let entity = &sent[0]["data"];
    assert_eq!(entity["title"], "Bill 4711");
    let reply = &sent[1]["ok"];
    assert_eq!(
        reply["imported"],
        json!([{ "files": ["a.jpg"], "id": entity["id"] }])
    );
    let failed: Vec<String> = reply["failed"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| shown(&f["error"]))
        .collect();
    assert_eq!(
        failed,
        [
            "b.jpg isn't read, or changed since; read it again.",
            "c.jpg is in the vault already.",
            "A document needs a page.",
        ]
    );
    let path = h.vault().join(entity["path"].as_str().unwrap());
    let text = fs::read_to_string(path).unwrap();
    assert!(
        text.contains(&format!("watch: {WATCH_ID}")) && text.contains("origin: a.jpg"),
        "{text}"
    );
    assert!(text.ends_with("# Bill 4711\n\nPay now.\n"), "{text}");

    let again = json!({ "watch": WATCH_ID, "docs": [{ "files": ["a.jpg"] }] });
    let sent = h.call("scan_import", again);
    assert_eq!(
        shown(&sent[0]["ok"]["failed"][0]["error"]),
        "a.jpg is in the vault already."
    );
}

// ----------------------------------------------------------------------------
#[test]
fn the_listing_tells_what_is_read_and_what_is_in_the_vault() {
    let (mut h, folder) = with_scans("scan-list");
    read_page(&mut h, &folder, "a.jpg", "# A");
    let sent = h.call_waiting("scan_list", json!({ "watch": WATCH_ID }));
    let listing = &reply(&sent)["ok"];
    let files = listing["files"].as_array().unwrap();
    let names: Vec<&str> = files.iter().map(|f| f["file"].as_str().unwrap()).collect();
    assert_eq!(names, ["a.jpg", "b.jpg", "c.jpg"]);
    assert_eq!(files[0]["read"]["title"], "A");
    assert_eq!(
        (&files[0]["in_vault"], &files[1]["read"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(files[2]["in_vault"], IMPORTED_ID);
    assert_eq!(listing["job"], Value::Null, "nothing is being read");
}

// ----------------------------------------------------------------------------
#[test]
fn a_read_pauses_before_its_next_page_at_the_spend_limit() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m"])
        .replying(&["# A"])
        .recording(&requests)
        .start();
    let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
    let (mut h, _) = with_scans_and("scan-limit", &[(".avelor/accounts/ollama.yaml", account)]);
    let args = json!({ "watch": WATCH_ID, "files": ["a.jpg", "b.jpg"] });
    let request = json!({ "id": 1, "cmd": "scan_read", "args": args });
    h.app.on_web_message(request.to_string());
    // The first page is on its way; then the limit is reached.
    let id = Id::parse(OLLAMA_ID).unwrap();
    h.app.ai.update(id, |s| s.spend_limit = Some(0.0)).unwrap();
    let paused = |t: &String| t.contains(r#""state":"paused""#);
    let sent = parse(&h.wait_for(|sent| sent.iter().any(paused)));

    let last_of = |file: &str| {
        let mut pages = sent.iter().filter(|m| m["ev"] == "scan_page");
        pages.rfind(|m| m["data"]["file"] == file).unwrap()["data"]["status"].clone()
    };
    assert_eq!(last_of("a.jpg"), "read");
    assert_eq!(last_of("b.jpg"), "queued");
    let requests = requests.lock().unwrap().clone();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0]["options"]["num_ctx"], ai::CONTEXT_TOKENS);
    let notice = sent.iter().find(|m| m["ev"] == "notice").unwrap();
    let message = shown(&notice["data"]["text"]);
    assert!(
        message.contains(" is paused: Ollama has reached its spend limit"),
        "{message}"
    );

    // Resumed below the limit, it reads the other page.
    let job = h.app.scans.read.as_ref().unwrap().job;
    h.app.ai.update(id, |s| s.spend_limit = None).unwrap();
    let ended = |sent: &[String]| sent.iter().any(|t| t.contains(r#""state":"done""#));
    let sent = parse(&h.call_until("resume_job", json!({ "id": job }), ended));
    let job = sent.iter().rfind(|m| m["ev"] == "job").unwrap();
    assert_eq!(shown(&job["data"]["summary"]), "2 read");
    assert!(h.app.scans.read.is_none());
    h.app.ai.update(id, |s| s.spend_limit = Some(0.0)).unwrap();

    // The next read is refused before it starts.
    let sent = h.call(
        "scan_read",
        json!({ "watch": WATCH_ID, "files": ["b.jpg"], "again": true }),
    );
    assert_eq!(sent[0]["err"]["code"], "spend_limit");
}

// ----------------------------------------------------------------------------
#[test]
fn a_page_whose_answer_is_cut_off_fails() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m"])
        .replying(&["The same line. The same line."])
        .cut_off()
        .recording(&requests)
        .start();
    let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
    let (mut h, _) = with_scans_and("scan-cut", &[(".avelor/accounts/ollama.yaml", account)]);
    let sent = read_all(&mut h, &["a.jpg"]);

    let page = last_page(&sent, "a.jpg");
    assert_eq!(page["status"], "failed");
    assert_eq!(page["error"]["key"], "reader.cut_off");
    let requests = requests.lock().unwrap();
    assert_eq!(requests[0]["options"]["num_predict"], reader::PAGE_TOKENS);
}

// ----------------------------------------------------------------------------
#[test]
fn files_that_join_a_read_take_the_newest_pick() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m", "n"])
        .replying(&["# A"])
        .recording(&requests)
        .start();
    let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m, n]\n");
    let (mut h, _) = with_scans_and("scan-join", &[(".avelor/accounts/ollama.yaml", account)]);
    let send = |h: &mut Harness, cmd: &str, args: Value| {
        let request = json!({ "id": 1, "cmd": cmd, "args": args });
        h.app.on_web_message(request.to_string());
    };
    // Sent without running the queue, so the first file is still being read.
    send(
        &mut h,
        "scan_read",
        json!({ "watch": WATCH_ID, "files": ["a.jpg"] }),
    );
    send(&mut h, "set_vault_settings", read_by("n"));
    send(
        &mut h,
        "scan_read",
        json!({ "watch": WATCH_ID, "files": ["b.jpg"] }),
    );
    let ended = |t: &String| t.contains(r#""state":"done""#);
    h.wait_for(|sent| sent.iter().any(ended));

    let requests = requests.lock().unwrap().clone();
    let chats = requests.iter().filter(|r| r.get("messages").is_some());
    let models: Vec<&Value> = chats.map(|r| &r["model"]).collect();
    assert_eq!(models, ["m", "n"]);
}

// ----------------------------------------------------------------------------
#[test]
fn requests_for_unknown_watches_accounts_and_files_are_refused() {
    let (mut h, folder) = with_scans("scan-refused");
    let unknown = Id::generate();
    let requests = [
        ("scan_list", json!({ "watch": unknown })),
        ("scan_read", json!({ "watch": unknown, "files": [] })),
        ("scan_previews", json!({ "watch": unknown, "files": [] })),
        ("scan_open", json!({ "watch": unknown, "file": "a.jpg" })),
        ("scan_import", json!({ "watch": unknown, "docs": [] })),
    ];
    for (cmd, args) in requests {
        let sent = h.call(cmd, args);
        assert_eq!(sent[0]["err"]["code"], "not_found", "{cmd}");
    }

    // The account of the watch's OCR model is gone.
    let sent = h.call(
        "scan_read",
        json!({ "watch": WATCH_ID, "files": ["a.jpg"] }),
    );
    assert_eq!(shape(&sent), ["reply"], "nothing queued");
    assert_eq!(sent[0]["err"]["code"], "invalid_argument");
    assert_eq!(
        shown(&sent[0]["err"]["text"]),
        "For OCR, the picked model\u{2019}s account is gone; pick another model."
    );
    assert!(h.app.scans.read.is_none());

    fs::write(folder.with_file_name("outside.jpg"), "x").unwrap();
    let outside = Path::new("..").join("outside.jpg");
    let sent = h.call("scan_open", json!({ "watch": WATCH_ID, "file": outside }));
    assert_eq!(sent[0]["err"]["code"], "invalid_path");
    let sent = h.call(
        "scan_open",
        json!({ "watch": WATCH_ID, "file": "gone.jpg" }),
    );
    assert_eq!(sent[0]["err"]["code"], "invalid_path");
    fs::write(folder.join("setup.exe"), "MZ").unwrap();
    let sent = h.call(
        "scan_open",
        json!({ "watch": WATCH_ID, "file": "setup.exe" }),
    );
    assert_eq!(sent[0]["err"]["code"], "invalid_argument");
    let message = "setup.exe isn't opened from the app: only PDFs and images are.";
    assert_eq!(shown(&sent[0]["err"]["text"]), message);
}

// ----------------------------------------------------------------------------
#[test]
fn titles_come_from_the_first_heading_or_line() {
    let letter = "Stadtwerke Springfield\nMain Street 1\n\n## Rechnung Nr. 4711\n\nText";
    assert_eq!(first_title(letter, TITLE_LEN), "Rechnung Nr. 4711");
    assert_eq!(
        first_title("\n**Dear Mr. Yahnek,**\nText", TITLE_LEN),
        "Dear Mr. Yahnek,"
    );
    assert_eq!(
        first_title("| Date | Amount |\n|---|---|", TITLE_LEN),
        "Date Amount"
    );
    let long = format!("# {}", "word ".repeat(30));
    assert!(first_title(&long, TITLE_LEN).chars().count() <= TITLE_LEN + 1);
    assert_eq!(first_title("", TITLE_LEN), "");
}

// ----------------------------------------------------------------------------
#[test]
fn statuses_and_summaries_read_well() {
    fn json(status: PageStatus) -> String {
        serde_json::to_string(&status).unwrap()
    }
    assert_eq!(json(PageStatus::Queued), r#"{"status":"queued"}"#);
    let watch = Id::generate();
    let gone = Text::new("reader.unread");
    let status = PageStatus::Failed { error: &gone };
    let event = PageEvent {
        watch,
        file: "a.jpg",
        status: &status,
    };
    assert_eq!(
        serde_json::to_value(event).unwrap(),
        json!({ "watch": watch, "file": "a.jpg", "status": "failed", "error": { "key": "reader.unread" } })
    );
    assert_eq!(
        json(PageStatus::Read {
            words: 3,
            title: "Bill",
            encrypted: false,
        }),
        r#"{"status":"read","words":3,"title":"Bill"}"#
    );
    assert_eq!(
        json(PageStatus::Read {
            words: 0,
            title: "",
            encrypted: true,
        }),
        r#"{"status":"read","words":0,"title":"","encrypted":true}"#
    );
    let counts = ReadCounts {
        read: 2,
        failed: 0,
        stopped: 1,
    };
    assert_eq!(words(&counts.summary()), "2 read · 1 stopped");
    assert_eq!(words(&ReadCounts::default().summary()), "nothing to read");
}

// ----------------------------------------------------------------------------
#[test]
fn only_files_in_the_folder_open_and_stamps_tell_changes() {
    let dir = std::env::temp_dir().join(format!("avelor-scan-test-{}", Id::generate()));
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("sub").join("a.jpg"), "a").unwrap();
    std::fs::write(dir.with_extension("outside"), "x").unwrap();
    let file = FolderFile::read(&dir, "sub/a.jpg").unwrap();
    let stamp = file.stamp();
    let in_sub = inside(&dir, &dir.join("sub").join("a.jpg"));
    let up = inside(
        &dir.join("sub"),
        &dir.join("sub").join("..").join("sub").join("a.jpg"),
    );
    let escaped = inside(
        &dir.join("sub"),
        &dir.join("sub").join("..").join("..").join("x"),
    );
    let folder = inside(&dir, &dir.join("sub"));
    std::fs::write(dir.join("sub").join("a.jpg"), "changed").unwrap();
    let changed = FolderFile::read(&dir, "sub/a.jpg").unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    std::fs::remove_file(dir.with_extension("outside")).unwrap();

    assert!(in_sub && up, "inside, also by way of ..");
    assert!(!escaped && !folder, "nothing outside, no folders");
    assert!(stamp == file.stamp() && stamp != changed.stamp());
}

// ----------------------------------------------------------------------------
/// A read of `a.jpg` and `b.jpg` paused by a server out of reach: its vault
/// and job. The server is at `address` from now on, and offers `m` and `n`.
fn paused_then_at(name: &str, address: String) -> (Harness, Id) {
    let account =
        format!("id: {OLLAMA_ID}\nollama:\n  address: http://127.0.0.1:9\n  offered: [m]\n");
    let (mut h, _) = with_scans_and(name, &[(".avelor/accounts/ollama.yaml", account)]);
    let args = json!({ "watch": WATCH_ID, "files": ["a.jpg", "b.jpg"] });
    let paused = |sent: &[String]| sent.iter().any(|t| t.contains(r#""state":"paused""#));
    h.call_until("scan_read", args, paused);
    let set = h.app.ai.update(Id::parse(OLLAMA_ID).unwrap(), |s| {
        s.address = Some(address);
        s.offered = vec!["m".to_string(), "n".to_string()];
    });
    set.unwrap();
    let job = h.app.scans.read.as_ref().unwrap().job;
    (h, job)
}

// ----------------------------------------------------------------------------
/// `job` resumed and run to its end: its summary.
fn resumed(h: &mut Harness, job: Id) -> String {
    let ended = |sent: &[String]| sent.iter().any(|t| t.contains(r#""state":"done""#));
    let sent = parse(&h.call_until("resume_job", json!({ "id": job }), ended));
    let job = sent.iter().rfind(|m| m["ev"] == "job").unwrap();
    shown(&job["data"]["summary"])
}

// ----------------------------------------------------------------------------
#[test]
fn a_model_switched_while_paused_reads_the_rest() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m", "n"])
        .replying(&["# A"])
        .recording(&requests)
        .start();
    let (mut h, job) = paused_then_at("scan-switched", address);
    h.call("set_vault_settings", read_by("n"));
    assert_eq!(resumed(&mut h, job), "2 read");
    let requests = requests.lock().unwrap();
    let asks = |r: &&Value| r["messages"].as_array().is_some_and(|m| !m.is_empty());
    let models: Vec<&Value> = requests.iter().filter(asks).map(|r| &r["model"]).collect();
    assert_eq!(models, ["n", "n"]);
}

// ----------------------------------------------------------------------------
#[test]
fn a_read_whose_watch_is_gone_ends() {
    let (mut h, job) = paused_then_at("scan-watch-gone", "http://127.0.0.1:9".to_string());
    h.call("remove_watch", json!({ "watch": WATCH_ID }));
    assert_eq!(resumed(&mut h, job), "2 stopped");
    assert!(h.app.scans.read.is_none());
}

// ----------------------------------------------------------------------------
#[test]
fn scans_kept_for_this_pc_wait_for_a_model_here() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m", "n"]).recording(&requests).start();
    let (mut h, job) = paused_then_at("scan-to-cloud", address);
    h.call("set_vault_settings", json!({ "classification": "local" }));
    let id = Id::parse(OLLAMA_ID).unwrap();
    let offered = vec!["big:cloud".to_string()];
    h.app.ai.update(id, |s| s.offered = offered).unwrap();
    h.call("set_vault_settings", read_by("big:cloud"));
    let sent = h.call("resume_job", json!({ "id": job }));
    let last = sent.iter().rfind(|m| m["ev"] == "job").unwrap();
    assert_eq!(last["data"]["state"], "paused", "{sent:?}");
    assert_eq!(last["data"]["why"]["key"], "scans.kept_local");
    assert!(requests.lock().unwrap().is_empty());
}

// ----------------------------------------------------------------------------
/// Import `paths` into `topics` as the picker hands them over, until the
/// job and what it started have ended: the answer, and all the page got.
fn import_picked(h: &mut Harness, paths: Vec<PathBuf>, topics: Vec<Id>) -> (Value, Vec<Value>) {
    let req = h.app.req(1);
    files::import_paths(&mut h.app, req, paths, topics, Keep::All);
    let ended = |sent: &[String]| {
        let sent = parse(sent);
        let mut jobs = HashMap::new();
        for job in sent.iter().filter(|m| m["ev"] == "job") {
            jobs.insert(
                job["data"]["id"].to_string(),
                job["data"]["state"] == "done",
            );
        }
        sent.iter().any(|m| m["re"] == 1) && jobs.values().all(|done| *done)
    };
    let sent = parse(&h.wait_for(ended));
    let answer = sent.iter().find(|m| m["re"] == 1).unwrap()["ok"].clone();
    (answer, sent)
}

// ----------------------------------------------------------------------------
/// The status bar's answers among `sent`.
fn notices(sent: &[Value]) -> Vec<&Value> {
    let notices = sent.iter().filter(|m| m["ev"] == "notice");
    notices.map(|m| &m["data"]).collect()
}

// ----------------------------------------------------------------------------
#[test]
fn picked_files_become_documents_of_their_own_without_a_model() {
    let mut h = Harness::new("files-import");
    let topic = "01a0e1cc-a24c-7490-82fe-e75669985b43";
    let vault = h.vault();
    fs::create_dir_all(vault.join("Topics")).unwrap();
    let text = format!("---\ntitle: Flat\ntopic: {{}}\navelor:\n  id: {topic}\n---\n");
    fs::write(vault.join("Topics/flat.md"), text).unwrap();
    crate::vaults::switch_to(&mut h.app, vault.clone());
    h.wait_indexed();
    h.take();
    let dir = vault.with_file_name("picked");
    fs::create_dir_all(&dir).unwrap();
    let bill = pdf_of(&[TestPage::Text(&["Stadtwerke Rechnung Nr. 4711"])]);
    fs::write(dir.join("bill.pdf"), &bill).unwrap();
    fs::write(dir.join("copy.pdf"), &bill).unwrap();
    fs::write(dir.join("photo.jpg"), b"photo").unwrap();
    fs::write(dir.join("notes.txt"), b"notes").unwrap();
    let paths = |names: &[&str]| names.iter().map(|name| dir.join(name)).collect::<Vec<_>>();

    let picked = paths(&["bill.pdf", "copy.pdf", "photo.jpg", "notes.txt"]);
    let (answer, sent) = import_picked(&mut h, picked, vec![Id::parse(topic).unwrap()]);
    let ids: Vec<Id> = serde_json::from_value(answer["imported"].clone()).unwrap();
    let told = notices(&sent);
    assert_eq!(
        shown(&told[0]["text"]),
        "Files imported \u{b7} 2 documents \u{b7} 1 already in the vault \u{b7} notes.txt: Only PDFs, images (JPEG, PNG, GIF, WebP) and emails (.eml) can be imported."
    );
    assert_eq!(told[0]["source"], "files");
    let index = h.app.vault.index();
    let docs: Vec<_> = ids.iter().map(|id| index.get(id).unwrap()).collect();
    assert_eq!(docs.len(), 2);
    assert_eq!(docs[0].content().trim(), "Stadtwerke Rechnung Nr. 4711");
    assert_eq!((docs[1].content().trim(), docs[1].title()), ("", ""));
    assert_eq!(docs[1].shown_title(), "photo");
    assert!(attachments::is_unread(docs[1]), "Read text is offered");
    let Some(Source::Scan(scan)) = docs[1].source() else {
        panic!("{:?}", docs[1].source());
    };
    assert_eq!(
        (scan.watch, scan.origin.as_slice()),
        (None, &["photo.jpg".to_string()][..])
    );
    assert_eq!(scan.hash.as_slice(), [sha256_hex(b"photo")]);
    for (doc, bytes) in docs.iter().zip([&bill[..], b"photo"]) {
        assert_eq!(doc.topics(), [Id::parse(topic).unwrap()]);
        let kept = index.original_path(&doc.id()).unwrap();
        assert_eq!(fs::read(kept).unwrap(), bytes);
    }
}

// ----------------------------------------------------------------------------
#[test]
fn files_picked_ahead_are_imported_once() {
    let (mut h, dir) = with_picked("files-picked");
    fs::write(dir.join("photo.jpg"), b"photo").unwrap();
    let mut keep = |paths: Vec<PathBuf>| {
        let req = h.app.req(1);
        files::keep_picked(&mut h.app, req, paths);
        reply(&parse(&h.wait_for(|sent| !sent.is_empty())))["ok"].clone()
    };
    let n = |n: usize| json!({ "n": n });
    assert_eq!(
        keep(vec![dir.join("photo.jpg")]),
        n(1),
        "how many, no paths"
    );
    assert_eq!(keep(Vec::new()), n(0), "a cancelled dialog leaves none");
    assert_eq!(keep(vec![dir.join("photo.jpg")]), n(1));

    let mut import = || {
        let sent = h.call_waiting("import_files", json!({ "picked": true }));
        let imported = reply(&sent)["ok"]["imported"].clone();
        imported.as_array().unwrap().len()
    };
    assert_eq!(import(), 1);
    assert_eq!(import(), 0, "taken once");
}

// ----------------------------------------------------------------------------
/// An email as a mail program saves it, with `headers` (each ending its line),
/// and `bytes` attached as `name`.
fn eml(headers: &str, name: &str, bytes: &[u8]) -> Vec<u8> {
    let file = to_base64(bytes);
    let headers = headers.replace('\n', "\r\n");
    let text = format!(
        "{headers}Content-Type: multipart/mixed; boundary=b\r\n\r\n--b\r\nContent-Type: text/plain\r\n\r\nSee the bill.\r\n--b\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename={name}\r\nContent-Transfer-Encoding: base64\r\n\r\n{file}\r\n--b--\r\n"
    );
    text.into_bytes()
}

// ----------------------------------------------------------------------------
/// A harness with an open vault, and a folder beside it to pick files from.
fn with_picked(name: &str) -> (Harness, PathBuf) {
    let mut h = Harness::new(name);
    let vault = h.vault();
    crate::vaults::switch_to(&mut h.app, vault.clone());
    h.wait_indexed();
    h.take();
    let dir = vault.with_file_name("picked");
    fs::create_dir_all(&dir).unwrap();
    (h, dir)
}

// ----------------------------------------------------------------------------
#[test]
fn picked_emails_come_in_with_all_their_attachments() {
    let (mut h, dir) = with_picked("files-emails");
    let topic = Id::generate();
    let bill = pdf_of(&[TestPage::Text(&["Stadtwerke Rechnung Nr. 4711"])]);
    let named = "From: Stadtwerke <info@stadtwerke.example>\nTo: jan@example.com\nSubject: Rechnung\nDate: Thu, 1 Oct 2026 10:00:00 +0200\nMessage-ID: <bill@x>\n";
    fs::write(dir.join("bill.eml"), eml(named, "bill.pdf", &bill)).unwrap();
    fs::write(dir.join("copy.EML"), eml(named, "other.zip", b"zip")).unwrap();
    let bare = eml("Subject: Notes\n", "data.zip", b"zip");
    fs::write(dir.join("bare.eml"), &bare).unwrap();
    fs::write(dir.join("again.eml"), &bare).unwrap();
    fs::write(dir.join("noise.eml"), b"Just some text.").unwrap();
    fs::write(dir.join("photo.jpg"), b"photo").unwrap();

    let names = [
        "bill.eml",
        "copy.EML",
        "bare.eml",
        "again.eml",
        "noise.eml",
        "photo.jpg",
    ];
    let paths = names.iter().map(|name| dir.join(name)).collect();
    let (answer, sent) = import_picked(&mut h, paths, vec![topic]);
    assert_eq!(
        shown(&notices(&sent)[0]["text"]),
        "Files imported \u{b7} 2 emails \u{b7} 1 document \u{b7} 2 attachments \u{b7} 2 already in the vault \u{b7} noise.eml: This isn\u{2019}t an email."
    );
    let ids: Vec<Id> = serde_json::from_value(answer["imported"].clone()).unwrap();
    let index = h.app.vault.index();
    let docs: Vec<_> = ids.iter().map(|id| index.get(id).unwrap()).collect();
    assert_eq!(docs.len(), 3, "the attachments aren't named");
    let (first, second) = (docs[0], docs[1]);
    assert_eq!(first.shown_title(), "Rechnung");
    assert_eq!(first.date().unwrap().as_iso8601(), "2026-10-01T08:00:00Z");
    assert!(first.content().contains("See the bill."));
    let remote = |doc: &Document| match doc.source() {
        Some(Source::Remote(remote)) => remote.clone(),
        other => panic!("{other:?}"),
    };
    assert_eq!(remote(first).account, None);
    assert_eq!(remote(first).get(MESSAGE_ID), Some("<bill@x>"));
    assert_eq!(remote(first).get(SHA256), None);
    assert_eq!(remote(second).get(SHA256), Some(&*sha256_hex(&bare)));
    let made = FolderFile::read(&dir, "bare.eml").unwrap().taken;
    assert_eq!(second.date(), Some(made), "without a date, its file's");
    assert!(docs.iter().all(|doc| doc.topics() == [topic]));

    let attached: Vec<_> = index.attachments_of(first.id()).collect();
    assert_eq!(attached.len(), 1);
    let attached = attached[0].doc();
    assert_eq!(attached.content().trim(), "Stadtwerke Rechnung Nr. 4711");
    assert!(attached.topics().is_empty());
    assert_eq!(attached.date(), first.date());
    assert_eq!(remote(attached), remote(first));
    assert_eq!(index.attachments_of(second.id()).count(), 1, "a .zip too");
}

// ----------------------------------------------------------------------------
#[test]
fn an_email_in_a_file_that_isnt_imported_isnt_known() {
    let foreign =
        "---\nemail: {}\nvia:\n  remote:\n    remote:\n    - message-id: <m1@x>\n---\nText\n";
    let known = foreign.replace(
        "---\nText",
        "avelor:\n  id: 01a0e1cc-a24c-7490-82fe-e75669985b30\n---\nText",
    );
    for (name, text, imported) in [
        ("files-email-foreign", foreign, 1),
        ("files-email-known", &*known, 0),
    ] {
        let mut h = Harness::with_vault(name, &[("Email/note.md", text.to_string())]);
        let path = h.vault().with_file_name("m1.eml");
        fs::write(&path, eml("Message-ID: <m1@x>\n", "a.zip", b"zip")).unwrap();
        let (answer, _) = import_picked(&mut h, vec![path], Vec::new());
        assert_eq!(answer["imported"].as_array().unwrap().len(), imported);
    }
}

// ----------------------------------------------------------------------------
#[test]
fn a_picked_email_is_analysed_once_its_attachment_is_read() {
    let requests = Arc::new(Mutex::new(Vec::new()));
    let address = FakeOllama::new(&["m"])
        .answering_in_turn(&[r#"{"type": "bill"}"#, r#"{"type": "bill"}"#])
        .recording(&requests)
        .start();
    let account = format!("id: {OLLAMA_ID}\nollama:\n  address: {address}\n  offered: [m]\n");
    let mut h = Harness::with_vault(
        "files-email-analysis",
        &[(".avelor/accounts/ollama.yaml", account)],
    );
    let model = json!({ "account": OLLAMA_ID, "model": "m" });
    let settings = json!({ "analysis": { "model": model, "auto": true } });
    let sent = h.call("set_vault_settings", settings);
    assert!(!sent.iter().any(|m| m.get("error").is_some()), "{sent:?}");
    let file = h.vault().with_file_name("bill.eml");
    let bill = pdf_of(&[TestPage::Text(&["Betrag 42 EUR"])]);
    fs::write(
        &file,
        eml("From: a@x\nSubject: Rechnung\n", "bill.pdf", &bill),
    )
    .unwrap();

    let (answer, sent) = import_picked(&mut h, vec![file], Vec::new());
    let requests = requests.lock().unwrap();
    assert_eq!(requests.len(), 2, "{sent:?}");
    let asked = requests[0]["messages"][1]["content"].as_str().unwrap();
    assert!(asked.contains("Subject: Rechnung"), "{asked}");
    assert!(asked.contains("Betrag 42 EUR"), "{asked}");
    let id: Id = serde_json::from_value(answer["imported"][0].clone()).unwrap();
    let email = h.app.vault.index().get(&id).unwrap();
    assert_eq!(
        email.roles().email.as_ref().unwrap().subject.as_deref(),
        Some("Rechnung")
    );
}

// ----------------------------------------------------------------------------
#[test]
fn a_file_in_the_vault_comes_in_again_only_once_its_document_is_deleted() {
    let mut h = Harness::new("files-known");
    let vault = h.vault();
    crate::vaults::switch_to(&mut h.app, vault.clone());
    h.wait_indexed();
    h.take();
    let dir = vault.with_file_name("picked");
    fs::create_dir_all(&dir).unwrap();
    fs::write(dir.join("photo.jpg"), b"photo").unwrap();
    fs::write(dir.join("renamed.jpg"), b"photo").unwrap();

    let (first, _) = import_picked(&mut h, vec![dir.join("photo.jpg")], Vec::new());
    let id = &first["imported"][0];
    let (again, sent) = import_picked(&mut h, vec![dir.join("renamed.jpg")], Vec::new());
    assert_eq!(again["imported"], json!([]));
    let told = notices(&sent);
    assert_eq!(
        shown(&told[0]["text"]),
        "Nothing imported \u{b7} 1 already in the vault"
    );
    assert_eq!(
        &told[0]["entity"], id,
        "Show shows the document that has it"
    );

    h.call("delete_entity", json!({ "id": id }));
    let (after, _) = import_picked(&mut h, vec![dir.join("renamed.jpg")], Vec::new());
    assert_eq!(after["imported"].as_array().map(Vec::len), Some(1));
}

// ----------------------------------------------------------------------------
/// A vault without watches, and the folder `dir` beside it, holding `files`,
/// picked to import images from: the harness, the folder and its id.
fn with_picked_folder(name: &str, files: &[(&str, &[u8])]) -> (Harness, PathBuf, Value) {
    let mut h = Harness::new(name);
    let vault = h.vault();
    crate::vaults::switch_to(&mut h.app, vault.clone());
    h.wait_indexed();
    h.take();
    let dir = vault.with_file_name("dir");
    fs::create_dir_all(&dir).unwrap();
    for (file, bytes) in files {
        fs::write(dir.join(file), bytes).unwrap();
    }
    let id = pick(&mut h, &dir);
    (h, dir, id)
}

// ----------------------------------------------------------------------------
/// Pick the folder `dir` for its images, as the dialog hands it over; its id.
fn pick(h: &mut Harness, dir: &Path) -> Value {
    let request = json!({ "title": "", "type": "images", "patterns": ["*.jpg", "*.webp"], "collect": "together" });
    let req = h.app.req(1);
    let request = serde_json::from_value(request).unwrap();
    folder::take(&mut h.app, req, request, dir.to_path_buf());
    let answered = |sent: &[String]| sent.iter().any(|m| m.contains(r#""re":1"#));
    let sent = parse(&h.wait_for(answered));
    sent.iter().find(|m| m["re"] == 1).unwrap()["ok"]["watch"]["id"].clone()
}

// ----------------------------------------------------------------------------
/// The files `scan_list` lists of `watch`, with the document each is in.
fn listed(h: &mut Harness, watch: &Value) -> Vec<(String, Value)> {
    let request = json!({ "id": 1, "cmd": "scan_list", "args": { "watch": watch } });
    h.app.on_web_message(request.to_string());
    let answered = |sent: &[String]| sent.iter().any(|m| m.contains(r#""re":1"#));
    let sent = parse(&h.wait_for(answered));
    let ok = &sent.iter().find(|m| m["re"] == 1).unwrap()["ok"];
    let files = ok["files"].as_array().unwrap().iter();
    let mut files: Vec<_> = files
        .map(|f| {
            (
                f["file"].as_str().unwrap().to_string(),
                f["in_vault"].clone(),
            )
        })
        .collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

// ----------------------------------------------------------------------------
#[test]
fn a_picked_folder_is_imported_without_a_watch_and_known_by_content() {
    let files: [(&str, &[u8]); 3] = [("a.jpg", b"one"), ("b.jpg", b"two"), ("c.txt", b"three")];
    let (mut h, dir, watch) = with_picked_folder("folder-import", &files);
    assert_eq!(pick(&mut h, &dir), watch, "picked again, it is the same");
    assert_eq!(h.app.watches.iter().count(), 0, "it is no watch");
    let names = |files: &[(String, Value)]| files.iter().map(|f| f.0.clone()).collect::<Vec<_>>();
    let before = listed(&mut h, &watch);
    assert_eq!(names(&before), ["a.jpg", "b.jpg"]);

    read_page(&mut h, &dir, "a.jpg", "# A");
    let docs = json!([{ "files": ["a.jpg"] }, { "files": ["b.jpg"] }, { "files": ["b.jpg"], "unread": true }]);
    let sent = h.call(
        "scan_import",
        json!({ "watch": watch, "docs": docs, "topics": [IMPORTED_ID] }),
    );
    let ok = &sent.iter().find(|m| m["re"] == 1).unwrap()["ok"];
    assert_eq!(ok["imported"].as_array().map(Vec::len), Some(2), "{ok}");
    let failed = shown(&ok["failed"][0]["error"]);
    assert_eq!(failed, "b.jpg isn't read, or changed since; read it again.");

    let index = h.app.vault.index();
    let id = |at: usize| Id::parse(ok["imported"][at]["id"].as_str().unwrap()).unwrap();
    let unread = index.get(&id(1)).unwrap();
    assert_eq!((unread.content().trim(), &*unread.shown_title()), ("", "b"));
    assert!(attachments::is_unread(unread));
    assert_eq!(unread.topics(), [Id::parse(IMPORTED_ID).unwrap()]);
    assert_eq!(
        fs::read(index.original_path(&id(1)).unwrap()).unwrap(),
        b"two"
    );
    let Some(Source::Scan(scan)) = unread.source() else {
        panic!("{:?}", unread.source());
    };
    assert_eq!(
        (scan.watch, scan.hash.as_slice()),
        (None, &[sha256_hex(b"two")][..])
    );

    fs::rename(dir.join("b.jpg"), dir.join("z.jpg")).unwrap();
    let after = listed(&mut h, &watch);
    assert_eq!(names(&after), ["a.jpg", "z.jpg"]);
    assert_eq!(
        after[1].1,
        json!(id(1)),
        "renamed, it is still in the vault"
    );
}

// ----------------------------------------------------------------------------
#[test]
fn unread_pages_that_no_pdf_can_keep_stay_out() {
    let files: [(&str, &[u8]); 2] = [("a.webp", b"one"), ("b.webp", b"two")];
    let (mut h, _, watch) = with_picked_folder("folder-unkept", &files);
    let docs = json!([{ "files": ["a.webp", "b.webp"], "unread": true }]);
    let sent = h.call("scan_import", json!({ "watch": watch, "docs": docs }));
    let ok = &sent.iter().find(|m| m["re"] == 1).unwrap()["ok"];
    assert_eq!(ok["imported"], json!([]));
    assert!(shown(&ok["failed"][0]["error"]).contains("read them first"));
}
