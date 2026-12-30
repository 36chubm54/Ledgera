//! Hybrid logical clock (HLC) helpers.
//!
//! Timestamps are fixed-width strings `<ms:13 digits>-<counter:4 hex>-<device_id>`
//! (see `ledgera_engine_storage::sync_metadata`), so plain string comparison
//! orders them. The clock itself lives in `sync_state` (`hlc_ms`,
//! `hlc_counter`) and is advanced by triggers for local writes; this module
//! merges remote stamps and ticks the clock for engine-made changes.

use rusqlite::{Connection, OptionalExtension};
use std::time::{SystemTime, UNIX_EPOCH};

use super::P2pResult;
use super::engine::Cached;

pub const ZERO_PREFIX: &str = "0000000000000-0000";
/// Remote stamps further ahead than this are refused: one device with a broken
/// clock must not make its edits win forever.
pub const MAX_DRIFT_MS: i64 = 24 * 60 * 60 * 1000;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct Timestamp {
    pub millis: i64,
    pub counter: u32,
    pub device: String,
}

impl Timestamp {
    pub fn parse(value: &str) -> P2pResult<Self> {
        let mut parts = value.splitn(3, '-');
        let (Some(millis), Some(counter), Some(device)) =
            (parts.next(), parts.next(), parts.next())
        else {
            return Err(format!("malformed HLC timestamp: {value:?}").into());
        };
        if millis.len() != 13 || counter.len() != 4 {
            return Err(format!("malformed HLC timestamp: {value:?}").into());
        }
        Ok(Self {
            millis: millis
                .parse()
                .map_err(|_| format!("malformed HLC timestamp: {value:?}"))?,
            counter: u32::from_str_radix(counter, 16)
                .map_err(|_| format!("malformed HLC timestamp: {value:?}"))?,
            device: device.to_owned(),
        })
    }
}

impl std::fmt::Display for Timestamp {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{:013}-{:04x}-{}",
            self.millis, self.counter, self.device
        )
    }
}

pub fn wall_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|value| i64::try_from(value.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn state_int(conn: &Connection, key: &str) -> P2pResult<i64> {
    let value = conn
        .one(
            "SELECT value FROM sync_state WHERE key = ?1",
            [key],
            |row| row.get::<_, String>(0),
        )
        .optional()
        .map_err(|error| error.to_string())?;
    Ok(value.and_then(|value| value.parse().ok()).unwrap_or(0))
}

fn set_state(conn: &Connection, key: &str, value: i64) -> P2pResult<()> {
    conn.run(
        "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2)",
        (key, value.to_string()),
    )
    .map(|_| ())
    .map_err(|error| error.to_string().into())
}

pub fn device_id(conn: &Connection) -> P2pResult<String> {
    conn.one(
        "SELECT value FROM sync_state WHERE key = 'device_id'",
        [],
        |row| row.get::<_, String>(0),
    )
    .map_err(|_| "sync_state has no device_id: enable sync metadata first".into())
}

/// Advance the local clock and return a fresh timestamp.
pub fn tick(conn: &Connection, now_ms: i64) -> P2pResult<String> {
    let mut millis = state_int(conn, "hlc_ms")?;
    let mut counter = state_int(conn, "hlc_counter")?;
    if now_ms > millis {
        millis = now_ms;
        counter = 0;
    } else if counter >= 0xFFFF {
        millis += 1;
        counter = 0;
    } else {
        counter += 1;
    }
    set_state(conn, "hlc_ms", millis)?;
    set_state(conn, "hlc_counter", counter)?;
    Ok(Timestamp {
        millis,
        counter: u32::try_from(counter).unwrap_or(0),
        device: device_id(conn)?,
    }
    .to_string())
}

/// Raise the local clock to a remote timestamp, so later local edits win over it.
pub fn observe(conn: &Connection, remote: &str, now_ms: i64) -> P2pResult<()> {
    let other = Timestamp::parse(remote)?;
    if other.millis - now_ms > MAX_DRIFT_MS {
        return Err(format!(
            "a peer's clock is more than a day ahead ({remote}); fix the date on that device"
        )
        .into());
    }
    let millis = state_int(conn, "hlc_ms")?;
    let counter = state_int(conn, "hlc_counter")?;
    if (other.millis, i64::from(other.counter)) > (millis, counter) {
        set_state(conn, "hlc_ms", other.millis)?;
        set_state(conn, "hlc_counter", i64::from(other.counter))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timestamps_round_trip_and_order_as_strings() {
        let a = Timestamp {
            millis: 1_765_000_000_000,
            counter: 9,
            device: "dev-a".into(),
        };
        let b = Timestamp {
            millis: 1_765_000_000_000,
            counter: 10,
            device: "dev-a".into(),
        };
        assert_eq!(Timestamp::parse(&a.to_string()).unwrap(), a);
        assert!(a.to_string() < b.to_string());
        assert!(Timestamp::parse("12-0000-x").is_err());
    }
}
