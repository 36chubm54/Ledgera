//! Reusable SQLite connections.
//!
//! SQLite parses the whole schema the first time a new connection runs a
//! statement. Once sync capture is on, the schema carries dozens of triggers
//! and that parse costs several milliseconds, while storage opens a
//! connection for almost every call (often more than one). With pooling on,
//! a finished connection goes back to an idle list for its database path and
//! the next call takes it from there instead of opening the file again.
//!
//! Pooling is off by default, so the Python bridge keeps one connection per
//! call and never holds the file open between calls; the Kotlin engine turns
//! it on. A connection only goes back when it is outside a transaction, and
//! it goes back with `foreign_keys` as it was opened, so no call sees state
//! another call left behind.

use crate::{StorageResult, sqlite_err};
use rusqlite::Connection;
use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

/// Idle connections kept for one database.
const MAX_IDLE_PER_DATABASE: usize = 8;
/// Databases with idle connections; the least recently used one is closed first.
const MAX_DATABASES: usize = 2;

static POOLING: AtomicBool = AtomicBool::new(false);
static POOL: Mutex<Pool> = Mutex::new(Pool {
    databases: Vec::new(),
});

struct Pool {
    /// Most recently used last.
    databases: Vec<(String, Vec<Idle>)>,
}

struct Idle {
    conn: Connection,
    foreign_keys: bool,
}

fn pool() -> MutexGuard<'static, Pool> {
    POOL.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Pool {
    fn take(&mut self, db_path: &str) -> Option<Idle> {
        let index = self
            .databases
            .iter()
            .position(|(path, _)| path == db_path)?;
        self.databases[index].1.pop()
    }

    fn give_back(&mut self, db_path: &str, idle: Idle) {
        let entry = match self.databases.iter().position(|(path, _)| path == db_path) {
            Some(index) => {
                let entry = self.databases.remove(index);
                self.databases.push(entry);
                self.databases.last_mut()
            }
            None => {
                if self.databases.len() >= MAX_DATABASES {
                    self.databases.remove(0);
                }
                self.databases.push((db_path.to_owned(), Vec::new()));
                self.databases.last_mut()
            }
        };
        if let Some((_, idle_list)) = entry
            && idle_list.len() < MAX_IDLE_PER_DATABASE
        {
            idle_list.push(idle);
        }
    }
}

/// Turn connection reuse on or off for this process. Turning it off closes the
/// idle connections.
pub fn storage_set_connection_pooling(enabled: bool) {
    POOLING.store(enabled, Ordering::SeqCst);
    if !enabled {
        storage_close_idle_connections();
    }
}

/// Close every idle pooled connection (connections in use close when their
/// call ends).
pub fn storage_close_idle_connections() {
    let closed = std::mem::take(&mut pool().databases);
    drop(closed);
}

/// Close the idle connections of one ledger, so that nothing here keeps its
/// file open once the calls on it have ended.
pub fn storage_release_ledger(db_path: &str) {
    let closed: Vec<_> = pool()
        .databases
        .extract_if(.., |(path, _)| path == db_path)
        .collect();
    drop(closed);
}

/// Whether finished connections are reused in this process.
pub(crate) fn pooling() -> bool {
    POOLING.load(Ordering::SeqCst)
}

/// A connection for one storage call. It dereferences to the rusqlite
/// connection; when pooling is on it returns to the pool on drop.
pub(crate) struct StorageConnection {
    conn: Option<Connection>,
    db_path: Option<String>,
    foreign_keys: bool,
}

impl Deref for StorageConnection {
    type Target = Connection;

    fn deref(&self) -> &Connection {
        self.conn
            .as_ref()
            .expect("storage connection is present until drop")
    }
}

impl DerefMut for StorageConnection {
    fn deref_mut(&mut self) -> &mut Connection {
        self.conn
            .as_mut()
            .expect("storage connection is present until drop")
    }
}

impl Drop for StorageConnection {
    fn drop(&mut self) {
        let (Some(conn), Some(db_path)) = (self.conn.take(), self.db_path.take()) else {
            return;
        };
        if !POOLING.load(Ordering::SeqCst) || !conn.is_autocommit() {
            return;
        }
        let restored = conn
            .pragma_update(None, "foreign_keys", self.foreign_keys)
            .is_ok();
        if restored {
            pool().give_back(
                &db_path,
                Idle {
                    conn,
                    foreign_keys: self.foreign_keys,
                },
            );
        }
    }
}

/// A pooled connection to `db_path` if one is idle, otherwise a new one
/// prepared by `configure`.
pub(crate) fn connect(
    db_path: &str,
    configure: impl FnOnce(&mut Connection),
) -> StorageResult<StorageConnection> {
    let pooling = POOLING.load(Ordering::SeqCst);
    if pooling && let Some(idle) = pool().take(db_path) {
        return Ok(StorageConnection {
            conn: Some(idle.conn),
            db_path: Some(db_path.to_owned()),
            foreign_keys: idle.foreign_keys,
        });
    }
    let mut conn = crate::open_ledger(db_path).map_err(sqlite_err)?;
    configure(&mut conn);
    let foreign_keys = if pooling {
        conn.query_row("PRAGMA foreign_keys", [], |row| row.get::<_, bool>(0))
            .map_err(sqlite_err)?
    } else {
        false
    };
    Ok(StorageConnection {
        conn: Some(conn),
        db_path: pooling.then(|| db_path.to_owned()),
        foreign_keys,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as TestMutex;

    /// Pooling is process-wide: these tests must not interleave.
    static SERIAL: TestMutex<()> = TestMutex::new(());

    fn serial() -> std::sync::MutexGuard<'static, ()> {
        SERIAL
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn temp_db(name: &str) -> String {
        let path = std::env::temp_dir().join(format!(
            "ledgera-pool-{name}-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        path.to_string_lossy().into_owned()
    }

    /// Tags a connection with a temp table, which lives as long as the connection.
    fn mark(conn: &Connection) {
        conn.execute_batch("CREATE TEMP TABLE pool_marker (x)")
            .unwrap();
    }

    fn is_marked(conn: &Connection) -> bool {
        conn.query_row(
            "SELECT COUNT(*) FROM temp.sqlite_master WHERE name = 'pool_marker'",
            [],
            |row| row.get::<_, i64>(0),
        )
        .unwrap()
            == 1
    }

    #[test]
    fn reuses_a_finished_connection_only_when_pooling_is_on() {
        let _serial = serial();
        let db = temp_db("reuse");
        storage_set_connection_pooling(false);
        let conn = connect(&db, |_| {}).unwrap();
        mark(&conn);
        drop(conn);
        assert!(!is_marked(&connect(&db, |_| {}).unwrap()));

        storage_set_connection_pooling(true);
        let conn = connect(&db, |_| {}).unwrap();
        mark(&conn);
        drop(conn);
        assert!(is_marked(&connect(&db, |_| {}).unwrap()));
        storage_set_connection_pooling(false);
        let _ = std::fs::remove_file(&db);
    }

    #[test]
    fn returns_with_foreign_keys_as_opened_and_drops_open_transactions() {
        let _serial = serial();
        let db = temp_db("state");
        storage_set_connection_pooling(true);
        let conn = connect(&db, |_| {}).unwrap();
        let opened: bool = conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        mark(&conn);
        conn.pragma_update(None, "foreign_keys", !opened).unwrap();
        drop(conn);
        let conn = connect(&db, |_| {}).unwrap();
        assert!(is_marked(&conn));
        let now: bool = conn
            .query_row("PRAGMA foreign_keys", [], |row| row.get(0))
            .unwrap();
        assert_eq!(now, opened);

        conn.execute_batch("BEGIN").unwrap();
        drop(conn);
        let fresh = connect(&db, |_| {}).unwrap();
        assert!(
            !is_marked(&fresh),
            "a connection left in a transaction is closed"
        );
        assert!(fresh.is_autocommit());
        drop(fresh);
        storage_set_connection_pooling(false);
        let _ = std::fs::remove_file(&db);
    }

    #[test]
    fn keeps_idle_connections_for_the_most_recent_databases_only() {
        let _serial = serial();
        storage_set_connection_pooling(true);
        let paths: Vec<String> = (0..=MAX_DATABASES)
            .map(|i| temp_db(&format!("lru{i}")))
            .collect();
        for path in &paths {
            drop(connect(path, |_| {}).unwrap());
        }
        {
            let pool = pool();
            assert_eq!(pool.databases.len(), MAX_DATABASES);
            assert!(pool.databases.iter().all(|(path, _)| path != &paths[0]));
        }
        storage_set_connection_pooling(false);
        assert!(pool().databases.is_empty());
        for path in &paths {
            let _ = std::fs::remove_file(path);
        }
    }
}
