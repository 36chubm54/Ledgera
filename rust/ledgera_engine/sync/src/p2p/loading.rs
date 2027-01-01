//! How far a ledger on its way between two devices is, for the screen.
//!
//! Only the first load of a whole feed is shown: later exchanges are over
//! before a number could be read. The percent comes from counted changes,
//! never from a clock.

use crate::p2p::P2pResult;
use crate::{ErrorCode, SyncError};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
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
    cancelled: AtomicBool,
    /// The load that was on the screen when "Cancel" was pressed, whoever
    /// began it; 0 = none.
    stopped: AtomicU64,
    /// Changes the other device still has for this one, in any exchange.
    left: AtomicU64,
    /// How far into this journal a device is that takes it now.
    reached: Mutex<HashMap<String, (Instant, i64)>>,
    /// Held by the one exchange with the relay that takes a whole ledger, and
    /// by the one that sends it: a second one would do the same again.
    pub taking: Mutex<()>,
    pub sending: Mutex<()>,
}

/// One load; what it said last leaves the screen with it.
pub(crate) struct Track<'a> {
    loading: &'a Loading,
    owner: u64,
    /// The person began this load here and may stop it.
    asked_for: bool,
}

pub(crate) fn cancelled() -> SyncError {
    ErrorCode::LoadCancelled.because("the load was stopped on this device")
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

    pub fn track(&self, asked_for: bool) -> Track<'_> {
        Track {
            loading: self,
            owner: self.owner(),
            asked_for,
        }
    }

    /// The person begins a load: an earlier "Cancel" was not about this one.
    pub fn begin(&self) {
        self.cancelled.store(false, Ordering::SeqCst);
    }

    /// Heard before the next page and the next change written.
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        let shown = self.lock().as_ref().map_or(0, |state| state.owner);
        if shown != 0 {
            self.stopped.store(shown, Ordering::SeqCst);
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

    pub fn note_reached(&self, peer: &str, lseq: i64) {
        self.lock_reached()
            .insert(peer.to_owned(), (Instant::now(), lseq));
    }

    pub fn reached(&self, peer: &str) -> Option<i64> {
        self.lock_reached()
            .get(peer)
            .filter(|(at, _)| at.elapsed() < SILENCE)
            .map(|(_, lseq)| *lseq)
    }

    pub fn forget_reached(&self, peer: &str) {
        self.lock_reached().remove(peer);
    }

    fn lock_reached(&self) -> MutexGuard<'_, HashMap<String, (Instant, i64)>> {
        self.reached
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// 0: unknown, or none.
    pub fn left(&self) -> u64 {
        self.left.load(Ordering::SeqCst)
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
    pub fn note_reached(&self, peer: &str, lseq: i64) {
        self.loading.note_reached(peer, lseq);
    }

    pub fn note_left(&self, left: u64) {
        self.loading.left.store(left, Ordering::SeqCst);
    }

    /// An error once the person has stopped the load.
    pub fn show(&self, percent: Option<u8>) -> P2pResult<()> {
        if self.asked_for && self.loading.cancelled.load(Ordering::SeqCst)
            || self.loading.stopped.load(Ordering::SeqCst) == self.owner
        {
            return Err(cancelled());
        }
        self.loading.show(self.owner, percent);
        Ok(())
    }
}

impl Drop for Track<'_> {
    fn drop(&mut self) {
        self.loading.end(self.owner);
        self.note_left(0);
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
    fn cancel_stops_the_load_on_the_screen_whoever_began_it() {
        let loading = Loading::default();
        let background = loading.track(false);
        background.show(Some(10)).unwrap();
        // The person's own waits for that one to end.
        loading.begin();
        loading.cancel();
        assert!(background.show(Some(20)).is_err());
        drop(background);
        assert!(loading.track(true).show(None).is_err());
        // The press was not about what comes later.
        loading.track(false).show(None).unwrap();
        loading.begin();
        loading.track(true).show(None).unwrap();
    }

    #[test]
    fn the_number_never_goes_back_and_leaves_with_its_load() {
        let loading = Loading::default();
        assert_eq!(loading.percent(), None);
        let first = loading.track(true);
        first.show(None).unwrap();
        assert_eq!(loading.percent(), Some(None));
        first.show(Some(40)).unwrap();
        first.show(Some(30)).unwrap();
        let second = loading.track(true);
        second.show(Some(90)).unwrap();
        drop(second);
        assert_eq!(loading.percent(), Some(Some(40)));
        drop(first);
        assert_eq!(loading.percent(), None);
    }
}
