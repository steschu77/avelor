//! Work off the UI thread and back (`architecture.md`, Threads): the run family
//! of `App`, the progress it tells, and the queue every way into `App` goes
//! through (`architecture.md#one-way-in`).

use std::collections::VecDeque;
#[cfg(test)]
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use av_utils::cancel::Cancel;

use crate::app::App;
use crate::catalog::CatalogState;
use crate::config::Theme;
use crate::sys::{Owner, WindowStep};
use crate::window::UiSignal;

impl App {
    // ------------------------------------------------------------------------
    /// Run blocking `work` (requests, filesystem, hashing, …) on a worker
    /// thread, then apply its output on the UI thread. Aborting the returned
    /// task cancels `work` through its `Cancel` and skips `apply`.
    pub fn run<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) -> Task {
        let cancel = Cancel::new();
        let _ = self.spawn(cancel.clone(), false, work, apply);
        Task(cancel)
    }

    // ------------------------------------------------------------------------
    /// Run `work` on a new worker thread under `cancel`, then `apply` its
    /// output on the UI thread -- unless `cancel` was cancelled meanwhile
    /// and not `apply_if_cancelled` (`run`; a job's continuation always runs,
    /// `App::run_job`). If the thread can't start, which is logged, neither
    /// runs, and the caller ends what waits for them.
    pub(crate) fn spawn<T: Send + 'static>(
        &self,
        cancel: Cancel,
        apply_if_cancelled: bool,
        work: impl FnOnce(&Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) -> std::io::Result<()> {
        let ui = Arc::clone(&self.ui);
        let spawned = std::thread::Builder::new()
            .name("avelor-worker".to_string())
            .spawn(move || {
                let out = work(&cancel);
                if apply_if_cancelled || !cancel.is_cancelled() {
                    ui.send_to_ui(move |app| apply(app, out));
                }
            });
        if let Err(e) = &spawned {
            log::error!("Could not start a worker thread: {e}");
        }
        spawned.map(drop)
    }

    // ------------------------------------------------------------------------
    /// Run `work` like `run`, handing it a `Progress` to report along the
    /// way: each `Progress::send` queues `on_progress` on the UI thread, in
    /// order (`send_latest` replaces what hasn't arrived yet), and `apply`
    /// runs after the last of them. Aborting the returned task cancels
    /// `work` and skips `apply`; progress queued before still arrives, so
    /// `on_progress` must check it is still wanted.
    pub fn run_with_progress<P, T>(
        &self,
        work: impl FnOnce(Progress<P>, &Cancel) -> T + Send + 'static,
        on_progress: impl FnMut(&mut App, P) + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) -> Task
    where
        P: Send + 'static,
        T: Send + 'static,
    {
        let progress = self.progress(on_progress);
        self.run(move |cancel| work(progress, cancel), apply)
    }

    // ------------------------------------------------------------------------
    /// The `Progress` that queues `on_progress` on the UI thread.
    pub(crate) fn progress<P: Send + 'static>(
        &self,
        on_progress: impl FnMut(&mut App, P) + Send + 'static,
    ) -> Progress<P> {
        Progress {
            ui: Arc::clone(&self.ui),
            on_progress: Arc::new(Mutex::new(Box::new(on_progress))),
            latest: Arc::new(Mutex::new(None)),
        }
    }

    // ------------------------------------------------------------------------
    /// Run `work` like `run`, but on the catalog's thread (`catalog.rs`),
    /// after every change of the index queued before it, so what it reads of
    /// the catalog is as the index is now. Aborting the returned task skips
    /// `work` if it hasn't started, and `apply`.
    pub fn run_on_catalog<T: Send + 'static>(
        &self,
        work: impl FnOnce(&CatalogState, &Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) -> Task {
        let cancel = Cancel::new();
        let task = Task(cancel.clone());
        let ui = Arc::clone(&self.ui);
        self.vault.catalog().queue(move |state| {
            if cancel.is_cancelled() {
                return;
            }
            let out = work(state, &cancel);
            if !cancel.is_cancelled() {
                ui.send_to_ui(move |app| apply(app, out));
            }
        });
        task
    }

    // ------------------------------------------------------------------------
    /// The UI queue, for what must run after the current task.
    pub(crate) fn ui(&self) -> &UiQueue {
        &self.ui
    }

    // ------------------------------------------------------------------------
    /// Run `work` like `run`, as the request `req_id` on `channel`, where
    /// only the latest request counts (a preview while the user types): it
    /// aborts the channel's previous work, and `apply` only runs while
    /// `req_id` is still the channel's latest -- so a superseded reply is
    /// never applied, whatever order the network answers in.
    pub fn run_superseding<T: Send + 'static>(
        &mut self,
        channel: &'static str,
        req_id: &str,
        work: impl FnOnce(&Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        self.supersede(channel, req_id, apply, |app, apply| app.run(work, apply));
    }

    // ------------------------------------------------------------------------
    /// `run_superseding` on the catalog's thread (`run_on_catalog`).
    pub fn run_superseding_on_catalog<T: Send + 'static>(
        &mut self,
        channel: &'static str,
        req_id: &str,
        work: impl FnOnce(&CatalogState, &Cancel) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        self.supersede(channel, req_id, apply, |app, apply| {
            app.run_on_catalog(work, apply)
        });
    }

    // ------------------------------------------------------------------------
    /// Make the request `req_id`, which `start` starts, the latest on
    /// `channel`: the one before is aborted, and `apply` runs only while
    /// `req_id` is still the latest (`run_superseding`).
    fn supersede<T: Send + 'static>(
        &mut self,
        channel: &'static str,
        req_id: &str,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
        start: impl FnOnce(&App, Box<dyn FnOnce(&mut App, T) + Send>) -> Task,
    ) {
        let latest = req_id.to_string();
        let task = start(
            self,
            Box::new(move |app, out| {
                let current = app.superseding.get(channel);
                if current.is_some_and(|(req_id, _)| *req_id == latest) {
                    app.superseding.remove(channel);
                    apply(app, out);
                }
            }),
        );
        // `apply` runs on this (the UI) thread, so it can't look before
        // this insert.
        let previous = self.superseding.insert(channel, (req_id.to_string(), task));
        if let Some((old, task)) = previous {
            log::debug!("{channel}: {req_id} supersedes {old}");
            task.abort();
        }
    }

    // ------------------------------------------------------------------------
    /// Run `work` on the UI thread once the current handler has returned and
    /// released `App`, with the main window as the dialog's owner;
    /// then `apply` its result with `App`. A modal dialog runs its own
    /// message loop: shown from inside a handler, it would dispatch messages
    /// into an `App` still in use. Messages that arrive while the dialog is
    /// open run normally; the window can't be closed until it ends.
    pub fn on_ui<T: 'static>(
        &self,
        work: impl FnOnce(&Owner) -> T + Send + 'static,
        apply: impl FnOnce(&mut App, T) + Send + 'static,
    ) {
        self.ui.send(UiTask::Modal(Box::new(move |owner| {
            let out = work(owner);
            Box::new(move |app: &mut App| apply(app, out))
        })));
    }
}

// ----------------------------------------------------------------------------
/// Work started by `App::run` and its variants. Dropping it leaves the
/// work running.
pub struct Task(Cancel);

impl Task {
    // ------------------------------------------------------------------------
    /// Cancel the work and skip its `apply`. Too late once `apply` is
    /// queued, so continuations check they are still wanted.
    pub fn abort(&self) {
        self.0.cancel();
    }
}

// ----------------------------------------------------------------------------
/// Work queued for the UI thread, run in order by `Shell::run_tasks`.
pub enum UiTask {
    /// Runs with `App` (`UiQueue::send_to_ui`, the window's own
    /// messages).
    App(Box<dyn FnOnce(&mut App) + Send>),
    /// Runs without `App` -- a modal dialog, owned by the main window
    /// -- then returns what to apply with it (`App::on_ui`).
    Modal(Box<dyn FnOnce(&Owner) -> Apply + Send>),
}

/// What a `UiTask::Modal` applies once its dialog has closed.
pub type Apply = Box<dyn FnOnce(&mut App)>;
type OnProgress<P> = Box<dyn FnMut(&mut App, P) + Send>;

// ----------------------------------------------------------------------------
/// What `App::run_with_progress` hands its work: `send` queues the
/// run's `on_progress` on the UI thread, `send_latest` coalesces. It never
/// reaches the webview itself; only the queued continuation runs, with the
/// `App`.
pub struct Progress<P> {
    ui: Arc<UiQueue>,
    on_progress: Arc<Mutex<OnProgress<P>>>,
    /// The item of `send_latest` waiting for its queued task.
    latest: Arc<Mutex<Option<P>>>,
}

impl<P> Clone for Progress<P> {
    // ------------------------------------------------------------------------
    fn clone(&self) -> Self {
        Self {
            ui: Arc::clone(&self.ui),
            on_progress: Arc::clone(&self.on_progress),
            latest: Arc::clone(&self.latest),
        }
    }
}

impl<P: Send + 'static> Progress<P> {
    // ------------------------------------------------------------------------
    /// Queue `on_progress(app, item)` on the UI thread: every item
    /// arrives (a preview each).
    pub fn send(&self, item: P) {
        let on_progress = Arc::clone(&self.on_progress);
        self.ui.send_to_ui(move |app| {
            let mut on_progress = on_progress.lock().unwrap();
            on_progress(app, item);
        });
    }

    // ------------------------------------------------------------------------
    /// Queue `on_progress(app, item)` on the UI thread, replacing an
    /// item sent this way that hasn't arrived yet: for state so far (a
    /// reply's text, the words read), at most one per run of the UI queue
    /// however fast the work sends. A run uses either this or `send`.
    pub fn send_latest(&self, item: P) {
        if self.latest.lock().unwrap().replace(item).is_some() {
            return; // its task is queued already
        }
        let (latest, on_progress) = (Arc::clone(&self.latest), Arc::clone(&self.on_progress));
        self.ui.send_to_ui(move |app| {
            let Some(item) = latest.lock().unwrap().take() else {
                return;
            };
            let mut on_progress = on_progress.lock().unwrap();
            on_progress(app, item);
        });
    }
}

// ----------------------------------------------------------------------------
pub struct UiQueue {
    signal: UiSignal,
    tasks: Mutex<VecDeque<UiTask>>,
    /// Whether `close_window` was called (`window_closed`).
    #[cfg(test)]
    closed: AtomicBool,
    /// What the window was asked (`window_step`).
    #[cfg(test)]
    steps: Mutex<Vec<WindowStep>>,
    /// The theme the window was told last (`window_theme`).
    #[cfg(test)]
    theme: Mutex<Option<Theme>>,
}

// ----------------------------------------------------------------------------
impl UiQueue {
    // ------------------------------------------------------------------------
    pub fn new(signal: UiSignal) -> Self {
        Self {
            signal,
            tasks: Mutex::new(VecDeque::new()),
            #[cfg(test)]
            closed: AtomicBool::new(false),
            #[cfg(test)]
            steps: Mutex::default(),
            #[cfg(test)]
            theme: Mutex::default(),
        }
    }

    // ------------------------------------------------------------------------
    /// Have the window close (`UiSignal::close`): how `App` ends the program
    /// once the page is ready (`close`). A queue without a window (in
    /// tests) only remembers it.
    pub fn close_window(&self) {
        #[cfg(test)]
        self.closed.store(true, Ordering::Relaxed);
        self.signal.close();
    }

    // ------------------------------------------------------------------------
    /// Whether the window was asked to close (`close_window`).
    #[cfg(test)]
    pub fn window_closed(&self) -> bool {
        self.closed.load(Ordering::Relaxed)
    }

    // ------------------------------------------------------------------------
    /// Have the window do `step` (`UiSignal::step`), a zoom or fullscreen. A
    /// queue without a window (in tests) only remembers it.
    pub fn window_step(&self, step: WindowStep) {
        #[cfg(test)]
        self.steps.lock().unwrap().push(step);
        self.signal.step(step);
    }

    // ------------------------------------------------------------------------
    /// What the window was asked since, taken (`window_step`).
    #[cfg(test)]
    pub fn window_steps(&self) -> Vec<WindowStep> {
        std::mem::take(&mut *self.steps.lock().unwrap())
    }

    // ------------------------------------------------------------------------
    /// Have the window's frame follow `theme` (`UiSignal::theme`). A queue
    /// without a window (in tests) only remembers it.
    pub fn window_theme(&self, theme: Theme) {
        #[cfg(test)]
        self.theme.lock().unwrap().replace(theme);
        self.signal.theme(theme);
    }

    // ------------------------------------------------------------------------
    /// The theme the window was told since, taken (`window_theme`).
    #[cfg(test)]
    pub fn theme_told(&self) -> Option<Theme> {
        self.theme.lock().unwrap().take()
    }

    // ------------------------------------------------------------------------
    /// Queue `apply` to run on the UI thread and wake the queue.
    pub fn send_to_ui(&self, apply: impl FnOnce(&mut App) + Send + 'static) {
        self.send(UiTask::App(Box::new(apply)));
    }

    // ------------------------------------------------------------------------
    /// Queue `task` and wake the queue.
    fn send(&self, task: UiTask) {
        self.push(task);
        self.wake();
    }

    // ------------------------------------------------------------------------
    /// Have the UI thread run the queue (`UiSignal::wake`). A queue without a
    /// window (in tests) only queues; the test runs the queue itself.
    pub fn wake(&self) {
        self.signal.wake();
    }

    // ------------------------------------------------------------------------
    /// Queue `task` without waking the queue: for the window's own
    /// messages, which run the queue right after.
    pub fn push(&self, task: UiTask) {
        self.tasks.lock().unwrap().push_back(task);
    }

    // ------------------------------------------------------------------------
    /// Take the oldest queued task.
    pub fn pop(&self) -> Option<UiTask> {
        self.tasks.lock().unwrap().pop_front()
    }

    // ------------------------------------------------------------------------
    /// How many tasks are queued.
    pub fn queued(&self) -> usize {
        self.tasks.lock().unwrap().len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::Harness;

    // ------------------------------------------------------------------------
    #[test]
    fn latest_progress_replaces_what_has_not_arrived() {
        let mut h = Harness::new("latest-progress");
        let got = Arc::new(Mutex::new(Vec::new()));
        let progress = {
            let got = Arc::clone(&got);
            h.app
                .progress(move |_app, n: u32| got.lock().unwrap().push(n))
        };
        for n in 1..=3 {
            progress.send_latest(n);
        }
        assert_eq!(h.ui.queued(), 1, "one task for all three");
        h.run_queue();
        progress.send_latest(4);
        h.run_queue();
        assert_eq!(*got.lock().unwrap(), [3, 4]);
    }
}
