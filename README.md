# Avelor
![CI](https://github.com/steschu77/avelor/actions/workflows/ci.yml/badge.svg)
![CodeQL](https://github.com/steschu77/avelor/actions/workflows/codeql.yml/badge.svg)

Avelor is a privacy-first desktop application for organizing the paperwork of everyday life. It brings documents, emails, topics, conversations, tasks, and calendar events together in one place, built around a simple idea: **your personal data should remain yours.**

Avelor targets both Windows and Linux.

![Avelor's Dashboard, Documents, and a document with its conversation](docs/images/screenshots.webp)

## Why Avelor?

This project started with a personal need: getting my own paperwork organized.

Documents accumulate in folders, important information gets buried in emails, and keeping track of deadlines, appointments, and ongoing matters becomes a task in itself. I wanted one place to bring these things together, connect related information, and make it easier to find what matters — without handing my personal archive over to another cloud service.

Avelor is my attempt to build that tool. It is developed for practical everyday use, with a focus on what one person can reasonably manage: organizing information, keeping track of ongoing matters, and getting help from AI when it is useful.

It is a personal project, not a commercial product or a claim to have solved personal information management. The goal is to make private-life paperwork more manageable, one useful feature at a time.

## What to Expect

Avelor is an early version, for people who don't mind building it and setting it up:

- **Its file format can still change**, without a migration. Your files stay readable Markdown and YAML; keep a backup of the folder.
- **Email, calendars, contacts, and task lists sync with Google only**, through an OAuth client you make once in a Google Cloud project of your own ([how to make one](docs/accounts.md#own-client)). There is no IMAP, CalDAV, or Outlook; emails from elsewhere can be imported as `.eml` files. Avelor sends no email.
- **AI is optional.** Without a model you can write, file, search, and link, sync with Google, and import PDFs that have a text layer. Reading scans, the analysis, and the assistant need a provider's API key or a local Ollama model.
- **It runs on one PC**, with no phone app and no sync between devices of its own.
- **It is made for a personal archive.** With 10,000 documents and more, the document list takes seconds to open.

## Core Principles

- **Your files are the source of truth.** A vault is a user-owned folder of plain Markdown and YAML files, not a proprietary database. You can inspect, back up, edit, and move your data with ordinary tools.
- **Privacy first.** Personal information stays in local files under your control. AI features can use local models, so sensitive documents can be processed without sending their contents to a cloud AI provider. External integrations, such as email and calendar synchronization, remain available when you choose to use them.
- **Edits stay with the document.** Changes are saved directly to the source file; the application does not maintain drafts or temporary document copies.
- **Connect the pieces.** Documents, emails, topics, threads, conversations, tasks, and calendar events can be organized together rather than treated as isolated information in separate applications.
- **AI should assist, not take over.** AI can help process paperwork and make information more useful, while the user remains in control of the data and the workflow.
- **Stay useful within realistic limits.** Avelor aims to cover the recurring needs of everyday paperwork without becoming an unnecessarily complex, all-purpose productivity suite.
- **Stay focused and lightweight.** The application avoids an npm or JavaScript bundler dependency and keeps its underlying documents accessible outside the application.
- **AI-friendly by design.** Markdown and YAML are human-readable, structured, and compact. This makes it cheaper for AI features to understand your data, especially when running local models.

## What Leaves Your PC

- **Google**, only for the accounts you add: their email, calendars, contacts, and tasks, as far as you allow each, through Google's APIs and your own OAuth client. Contacts are only read; Avelor writes nothing back to them.
- **AI providers**, only the ones you set up, and only what a conversation or an analysis sends them. A local Ollama model keeps it on your PC.
- **Nothing else.** No telemetry, no crash reports, no update check. The app's page loads nothing from the web, not even the images an email links to.

The window shows its page in the system's web view (WebView2 on Windows, WebKitGTK on Linux), under the system's settings. Help → About in the app says the same.

## Features

- **A vault of plain files.** Documents, emails, notes, tasks, events, contacts, lists, and records are Markdown and YAML files in a folder you own. Edits are saved straight to the file, and Ctrl+Z takes the last one back; what you delete moves to a trash folder inside the vault.
- **Lenses on your data.** A dashboard of cards (the week, tasks, upcoming events, payments, recent files), your topics, a document list, a timeline, a calendar, a bank view, and your contacts by circle, closest first, each following one filter by topics, sources, labels, dates, types, people, and words, which can leave things out too. One more lens is for chats about the whole vault.
- **Topics, threads, and links.** Documents are grouped into topics and threads, linked to each other (a task to its letter, a payment to its bill), and labeled.
- **A WYSIWYG editor.** Lists, checklists, tables, code blocks, and links, written back to Markdown (an image from the web stays in the text, but isn't loaded); a change made to a file outside the app is taken in without losing yours.
- **Google account sync.** Gmail and Google Calendar sync into the vault: email fetched by a filter or kept in sync automatically, its attachments saved and new email announced; calendars two-way with full access, an event changed on both sides kept as a copy, never overwritten. Contacts are imported once you have reviewed them, and read again every day if you like. Google Tasks lists sync the same way, two-way with full access.
- **Imports.** Scans and PDFs are imported one by one or from folders on your PC, scanned pages arranged into documents. Emails saved as `.eml` files, single ones or a folder's by a filter, come in with their attachments, which are read with them. A PDF with a text layer is read on your PC without a model; images and image-based PDFs are read by an AI model's OCR. The original file can stay beside its document, and a file already imported is recognized by its content. Markdown and YAML files from other apps, put into the vault, are imported where they are.
- **Bank accounts.** comdirect's account statements, its CSV export, are imported into the bank view, transfers between your accounts paired; a recurring payment, set up from one of its transactions, finds the later ones. Other banks' exports aren't read.
- **Topics of every kind.** A project, a trip, a home, a car, a pet or any other thing: each kind brings the facts it needs, its owner and how it ends (done, sold, gone), and checks that show what is missing and what comes next. All of them stand side by side as tiles, each with a page for its description, facts, money and next steps. A trip shows its route, the days it could take, what it still lacks, and the travelers' ID documents.
- **An assistant.** Conversations about a document, a thread, a topic, or the whole vault, with Anthropic, OpenAI, Mistral, Gemini, or a local Ollama model, within a spend limit. With a model that can use tools, it looks things up in your vault before it answers, and shows what it read.
- **You decide what a model reads.** An entry can be open to any model, masked (a model elsewhere gets placeholders for its values), kept to models on your PC, or sealed from all of them. Bank accounts and their statements are masked unless you change it.
- **Analysis.** New email and imported documents are sorted by a model of your choice (what it is, a clean title, a document's date, labels, topics); a closer look adds the points to check, the questions to ask and the tasks it proposes (made only when you apply them), for an email a draft reply, as a conversation. Any document or email can be analysed later too, and a scan read, from its card. This work can be paused, and goes on after a restart.
- **In your language.** English, German, and Spanish: the system's language or the one picked in Settings, informal by default and formal on request. A new language is a catalog of texts, checked by a script.
- **Light or dark, by mouse or keyboard.** Avelor follows the system's light or dark theme, or the one picked in Settings, on Windows its title bar too; nearly everything is in the keyboard's reach, with a visible focus, and every place, entry and command is found by its name, an entry by the words in its text too (Ctrl+Shift+P).

## How It Compares

Avelor builds on ideas found in several existing tools for managing personal information. Applications such as [Obsidian](https://obsidian.md/) and [Joplin](https://joplinapp.org/) demonstrate the value of local, file-based notes; [Paperless-ngx](https://docs.paperless-ngx.com/), [Papra](https://papra.app/), and [Docspell](https://docspell.org/) focus on document archiving and retrieval; and [Nextcloud](https://nextcloud.com/) brings together services such as files, email, and calendars in a self-hosted environment.

| Alternative | What it does well | Where Avelor differs |
|---|---|---|
| **Obsidian** | Local Markdown notes, linked knowledge, and extensibility | Provides a dedicated model for personal paperwork and its relationships to correspondence, topics, tasks, and events |
| **Joplin** | Notes, to-dos, offline use, and optional encrypted synchronization | Organizes a broader set of personal information around documents and their related activities |
| **Paperless-ngx, Papra, Docspell** | Document archiving, indexing, retrieval, and metadata management | Connects paperwork to the ongoing matters of everyday life, rather than focusing primarily on the document archive |
| **Nextcloud** | An integrated, self-hosted ecosystem for files, email, calendars, and other services | Uses a local desktop application and a user-owned folder of Markdown and YAML files as its foundation |

## Building

Avelor needs Rust 1.100 or later; on Windows also the WebView2 Runtime,
which Windows 11 has. On Linux it needs GTK 4.10 or later with its development files, and SQLite's
(`libgtk-4-dev`, `libwebkitgtk-6.0-dev` and `libsqlite3-dev` on Ubuntu
24.04 and later):

```sh
sudo apt install libgtk-4-dev libwebkitgtk-6.0-dev libsqlite3-dev
```

```sh
cargo run
```

To look around without papers of your own, open Alex's papers, a made-up vault Avelor
brings along: on the welcome, or later under Help. You can change it and start it over.

For a test vault of your own instead, forge the same story into
`data/forged` (Python 3 with PyYAML, `python` on Windows; forging again undoes edits):

```sh
python3 tools/forge/forge.py
cargo run -- data/forged
```

The video [Gone in 60 Documents](https://youtu.be/mGvF7rzJQkk) introduces
Avelor through Alex's story, the one behind the sample vault:

[![Gone in 60 Documents](docs/images/gone.webp)](https://youtu.be/mGvF7rzJQkk)

Avelor signs in to Google through a Desktop client of your own Google
Cloud project, given under Settings → Sources
([how to make one](docs/accounts.md#own-client)), or through the build's,
if `AVELOR_GOOGLE_CLIENT_ID` and `AVELOR_GOOGLE_CLIENT_SECRET` are in its
environment.

On Linux the desktop shows the app and its icon once they are installed:

```sh
cargo install --path app
cp -r app/res/icons ~/.local/share/
install -Dm644 -t ~/.local/share/applications app/res/io.github.steschu77.Avelor.desktop
```

The checks every change passes are in [`docs/development.md`](docs/development.md#checks).

## Documentation

[`docs/architecture.md`](docs/architecture.md) is the entry point: what the app is, the rules it is built on, and [the map of the other documents](docs/architecture.md#documents).

## Reporting Problems

A bug or an idea goes into the [issues](https://github.com/steschu77/avelor/issues); About in the app shows the version and the folder of the log to go with it. A vulnerability is reported privately, as [SECURITY.md](SECURITY.md) describes.

## Development and AI Assistance

Avelor has been developed with the assistance of [Claude.ai](https://claude.ai/).

AI assistance is a tool in the development process, not a substitute for code ownership. Every commit has been carefully reviewed as if I had written the code myself. Architectural decisions, implementation choices, and the responsibility for the resulting software remain mine.

## License

This project is licensed under the [MIT license](LICENSE).

The licenses of the third-party components Avelor is built with are in
[`THIRD-PARTY-NOTICES.txt`](THIRD-PARTY-NOTICES.txt)
([how it is made](docs/development.md#notices)).

The icons in `app/static/icons` are from
[Fluent UI System Icons](https://github.com/microsoft/fluentui-system-icons)
by Microsoft, under the MIT license
([`app/static/icons/LICENSE`](app/static/icons/LICENSE)).
