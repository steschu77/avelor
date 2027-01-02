# Avelor — Development and testing

> How to check a change, release a build, find a problem, measure the executable. The rules the code
> follows are `architecture.md#principles` and `architecture.md#conventions`.

## Checks <a id="checks"></a>

- `cargo test --workspace` runs the unit tests and every feature module's
  dispatch tests (`testing.rs`: `Harness` over a temporary vault, `call` and
  the collected events and notes, `with_google` for a vault with a Google
  account, `FakeOllama` for the assistant; `architecture.md#vault-edits`).
  The indexing reads on a worker: a test that opens or switches a vault
  runs the queue with `wait_indexed`, which waits for the indexing's end.
  av-vault's `forged_vault_loads_with_multi_roles` indexes
  `data/fixtures/thread`, a few of the forged vault's files
  (`vault.md#forged-vault`), so every file there must load;
  `the_forged_vault_loads`, ignored, indexes the whole forged vault once
  it is forged.
- The docs (`app/tests/docs.rs`): `architecture.md`'s Doc conventions, in
  the docs, the README and the code's comments; an element of the page is
  an `id` in its HTML or an `.id` a module sets; a file name in backticks
  (`.rs`, `.js`, `.css`, `.html`, with a `:line` or not) is the end of a
  file's path in the repository, `src/` left out (`av-vault/envelope.rs`);
  a link names a file there; every id is referred to.
- The host's modules (`app/tests/modules.rs`): none uses another that uses
  it, directly or through more (`architecture.md#ownership`). A failure
  names the way round, each use with its file: `bank -> watches (bank.rs) ->
  bank (watches/folders.rs)`.
- The rule above every function and type (`app/tests/style.rs`,
  `architecture.md#conventions`): a failure names each line that lacks it.
- The page's modules (`app/tests/page.rs`): each test file of
  `app/tests/page`, bundled with the modules it imports as the page is, is
  run by node in three time zones. A test takes what a module exports; the
  stand-in for the page is `app/tests/page/harness.js`. A text is its key
  there, so no wording breaks a test. Without node the tests are left out,
  but not in CI.
- The catalog: av-store's tests make their catalogs in the temporary
  folder; a `Harness` keeps its vault's in its own folder (`catalog`),
  closed before the folder goes (`CatalogThread::close`), and reads the
  rows with `CatalogThread::locals` and `cached`. A file the tests write
  is too new to be cached (`vault.md#catalog`); one whose modified time is
  set an hour back (`File::set_modified`) is. On Windows the walk's
  stamps come from the directory listing
  (av-vault's `indexing_given_its_own_reads_loads_the_same_without_reading`).
  The words need SQLite's FTS5 with the trigram tokenizer, 3.34 or later.
- The build bundles the page's modules and checks them
  (`development.md#the-bundled-page`); `av-bundle`'s rules have their own
  tests, as have its CSS minifier, the colors' check and the icons' sprite
  (`css`, `icons`). It checks the catalogs too (`localization.md#check`), with
  the rules of `av-bundle`'s `texts` tested the same way.
- `cargo fmt --all --check` and
  `cargo clippy --workspace --all-targets -- -D warnings`. With
  `--target x86_64-pc-windows-msvc` clippy reads the Windows code on Linux
  too, once `rustup target add` has the target; the tests need Windows.
- `bash tools/imports.sh --check`, the order of the Rust imports
  (`architecture.md#conventions`), run by hand and not in CI; without
  `--check` it sorts them. Its two rules are unstable in rustfmt, so it uses
  a fixed nightly, and says how to install it; `cargo fmt` leaves the imports'
  groups as they are.
- `python tools/notices.py --check`, the third-party notices as
  `Cargo.lock` has them now (`development.md#notices`).
- `markdown.selftest.html` for the editor's markdown: the build's copy in
  `OUT_DIR`, opened from disk, in CI by Chrome (`markdown.md#testing`).
- What every AI provider is sent (method, URL, headers, with and without
  a key) is a golden table in `av-llm/client.rs`
  (`requests_of_every_provider`); a change to the request builder or to
  `ProviderSpec` keeps it, or changes it on purpose. Each provider's body
  with tools, an echo and results, and its stream with calls, are tests
  in its module; a tool loop with real models is an ignored test
  (`av-llm/tests/live.rs`), run by hand with the keys in the environment.
- The user tests new flows by hand against `data/forged`, forged first
  (`python tools/forge/forge.py`).

## CI and releases <a id="ci"></a>

CI (`.github/workflows/ci.yml`) builds on Windows and Linux and runs
clippy and the tests on both, as neither compiles the other's code. On
Linux alone it runs fmt, checks every catalog as one from
outside is checked (`tools/check_catalog.py`,
`localization.md#new-language`) and the notices (`#notices`). CI sets
none of the client's variables, so what CI builds, a release too, signs
in through the user's own client (`accounts.md#own-client`), and CI
needs no secrets. The test job forges the sample vault
(`tools/forge/forge.py`, Python with PyYAML), loads it with av-vault's
ignored `the_forged_vault_loads`, and compares `app/sample` with what the forge
writes (`vault.md#sample`). Each build keeps its result as an artifact: on
Windows `avelor-<version>-windows-x64.zip` with the exe; on Linux
`avelor-<version>-linux-x86_64.tar.gz` with the exe, the icons and the
desktop file the README installs; both with the license and the
third-party notices. A pushed tag `v<version>`, the
workspace's version (the root `Cargo.toml`'s `[workspace.package]`),
makes a draft release with both once every job has passed. The draft is
published by hand.

Microsoft Defender scans the Windows zip on every run, and a release
waits for it: a false alarm shows before a user meets it, and at the
commit that set it off. The scan teaches Defender nothing. The runner's
image excludes both drives and leaves archives out, so a plain scan would
pass without looking; `-DisableRemediation` ignores both, and the EICAR
test file in a zip, which the job must find first, proves it. A new
signature can fail a run without a change here: a false alarm is reported
to Microsoft (`https://www.microsoft.com/en-us/wdsi/filesubmission`).

CodeQL (`.github/workflows/codeql.yml`) analyses the Rust, JavaScript,
Python and workflow files on every push to `main` and once a week. Its run
passes whatever it finds: the findings are the repository's code scanning
alerts. Its rule against secrets in the log is off
(`.github/codeql/codeql-config.yml`), as it takes every account's id for
one; that no key, token or password is logged (`#diagnosis`) is for the
review of a change.

A release is its tag pushed. The first commit after it raises the
version (`chore: v<next>`), so `main` between two releases carries the
next one's: the workspace's line, `Cargo.lock`, and the manifest's
`assemblyIdentity` (`app/res/avelor.exe.manifest`), which the resource
compiler takes as it is, so it is written by hand as `<version>.0`;
`build.rs` fails the build when it differs. The exe's VERSIONINFO comes
from the same version: `build.rs` hands `avelor.rc` its numbers and its
text, and the `.rc` never changes for a raise.

## Third-party notices <a id="notices"></a>

The licenses of what the exe is built from are in the repository, in
`THIRD-PARTY-NOTICES.txt` beside `LICENSE`, not in the exe or a release;
About links to it (`ui.md#about`).
`tools/notices.py` writes the file from `cargo metadata`, for Windows and
Linux together: the crates the app reaches along normal dependencies,
without the proc-macros, which run in the build only, and without the
workspace's own. Of an OR it takes MIT where it is offered, as Avelor's own
is; of an AND each. A text is the crate's own file for that license; the
crates that ship none have theirs in `tools/notices/`, named by
`tools/notices/extra.json`, which also lists what isn't a crate: the icons,
LodePNG and the WebView2 loader. A crate without a text, or under a license
the script doesn't know, fails it. Each text is written once, after the
components under it. A change to `Cargo.lock` runs it again; CI fails
while the file is out of date (`--check`).

## The bundled page <a id="the-bundled-page"></a>

`build.rs` bundles the page into
`target/debug/build/avelor/<hash>/out/index.html`, and the
markdown selftest beside it (`markdown.selftest.html`). Several hash
folders exist, so take the one newer than the edited file. While the app
runs, `cargo build` compiles but can't replace the locked exe; `cargo test
-p avelor --no-run` still runs `build.rs`, so the page is bundled
and checked. The bundle holds the modules `app.js` imports, directly or
not: a new module nothing imports is simply absent from the page, and one
that registers or subscribes when it loads goes into `app.js`'s imports
at the place it acts.

`build.rs` also writes `page-deps.txt` there: a count, then each module in
the order it runs, with the names it imports by the module they come
from; a module imported for its side effects stands alone. What the
bundle can't take fails the build, each problem naming its modules:
an import cycle, a name imported that isn't
exported, a module imported in two statements, an exported `let`, a write to an import, a name used without
its import (`features/x.js uses el, which core/dom.js declares, without
importing it`), a module in no layer, or one importing from a higher layer
(`core/dom.js imports from ui/log.js, a higher layer (ui/)`). So does an
export no module of the page or the selftest imports (`core/x.js exports
b, which no module imports`), and a non-ASCII character in any page source, a module, a stylesheet or an HTML file
(`line 273, column 53: '§' (U+00A7) isn't ASCII`), listed once per module
that imports the file.

## Testing session end <a id="session-end"></a>

Start the exe from Explorer, not with `cargo run`: under cargo the app sits
in cargo's job object, which is killed together with cargo before Windows
asks the app anything. Without a restart, a PowerShell script finds the
window with `FindWindow("Avelor", [NullString]::Value)` (`$null`
would become `""` and match nothing) and sends `WM_QUERYENDSESSION`
(0x11), then `WM_ENDSESSION` (0x16, wParam 1). The app keeps running, and
the log shows "Windows asks to end the session (flags …): yes", "Windows
is ending the session" and, per held conflict, "Kept the edits of … as …".
To stage a conflict: edit in the app, change the file outside, switch back
so `check_files` opens the dialog. The kept copy is a new entity labelled
`conflict`, named from its title (`saving.md#session-end`).

On Linux, `kill -TERM` or `kill -HUP` with the app's process id ends the
session as a logout's signal does: the log shows "SIGTERM: the session
ends" and the window's size is in `config.yaml`. Ctrl+C in the terminal
does the same with SIGINT. The session manager's `query-end` needs a
desktop session; WSLg has none.

## The command line <a id="command-line"></a>

`avelor [--lessons] [--today <day>] [<folder>]`, in any order (`args.rs`), for this run alone:

- `<folder>` is the vault to open, in place of the last session's, which stays
  the one remembered.
- `--lessons` starts the lessons (`ui.md#lessons`) over with the introduction, once a
  vault is open, whatever was done before: to try them, on a forged vault say.
- `--today 2027-01-02` sets the vault's clock (`clock.rs`) to that day, with this
  PC's time of day, past midnight too: what is overdue, the calendar's and the
  Dashboard's today go by it, new entries and the assistant's messages are dated by
  it, and the assistant is told it is today. A forged vault is as it was forged on
  any day. The auto-syncs, the spend limits, the accounts, the trash and the log go by
  the system's clock.

An unknown switch, a second folder and a `--today` without a day are logged and
left out.

## Diagnosis <a id="diagnosis"></a>

Read the log first, in the app's `log` folder (`architecture.md#platforms`;
About shows it, `ui.md#about`), one file per run
(`av-utils/logger.rs`), times in UTC, kept 30 days;
the panic hook logs a panic's
thread, message and location before the abort. A start that fails names the
log's folder in its box. The page's own errors are logged as `Page: …`
with where they were thrown. Requests that take
multiples of 21 s are TCP connect timeouts on a network whose IPv6 goes
nowhere, not the code: compare the `in N ms` lines with older logs (a
debug build's; a release build logs a request's time only when it fails,
`after N ms`), then `curl -4` and `curl -6` to the host. av-http's IPv6 fast fallback
(`architecture.md#crates`) covers the usual case.

The log keeps paths and file names, an attachment's among them, the
user's name in them, and the accounts' addresses, since a problem is
found by them; never a token, a key or a
password, nor what a mail or an event says, its subject, a search or a
link's query. A debug build also logs the auto-sync's search and a
model's answers. Look a log over before sharing it, in an issue for one.

A vault's indexing logs how many files came from the catalog ("N of M files
from the catalog"); a catalog that couldn't be opened or written is
logged, and "no such tokenizer: trigram" is a system SQLite older than
3.34. A file the app shows as it was before a change outside it:
Rebuild index on the Vault page, or deleting `…\Avelor\catalog`, has every
file read again.

## Measuring size <a id="measuring-size"></a>

`target/release` holds the exe the user runs, so it
isn't rebuilt to measure. The `bloat` profile is the same code with a PDB:
`CARGO_PROFILE_BLOAT_INHERITS=release CARGO_PROFILE_BLOAT_DEBUG=1
CARGO_PROFILE_BLOAT_STRIP=none cargo build --profile bloat -p
avelor` (`build.rs` sees `PROFILE=release`). On
`target/bloat/avelor.pdb`, `llvm-pdbutil dump -symbols`
(`S_GPROC32` records carry a code size), `-section-contribs`, `-modules`
and `-publics` break it down, `llvm-size -A` gives the sections; a change
is judged by diffing the per-function sizes of two PDBs.

On Linux the same build has its symbols in the exe itself,
`target/bloat/avelor`: `nm -S -C` gives the per-function sizes, `size -A`
the sections of a stripped copy (`strip -o`).

A release for Linux has no unwind tables (`.eh_frame`): `build.rs` has the
linker drop them (`app/res/no-unwind.ld`), as a panic ends the process and
the log names its place without them (`#diagnosis`). A debugger or profiler
that walks a release's stack needs a build without that script.

## Line endings

Line endings are LF everywhere (`.gitattributes`).
