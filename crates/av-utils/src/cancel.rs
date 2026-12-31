//! Cancelling from another thread.

use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::error::{Error, Result};

// ----------------------------------------------------------------------------
/// Cancels the work it is attached to, from any thread. Cancelling after the
/// work finished does nothing.
#[derive(Clone, Default)]
pub struct Cancel(Arc<Mutex<State>>);

// ----------------------------------------------------------------------------
#[derive(Default)]
struct State {
    cancelled: bool,
    /// The aborts of the work open under this `Cancel`, by their hook's key.
    hooks: Vec<(u64, Box<dyn FnOnce() + Send>)>,
    next_key: u64,
}

impl Cancel {
    // ------------------------------------------------------------------------
    pub fn new() -> Self {
        Self::default()
    }

    // ------------------------------------------------------------------------
    /// Mark this cancelled and run the aborts. They run under the lock, so
    /// an abort mustn't call this `Cancel`: it would deadlock. The lock makes
    /// `Hook::release` wait for an abort under way, so its `false` means the
    /// abort has run; av-http's WinHTTP handle relies on that, so it is never
    /// closed after its owner is gone.
    pub fn cancel(&self) {
        let mut state = self.lock();
        state.cancelled = true;
        for (_, abort) in state.hooks.drain(..) {
            abort();
        }
    }

    // ------------------------------------------------------------------------
    pub fn is_cancelled(&self) -> bool {
        self.lock().cancelled
    }

    // ------------------------------------------------------------------------
    /// Run `abort` when this is cancelled, while the returned `Hook` holds
    /// it: how work that blocks (a request waiting on the network) stops at
    /// once. `abort` mustn't call this `Cancel` (`cancel`).
    /// `Error::Cancelled` if this is cancelled already.
    pub fn on_cancel(&self, abort: impl FnOnce() + Send + 'static) -> Result<Hook> {
        let mut state = self.lock();
        if state.cancelled {
            return Err(Error::Cancelled);
        }
        let key = state.next_key;
        state.next_key += 1;
        state.hooks.push((key, Box::new(abort)));
        Ok(Hook {
            cancel: self.clone(),
            key,
        })
    }

    // ------------------------------------------------------------------------
    /// Wait for `time`; `Error::Cancelled` as soon as this is cancelled.
    pub fn wait(&self, time: Duration) -> Result<()> {
        let (wake, woken) = mpsc::channel();
        let _hook = self.on_cancel(move || {
            let _ = wake.send(());
        })?;
        match woken.recv_timeout(time) {
            Err(RecvTimeoutError::Timeout) => Ok(()),
            Ok(()) | Err(RecvTimeoutError::Disconnected) => Err(Error::Cancelled),
        }
    }

    // ------------------------------------------------------------------------
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

// ----------------------------------------------------------------------------
/// An abort `Cancel::on_cancel` holds; dropped, it is taken back unrun.
pub struct Hook {
    cancel: Cancel,
    key: u64,
}

impl Hook {
    // ------------------------------------------------------------------------
    /// Take the abort back unrun: `false` if the cancel ran it already.
    pub fn release(&self) -> bool {
        let mut state = self.cancel.lock();
        let i = state.hooks.iter().position(|(key, _)| *key == self.key);
        i.map(|i| state.hooks.swap_remove(i)).is_some()
    }
}

impl Drop for Hook {
    // ------------------------------------------------------------------------
    fn drop(&mut self) {
        self.release();
    }
}

// ----------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    // ------------------------------------------------------------------------
    #[test]
    fn a_cancel_runs_the_aborts_it_holds_once() {
        let runs = Arc::new(AtomicUsize::new(0));
        let cancel = Cancel::new();
        let counted = Arc::clone(&runs);
        let hook = cancel.on_cancel(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        cancel.cancel();
        cancel.cancel();
        assert_eq!(runs.load(Ordering::SeqCst), 1);
        assert!(!hook.unwrap().release(), "the cancel ran it");
        assert!(matches!(cancel.on_cancel(|| ()), Err(Error::Cancelled)));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn a_wait_ends_with_its_time_or_the_cancel() {
        let cancel = Cancel::new();
        assert!(cancel.wait(Duration::from_millis(1)).is_ok());

        let hour = Duration::from_secs(3600);
        let waiting = cancel.clone();
        let wait = std::thread::spawn(move || waiting.wait(hour));
        cancel.cancel();
        assert!(matches!(wait.join().unwrap(), Err(Error::Cancelled)));
        assert!(matches!(cancel.wait(hour), Err(Error::Cancelled)));
    }

    // ------------------------------------------------------------------------
    #[test]
    fn an_abort_taken_back_doesnt_run() {
        let runs = Arc::new(AtomicUsize::new(0));
        let cancel = Cancel::new();
        let counted = Arc::clone(&runs);
        let released = cancel.on_cancel(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        });
        assert!(released.unwrap().release());
        let counted = Arc::clone(&runs);
        drop(cancel.on_cancel(move || {
            counted.fetch_add(1, Ordering::SeqCst);
        }));
        cancel.cancel();
        assert_eq!(runs.load(Ordering::SeqCst), 0);
    }
}
