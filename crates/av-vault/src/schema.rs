//! The names the vault's files use beyond the envelope's typed fields: the
//! well-known `remote:` properties and the folders entities are written
//! into (vault.md#remote, vault.md#vault-layout).

/// The vault's format, which its settings carry (vault.md#vault-config): a
/// vault of a higher one was written by a newer app, and isn't opened.
pub const VAULT_FORMAT: u32 = 1;

/// The well-known properties of a `remote:` block (vault.md#remote).
pub mod remote {
    pub const MESSAGE_ID: &str = "message-id";
    pub const GMAIL_ID: &str = "gmail-id";
    pub const SHA256: &str = "sha256";
    pub const CALENDAR_ID: &str = "calendar-id";
    pub const SYNC_TOKEN: &str = "sync-token";
    pub const TIME_MIN: &str = "time-min";
    pub const EVENT_ID: &str = "event-id";
    pub const ETAG: &str = "etag";
    pub const SNAPSHOT: &str = "snapshot";
    pub const EVENT_TYPE: &str = "event-type";
    pub const RESOURCE_NAME: &str = "resource-name";
    pub const TASK_LIST_ID: &str = "task-list-id";
    pub const TASK_ID: &str = "task-id";
    pub const UPDATED_MIN: &str = "updated-min";
}

/// The folders the app writes entities into, relative to the vault's root
/// (vault.md#vault-layout). A convention: entities are found by
/// their frontmatter, wherever they are.
pub mod layout {
    /// Topics, made with `Index::create_topic`.
    pub const TOPICS: &str = "Topics";
    /// Documents (notes) made in the app (`Index::create_new`).
    pub const DOCUMENTS: &str = "Documents";
    /// Tasks made in the app; task lists, each one's tasks in a subfolder
    /// named after it.
    pub const TASKS: &str = "Tasks";
    /// Events made in the app, in no calendar.
    pub const CREATED_EVENTS: &str = "Calendar/Created Here";
    /// Contacts made in the app.
    pub const CONTACTS: &str = "Contacts";
    /// Lists made in the app.
    pub const LISTS: &str = "Lists";
    /// Records made in the app.
    pub const RECORDS: &str = "Records";
    /// Emails fetched from an account.
    pub const EMAIL: &str = "Email";
    /// Calendar entities; each calendar's events in a subfolder named after
    /// it.
    pub const CALENDAR: &str = "Calendar";
    /// Conversations with the assistant.
    pub const CONVERSATIONS: &str = "Conversations";
    /// Documents imported from folder watches: scans, PDFs.
    pub const SCANS: &str = "Scans";
    /// An email's attachments: a document per file, with the file beside it.
    pub const ATTACHMENTS: &str = "Attachments";
    /// Bank accounts, the statements imported into them, and the recurring
    /// payments.
    pub const BANK_ACCOUNTS: &str = "Accounts";
    /// Deleted entities, kept at their vault-relative path; the indexing skips
    /// it like every dot-folder.
    pub const TRASH: &str = ".trash";
    /// The vault's accounts (Google, AI providers), one YAML file each; no
    /// entities, and skipped by the indexing like every dot-folder. Their
    /// secrets stay with the app.
    pub const ACCOUNTS: &str = ".avelor/accounts";
    /// The vault's folder watches, one YAML file each; no entities, and
    /// skipped by the indexing like every dot-folder.
    pub const WATCHES: &str = ".avelor/watches";
    /// The vault's own settings (`vault.md#vault-config`); skipped by the
    /// indexing like every dot-folder.
    pub const VAULT_SETTINGS: &str = ".avelor/vault.yaml";
}
