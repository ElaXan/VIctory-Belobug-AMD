//! Work for a list that a thread of ours does while the title records on:
//! the pass over the heap's buffer views (`crate::draw`), which took 12 to 17
//! ms of one recording thread at the frame's first list that needs it, with
//! the submission of that list, and of those behind it, waiting.
//! `VICTORY_HEAP_PASS_ASIDE=0`: done where it is needed, as before.
//!
//! What it finds are refreshes of host copies, which are steps of the list
//! for its submission, and what it makes are descriptors, which the card
//! reads when the list runs. Native close waits for the results and inserts
//! the refreshes where the pass began. A thin translation worker can hand
//! that final close off to the sweep instead of waiting for it.

use super::*;

/// A host copy, and the title memory of it (from, to).
pub(crate) type Refresh = (std::sync::Arc<crate::shadow::Shadow>, u64, u64);

/// What is being found, until it is.
pub(crate) struct Coming(Mutex<ResultState>, std::sync::Condvar);

enum ResultState {
    Waiting(Option<Job>),
    Ready(Option<Vec<Refresh>>),
}

/// Since the last frame line: microseconds lists waited at their close.
pub(crate) static WAITED: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl Coming {
    /// What was found.
    pub(crate) fn wait(&self) -> Vec<Refresh> {
        let began = std::time::Instant::now();
        let _waiting = crate::timeline::span("a list's close waits for the heap's views");
        let mut found = self.0.lock().unwrap_or_else(|e| e.into_inner());
        loop {
            if let ResultState::Ready(found) = &mut *found {
                let found = found.take().expect("heap results are consumed only once");
                WAITED.fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
                return found;
            }
            found = self.1.wait(found).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// Hands off the final close only while the sweep is still in progress.
    /// If it is ready, the caller closes the list directly.
    pub(crate) fn after_if_pending(&self, close: impl FnOnce() + Send + 'static) -> bool {
        let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let ResultState::Waiting(after) = &mut *state else { return false };
        assert!(after.is_none(), "a heap sweep closes at most one list");
        *after = Some(Box::new(close));
        true
    }

    fn found(&self, what: Vec<Refresh>) {
        let before = {
            let mut state = self.0.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::replace(&mut *state, ResultState::Ready(Some(what)))
        };
        self.1.notify_all();
        if let ResultState::Waiting(Some(close)) = before {
            close();
        }
    }
}

pub(crate) fn on() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_HEAP_PASS_ASIDE").is_none_or(|v| v != "0"))
}

type Job = Box<dyn FnOnce() + Send>;

/// `work` begins on the thread for it, one after another; here and now if
/// there is no such thread.
pub(crate) fn begin(work: impl FnOnce() -> Vec<Refresh> + Send + 'static) -> std::sync::Arc<Coming> {
    static THREAD: OnceLock<Option<Mutex<std::sync::mpsc::Sender<Job>>>> = OnceLock::new();
    let coming = std::sync::Arc::new(Coming(Mutex::new(ResultState::Waiting(None)), std::sync::Condvar::new()));
    let told = coming.clone();
    let job: Job = Box::new(move || {
        // (However it ends, the list that waits goes on.)
        let aside = crate::timeline::span("beside: the heap's views");
        let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work)).unwrap_or_default();
        aside.end();
        told.found(found);
    });
    let thread = THREAD.get_or_init(|| {
        let (send, jobs) = std::sync::mpsc::channel::<Job>();
        std::thread::Builder::new()
            .name("victory-aside".into())
            .spawn(move || {
                crate::cores::keep_on_fast_cores("victory-aside");
                crate::queue::no_drain_here();
                jobs.into_iter().for_each(|job| job())
            })
            .ok()
            .map(|_| Mutex::new(send))
    });
    match thread {
        Some(send) => {
            if let Err(job) = send.lock().unwrap_or_else(|e| e.into_inner()).send(job) {
                (job.0)();
            }
        }
        None => job(),
    }
    coming
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_found_is_waited_for_and_a_panic_lets_the_list_go_on() {
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let coming = begin(move || {
            let _ = wait.recv();
            Vec::new()
        });
        assert!(matches!(*coming.0.lock().unwrap(), ResultState::Waiting(None)));
        go.send(()).unwrap();
        assert!(coming.wait().is_empty());
        assert!(begin(|| panic!("a panic of the work")).wait().is_empty());
        assert!(begin(Vec::new).wait().is_empty());
    }

    #[test]
    fn a_deferred_close_runs_after_heap_results_are_available() {
        let (go, sweep) = std::sync::mpsc::channel::<()>();
        let coming = begin(move || {
            sweep.recv().unwrap();
            Vec::new()
        });
        let for_close = coming.clone();
        let (closed, done) = std::sync::mpsc::channel();
        assert!(coming.after_if_pending(move || closed.send(for_close.wait()).unwrap()));
        assert!(matches!(done.try_recv(), Err(std::sync::mpsc::TryRecvError::Empty)));
        go.send(()).unwrap();
        assert!(done.recv_timeout(std::time::Duration::from_secs(2)).unwrap().is_empty());
        assert!(!coming.after_if_pending(|| panic!("a finished sweep must not queue a second close")));
    }
}
