//! For tests: an `App` without a window, on a temporary config folder and,
//! if asked, a temporary vault. What it sends to the page is collected, and
//! the test runs its UI queue.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use av_google::auth::{OAuth, OAuthClient};
use av_pdf::{Dict, Object, Stream, Writer};
use av_utils::id::Id;
use serde_json::{Value, json};

use crate::ai::accounts::EnvKeys;
use crate::app::{App, UiQueue, UiTask};
use crate::config::load_config;
use crate::email_filter::{FilterOf, Origin};
use crate::feature_settings::FetchEmail;
use crate::google::accounts::GoogleAccounts;
use crate::google::oauth::GoogleClient;
use crate::sys::Folders;
use crate::vaults;
use crate::window::UiSignal;

// ----------------------------------------------------------------------------
pub struct Harness {
    pub app: App,
    pub ui: Arc<UiQueue>,
    sent: Rc<RefCell<Vec<String>>>,
    dir: PathBuf,
}

impl Harness {
    // ------------------------------------------------------------------------
    /// An `App` on an empty config folder, named after the test, whose
    /// queue nothing wakes: the test runs it.
    pub fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("avelor-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let config = load_config(&dir).unwrap();
        let ui = Arc::new(UiQueue::new(UiSignal::none()));
        let sent = Rc::new(RefCell::new(Vec::new()));
        let outbox = {
            let sent = Rc::clone(&sent);
            Box::new(move |text: &str| sent.borrow_mut().push(text.to_string()))
        };
        let folders = Folders::in_dir(&dir);
        let mut app = App::new(Arc::clone(&ui), outbox, config, folders, EnvKeys::default());
        // The tests run as a build with its own client, whatever its
        // variables.
        app.sign_in.client = GoogleClient::BuiltIn;
        app.sign_in.oauth = OAuth::new(Some(OAuthClient {
            id: "test.apps.googleusercontent.com".to_string(),
            secret: "test-secret".to_string(),
        }));
        Self { app, ui, sent, dir }
    }

    // ------------------------------------------------------------------------
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    // ------------------------------------------------------------------------
    /// An `App` with a vault of `files` (vault-relative path, text), opened and
    /// indexed as the app does it (`vaults::switch_to`); what the indexing sent is
    /// dropped.
    pub fn with_vault(name: &str, files: &[(impl AsRef<Path>, impl AsRef<str>)]) -> Self {
        let mut harness = Self::new(name);
        let root = harness.vault();
        for (path, text) in files {
            let path = root.join(path);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text.as_ref()).unwrap();
        }
        vaults::switch_to(&mut harness.app, root.clone());
        harness.wait_indexed();
        harness.take();
        harness
    }

    // ------------------------------------------------------------------------
    /// Open the vault again, as the app does after a restart: indexed, and
    /// what its journals left going on (`indexing::go_on`). What the page got
    /// meanwhile.
    pub fn reopen(&mut self) -> Vec<String> {
        let root = self.vault();
        vaults::switch_to(&mut self.app, root);
        self.wait_indexed();
        self.take()
    }

    // ------------------------------------------------------------------------
    /// `reopen`, then the queue run until `done` holds for all the page got
    /// since: a job the opening resumes may end while the vault indexes.
    pub fn reopen_until(&mut self, done: impl Fn(&[String]) -> bool) -> Vec<String> {
        let first = self.reopen();
        if done(&first) {
            return first;
        }
        let later = self.wait_for(|later| done(&[first.as_slice(), later].concat()));
        [first, later].concat()
    }

    // ------------------------------------------------------------------------
    /// Whether an analysis has ended among `sent`.
    pub fn analysed(sent: &[String]) -> bool {
        let done = |m: &String| m.contains("analysis.label") && m.contains(r#""state":"done""#);
        sent.iter().any(done)
    }

    // ------------------------------------------------------------------------
    /// Write the journal of the job `id` on the open vault, its `lines`
    /// (`journal.rs`).
    pub fn write_journal(&self, id: Id, lines: &[String]) {
        let root = self.app.vault.root().unwrap();
        let name = format!("{}-{id}.jsonl", av_store::catalog::name_hash(root));
        let dir = &self.app.folders.journal;
        std::fs::create_dir_all(dir).unwrap();
        std::fs::write(dir.join(name), lines.join("\n") + "\n").unwrap();
    }

    // ------------------------------------------------------------------------
    /// The journals in the app's folder: each one's lines.
    pub fn journals(&self) -> Vec<Vec<String>> {
        let Ok(entries) = std::fs::read_dir(&self.app.folders.journal) else {
            return Vec::new();
        };
        let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
        paths.sort();
        let lines = |path: &PathBuf| {
            let text = std::fs::read_to_string(path).unwrap();
            text.lines().map(str::to_string).collect()
        };
        paths.iter().map(lines).collect()
    }

    // ------------------------------------------------------------------------
    /// The vault's folder (`with_vault`).
    pub fn vault(&self) -> PathBuf {
        self.dir.join("vault")
    }

    // ------------------------------------------------------------------------
    /// Send `text` from the page, run the queue, and return what the page
    /// got back.
    pub fn send(&mut self, text: &str) -> Vec<String> {
        self.app.on_web_message(text.to_string());
        self.run_queue();
        self.take()
    }

    // ------------------------------------------------------------------------
    /// Run the queued tasks, and those they queue, until none is left.
    pub fn run_queue(&mut self) {
        while let Some(task) = self.ui.pop() {
            match task {
                UiTask::App(task) => task(&mut self.app),
                UiTask::Modal(_) => panic!("a dialog in a test"),
            }
        }
    }

    // ------------------------------------------------------------------------
    /// Run the queue until the indexing has ended -- it reads on a worker
    /// (`indexing`); at most 5 seconds.
    pub fn wait_indexed(&mut self) {
        let deadline = Instant::now() + Duration::from_secs(5);
        loop {
            self.run_queue();
            if !self.app.indexing() {
                return;
            }
            assert!(Instant::now() < deadline, "the indexing didn't end");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    // ------------------------------------------------------------------------
    /// The window becomes active: what the page got until the look at the
    /// vault's files ended (`outside`), the `activated` event left out; at
    /// most 5 seconds.
    pub fn activate(&mut self) -> Vec<serde_json::Value> {
        self.app.on_activated();
        let deadline = Instant::now() + Duration::from_secs(5);
        while self.app.outside.is_looking() {
            assert!(Instant::now() < deadline, "the look didn't end");
            std::thread::sleep(Duration::from_millis(1));
            self.run_queue();
        }
        let mut sent = parse(&self.take());
        assert_eq!(sent.remove(0)["ev"], "activated");
        sent
    }

    // ------------------------------------------------------------------------
    /// Run the queue until what the page got satisfies `done` -- workers post
    /// from their own threads -- and return it; at most 5 seconds.
    pub fn wait_for(&mut self, done: impl Fn(&[String]) -> bool) -> Vec<String> {
        let deadline = Instant::now() + Duration::from_secs(5);
        let mut sent = Vec::new();
        loop {
            self.run_queue();
            sent.extend(self.take());
            if done(&sent) {
                return sent;
            }
            assert!(Instant::now() < deadline, "timed out, got {sent:?}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    // ------------------------------------------------------------------------
    /// Send `cmd` with `args` as the typed request 1; what the page got
    /// back, parsed.
    pub fn call(&mut self, cmd: &str, args: Value) -> Vec<Value> {
        let request = json!({ "id": 1, "cmd": cmd, "args": args });
        parse(&self.send(&request.to_string()))
    }

    // ------------------------------------------------------------------------
    /// `call` of `edit_entities`: `change` to the entity `id`.
    pub fn edit(&mut self, id: impl serde::Serialize, change: Value) -> Vec<Value> {
        self.call("edit_entities", json!({ "ids": [id], "change": change }))
    }

    // ------------------------------------------------------------------------
    /// The vault's files with what they hold, by their path in the vault, a
    /// file not in UTF-8 as its bytes; not those in its dot-folders, the
    /// trash among them.
    pub fn files(&self) -> BTreeMap<PathBuf, String> {
        fn walk(root: &Path, dir: &Path, files: &mut BTreeMap<PathBuf, String>) {
            for entry in std::fs::read_dir(dir).unwrap() {
                let path = entry.unwrap().path();
                if path.file_name().unwrap().to_string_lossy().starts_with('.') {
                    continue;
                }
                if path.is_dir() {
                    walk(root, &path, files);
                } else {
                    let bytes = std::fs::read(&path).unwrap();
                    let text = String::from_utf8(bytes)
                        .unwrap_or_else(|e| format!("{:?}", e.into_bytes()));
                    files.insert(path.strip_prefix(root).unwrap().to_path_buf(), text);
                }
            }
        }
        let mut files = BTreeMap::new();
        walk(&self.vault(), &self.vault(), &mut files);
        files
    }

    // ------------------------------------------------------------------------
    /// `call`, for a command answered from a worker: run the queue until the
    /// reply came (`wait_for`).
    pub fn call_waiting(&mut self, cmd: &str, args: Value) -> Vec<Value> {
        let request = json!({ "id": 1, "cmd": cmd, "args": args });
        self.app.on_web_message(request.to_string());
        let is_reply =
            |m: &String| serde_json::from_str::<Value>(m).is_ok_and(|m| m.get("re").is_some());
        parse(&self.wait_for(|sent| sent.iter().any(is_reply)))
    }

    // ------------------------------------------------------------------------
    /// `call`, then the queue run until `done` holds for all the page got:
    /// a fast worker's events may come with the reply already.
    pub fn call_until(
        &mut self,
        cmd: &str,
        args: Value,
        done: impl Fn(&[String]) -> bool,
    ) -> Vec<String> {
        let request = json!({ "id": 1, "cmd": cmd, "args": args });
        let first = self.send(&request.to_string());
        if done(&first) {
            return first;
        }
        let later = self.wait_for(|later| done(&[first.as_slice(), later].concat()));
        [first, later].concat()
    }

    // ------------------------------------------------------------------------
    /// What the page got since the last call.
    pub fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.sent.borrow_mut())
    }
}

impl Drop for Harness {
    // ------------------------------------------------------------------------
    fn drop(&mut self) {
        // Its file is held open until then.
        self.app.vault.catalog().close_waiting();
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

// ----------------------------------------------------------------------------
/// The messages the page got, parsed.
pub fn parse(sent: &[String]) -> Vec<Value> {
    sent.iter()
        .map(|text| serde_json::from_str(text).unwrap())
        .collect()
}

// ----------------------------------------------------------------------------
/// A text the host sent (`{key, args}`, `texts::Text`) as it reads in
/// English, the tests' language; a list of them a job's summary, its parts
/// joined.
pub fn shown(text: &Value) -> String {
    match text {
        Value::Array(parts) => {
            let parts: Vec<String> = parts.iter().map(shown).collect();
            parts.join(" · ")
        }
        Value::Object(text) => {
            let key = text.get("key").and_then(Value::as_str).unwrap_or_default();
            let args = text.get("args").and_then(Value::as_object);
            crate::texts::rendered(key, &args.cloned().unwrap_or_default())
        }
        _ => String::new(),
    }
}

// ----------------------------------------------------------------------------
/// A job's summary, its parts (`jobs::count_summary`), as it reads in
/// English.
pub fn words(summary: &[crate::texts::Text]) -> String {
    shown(&serde_json::to_value(summary).unwrap_or_default())
}

// ----------------------------------------------------------------------------
/// Call the edit `cmd` with `args`, then `undo` and `redo`
/// (`saving.md#undo`): the vault's files after the undo as they were
/// before the edit, after the redo as the edit left them. What the page got
/// from the edit.
pub fn undoes(h: &mut Harness, cmd: &str, args: Value) -> Vec<Value> {
    let before = h.files();
    let sent = h.call(cmd, args);
    let after = h.files();
    assert_ne!(before, after, "{cmd} wrote nothing");
    h.call("undo", json!({}));
    assert_eq!(h.files(), before, "{cmd} undone");
    h.call("redo", json!({}));
    assert_eq!(h.files(), after, "{cmd} redone");
    sent
}

// ----------------------------------------------------------------------------
/// The reply among `sent` (`call`): the message with `re`, not the last one,
/// as a worker's events may come after it.
pub fn reply(sent: &[Value]) -> &Value {
    let reply = sent.iter().find(|m| m.get("re").is_some());
    reply.unwrap_or_else(|| panic!("no reply in {sent:?}"))
}

// ----------------------------------------------------------------------------
/// Each message as its event's name, `reply` for an answer.
pub fn shape(sent: &[Value]) -> Vec<&str> {
    sent.iter()
        .map(|m| m["ev"].as_str().unwrap_or("reply"))
        .collect()
}

// ----------------------------------------------------------------------------
/// A page of `pdf_of`.
pub enum TestPage<'a> {
    /// Lines (Latin-1) in Helvetica: a text layer.
    Text(&'a [&'a str]),
    /// A JPEG covering the page: a scan.
    Scan(&'a [u8]),
}

// ----------------------------------------------------------------------------
/// A PDF of the A4 pages `pages`.
pub fn pdf_of(pages: &[TestPage]) -> Vec<u8> {
    let mut w = Writer::new();
    let tree = w.reserve();
    let mut kids = Vec::new();
    for page in pages {
        let (content, resources) = match page {
            TestPage::Text(lines) => text_page(lines),
            TestPage::Scan(jpeg) => scan_page(&mut w, jpeg),
        };
        let content = w.add(Object::Stream(Stream {
            dict: Dict::default(),
            data: content,
        }));
        let media = Object::Array([0, 0, 595, 842].map(Object::Int).to_vec());
        let page = Dict::default()
            .with("Type", Object::name("Page"))
            .with("Parent", tree.into())
            .with("MediaBox", media)
            .with("Contents", content.into())
            .with("Resources", resources.into());
        kids.push(w.add(page.into()).into());
    }
    let pages = Dict::default()
        .with("Type", Object::name("Pages"))
        .with("Count", Object::Int(kids.len() as i64))
        .with("Kids", Object::Array(kids));
    w.put(tree, pages.into());
    let catalog = Dict::default()
        .with("Type", Object::name("Catalog"))
        .with("Pages", tree.into());
    let catalog = w.add(catalog.into());
    w.finish(catalog)
}

// ----------------------------------------------------------------------------
/// `pdf` with `/Encrypt` in its trailer: encrypted, as av-pdf reads it.
pub fn encrypted(pdf: Vec<u8>) -> Vec<u8> {
    let trailer = b"trailer\n<<";
    let at = pdf
        .windows(trailer.len())
        .rposition(|w| w == trailer)
        .unwrap()
        + trailer.len();
    let mut out = pdf[..at].to_vec();
    out.extend_from_slice(b"/Encrypt 99 0 R ");
    out.extend_from_slice(&pdf[at..]);
    out
}

// ----------------------------------------------------------------------------
fn text_page(lines: &[&str]) -> (Vec<u8>, Dict) {
    let mut content = b"BT /F1 12 Tf 14 TL 72 780 Td".to_vec();
    for line in lines {
        content.push(b' ');
        Object::Str(line.chars().map(|c| c as u8).collect()).write_to(&mut content);
        content.extend_from_slice(b" '");
    }
    content.extend_from_slice(b" ET");
    let font = Dict::default()
        .with("Type", Object::name("Font"))
        .with("Subtype", Object::name("Type1"))
        .with("BaseFont", Object::name("Helvetica"))
        .with("Encoding", Object::name("WinAnsiEncoding"));
    let fonts = Dict::default().with("F1", font.into());
    (content, Dict::default().with("Font", fonts.into()))
}

// ----------------------------------------------------------------------------
fn scan_page(w: &mut Writer, jpeg: &[u8]) -> (Vec<u8>, Dict) {
    let image = Dict::default()
        .with("Subtype", Object::name("Image"))
        .with("Filter", Object::name("DCTDecode"))
        .with("ColorSpace", Object::name("DeviceRGB"));
    let image = w.add(Object::Stream(Stream {
        dict: image,
        data: jpeg.to_vec(),
    }));
    let images = Dict::default().with("Im0", image.into());
    let content = b"q 595 0 0 842 0 0 cm /Im0 Do Q".to_vec();
    (content, Dict::default().with("XObject", images.into()))
}

// ----------------------------------------------------------------------------
/// Whether `path` is in the vault's `.trash`.
pub fn trashed(root: &Path, path: &str) -> bool {
    root.join(av_vault::schema::layout::TRASH)
        .join(path)
        .exists()
}

// ----------------------------------------------------------------------------
/// A vault of `n` documents, `Notes/n<i>.md`, titled `Note <i>`, with the
/// body `Body <i>`.
pub fn notes(name: &str, n: usize) -> (Harness, Vec<Id>) {
    let ids: Vec<Id> = (0..n).map(|_| Id::generate()).collect();
    let files: Vec<(String, String)> = ids
        .iter()
        .enumerate()
        .map(|(i, id)| {
            let text = format!("---\nid: {id}\ntitle: Note {i}\ndocument: {{}}\n---\nBody {i}\n");
            (format!("Notes/n{i}.md"), text)
        })
        .collect();
    (Harness::with_vault(name, &files), ids)
}

// ----------------------------------------------------------------------------
/// The Google accounts of `with_google`: one connected (with a token), one
/// disconnected.
pub const CONNECTED: &str = "01a0e1cc-a24c-7490-82fe-e75669985b24";
pub const DISCONNECTED: &str = "01a0e1cc-a24c-7490-82fe-e75669985b25";

// ----------------------------------------------------------------------------
/// Fetch email's filter of the account `CONNECTED`, as jan@example.com's.
pub fn filter() -> FilterOf {
    let account = Id::parse(CONNECTED).unwrap();
    FilterOf::new(account, Origin::Manual, "jan@example.com".to_string())
}

// ----------------------------------------------------------------------------
/// Change what Fetch email remembers for `CONNECTED`, which a vault without
/// it gets first, not signed in.
pub fn set_filter(app: &mut App, change: impl FnOnce(&mut FetchEmail)) {
    let id = Id::parse(CONNECTED).unwrap();
    if app.google.get(id).is_err() {
        let folder = app.vault.root().unwrap().join(".avelor/accounts");
        std::fs::create_dir_all(&folder).unwrap();
        let secrets = app.config.dir().to_path_buf();
        let text = format!("id: {id}\ngoogle:\n  email: jan@example.com\n");
        let value = serde_yaml_ng::from_str(&text).unwrap();
        let path = folder.join("google_jan.yaml");
        let account = crate::google::accounts::load(&path, value, &secrets, &app.sign_in.oauth);
        app.google = GoogleAccounts::new(folder, secrets, vec![account.unwrap()]);
    }
    let set = app.google.update(id, |account| {
        change(account.fetch_email_mut());
        true
    });
    set.unwrap();
}

// ----------------------------------------------------------------------------
/// A harness whose vault has the Google accounts `CONNECTED` (with a token)
/// and `DISCONNECTED`, both with the lines `google` in their `google:` block
/// (scopes, calendars, …), plus `files`; opened, and what that sent dropped.
pub fn with_google(name: &str, google: &str, files: &[(&str, String)]) -> Harness {
    let mut h = Harness::new(name);
    let root = h.vault();
    let account = |id: &str, extra: &str| {
        format!("id: {id}\ngoogle:\n  email: {id}@example.com\n{google}{extra}")
    };
    let mut all = vec![
        (".avelor/accounts/google_a.yaml", account(CONNECTED, "")),
        (
            ".avelor/accounts/google_b.yaml",
            account(DISCONNECTED, "  disconnected: 2026-10-01T08:00:00Z\n"),
        ),
    ];
    all.extend(files.iter().cloned());
    for (path, text) in all {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let token = h.app.config.dir().join(format!("{CONNECTED}.token"));
    std::fs::write(token, av_utils::secret::protect(b"1//token").unwrap()).unwrap();
    vaults::switch_to(&mut h.app, root.clone());
    h.wait_indexed();
    h.take();
    h
}

// ----------------------------------------------------------------------------
/// A fake Ollama on this computer, for the AI commands: `GET /api/tags` lists
/// its models, `/api/ps` that none is loaded; `POST /api/chat` streams its
/// reply as Ollama does (one JSON object per line, chunked), or, holding, sends
/// the first piece and keeps the answer open until the client goes away (a
/// reply to stop).
#[derive(Default)]
pub struct FakeOllama {
    models: Vec<String>,
    reply: Vec<String>,
    /// Whole answers, one per chat request in turn, the last one again
    /// after that; instead of `reply`. Each a message as Ollama sends it,
    /// its `content` or its `tool_calls`.
    turns: Vec<Value>,
    /// Its models take tools (`/api/show`).
    tools: bool,
    /// The chat requests answered so far.
    served: AtomicUsize,
    hold: bool,
    /// Replies end as if the model ran out of room (`length`).
    cut: bool,
    /// Where the chat requests go, as JSON, if they are kept.
    requests: Option<Arc<Mutex<Vec<Value>>>>,
}

impl FakeOllama {
    // ------------------------------------------------------------------------
    pub fn new(models: &[&str]) -> Self {
        Self {
            models: models.iter().map(|m| m.to_string()).collect(),
            ..Self::default()
        }
    }

    // ------------------------------------------------------------------------
    /// Answer chats with `pieces`, streamed one after the other.
    pub fn replying(mut self, pieces: &[&str]) -> Self {
        self.reply = pieces.iter().map(|p| p.to_string()).collect();
        self
    }

    // ------------------------------------------------------------------------
    /// Answer the first chat with the first of `answers`, the second with
    /// the second, …, and every later one with the last.
    pub fn answering_in_turn(mut self, answers: &[&str]) -> Self {
        self.turns = answers.iter().map(|a| json!({ "content": a })).collect();
        self
    }

    // ------------------------------------------------------------------------
    /// Say its models take tools, and answer the chats in turn with
    /// `messages`, as `answering_in_turn` does: each `{content}` or
    /// `{tool_calls}`.
    pub fn with_tools(mut self, messages: &[Value]) -> Self {
        self.tools = true;
        self.turns = messages.to_vec();
        self
    }

    // ------------------------------------------------------------------------
    /// Keep the chat requests, and those that unload a model, in `requests`.
    pub fn recording(mut self, requests: &Arc<Mutex<Vec<Value>>>) -> Self {
        self.requests = Some(Arc::clone(requests));
        self
    }

    // ------------------------------------------------------------------------
    /// End each reply as cut off: Ollama's `done_reason: length`.
    pub fn cut_off(mut self) -> Self {
        self.cut = true;
        self
    }

    // ------------------------------------------------------------------------
    /// Stop after the first piece of a reply, until the client goes away.
    pub fn holding(mut self) -> Self {
        self.hold = true;
        self
    }

    // ------------------------------------------------------------------------
    /// Listen on a free port, answering each connection on a thread of its
    /// own; its address.
    pub fn start(self) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let fake = Arc::new(self);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let fake = Arc::clone(&fake);
                std::thread::spawn(move || fake.answer(stream));
            }
        });
        address
    }

    // ------------------------------------------------------------------------
    /// Read the request, then answer it by its path.
    fn answer(&self, mut stream: TcpStream) {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut line = String::new();
        let _ = reader.read_line(&mut line);
        let path = line
            .split_whitespace()
            .nth(1)
            .unwrap_or_default()
            .to_string();
        let mut length = 0;
        loop {
            line.clear();
            if !reader.read_line(&mut line).is_ok_and(|n| n > 2) {
                break;
            }
            if let Some((name, value)) = line.split_once(':') {
                if name.eq_ignore_ascii_case("content-length") {
                    length = value.trim().parse().unwrap_or(0);
                }
            }
        }
        let mut body = vec![0; length];
        let _ = reader.read_exact(&mut body);
        if let (Some(requests), "/api/chat" | "/api/generate") = (&self.requests, path.as_str()) {
            let request = serde_json::from_slice(&body).unwrap_or_default();
            requests.lock().unwrap().push(request);
        }

        if path == "/api/ps" {
            return write_json(&mut stream, &json!({ "models": [] }));
        }
        if path == "/api/show" {
            let capabilities = if self.tools {
                json!(["completion", "tools"])
            } else {
                json!(["completion"])
            };
            return write_json(&mut stream, &json!({ "capabilities": capabilities }));
        }
        if path != "/api/chat" {
            let models: Vec<Value> = self
                .models
                .iter()
                .map(|name| json!({ "name": name, "details": {} }))
                .collect();
            return write_json(&mut stream, &json!({ "models": models }));
        }

        let head = "HTTP/1.1 200 OK\r\nContent-Type: application/x-ndjson\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n";
        let _ = stream.write_all(head.as_bytes());
        let send = |stream: &mut TcpStream, chunk: Value| {
            let line = format!("{chunk}\n");
            let _ = write!(stream, "{:x}\r\n{line}\r\n", line.len());
            let _ = stream.flush();
        };
        let turn = match self.turns.len() {
            0 => None,
            n => Some(self.turns[self.served.fetch_add(1, Ordering::Relaxed).min(n - 1)].clone()),
        };
        let pieces = || self.reply.iter().map(|p| json!({ "content": p })).collect();
        let reply: Vec<Value> = turn.map_or_else(pieces, |answer| vec![answer]);
        for (i, piece) in reply.iter().enumerate() {
            let mut message = json!({ "role": "assistant", "content": "" });
            for (key, value) in piece.as_object().into_iter().flatten() {
                message[key] = value.clone();
            }
            send(
                &mut stream,
                json!({ "model": "m", "message": message, "done": false }),
            );
            if self.hold && i == 0 {
                // Until the client gives up on the answer.
                let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
                let _ = reader.read(&mut [0; 1]);
                return;
            }
        }
        let done = json!({
            "model": "m",
            "message": { "role": "assistant", "content": "" },
            "done": true,
            "done_reason": if self.cut { "length" } else { "stop" },
            "prompt_eval_count": 5,
            "eval_count": 3,
        });
        send(&mut stream, done);
        let _ = stream.write_all(b"0\r\n\r\n");
    }
}

// ----------------------------------------------------------------------------
/// Answer with `body` as one JSON document, and close.
fn write_json(stream: &mut TcpStream, body: &Value) {
    let body = body.to_string();
    let head = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    let _ = stream.write_all(head.as_bytes());
    let _ = stream.write_all(body.as_bytes());
}
