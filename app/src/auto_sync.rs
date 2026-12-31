//! The auto-syncs (architecture.md#the-clock): when each may run next, its
//! quiet look, and what every source does around it. A source (`Source`)
//! brings its look, what becomes of what it found, and what of the vault waits
//! for it (its sync points: `changed`, `activated`).

use std::collections::{HashMap, HashSet};
use std::fmt::Debug;
use std::hash::Hash;
use std::path::{Path, PathBuf};

use av_utils::cancel::Cancel;
use av_utils::datetime::DateTime;
use av_utils::error::{Error, Result};
use av_utils::id::Id;

use crate::app::App;
use crate::texts::Text;

// ----------------------------------------------------------------------------
/// How often an auto-sync runs (an account's email, a calendar), in seconds.
pub const SYNC_EVERY: i64 = 15 * 60;

// ----------------------------------------------------------------------------
/// How long after its last look at Google a source looks again once the
/// window is active again (`activated`), in seconds.
const ACTIVATED_AFTER: i64 = 30;

// ----------------------------------------------------------------------------
/// The auto-syncs of one kind (an account's email, a calendar, an account's
/// contacts), by key: when each may run next, the one whose look at Google
/// is in flight, and those whose last run failed, which said so once.
pub struct AutoSyncs<K> {
    /// How long after a run the next one is due, in seconds.
    every: i64,
    /// When each may run next; none: at the next chance. Cleared when a
    /// vault opens.
    pub(crate) next: HashMap<K, DateTime>,
    /// When each ran last.
    ran: HashMap<K, DateTime>,
    /// The one whose list or search is in flight.
    pub(crate) listing: Option<K>,
    /// Those whose last auto-sync failed: only the first failure is shown.
    pub(crate) failing: HashSet<K>,
}

impl<K> Default for AutoSyncs<K> {
    // ------------------------------------------------------------------------
    fn default() -> Self {
        Self {
            every: SYNC_EVERY,
            next: HashMap::new(),
            ran: HashMap::new(),
            listing: None,
            failing: HashSet::new(),
        }
    }
}

impl<K> AutoSyncs<K> {
    // ------------------------------------------------------------------------
    /// Auto-syncs that run every `seconds`, not every `SYNC_EVERY`.
    pub fn every(seconds: i64) -> Self {
        Self {
            every: seconds,
            ..Self::default()
        }
    }
}

impl<K: Eq + Hash + Clone> AutoSyncs<K> {
    // ------------------------------------------------------------------------
    /// The first of `keys` whose auto-sync is due at `now`: never run, or
    /// its time has come.
    pub fn first_due(&self, keys: impl IntoIterator<Item = K>, now: DateTime) -> Option<K> {
        keys.into_iter()
            .find(|key| self.next.get(key).is_none_or(|at| *at <= now))
    }

    // ------------------------------------------------------------------------
    pub fn is_listing(&self) -> bool {
        self.listing.is_some()
    }

    // ------------------------------------------------------------------------
    /// The auto-sync of `key` looks at Google now; it runs next a run's
    /// interval later.
    pub fn listing(&mut self, key: K, now: DateTime) {
        self.ran(key.clone(), now);
        self.listing = Some(key);
    }

    // ------------------------------------------------------------------------
    /// The look at Google answered.
    pub fn listed(&mut self) {
        self.listing = None;
    }

    // ------------------------------------------------------------------------
    /// `key` was synced at `at`: it runs next a run's interval later.
    pub fn ran(&mut self, key: K, at: DateTime) {
        self.next.insert(key.clone(), at.plus_seconds(self.every));
        self.ran.insert(key, at);
    }

    // ------------------------------------------------------------------------
    /// `key` runs again at the next tick.
    pub fn again(&mut self, key: K) {
        self.next.insert(key, DateTime::now());
    }

    // ------------------------------------------------------------------------
    /// `key` is due at once.
    pub fn due(&mut self, key: &K) {
        self.next.remove(key);
    }

    // ------------------------------------------------------------------------
    /// Each runs again `seconds` after its last run, if not sooner.
    pub fn due_after(&mut self, seconds: i64) {
        for (key, at) in &mut self.next {
            if let Some(ran) = self.ran.get(key) {
                *at = (*at).min(ran.plus_seconds(seconds));
            }
        }
    }

    // ------------------------------------------------------------------------
    /// The auto-sync of `key` failed; whether that is new, to be said.
    pub fn failed(&mut self, key: K) -> bool {
        self.failing.insert(key)
    }

    // ------------------------------------------------------------------------
    pub fn worked(&mut self, key: &K) {
        self.failing.remove(key);
    }

    // ------------------------------------------------------------------------
    pub fn is_failing(&self, key: &K) -> bool {
        self.failing.contains(key)
    }

    // ------------------------------------------------------------------------
    /// A vault opened: every auto-sync is due, and no failure said.
    pub fn clear(&mut self) {
        self.next.clear();
        self.ran.clear();
        self.failing.clear();
    }
}

// ----------------------------------------------------------------------------
/// A look at a source, run on a worker.
pub type Look<T> = Box<dyn FnOnce(&Cancel) -> Result<T> + Send>;

// ----------------------------------------------------------------------------
/// What became of what a look found.
pub enum Turn {
    /// Nothing more to do: the auto-sync worked.
    Worked,
    /// Not now: again at the next tick.
    Again,
    /// It failed before its job.
    Failed(Error),
    /// A job goes on with it, and tells the schedule at its end whether it
    /// worked; or its account was disconnected meanwhile.
    Started,
}

// ----------------------------------------------------------------------------
/// What syncs on its own: an account's email or contacts, a calendar.
pub trait Source: 'static {
    /// Its name in the log.
    const NAME: &'static str;
    type Key: Clone + Debug + Eq + Hash + Send;
    /// What a look brings.
    type Found: Send;

    fn schedule(app: &mut App) -> &mut AutoSyncs<Self::Key>;

    // ------------------------------------------------------------------------
    /// Whether something of its own runs that a look has to wait for.
    fn is_busy(_app: &App) -> bool {
        false
    }

    /// Those whose auto-sync may run now, in the accounts' order.
    fn keys(app: &App) -> Vec<Self::Key>;

    /// The look at `key`, which writes nothing; none if it is gone.
    fn look(app: &App, key: &Self::Key, now: DateTime) -> Option<Look<Self::Found>>;

    /// Whether the auto-sync of `key` is still switched on, once its look
    /// answered.
    fn is_on(app: &App, key: &Self::Key) -> bool;

    // ------------------------------------------------------------------------
    /// The source the entity `id` waits to be written to, if its auto-sync is
    /// on: a change here makes it due (`changed`).
    fn waiting_push(_app: &App, _id: &Id) -> Option<Self::Key> {
        None
    }

    /// What the status bar says when the auto-sync of `key` failed.
    fn failure(app: &App, key: &Self::Key) -> Text;

    /// What `key`'s look found, with the vault indexed: start a job, or
    /// nothing.
    fn found(app: &mut App, key: &Self::Key, found: Self::Found) -> Turn;
}

// ----------------------------------------------------------------------------
/// The clock ticked, the indexing ended (`App::on_clock`), or a source was
/// made due: look at the first of `S` that is due, unless the indexing, `S`
/// itself or another of its looks still runs. One at a time; the next tick
/// takes the next one.
pub fn tick<S: Source>(app: &mut App, now: DateTime) {
    if app.indexing() || S::is_busy(app) || S::schedule(app).is_listing() {
        return;
    }
    let keys = S::keys(app);
    let Some(key) = S::schedule(app).first_due(keys, now) else {
        return;
    };
    let Some(look) = S::look(app, &key, now) else {
        return;
    };
    S::schedule(app).listing(key.clone(), now);
    let root = app.vault.root().map(Path::to_path_buf);
    log::info!("{} of {key:?}: looking", S::NAME);
    app.run(look, move |app, result| {
        answered::<S>(app, key, root, result)
    });
}

// ----------------------------------------------------------------------------
/// The vault holds the entities `ids` differently now, or they left edit mode
/// (`App::changed`): one that waits to be written makes its source of `S` due
/// -- unless it is in edit mode, or new and its card open, whose end is the
/// sync point.
pub(crate) fn changed<S: Source>(app: &mut App, ids: &[Id]) {
    for id in ids {
        if app.documents.is_editing(id) || app.new_entries.is_open(id) {
            continue;
        }
        if let Some(key) = S::waiting_push(app, id) {
            due::<S>(app, &key, &format!("{id} waits to be pushed"));
        }
    }
}

// ----------------------------------------------------------------------------
/// The auto-sync of `key` is due now, for the reason `why`.
pub(crate) fn due<S: Source>(app: &mut App, key: &S::Key, why: &str) {
    log::info!("{} of {key:?}: due, {why}", S::NAME);
    S::schedule(app).due(key);
}

// ----------------------------------------------------------------------------
/// The window is active again (`App::on_activated`): each source of `S` is due
/// 30 seconds after its last look at Google, so a change just made there shows
/// soon, and switching to and fro doesn't ask each time. The first that is due
/// already runs now, the others with the clock.
pub(crate) fn activated<S: Source>(app: &mut App, now: DateTime) {
    S::schedule(app).due_after(ACTIVATED_AFTER);
    tick::<S>(app, now);
}

// ----------------------------------------------------------------------------
/// The look at `key` answered, begun in the vault `root`. Dropped if another
/// vault opened or the auto-sync was switched off meanwhile; a failure is
/// said once, not at every run while offline; while the vault is indexed
/// again, whose index doesn't know every entity yet, again at the next tick.
pub(crate) fn answered<S: Source>(
    app: &mut App,
    key: S::Key,
    root: Option<PathBuf>,
    result: Result<S::Found>,
) {
    S::schedule(app).listed();
    if app.vault.root() != root.as_deref() || !S::is_on(app, &key) {
        return log::info!(
            "{} of {key:?}: dropped, the vault or setting changed",
            S::NAME
        );
    }
    let turn = match result {
        Err(e) => Turn::Failed(e),
        Ok(_) if app.indexing() => Turn::Again,
        Ok(found) => S::found(app, &key, found),
    };
    match turn {
        Turn::Worked => S::schedule(app).worked(&key),
        Turn::Again => S::schedule(app).again(key),
        Turn::Failed(e) => {
            log::warn!("{} of {key:?} failed: {e}", S::NAME);
            if S::schedule(app).failed(key.clone()) {
                app.notice(S::failure(app, &key));
            }
        }
        Turn::Started => {}
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::time::{Duration, Instant};

    use av_utils::id::Id;

    use super::*;
    use crate::testing::{Harness, parse, shape};

    // ------------------------------------------------------------------------
    /// What the toy source says, and what it was given.
    #[derive(Default)]
    struct Toy {
        busy: bool,
        off: bool,
        keys: Vec<Id>,
        offline: bool,
        turn: Option<Turn>,
        found: Vec<Id>,
    }

    thread_local! {
        static TOY: RefCell<Toy> = RefCell::default();
    }

    /// Its schedule is the contacts', which nothing else uses in a vault
    /// without an account.
    impl Source for Toy {
        const NAME: &'static str = "Toy";
        type Key = Id;
        type Found = Id;

        // --------------------------------------------------------------------
        fn schedule(app: &mut App) -> &mut AutoSyncs<Id> {
            &mut app.contacts_sync
        }

        // --------------------------------------------------------------------
        fn is_busy(_: &App) -> bool {
            TOY.with_borrow(|toy| toy.busy)
        }

        // --------------------------------------------------------------------
        fn keys(_: &App) -> Vec<Id> {
            TOY.with_borrow(|toy| toy.keys.clone())
        }

        // --------------------------------------------------------------------
        fn look(_: &App, key: &Id, _: DateTime) -> Option<Look<Id>> {
            let (key, offline) = (*key, TOY.with_borrow(|toy| toy.offline));
            Some(Box::new(move |_| {
                if offline {
                    Err(Error::Expired)
                } else {
                    Ok(key)
                }
            }))
        }

        // --------------------------------------------------------------------
        fn is_on(_: &App, _: &Id) -> bool {
            TOY.with_borrow(|toy| !toy.off)
        }

        // --------------------------------------------------------------------
        fn failure(_: &App, _: &Id) -> Text {
            Text::new("contacts_import.auto_sync_failed").arg("email", "toy")
        }

        // --------------------------------------------------------------------
        fn found(_: &mut App, _: &Id, found: Id) -> Turn {
            TOY.with_borrow_mut(|toy| {
                toy.found.push(found);
                toy.turn.take().unwrap_or(Turn::Worked)
            })
        }
    }

    // ------------------------------------------------------------------------
    /// A vault, and a toy source with the keys given back.
    fn toy(name: &str) -> (Harness, Id, Id) {
        let files: [(&str, &str); 0] = [];
        let h = Harness::with_vault(name, &files);
        let (a, b) = (Id::generate(), Id::generate());
        TOY.set(Toy {
            keys: vec![a, b],
            ..Toy::default()
        });
        h.take();
        (h, a, b)
    }

    // ------------------------------------------------------------------------
    /// The look in flight, answered; what it told the page.
    fn answer(h: &mut Harness) -> Vec<String> {
        let start = Instant::now();
        while h.app.contacts_sync.is_listing() {
            assert!(start.elapsed() < Duration::from_secs(20), "no answer");
            std::thread::sleep(Duration::from_millis(1));
            h.run_queue();
        }
        shape(&parse(&h.take()))
            .into_iter()
            .map(String::from)
            .collect()
    }

    // ------------------------------------------------------------------------
    fn set(change: impl FnOnce(&mut Toy)) {
        TOY.with_borrow_mut(change);
    }

    // ------------------------------------------------------------------------
    fn found() -> Vec<Id> {
        TOY.with_borrow(|toy| toy.found.clone())
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_tick_looks_at_one_that_is_due_and_at_the_next_later() {
        let (mut h, a, b) = toy("auto-sync-tick");
        let now = DateTime::now();
        tick::<Toy>(&mut h.app, now);
        assert_eq!(h.app.contacts_sync.listing, Some(a));
        tick::<Toy>(&mut h.app, now);
        assert_eq!(h.app.contacts_sync.listing, Some(a), "one at a time");
        assert!(answer(&mut h).is_empty(), "nothing is told");
        assert_eq!(found(), [a]);
        tick::<Toy>(&mut h.app, now);
        assert!(answer(&mut h).is_empty());
        assert_eq!(found(), [a, b]);
        tick::<Toy>(&mut h.app, now);
        assert!(!h.app.contacts_sync.is_listing(), "none is due");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_tick_waits_for_the_source_and_the_indexing() {
        let (mut h, ..) = toy("auto-sync-wait");
        let now = DateTime::now();
        set(|toy| toy.busy = true);
        tick::<Toy>(&mut h.app, now);
        assert!(!h.app.contacts_sync.is_listing(), "busy");
        set(|toy| toy.busy = false);
        let root = h.vault();
        crate::vaults::switch_to(&mut h.app, root);
        assert!(h.app.indexing());
        tick::<Toy>(&mut h.app, now);
        assert!(!h.app.contacts_sync.is_listing(), "the indexing runs");
        h.wait_indexed();
        tick::<Toy>(&mut h.app, now);
        assert!(h.app.contacts_sync.is_listing());
        answer(&mut h);
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_answer_is_dropped_once_the_vault_or_the_setting_changed() {
        let (mut h, a, _) = toy("auto-sync-drop");
        let root = Some(h.vault());
        let other = Some(h.vault().with_file_name("other"));
        answered::<Toy>(&mut h.app, a, other.clone(), Ok(a));
        answered::<Toy>(&mut h.app, a, other, Err(Error::Expired));
        set(|toy| toy.off = true);
        answered::<Toy>(&mut h.app, a, root.clone(), Ok(a));
        answered::<Toy>(&mut h.app, a, root, Err(Error::Expired));
        assert!(found().is_empty());
        assert!(h.take().is_empty(), "nothing is told");
        assert!(!h.app.contacts_sync.is_failing(&a));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_look_that_fails_is_told_once_until_one_works() {
        let (mut h, a, _) = toy("auto-sync-fail");
        let run = |h: &mut Harness| {
            h.app.contacts_sync.due(&a);
            tick::<Toy>(&mut h.app, DateTime::now());
            answer(h)
        };
        set(|toy| toy.offline = true);
        assert_eq!(run(&mut h), ["notice"]);
        assert!(run(&mut h).is_empty(), "failing already");
        set(|toy| toy.offline = false);
        assert!(run(&mut h).is_empty());
        set(|toy| toy.turn = Some(Turn::Failed(Error::Expired)));
        assert_eq!(run(&mut h), ["notice"], "what was found can fail too");
        set(|toy| toy.turn = Some(Turn::Started));
        run(&mut h);
        assert!(h.app.contacts_sync.is_failing(&a), "its job's end tells");
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_answer_that_comes_too_soon_comes_again() {
        let (mut h, a, _) = toy("auto-sync-again");
        let root = h.vault();
        let next = |h: &Harness| h.app.contacts_sync.next[&a];
        h.app.contacts_sync.ran(a, DateTime::now());
        set(|toy| toy.turn = Some(Turn::Again));
        answered::<Toy>(&mut h.app, a, Some(root.clone()), Ok(a));
        assert!(next(&h) <= DateTime::now(), "the source can't yet");

        crate::vaults::switch_to(&mut h.app, root.clone());
        assert!(h.app.indexing());
        h.app.contacts_sync.ran(a, DateTime::now());
        answered::<Toy>(&mut h.app, a, Some(root), Ok(a));
        assert!(next(&h) <= DateTime::now(), "the vault is indexed");
        assert_eq!(found(), [a], "found only once");
        h.wait_indexed();
    }

    // ------------------------------------------------------------------------
    #[test]
    fn the_first_due_is_one_never_run_or_whose_time_has_come() {
        let (a, b) = (Id::generate(), Id::generate());
        let now = DateTime::from_unix_millis(1_790_000_000_000);
        let mut syncs = AutoSyncs::default();
        assert_eq!(syncs.first_due([a, b], now), Some(a), "never run: due");
        syncs.listing(a, now);
        assert!(syncs.is_listing());
        assert_eq!(syncs.next[&a], now.plus_seconds(SYNC_EVERY));
        assert_eq!(syncs.first_due([a, b], now), Some(b));
        syncs.next.insert(b, now);
        assert_eq!(syncs.first_due([a, b], now), Some(b), "due at its time");
        syncs.next.insert(b, now.plus_seconds(1));
        assert_eq!(syncs.first_due([a, b], now), None);
        syncs.due(&b);
        assert_eq!(syncs.first_due([a, b], now), Some(b), "made due");
        syncs.listed();
        assert!(!syncs.is_listing());
    }

    // ------------------------------------------------------------------------
    #[test]
    fn auto_syncs_of_their_own_interval_run_that_much_later() {
        let a = Id::generate();
        let now = DateTime::from_unix_millis(1_790_000_000_000);
        let mut syncs = AutoSyncs::every(24 * 60 * 60);
        syncs.listing(a, now);
        assert_eq!(syncs.first_due([a], now.plus_seconds(SYNC_EVERY)), None);
        let day = now.plus_seconds(24 * 60 * 60);
        assert_eq!(syncs.first_due([a], day), Some(a));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_failure_is_said_once_until_it_works_again() {
        let a = Id::generate();
        let mut syncs = AutoSyncs::default();
        assert!(syncs.failed(a), "said");
        assert!(!syncs.failed(a), "not again");
        assert!(syncs.is_failing(&a));
        syncs.worked(&a);
        assert!(syncs.failed(a), "said again");
        syncs.clear();
        assert!(!syncs.is_failing(&a));
    }
}
