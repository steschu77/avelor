//! The auto-syncs' schedule (architecture.md#the-clock): when each may run
//! next, the look in flight, and a failure said once.

use std::collections::{HashMap, HashSet};
use std::hash::Hash;

use av_utils::datetime::DateTime;

// ----------------------------------------------------------------------------
/// How often an auto-sync runs (an account's email, a calendar), in seconds.
pub const SYNC_EVERY: i64 = 15 * 60;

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
    /// The one whose list or search is in flight.
    pub(crate) listing: Option<K>,
    /// Those whose last auto-sync failed: only the first failure is shown.
    pub(crate) failing: HashSet<K>,
}

impl<K> Default for AutoSyncs<K> {
    fn default() -> Self {
        Self {
            every: SYNC_EVERY,
            next: HashMap::new(),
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
        self.next.insert(key, at.plus_seconds(self.every));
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
    /// Those of `keys` whose next run was set before `stale` are due at
    /// once.
    pub fn due_if_older(&mut self, keys: &[K], stale: DateTime) {
        self.next
            .retain(|key, at| !keys.contains(key) || *at > stale);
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
        self.failing.clear();
    }
}

#[cfg(test)]
mod tests {
    use av_utils::id::Id;

    use super::*;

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
