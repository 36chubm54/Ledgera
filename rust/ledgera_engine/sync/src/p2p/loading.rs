//! How far a ledger on its way between two devices is, for the screen.
//!
//! Only the first load of a whole feed is shown: later exchanges are over
//! before a number could be read. The percent comes from counted changes,
//! never from a clock.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// A load without news for this long is over: the other device went away.
const SILENCE: Duration = Duration::from_secs(30);

/// Of the work of a load, taking the changes over the network; the rest is
/// writing them into the ledger.
const FETCH_SHARE: f64 = 0.5;

struct State {
    owner: u64,
    percent: Option<u8>,
    at: Instant,
}

#[derive(Default)]
pub(crate) struct Loading {
    state: Mutex<Option<State>>,
    owners: AtomicU64,
}

/// One load; what it said last leaves the screen with it.
pub(crate) struct Track<'a> {
    loading: &'a Loading,
    owner: u64,
}

impl Loading {
    fn lock(&self) -> MutexGuard<'_, Option<State>> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    pub fn owner(&self) -> u64 {
        self.owners.fetch_add(1, Ordering::Relaxed) + 1
    }

    pub fn track(&self) -> Track<'_> {
        Track {
            loading: self,
            owner: self.owner(),
        }
    }

    /// `percent` is `None` until the size of the load is known. The number
    /// never goes back, and a second load does not show over the first.
    pub fn show(&self, owner: u64, percent: Option<u8>) {
        let mut state = self.lock();
        let shown = match state.as_ref() {
            Some(other) if other.owner != owner && other.at.elapsed() < SILENCE => return,
            Some(own) if own.owner == owner => own.percent,
            _ => None,
        };
        *state = Some(State {
            owner,
            percent: shown.max(percent),
            at: Instant::now(),
        });
    }

    pub fn end(&self, owner: u64) {
        let mut state = self.lock();
        if state.as_ref().is_some_and(|state| state.owner == owner) {
            *state = None;
        }
    }

    /// `None`: nothing is being loaded. `Some(None)`: it is, how much is unknown.
    pub fn percent(&self) -> Option<Option<u8>> {
        self.lock()
            .as_ref()
            .filter(|state| state.at.elapsed() < SILENCE)
            .map(|state| state.percent)
    }
}

impl Track<'_> {
    pub fn show(&self, percent: Option<u8>) {
        self.loading.show(self.owner, percent);
    }
}

impl Drop for Track<'_> {
    fn drop(&mut self) {
        self.loading.end(self.owner);
    }
}

fn share(done: u64, total: u64) -> f64 {
    if total == 0 {
        return 1.0;
    }
    done.min(total) as f64 / total as f64
}

fn whole_percent(share: f64) -> u8 {
    (share * 100.0).floor().clamp(0.0, 100.0) as u8
}

/// `left` is what the other device still has to send; a build from before it
/// does not tell.
pub(crate) fn fetched(done: u64, left: Option<u64>) -> Option<u8> {
    left.map(|left| whole_percent(share(done, done + left) * FETCH_SHARE))
}

pub(crate) fn written(done: u64, total: u64) -> Option<u8> {
    Some(whole_percent(FETCH_SHARE + share(done, total) * (1.0 - FETCH_SHARE)))
}

/// The device that gives its ledger sees what the other one has taken.
pub(crate) fn sent(done: u64, left: u64) -> Option<u8> {
    Some(whole_percent(share(done, done + left)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_percent_counts_changes_and_ends_at_a_hundred() {
        assert_eq!(fetched(500, None), None);
        assert_eq!(fetched(0, Some(1000)), Some(0));
        assert_eq!(fetched(500, Some(500)), Some(25));
        assert_eq!(fetched(1000, Some(0)), written(0, 1000));
        assert_eq!(written(999, 1000), Some(99));
        assert_eq!(written(1000, 1000), Some(100));
        assert_eq!(written(0, 0), Some(100));
        assert_eq!(sent(50, 150), Some(25));
    }

    #[test]
    fn the_number_never_goes_back_and_leaves_with_its_load() {
        let loading = Loading::default();
        assert_eq!(loading.percent(), None);
        let first = loading.track();
        first.show(None);
        assert_eq!(loading.percent(), Some(None));
        first.show(Some(40));
        first.show(Some(30));
        let second = loading.track();
        second.show(Some(90));
        drop(second);
        assert_eq!(loading.percent(), Some(Some(40)));
        drop(first);
        assert_eq!(loading.percent(), None);
    }
}
