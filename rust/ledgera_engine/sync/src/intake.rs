//! Taking changes from other devices into the ledger.
//!
//! Pages come three ways: this device asks a peer for them, a peer pushes
//! them, and the cloud relay hands them on. The ways only deliver; whether a
//! page may go into the ledger, and how, is decided here once: the service
//! still runs, the group key is still the one the exchange began with, the
//! base currency is the same, and the feed moves forward.
//!
//! Requests run outside the ledger lock, so anything may happen between two
//! pages: sync stops, a device is revoked, this one leaves the group. The
//! [`Permit`] is therefore asked again under the lock before every step that
//! reads or writes the ledger for an exchange, sending included.

use crate::group::Held;
use crate::p2p::engine::Load;
use crate::p2p::loading;
use crate::p2p::transport::{DbLock, check_base_currency};
use crate::p2p::{Change, P2pResult, SyncEngine, TableCounts};
use crate::{ErrorCode, SyncError};

/// Sync stopped while the exchange ran, or before it began.
pub(crate) fn stopped() -> SyncError {
    ErrorCode::Stopped.because("sync is stopped")
}

/// The key changed under the exchange: a device was revoked, or this one left
/// the group or entered another. Not a fault to show to anybody.
pub(crate) fn group_changed() -> SyncError {
    ErrorCode::GroupChanged.because("the exchange ended: the group key changed")
}

/// What an exchange needs to go on.
pub(crate) trait Permit {
    fn ledger(&self) -> &DbLock;

    /// An error ([`stopped`], [`group_changed`]) once the exchange must end.
    fn check(&self) -> P2pResult<()>;

    /// Runs one step of the exchange on the ledger, if it may still go on.
    /// Whoever stops sync or changes the group waits for the step to end.
    fn step<T>(&self, work: impl FnOnce(&Held<'_>) -> P2pResult<T>) -> P2pResult<T>
    where
        Self: Sized,
    {
        let held = self
            .ledger()
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        self.check()?;
        work(&held)
    }
}

/// How far this device has taken a feed. All of it runs in a [`Permit::step`].
pub(crate) trait Place {
    /// Whose feed it is: a device, or the cloud.
    fn feed(&self) -> &str;

    fn through(&self, engine: &SyncEngine) -> P2pResult<i64>;

    /// Whether nothing of this ledger's own waits to go back the same way.
    fn quiet(&self, _engine: &SyncEngine) -> P2pResult<bool> {
        Ok(false)
    }

    /// The feed up to `through` is in the ledger. `quiet` is what
    /// [`Place::quiet`] said just before.
    fn moved(
        &self,
        engine: &SyncEngine,
        held: &Held<'_>,
        through: i64,
        quiet: bool,
    ) -> P2pResult<()>;

    /// The other side holds versions made here that this ledger has lost (its
    /// file is an older copy): the feed is to be read from its start.
    fn read_again(&self, _engine: &SyncEngine) -> P2pResult<()> {
        Ok(())
    }
}

/// A page of somebody's feed, opened with the group key.
#[derive(Debug, Default)]
pub(crate) struct Page {
    pub changes: Vec<Change>,
    /// The feed place after this page.
    pub next: i64,
    pub more: bool,
    /// The sender's base currency, when the way tells it.
    pub base_currency: Option<String>,
    /// How many changes come after this page; `None` from a build that does
    /// not tell.
    pub left: Option<u64>,
}

/// A feed this device reads page by page.
pub(crate) trait Delivery: Place + Permit {
    /// The page after `since`.
    fn fetch(&mut self, engine: &SyncEngine, since: i64) -> P2pResult<Page>;

    /// The page is in the ledger.
    fn taken(&mut self, since: i64, page: &Page) -> P2pResult<()>;

    /// Whether a feed read from its start goes into the ledger only when all
    /// of it is here.
    fn whole(&self) -> bool {
        false
    }

    /// After a page: it belongs to a load of a whole ledger, which goes into
    /// the ledger at once even when this page holds all of it.
    fn loads(&self) -> bool {
        self.gathers()
    }

    /// After a page: it began a load of a whole ledger, or went on with one,
    /// and the rest is still to come, maybe later. All of it goes into the
    /// ledger at once.
    fn gathers(&self) -> bool {
        false
    }

    /// All of such a feed is in the ledger.
    fn whole_taken(&mut self, _load: &Load) {}

    /// How far such a load is, see [`crate::p2p::loading`].
    /// An error once the person has stopped it.
    fn loaded(&self, _percent: Option<u8>) -> P2pResult<()> {
        Ok(())
    }
}

fn add_counts(to: &mut TableCounts, counts: TableCounts) {
    for (table, count) in counts {
        *to.entry(table).or_default() += count;
    }
}

/// Puts one page into the ledger and moves the place with it. Returns the
/// changes that took effect, by table.
pub(crate) fn accept(
    engine: &SyncEngine,
    held: &Held<'_>,
    place: &impl Place,
    page: &Page,
) -> P2pResult<TableCounts> {
    check_base_currency(
        engine.base_currency()?.as_deref(),
        page.base_currency.as_deref(),
    )?;
    engine.ingest()?;
    let quiet = place.quiet(engine)?;
    let mut received = if page.changes.is_empty() {
        TableCounts::new()
    } else {
        engine.keep_before_deletion(place.feed(), &page.changes, page.left, page.more)?;
        engine.apply(&page.changes)?.received_by_table
    };
    if !page.more {
        add_counts(&mut received, engine.settle_waiting()?);
    }
    let through = page.next.max(place.through(engine)?);
    place.moved(engine, held, through, quiet)?;
    if engine.has_lost(&page.changes)? {
        place.read_again(engine)?;
    }
    Ok(received)
}

/// Puts a whole feed into the ledger at once, see [`SyncEngine::apply_load`].
pub(crate) fn accept_load(
    engine: &SyncEngine,
    held: &Held<'_>,
    place: &impl Place,
    load: &Load,
    next: i64,
    shown: &dyn Fn(Option<u8>) -> P2pResult<()>,
) -> P2pResult<TableCounts> {
    engine.ingest()?;
    let quiet = place.quiet(engine)?;
    let total = load.len() as u64;
    engine.keep_before_deletion(place.feed(), load.heads(), Some(0), false)?;
    let mut received = engine
        .apply_load(load, &|done| shown(loading::written(done as u64, total)))?
        .received_by_table;
    add_counts(&mut received, engine.settle_waiting()?);
    // All of it is in the ledger: too late to stop.
    let _ = shown(loading::written(total, total));
    let through = next.max(place.through(engine)?);
    place.moved(engine, held, through, quiet)?;
    Ok(received)
}

/// The first load of a feed, from the page `first` after `since`. The ledger
/// changes once, after the last page: a connection lost before that leaves it
/// as it was, and the next exchange starts over.
fn take_whole(
    engine: &SyncEngine,
    feed: &mut impl Delivery,
    since: i64,
    mut first: Option<Page>,
) -> P2pResult<TableCounts> {
    let mut load = Load::default();
    let mut through = since;
    let mut fetched = 0;
    feed.loaded(None)?;
    loop {
        let page = match first.take() {
            Some(page) => page,
            None => feed.fetch(engine, through)?,
        };
        if page.more && page.next <= through {
            return Err("a change feed does not advance; try again later".into());
        }
        feed.step(|_| {
            check_base_currency(
                engine.base_currency()?.as_deref(),
                page.base_currency.as_deref(),
            )
        })?;
        through = page.next;
        fetched += page.changes.len() as u64;
        load.add(page.changes)?;
        feed.loaded(loading::fetched(fetched, page.left))?;
        if !page.more && !feed.gathers() {
            break;
        }
    }
    let received =
        feed.step(|held| accept_load(engine, held, feed, &load, through, &|part| feed.loaded(part)))?;
    feed.whole_taken(&load);
    feed.taken(
        since,
        &Page {
            next: through,
            ..Page::default()
        },
    )?;
    Ok(received)
}

/// Takes everything new from a feed, adding what took effect to `received`,
/// also when it ends early: the pages before stay, and the next exchange goes
/// on from there.
pub(crate) fn take_all(
    engine: &SyncEngine,
    feed: &mut impl Delivery,
    received: &mut TableCounts,
) -> P2pResult<()> {
    loop {
        let since = feed.step(|_| feed.through(engine))?;
        if feed.whole() && since == 0 {
            add_counts(received, take_whole(engine, feed, 0, None)?);
            return Ok(());
        }
        let page = feed.fetch(engine, since)?;
        if page.more && page.next <= since {
            // The other side claims more but stays where it is: stop instead
            // of asking for the same page forever.
            return Err("a change feed does not advance; try again later".into());
        }
        if feed.loads() {
            add_counts(received, take_whole(engine, feed, since, Some(page))?);
            return Ok(());
        }
        add_counts(
            received,
            feed.step(|held| accept(engine, held, feed, &page))?,
        );
        feed.taken(since, &page)?;
        // From the start then, see `Place::read_again`.
        let again = feed.whole() && feed.step(|_| feed.through(engine))? == 0;
        if !page.more && !again {
            return Ok(());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;
    use std::collections::VecDeque;

    /// A feed in memory: no sockets, no waiting.
    struct Memory {
        lock: DbLock,
        pages: VecDeque<Page>,
        asked: Vec<i64>,
        through: Cell<i64>,
        /// Ends the exchange while this page (counted from 1) is on its way.
        ends_at: Option<(usize, fn() -> SyncError)>,
    }

    impl Memory {
        fn new(pages: impl IntoIterator<Item = Page>) -> Self {
            Self {
                lock: DbLock::default(),
                pages: pages.into_iter().collect(),
                asked: Vec::new(),
                through: Cell::new(0),
                ends_at: None,
            }
        }
    }

    impl Permit for Memory {
        fn ledger(&self) -> &DbLock {
            &self.lock
        }

        fn check(&self) -> P2pResult<()> {
            match self.ends_at {
                Some((page, reason)) if self.asked.len() >= page => Err(reason()),
                _ => Ok(()),
            }
        }
    }

    impl Place for Memory {
        fn feed(&self) -> &str {
            "memory"
        }

        fn through(&self, _engine: &SyncEngine) -> P2pResult<i64> {
            Ok(self.through.get())
        }

        fn moved(
            &self,
            _engine: &SyncEngine,
            _held: &Held<'_>,
            through: i64,
            _quiet: bool,
        ) -> P2pResult<()> {
            self.through.set(through);
            Ok(())
        }
    }

    impl Delivery for Memory {
        fn fetch(&mut self, _engine: &SyncEngine, since: i64) -> P2pResult<Page> {
            self.asked.push(since);
            self.pages.pop_front().ok_or_else(|| "nothing left".into())
        }

        fn taken(&mut self, _since: i64, _page: &Page) -> P2pResult<()> {
            Ok(())
        }
    }

    fn ledger(name: &str) -> SyncEngine {
        let dir =
            std::env::temp_dir().join(format!("ledgera-intake-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("ledger.db").to_string_lossy().into_owned();
        ledgera_engine_storage::initialize_database(&db).unwrap();
        SyncEngine::open(&db).unwrap()
    }

    /// Another ledger's journal in pages of one change.
    fn pages(name: &str) -> Vec<Page> {
        let other = ledger(name);
        for tag in ["one", "two", "three"] {
            other
                .connection()
                .execute(
                    "INSERT INTO tags (name, color) VALUES (?1, '#112233')",
                    [tag],
                )
                .unwrap();
        }
        other.ingest().unwrap();
        let (changes, _) = other.changes_since(0, 500, None).unwrap();
        let changes: Vec<_> = changes
            .into_iter()
            .filter(|change| change.table == "tags")
            .collect();
        assert_eq!(changes.len(), 3);
        let last = changes.len() - 1;
        changes
            .into_iter()
            .enumerate()
            .map(|(index, change)| Page {
                next: i64::try_from(index + 1).unwrap() * 10,
                more: index < last,
                changes: vec![change],
                base_currency: None,
                left: None,
            })
            .collect()
    }

    fn tags(engine: &SyncEngine) -> i64 {
        engine
            .connection()
            .query_row(
                "SELECT COUNT(*) FROM tags WHERE name IN ('one', 'two', 'three')",
                [],
                |row| row.get(0),
            )
            .unwrap()
    }

    fn run(engine: &SyncEngine, feed: &mut Memory) -> (P2pResult<()>, u32) {
        let mut received = TableCounts::new();
        let result = take_all(engine, feed, &mut received);
        (result, received.values().sum())
    }

    #[test]
    fn every_page_is_taken_once_and_moves_the_place() {
        let engine = ledger("all");
        let mut feed = Memory::new(pages("all-other"));
        assert_eq!(run(&engine, &mut feed), (Ok(()), 3));
        assert_eq!(feed.asked, [0, 10, 20]);
        assert_eq!((feed.through.get(), tags(&engine)), (30, 3));
    }

    #[test]
    fn an_exchange_that_must_end_writes_nothing_more() {
        for reason in [stopped as fn() -> SyncError, group_changed] {
            let engine = ledger("ends");
            let mut feed = Memory::new(pages("ends-other"));
            feed.ends_at = Some((2, reason));
            assert_eq!(run(&engine, &mut feed), (Err(reason()), 1));
            assert_eq!((feed.through.get(), tags(&engine)), (10, 1));
            // The next exchange goes on from the same place.
            feed.ends_at = None;
            feed.pages = pages("ends-again").into_iter().skip(1).collect();
            assert!(run(&engine, &mut feed).0.is_ok());
            assert_eq!((feed.through.get(), tags(&engine)), (30, 3));
        }
    }

    #[test]
    fn a_ledger_in_another_currency_is_refused() {
        let engine = ledger("currency");
        let mut other = pages("currency-other");
        other[0].base_currency = Some("ZZZ".to_owned());
        let mut feed = Memory::new(other);
        let (result, received) = run(&engine, &mut feed);
        assert!(result.is_err());
        assert_eq!((received, feed.through.get(), tags(&engine)), (0, 0, 0));
    }

    #[test]
    fn a_feed_that_stands_still_is_not_asked_forever() {
        let engine = ledger("still");
        let mut feed = Memory::new([Page {
            more: true,
            ..Page::default()
        }]);
        assert!(run(&engine, &mut feed).0.is_err());
        assert_eq!(feed.asked.len(), 1);
    }

    #[test]
    fn a_late_page_does_not_take_the_place_back() {
        let engine = ledger("late");
        let feed = Memory::new([]);
        feed.through.set(50);
        let page = Page {
            next: 20,
            ..Page::default()
        };
        feed.step(|held| accept(&engine, held, &feed, &page))
            .unwrap();
        assert_eq!(feed.through.get(), 50);
    }

    /// The screens read the ledger while a load is written: no lock before the commit,
    /// though it is larger than the page cache.
    #[test]
    fn a_large_load_does_not_lock_readers_out() {
        let other = ledger("large-from");
        other
            .connection()
            .execute_batch(
                "WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 400)
                 INSERT INTO tags (name, color)
                 SELECT 'tag ' || i || hex(zeroblob(8000)), '#112233' FROM n;",
            )
            .unwrap();
        other.ingest().unwrap();
        let mut load = Load::default();
        load.add(other.changes_since(0, 500, None).unwrap().0).unwrap();

        let engine = ledger("large-to");
        let path = engine.connection().path().unwrap();
        let reader = rusqlite::Connection::open(path).unwrap();
        reader.busy_timeout(std::time::Duration::ZERO).unwrap();
        let read = Cell::new(0);
        engine
            .apply_load(&load, &|_| {
                let tags: i64 = reader
                    .query_row("SELECT COUNT(*) FROM tags", [], |row| row.get(0))
                    .unwrap();
                assert_eq!(tags, 0);
                read.set(read.get() + 1);
                Ok(())
            })
            .unwrap();
        assert!(read.get() >= 400);
    }
}
