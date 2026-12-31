//! How far this ledger's exchange with the relay has come.
//!
//! Everything the exchange remembers between two requests lives here, in
//! `sync_state`: how far into the relay's feed this device has read, how far
//! into its own journal the relay has, and what it still has to say to the
//! others. The rest of the relay module names what happened (another account,
//! a newcomer, a new key) and never touches the keys.
//!
//! Requests run outside the ledger lock, so an answer may come back after
//! something asked to send the whole ledger again. A page of changes is
//! therefore sent under a [`Turn`]: every restart ends the turn, and an answer
//! from an ended turn moves nothing. Sending twice is harmless (the last
//! writer wins), counting a change nobody got is not.
//!
//! The callers hold the ledger lock (`HostLink::with_db_lock`).

use rusqlite::{Connection, OptionalExtension};

use crate::p2p::{P2pResult, SyncEngine};

/// How far into the relay's feed this device has applied.
const READ_KEY: &str = "relay_pull_seq";
/// How far into this device's journal the relay has.
const SENT_KEY: &str = "relay_push_lseq";
/// The journal up to here goes up in packed pages (see `relay::PAGE_MARK`),
/// the last of which says so; empty when nothing does.
const PACKED_KEY: &str = "relay_push_packed";
/// Counts the restarts: see [`Turn`].
const TURN_KEY: &str = "relay_turn";
const ACCOUNT_KEY: &str = "relay_account";
/// When the relay registered this device. Another time means that it was signed
/// out in between and the relay kept nothing for it.
const REGISTERED_KEY: &str = "relay_joined";
/// "1" until this device has asked the others for their whole ledger.
const ASK_KEY: &str = "relay_ask_resync";
/// Signatures of the last `resync:` markers this device answered.
const ANSWERED_KEY: &str = "relay_resync_seen";
const ANSWERED_LIMIT: usize = 50;
/// Fingerprint of the group key the feed knows this device to use.
const ANNOUNCED_KEY: &str = "relay_key_fp";
/// Markers of new keys signed with the keys they replaced, one a line, not
/// sent yet.
const KEY_MOVES_KEY: &str = "relay_key_moves";
/// Fingerprint of the key a revoke replaced: the recovery copy of it goes.
const DEAD_COPY_KEY: &str = "relay_dead_copy";
/// "1" once the whole ledger went up under turns. Earlier builds could lose a
/// restart and leave a newcomer without older entries; sending everything once
/// more brings them.
const REPAIRED_KEY: &str = "relay_repaired";

/// The stretch between two restarts a request belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Turn(i64);

// ----- events ----------------------------------------------------------------

/// The relay said which account this ledger talks to and when it registered
/// this device. Returns whether the account is another one than before.
pub(super) fn signed_in(
    engine: &SyncEngine,
    account: &str,
    registered: Option<i64>,
) -> P2pResult<bool> {
    let other = text(engine, ACCOUNT_KEY)?.as_deref() != Some(account);
    if other {
        set(engine, ACCOUNT_KEY, account)?;
        set(engine, READ_KEY, "0")?;
        set(engine, ANNOUNCED_KEY, "")?;
        send_all_again(engine)?;
    }
    if let Some(registered) = registered.map(|at| at.to_string())
        && text(engine, REGISTERED_KEY)?.as_deref() != Some(registered.as_str())
    {
        // Registered anew, it starts at the end of the feed.
        send_all_again(engine)?;
        ask_for_all(engine)?;
        set(engine, REGISTERED_KEY, &registered)?;
    }
    if number(engine, REPAIRED_KEY)? == 0 {
        send_all_again(engine)?;
        set(engine, REPAIRED_KEY, "1")?;
    }
    Ok(other)
}

/// Everything of this ledger goes up again, sealed with the current key: a
/// device that has nothing yet came in, or this one entered a group.
pub(crate) fn send_all_again(engine: &SyncEngine) -> P2pResult<()> {
    end_turn(engine)?;
    set(engine, PACKED_KEY, "")?;
    set(engine, SENT_KEY, "0")
}

/// The same for a device that reads packed pages. The others may not, but what
/// went up before they had one by one. `nobody_else`: there are no others, so
/// all of it goes packed.
pub(super) fn send_all_packed(engine: &SyncEngine, nobody_else: bool) -> P2pResult<()> {
    let through = if nobody_else {
        engine.ingest()?;
        engine.last_lseq()?
    } else {
        sent_through(engine)?.max(packed_through(engine)?.unwrap_or(0))
    };
    send_all_again(engine)?;
    set(engine, PACKED_KEY, &through.to_string())
}

/// The others are asked to send their whole ledgers with the next push.
pub(crate) fn ask_for_all(engine: &SyncEngine) -> P2pResult<()> {
    end_turn(engine)?;
    set(engine, ASK_KEY, "1")
}

/// A device of the group took this one in and sends it everything itself.
pub(super) fn taken_in(engine: &SyncEngine) -> P2pResult<()> {
    set(engine, ASK_KEY, "0")
}

/// The group moved to a new key; `mark` tells the devices on the old one. What
/// is on its way was sealed with the old key and does not count as sent.
pub(super) fn key_moved(engine: &SyncEngine, mark: &str) -> P2pResult<()> {
    end_turn(engine)?;
    let moves = text(engine, KEY_MOVES_KEY)?.unwrap_or_default();
    set(engine, KEY_MOVES_KEY, &format!("{moves}{mark}\n"))
}

/// This device went to another group: its key says nothing to the old one.
pub(crate) fn drop_key_moves(engine: &SyncEngine) -> P2pResult<()> {
    set(engine, KEY_MOVES_KEY, "")
}

/// The recovery copy of the key with this fingerprint restores a group nobody
/// uses after a revoke.
pub(super) fn copy_died(engine: &SyncEngine, fingerprint: &str) -> P2pResult<()> {
    set(engine, DEAD_COPY_KEY, fingerprint)
}

/// This device left its group: what it had to say about its keys is void.
pub(crate) fn group_left(engine: &SyncEngine) -> P2pResult<()> {
    for key in [ANNOUNCED_KEY, KEY_MOVES_KEY, DEAD_COPY_KEY] {
        set(engine, key, "")?;
    }
    set(engine, ASK_KEY, "0")?;
    send_all_again(engine)
}

/// The ledger has another number: another feed, of which nothing is read yet
/// and which knows nothing of this device.
pub(crate) fn feed_changed(engine: &SyncEngine) -> P2pResult<()> {
    set(engine, READ_KEY, "0")?;
    feed_erased(engine)
}

/// Nothing this device ever said is in the feed any more. The others are asked
/// too: they may have more than this device.
pub(crate) fn feed_erased(engine: &SyncEngine) -> P2pResult<()> {
    set(engine, ANNOUNCED_KEY, "")?;
    send_all_again(engine)?;
    ask_for_all(engine)
}

/// Whether the feed was told a group key of this ledger: a group exists there.
pub(crate) fn has_announced(engine: &SyncEngine) -> P2pResult<bool> {
    Ok(text(engine, ANNOUNCED_KEY)?.is_some_and(|key| !key.is_empty()))
}

/// This build reads what an earlier one skipped: the feed is read from the start.
pub(crate) fn read_feed_again(conn: &Connection) -> P2pResult<()> {
    write(conn, READ_KEY, "0")
}

// ----- sending ---------------------------------------------------------------

pub(super) fn turn(engine: &SyncEngine) -> P2pResult<Turn> {
    Ok(Turn(number(engine, TURN_KEY)?))
}

/// The journal place to send from.
pub(super) fn sent_through(engine: &SyncEngine) -> P2pResult<i64> {
    number(engine, SENT_KEY)
}

/// The relay took the journal up to `through`, in a request of `turn`.
pub(super) fn sent(engine: &SyncEngine, turn: Turn, through: i64) -> P2pResult<()> {
    if self::turn(engine)? != turn {
        return Ok(());
    }
    let through = through.max(sent_through(engine)?);
    set(engine, SENT_KEY, &through.to_string())
}

/// How far the journal goes up in packed pages; `None` when it does not.
pub(super) fn packed_through(engine: &SyncEngine) -> P2pResult<Option<i64>> {
    Ok(text(engine, PACKED_KEY)?.and_then(|through| through.parse().ok()))
}

/// [`sent`] for a packed page; after the `last` one the changes go one by one.
pub(super) fn sent_packed(
    engine: &SyncEngine,
    turn: Turn,
    through: i64,
    last: bool,
) -> P2pResult<()> {
    if self::turn(engine)? == turn && last {
        set(engine, PACKED_KEY, "")?;
    }
    sent(engine, turn, through)
}

pub(super) fn all_sent(engine: &SyncEngine) -> P2pResult<bool> {
    Ok(packed_through(engine)?.is_none() && sent_through(engine)? >= engine.last_lseq()?)
}

/// Whether the relay should hear from this device, which uses the key with
/// this fingerprint.
pub(super) fn has_news(engine: &SyncEngine, fingerprint: Option<&str>) -> P2pResult<bool> {
    Ok(!all_sent(engine)?
        || (fingerprint.is_some()
            && (text(engine, ANNOUNCED_KEY)?.as_deref() != fingerprint || asks_for_all(engine)?)))
}

pub(super) fn asks_for_all(engine: &SyncEngine) -> P2pResult<bool> {
    Ok(number(engine, ASK_KEY)? == 1)
}

/// The request for the others' ledgers got through, in a request of `turn`.
pub(super) fn asked_for_all(engine: &SyncEngine, turn: Turn) -> P2pResult<()> {
    if self::turn(engine)? != turn {
        return Ok(());
    }
    set(engine, ASK_KEY, "0")
}

// ----- keys to announce --------------------------------------------------------

/// The waiting markers if the feed does not know yet that this device uses the
/// key with this fingerprint.
pub(super) fn key_news(engine: &SyncEngine, fingerprint: &str) -> P2pResult<Option<String>> {
    if text(engine, ANNOUNCED_KEY)?.as_deref() == Some(fingerprint) {
        return Ok(None);
    }
    Ok(Some(text(engine, KEY_MOVES_KEY)?.unwrap_or_default()))
}

/// The relay took the marker of the key and `moves`.
pub(super) fn key_announced(engine: &SyncEngine, fingerprint: &str, moves: &str) -> P2pResult<()> {
    set(engine, ANNOUNCED_KEY, fingerprint)?;
    // The key may have changed again meanwhile: that move stays.
    let now = text(engine, KEY_MOVES_KEY)?.unwrap_or_default();
    set(
        engine,
        KEY_MOVES_KEY,
        now.strip_prefix(moves).unwrap_or(&now),
    )
}

pub(super) fn dead_copy(engine: &SyncEngine) -> P2pResult<Option<String>> {
    Ok(text(engine, DEAD_COPY_KEY)?.filter(|fingerprint| !fingerprint.is_empty()))
}

pub(super) fn dead_copy_gone(engine: &SyncEngine) -> P2pResult<()> {
    set(engine, DEAD_COPY_KEY, "")
}

// ----- reading -----------------------------------------------------------------

/// The feed place to read from.
pub(super) fn read_through(engine: &SyncEngine) -> P2pResult<i64> {
    number(engine, READ_KEY)
}

/// The feed up to `through` is in the ledger. `all_sent_before`: nothing of
/// this device's own was waiting, so what the page added to the journal came
/// from the relay and must not go back up to it.
pub(super) fn read(engine: &SyncEngine, through: i64, all_sent_before: bool) -> P2pResult<()> {
    let through = through.max(read_through(engine)?);
    set(engine, READ_KEY, &through.to_string())?;
    if all_sent_before {
        set(engine, SENT_KEY, &engine.last_lseq()?.to_string())?;
    }
    Ok(())
}

/// Whether one of `requests` (signatures of `resync:` markers) was not
/// answered yet, remembering them: the same marker sent again asks for nothing.
pub(super) fn note_requests(engine: &SyncEngine, requests: &[String]) -> P2pResult<bool> {
    let answered = text(engine, ANSWERED_KEY)?.unwrap_or_default();
    let mut answered: Vec<&str> = answered.lines().collect();
    let before = answered.len();
    for request in requests {
        if !answered.contains(&request.as_str()) {
            answered.push(request);
        }
    }
    if answered.len() == before {
        return Ok(false);
    }
    let kept = &answered[answered.len().saturating_sub(ANSWERED_LIMIT)..];
    set(engine, ANSWERED_KEY, &kept.join("\n"))?;
    Ok(true)
}

// ----- storage -------------------------------------------------------------------

fn end_turn(engine: &SyncEngine) -> P2pResult<()> {
    set(
        engine,
        TURN_KEY,
        &(number(engine, TURN_KEY)? + 1).to_string(),
    )
}

/// A failed read is an error, not 0: a busy ledger must not look like one that
/// was never synced, or this device would send or fetch everything again.
fn number(engine: &SyncEngine, key: &str) -> P2pResult<i64> {
    Ok(text(engine, key)?
        .and_then(|value| value.parse().ok())
        .unwrap_or(0))
}

fn text(engine: &SyncEngine, key: &str) -> P2pResult<Option<String>> {
    engine
        .connection()
        .query_row(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key],
            |row| row.get(0),
        )
        .optional()
        .map_err(|error| error.to_string().into())
}

fn set(engine: &SyncEngine, key: &str, value: &str) -> P2pResult<()> {
    write(engine.connection(), key, value)
}

fn write(conn: &Connection, key: &str, value: &str) -> P2pResult<()> {
    conn.execute(
        "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2)",
        (key, value),
    )
    .map(|_| ())
    .map_err(|error| error.to_string().into())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A ledger the relay has up to journal place 5, read up to 7.
    fn synced(name: &str) -> SyncEngine {
        let dir = std::env::temp_dir().join(format!(
            "ledgera-relay-position-{name}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("ledger.db").to_string_lossy().into_owned();
        ledgera_engine_storage::initialize_database(&db).unwrap();
        let engine = SyncEngine::attach(&db).unwrap();
        signed_in(&engine, "me", Some(1)).unwrap();
        asked_for_all(&engine, turn(&engine).unwrap()).unwrap();
        key_announced(&engine, "key", "").unwrap();
        sent(&engine, turn(&engine).unwrap(), 5).unwrap();
        read(&engine, 7, false).unwrap();
        engine
    }

    /// Sent, read and whether the others are asked for everything.
    type Place = (i64, i64, bool);

    fn place(engine: &SyncEngine) -> Place {
        (
            sent_through(engine).unwrap(),
            read_through(engine).unwrap(),
            asks_for_all(engine).unwrap(),
        )
    }

    #[test]
    fn what_each_event_does_to_the_position() {
        type Event = fn(&SyncEngine) -> P2pResult<()>;
        let cases: [(&str, Event, Place, bool); 10] = [
            (
                "the same sign-in",
                |e| signed_in(e, "me", Some(1)).map(|_| ()),
                (5, 7, false),
                true,
            ),
            (
                "another account",
                |e| signed_in(e, "you", Some(1)).map(|_| ()),
                (0, 0, false),
                false,
            ),
            (
                "signed in again",
                |e| signed_in(e, "me", Some(2)).map(|_| ()),
                (0, 7, true),
                false,
            ),
            ("a newcomer", send_all_again, (0, 7, false), false),
            (
                "a newcomer that reads packed pages",
                |e| send_all_packed(e, false),
                (0, 7, false),
                false,
            ),
            ("the others are asked", ask_for_all, (5, 7, true), false),
            ("a new key", |e| key_moved(e, "mark"), (5, 7, false), false),
            ("the group is left", group_left, (0, 7, false), false),
            (
                "an older build's gap",
                |e| read_feed_again(e.connection()),
                (5, 0, false),
                true,
            ),
            (
                "an older page comes late",
                |e| read(e, 6, false),
                (5, 7, false),
                true,
            ),
        ];
        for (index, (name, event, expected, turn_goes_on)) in cases.into_iter().enumerate() {
            let engine = synced(&format!("event-{index}"));
            let before = turn(&engine).unwrap();
            event(&engine).unwrap();
            assert_eq!(place(&engine), expected, "{name}");
            assert_eq!(turn(&engine).unwrap() == before, turn_goes_on, "{name}");
        }
    }

    #[test]
    fn an_answer_from_before_a_restart_moves_nothing() {
        let engine = synced("late-answer");
        let late = turn(&engine).unwrap();
        ask_for_all(&engine).unwrap();
        send_all_again(&engine).unwrap();
        sent(&engine, late, 9).unwrap();
        asked_for_all(&engine, late).unwrap();
        assert_eq!(place(&engine), (0, 7, true));

        let now = turn(&engine).unwrap();
        sent(&engine, now, 9).unwrap();
        // Two pushes at once: the slower one does not take the place back.
        sent(&engine, now, 4).unwrap();
        asked_for_all(&engine, now).unwrap();
        assert_eq!(place(&engine), (9, 7, false));
    }

    /// Only what the others have goes packed, and the last page says that it is
    /// the last, even an empty one.
    #[test]
    fn a_ledger_goes_packed_up_to_where_the_others_have_it() {
        let engine = synced("packed");
        send_all_packed(&engine, false).unwrap();
        assert_eq!(packed_through(&engine).unwrap(), Some(5));
        assert!(!all_sent(&engine).unwrap());
        let now = turn(&engine).unwrap();
        sent_packed(&engine, now, 3, false).unwrap();
        // A second newcomer in the middle of the first one's ledger.
        send_all_packed(&engine, false).unwrap();
        assert_eq!(packed_through(&engine).unwrap(), Some(5));
        sent_packed(&engine, now, 5, true).unwrap();
        assert_eq!(packed_through(&engine).unwrap(), Some(5), "an ended turn");
        sent_packed(&engine, turn(&engine).unwrap(), 5, true).unwrap();
        assert_eq!(packed_through(&engine).unwrap(), None);
        // One that does not read them gets all of it one by one.
        send_all_packed(&engine, true).unwrap();
        send_all_again(&engine).unwrap();
        assert_eq!(packed_through(&engine).unwrap(), None);
    }

    #[test]
    fn a_ledger_of_an_earlier_build_goes_up_once_more() {
        let engine = synced("repair");
        set(&engine, REPAIRED_KEY, "").unwrap();
        signed_in(&engine, "me", Some(1)).unwrap();
        assert_eq!(place(&engine), (0, 7, false));
        sent(&engine, turn(&engine).unwrap(), 5).unwrap();
        signed_in(&engine, "me", Some(1)).unwrap();
        assert_eq!(place(&engine), (5, 7, false));
    }

    #[test]
    fn a_state_that_cannot_be_read_is_not_taken_for_none() {
        let engine = synced("unreadable");
        engine
            .connection()
            .execute_batch("ALTER TABLE sync_state RENAME TO sync_state_gone")
            .unwrap();
        assert!(read_through(&engine).is_err());
        assert!(key_news(&engine, "key").is_err());
    }
}
