//! SQLite storage of the relay. The server sees accounts, devices and opaque,
//! end-to-end encrypted changes: entity ids are HMACs and blobs are sealed with
//! the group key, which never reaches the relay.
//!
//! All SQL lives here, behind plain methods, so the store can later move to
//! Postgres without touching the HTTP layer.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;

pub type StoreResult<T> = Result<T, StoreError>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoreError {
    /// A new code was asked for too soon; retry after this many seconds.
    TooSoon(i64),
    CodeInvalid,
    CodeExpired,
    TooManyAttempts,
    DeviceLimit,
    QuotaExceeded,
    /// Too many device-to-device messages of the account wait to be taken.
    TooManyMessages,
    /// The account already has [`MAX_LEDGERS`] ledgers.
    LedgerLimit,
    /// The ledger was erased, and this device has not brought it back since.
    LedgerErased,
    NotFound,
    Sql(String),
}

/// Ledgers (profiles) one account may have. Every id leaves small rows behind
/// (cursors, expiry), which the byte quota does not count.
pub const MAX_LEDGERS: i64 = 100;
/// Devices of one account that still have to hear of an erased ledger; past
/// this the oldest news go.
pub const MAX_ERASED_NEWS: i64 = 1000;
/// Device-to-device messages of one account waiting at once, and their size:
/// pairing needs a few short ones, and all of them go out in one answer.
pub const MAX_WAITING_MESSAGES: i64 = 100;
pub const MAX_WAITING_MESSAGE_BYTES: i64 = 1024 * 1024;
/// A page of changes ends before it grows past this (a single larger change
/// still goes out on its own).
pub const MAX_PAGE_BYTES: usize = 4 * 1024 * 1024;

impl From<rusqlite::Error> for StoreError {
    fn from(error: rusqlite::Error) -> Self {
        Self::Sql(error.to_string())
    }
}

/// One encrypted entity version as a device uploads it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NewChange {
    /// Opaque entity id (HMAC of table and uuid under the group key).
    pub entity: String,
    /// Hybrid logical clock stamp; sorts as a string.
    pub hlc: String,
    #[serde(default)]
    pub deleted: bool,
    /// Sealed payload (base64), opaque to the relay.
    pub blob: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoredChange {
    pub seq: i64,
    /// Device that uploaded it.
    pub author: String,
    pub entity: String,
    pub hlc: String,
    pub deleted: bool,
    pub blob: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeviceInfo {
    pub id: String,
    pub name: String,
    pub created_at: i64,
    pub last_seen: i64,
    /// Last change this device confirmed.
    pub cursor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Message {
    pub id: i64,
    pub sender: String,
    pub body: String,
    pub created_at: i64,
}

/// Who a valid token belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Session {
    pub account_id: String,
    pub device_id: String,
}

pub struct Store {
    conn: Mutex<Connection>,
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS accounts (
    id TEXT PRIMARY KEY,
    email TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    key_backup TEXT
);
-- One row per code asked for: several may wait for the same email, and a wrong
-- code counts only against the sign-in it names.
CREATE TABLE IF NOT EXISTS logins (
    id_hash TEXT PRIMARY KEY,
    email TEXT NOT NULL,
    requester TEXT NOT NULL,
    code_hash TEXT NOT NULL,
    sent_at INTEGER NOT NULL,
    expires_at INTEGER NOT NULL,
    attempts INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS logins_email ON logins(email, requester);
-- Of relays before `logins`; its codes lived ten minutes.
DROP TABLE IF EXISTS login_codes;
CREATE TABLE IF NOT EXISTS devices (
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    id TEXT NOT NULL,
    name TEXT NOT NULL,
    token_hash TEXT NOT NULL UNIQUE,
    created_at INTEGER NOT NULL,
    last_seen INTEGER NOT NULL,
    -- Where the device joined the feed: its cursor in a ledger it has not
    -- confirmed anything of yet (see ledger_cursors).
    cursor INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (account_id, id)
);
CREATE TABLE IF NOT EXISTS access_tokens (
    token_hash TEXT PRIMARY KEY,
    account_id TEXT NOT NULL,
    device_id TEXT NOT NULL,
    expires_at INTEGER NOT NULL,
    FOREIGN KEY (account_id, device_id) REFERENCES devices(account_id, id) ON DELETE CASCADE
);
CREATE TABLE IF NOT EXISTS changes (
    seq INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    author TEXT NOT NULL,
    entity TEXT NOT NULL,
    hlc TEXT NOT NULL,
    deleted INTEGER NOT NULL,
    blob TEXT NOT NULL,
    size INTEGER NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS changes_account_seq ON changes(account_id, seq);
CREATE INDEX IF NOT EXISTS changes_created ON changes(created_at);
CREATE TABLE IF NOT EXISTS messages (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    sender TEXT NOT NULL,
    recipient TEXT NOT NULL,
    body TEXT NOT NULL,
    created_at INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS messages_recipient ON messages(account_id, recipient);
-- One account may sync several ledgers (profiles), each with its own group
-- key. The relay knows a ledger only by an opaque id the devices choose; ''
-- is the ledger of clients that name none.
CREATE TABLE IF NOT EXISTS ledger_cursors (
    account_id TEXT NOT NULL,
    device_id TEXT NOT NULL,
    ledger_id TEXT NOT NULL,
    cursor INTEGER NOT NULL,
    PRIMARY KEY (account_id, device_id, ledger_id),
    FOREIGN KEY (account_id, device_id) REFERENCES devices(account_id, id) ON DELETE CASCADE
);
-- The last change of a ledger dropped by age rather than because every device
-- had it. A device whose cursor is before it missed changes for good.
CREATE TABLE IF NOT EXISTS ledger_expiry (
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    ledger_id TEXT NOT NULL,
    seq INTEGER NOT NULL,
    PRIMARY KEY (account_id, ledger_id)
);
CREATE TABLE IF NOT EXISTS key_backups (
    account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
    ledger_id TEXT NOT NULL,
    blob TEXT NOT NULL,
    PRIMARY KEY (account_id, ledger_id)
);
-- A ledger was erased while these devices could still send it: each is refused
-- until its person turns the cloud on for that ledger again.
CREATE TABLE IF NOT EXISTS erased_ledgers (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    account_id TEXT NOT NULL,
    device_id TEXT NOT NULL,
    ledger_id TEXT NOT NULL,
    UNIQUE (account_id, device_id, ledger_id),
    FOREIGN KEY (account_id, device_id) REFERENCES devices(account_id, id) ON DELETE CASCADE
);
";

/// Brings a database made by an older relay up to date.
fn migrate(conn: &Connection) -> StoreResult<()> {
    let has_ledger: i64 = conn.query_row(
        "SELECT COUNT(*) FROM pragma_table_info('changes') WHERE name = 'ledger_id'",
        [],
        |r| r.get(0),
    )?;
    if has_ledger == 0 {
        conn.execute_batch("ALTER TABLE changes ADD COLUMN ledger_id TEXT NOT NULL DEFAULT '';")?;
    }
    conn.execute_batch(
        "CREATE INDEX IF NOT EXISTS changes_ledger_seq ON changes(account_id, ledger_id, seq);
         INSERT OR IGNORE INTO key_backups (account_id, ledger_id, blob)
             SELECT id, '', key_backup FROM accounts WHERE key_backup IS NOT NULL;
         UPDATE accounts SET key_backup = NULL WHERE key_backup IS NOT NULL;",
    )?;
    Ok(())
}

impl Store {
    pub fn open(path: &str) -> StoreResult<Self> {
        let conn = Connection::open(path)?;
        conn.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA busy_timeout = 5000;",
        )?;
        conn.execute_batch(SCHEMA)?;
        migrate(&conn)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        // A panic while holding the lock leaves SQLite itself consistent (every
        // write is one statement or a transaction), so keep serving.
        self.conn
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    // ----- login codes -------------------------------------------------

    /// Refuses a new code when `requester` (a hash of its address) was sent one
    /// for `email` less than `resend_s` ago. Somebody else asking does not count.
    pub fn check_resend(
        &self,
        email: &str,
        requester: &str,
        now: i64,
        resend_s: i64,
    ) -> StoreResult<()> {
        let sent: Option<i64> = self.conn().query_row(
            "SELECT MAX(sent_at) FROM logins WHERE email = ?1 AND requester = ?2",
            [email, requester],
            |r| r.get(0),
        )?;
        match sent.map(|sent| sent + resend_s - now) {
            Some(wait) if wait > 0 => Err(StoreError::TooSoon(wait)),
            _ => Ok(()),
        }
    }

    /// Stores a fresh code for `email` under the sign-in `id_hash`.
    pub fn start_login(
        &self,
        id_hash: &str,
        email: &str,
        requester: &str,
        code_hash: &str,
        now: i64,
        ttl_s: i64,
    ) -> StoreResult<()> {
        self.conn().execute(
            "INSERT INTO logins (id_hash, email, requester, code_hash, sent_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![id_hash, email, requester, code_hash, now, now + ttl_s],
        )?;
        Ok(())
    }

    /// Forgets a code whose mail could not be sent, so it can be asked for again at once.
    pub fn cancel_login(&self, id_hash: &str) -> StoreResult<()> {
        self.conn()
            .execute("DELETE FROM logins WHERE id_hash = ?1", [id_hash])?;
        Ok(())
    }

    /// Checks a code; a right code is used up, a wrong one counts an attempt.
    pub fn verify_login(
        &self,
        id_hash: &str,
        email: &str,
        code_hash: &str,
        now: i64,
        max_attempts: i64,
    ) -> StoreResult<()> {
        let conn = self.conn();
        let row: Option<(String, i64, i64)> = conn
            .query_row(
                "SELECT code_hash, expires_at, attempts FROM logins WHERE id_hash = ?1 AND email = ?2",
                [id_hash, email],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
            )
            .optional()?;
        let Some((stored, expires_at, attempts)) = row else {
            return Err(StoreError::CodeInvalid);
        };
        let (result, done) = if expires_at <= now {
            (Err(StoreError::CodeExpired), true)
        } else if attempts >= max_attempts {
            (Err(StoreError::TooManyAttempts), true)
        } else if constant_time_eq(stored.as_bytes(), code_hash.as_bytes()) {
            (Ok(()), true)
        } else if attempts + 1 >= max_attempts {
            (Err(StoreError::TooManyAttempts), true)
        } else {
            (Err(StoreError::CodeInvalid), false)
        };
        conn.execute(
            if done {
                "DELETE FROM logins WHERE id_hash = ?1"
            } else {
                "UPDATE logins SET attempts = attempts + 1 WHERE id_hash = ?1"
            },
            [id_hash],
        )?;
        result
    }

    // ----- accounts and devices -----------------------------------------

    pub fn account_for_email(&self, email: &str, new_id: &str, now: i64) -> StoreResult<String> {
        let conn = self.conn();
        conn.execute(
            "INSERT INTO accounts (id, email, created_at) VALUES (?1, ?2, ?3) ON CONFLICT(email) DO NOTHING",
            params![new_id, email, now],
        )?;
        Ok(
            conn.query_row("SELECT id FROM accounts WHERE email = ?1", [email], |r| {
                r.get(0)
            })?,
        )
    }

    pub fn account_email(&self, account_id: &str) -> StoreResult<String> {
        self.conn()
            .query_row(
                "SELECT email FROM accounts WHERE id = ?1",
                [account_id],
                |r| r.get(0),
            )
            .optional()?
            .ok_or(StoreError::NotFound)
    }

    /// Signs a device in. The same device signing in again gets a new token
    /// (the old one stops working) and keeps its place in the change feed.
    pub fn register_device(
        &self,
        account_id: &str,
        device_id: &str,
        name: &str,
        token_hash: &str,
        now: i64,
        max_devices: i64,
    ) -> StoreResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let others: i64 = tx.query_row(
            "SELECT COUNT(*) FROM devices WHERE account_id = ?1 AND id <> ?2",
            params![account_id, device_id],
            |r| r.get(0),
        )?;
        if others >= max_devices {
            return Err(StoreError::DeviceLimit);
        }
        // A new device starts at the end of the feed: older changes are already
        // with the other devices, which send it the whole ledger when it pairs.
        let head: i64 = tx.query_row(
            "SELECT MAX(
                 COALESCE((SELECT MAX(seq) FROM changes WHERE account_id = ?1), 0),
                 COALESCE((SELECT MAX(seq) FROM ledger_expiry WHERE account_id = ?1), 0))",
            [account_id],
            |r| r.get(0),
        )?;
        tx.execute(
            "DELETE FROM access_tokens WHERE account_id = ?1 AND device_id = ?2",
            params![account_id, device_id],
        )?;
        tx.execute(
            "INSERT INTO devices (account_id, id, name, token_hash, created_at, last_seen, cursor)
             VALUES (?1, ?2, ?3, ?4, ?5, ?5, ?6)
             ON CONFLICT(account_id, id) DO UPDATE SET name = ?3, token_hash = ?4, last_seen = ?5",
            params![account_id, device_id, name, token_hash, now, head],
        )?;
        tx.commit()?;
        Ok(())
    }

    pub fn session_for_device_token(&self, token_hash: &str) -> StoreResult<Option<Session>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT account_id, id FROM devices WHERE token_hash = ?1",
                [token_hash],
                |r| {
                    Ok(Session {
                        account_id: r.get(0)?,
                        device_id: r.get(1)?,
                    })
                },
            )
            .optional()?)
    }

    pub fn add_access_token(
        &self,
        session: &Session,
        token_hash: &str,
        expires_at: i64,
    ) -> StoreResult<()> {
        self.conn().execute(
            "INSERT INTO access_tokens (token_hash, account_id, device_id, expires_at) VALUES (?1, ?2, ?3, ?4)",
            params![token_hash, session.account_id, session.device_id, expires_at],
        )?;
        Ok(())
    }

    /// The session of a live access token; marks its device as seen.
    pub fn session_for_access_token(
        &self,
        token_hash: &str,
        now: i64,
    ) -> StoreResult<Option<Session>> {
        let conn = self.conn();
        let session = conn
            .query_row(
                "SELECT account_id, device_id FROM access_tokens WHERE token_hash = ?1 AND expires_at > ?2",
                params![token_hash, now],
                |r| Ok(Session { account_id: r.get(0)?, device_id: r.get(1)? }),
            )
            .optional()?;
        if let Some(session) = &session {
            conn.execute(
                "UPDATE devices SET last_seen = ?3 WHERE account_id = ?1 AND id = ?2 AND last_seen < ?3",
                params![session.account_id, session.device_id, now],
            )?;
        }
        Ok(session)
    }

    /// Whether the device still belongs to the account: asked again after a
    /// long poll, during which it may have been revoked.
    pub fn is_signed_in(&self, session: &Session) -> StoreResult<bool> {
        Ok(self.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM devices WHERE account_id = ?1 AND id = ?2)",
            params![session.account_id, session.device_id],
            |r| r.get(0),
        )?)
    }

    pub fn devices(&self, account_id: &str) -> StoreResult<Vec<DeviceInfo>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT id, name, created_at, last_seen, cursor FROM devices WHERE account_id = ?1 ORDER BY created_at, id",
        )?;
        let rows = stmt.query_map([account_id], |r| {
            Ok(DeviceInfo {
                id: r.get(0)?,
                name: r.get(1)?,
                created_at: r.get(2)?,
                last_seen: r.get(3)?,
                cursor: r.get(4)?,
            })
        })?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Signs a device out everywhere (its tokens stop working) and drops
    /// changes only it was still waiting for.
    pub fn remove_device(&self, account_id: &str, device_id: &str) -> StoreResult<()> {
        let removed = self.conn().execute(
            "DELETE FROM devices WHERE account_id = ?1 AND id = ?2",
            params![account_id, device_id],
        )?;
        if removed == 0 {
            return Err(StoreError::NotFound);
        }
        let ledgers: Vec<String> = {
            let conn = self.conn();
            let mut stmt =
                conn.prepare("SELECT DISTINCT ledger_id FROM changes WHERE account_id = ?1")?;
            stmt.query_map([account_id], |r| r.get(0))?
                .collect::<Result<_, _>>()?
        };
        for ledger in ledgers {
            self.purge_confirmed(account_id, &ledger)?;
        }
        Ok(())
    }

    pub fn delete_account(&self, account_id: &str) -> StoreResult<()> {
        self.conn()
            .execute("DELETE FROM accounts WHERE id = ?1", [account_id])?;
        Ok(())
    }

    pub fn set_key_backup(
        &self,
        account_id: &str,
        ledger: &str,
        blob: Option<&str>,
        quota: i64,
    ) -> StoreResult<()> {
        let incoming = blob.map_or(0, |b| b.len() as i64);
        // One lock for the check and the write, so two requests at once cannot
        // both fit into the last free bytes.
        let conn = self.conn();
        let current: i64 = conn.query_row(
            "SELECT COALESCE(
                 (SELECT LENGTH(blob) FROM key_backups WHERE account_id = ?1 AND ledger_id = ?2), 0)",
            params![account_id, ledger],
            |r| r.get(0),
        )?;
        if used_bytes(&conn, account_id)? - current + incoming > quota {
            return Err(StoreError::QuotaExceeded);
        }
        if blob.is_some() {
            check_ledger(&conn, account_id, ledger)?;
        }
        match blob {
            Some(blob) => conn.execute(
                "INSERT INTO key_backups (account_id, ledger_id, blob) VALUES (?1, ?2, ?3)
                 ON CONFLICT(account_id, ledger_id) DO UPDATE SET blob = ?3",
                params![account_id, ledger, blob],
            )?,
            None => conn.execute(
                "DELETE FROM key_backups WHERE account_id = ?1 AND ledger_id = ?2",
                params![account_id, ledger],
            )?,
        };
        Ok(())
    }

    pub fn key_backup(&self, account_id: &str, ledger: &str) -> StoreResult<Option<String>> {
        Ok(self
            .conn()
            .query_row(
                "SELECT blob FROM key_backups WHERE account_id = ?1 AND ledger_id = ?2",
                params![account_id, ledger],
                |r| r.get(0),
            )
            .optional()?)
    }

    pub fn has_key_backup(&self, account_id: &str) -> StoreResult<bool> {
        Ok(self.conn().query_row(
            "SELECT EXISTS(SELECT 1 FROM key_backups WHERE account_id = ?1)",
            [account_id],
            |r| r.get(0),
        )?)
    }

    /// The key backups of all ledgers of the account: `(ledger, blob)`.
    pub fn key_backups(&self, account_id: &str) -> StoreResult<Vec<(String, String)>> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT ledger_id, blob FROM key_backups WHERE account_id = ?1 ORDER BY ledger_id",
        )?;
        let rows = stmt.query_map([account_id], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    // ----- erasing one ledger --------------------------------------------

    /// Drops everything of `ledger`. Every device of the account is refused
    /// for it from now on, until [`Self::resume_ledger`].
    pub fn erase_ledger(&self, account_id: &str, ledger: &str) -> StoreResult<()> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        for table in ["changes", "key_backups", "ledger_cursors", "ledger_expiry"] {
            tx.execute(
                &format!("DELETE FROM {table} WHERE account_id = ?1 AND ledger_id = ?2"),
                params![account_id, ledger],
            )?;
        }
        tx.execute(
            "INSERT OR IGNORE INTO erased_ledgers (account_id, device_id, ledger_id)
             SELECT account_id, id, ?2 FROM devices WHERE account_id = ?1",
            params![account_id, ledger],
        )?;
        tx.execute(
            "DELETE FROM erased_ledgers WHERE account_id = ?1 AND id NOT IN (
                 SELECT id FROM erased_ledgers WHERE account_id = ?1 ORDER BY id DESC LIMIT ?2)",
            params![account_id, MAX_ERASED_NEWS],
        )?;
        tx.commit()?;
        Ok(())
    }

    /// The person wants `ledger` on this device in the cloud. Returns whether
    /// it had been erased: then the device starts over.
    pub fn resume_ledger(&self, session: &Session, ledger: &str) -> StoreResult<bool> {
        let removed = self.conn().execute(
            "DELETE FROM erased_ledgers WHERE account_id = ?1 AND device_id = ?2 AND ledger_id = ?3",
            params![session.account_id, session.device_id, ledger],
        )?;
        Ok(removed > 0)
    }

    pub fn check_not_erased(&self, session: &Session, ledger: &str) -> StoreResult<()> {
        not_erased(&self.conn(), &session.account_id, &session.device_id, ledger)
    }

    /// Bytes counted against the quota: waiting changes and the key backups.
    pub fn used_bytes(&self, account_id: &str) -> StoreResult<i64> {
        used_bytes(&self.conn(), account_id)
    }

    // ----- change feed --------------------------------------------------

    /// Appends a page of changes to `ledger`; returns the last sequence number.
    pub fn push_changes(
        &self,
        account_id: &str,
        author: &str,
        ledger: &str,
        changes: &[NewChange],
        now: i64,
        quota: i64,
    ) -> StoreResult<i64> {
        let incoming: i64 = changes.iter().map(change_size).sum();
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        if used_bytes(&tx, account_id)? + incoming > quota {
            return Err(StoreError::QuotaExceeded);
        }
        // Under the same lock as the write: an erase cannot slip in between.
        not_erased(&tx, account_id, author, ledger)?;
        check_ledger(&tx, account_id, ledger)?;
        let mut last = 0;
        {
            let mut stmt = tx.prepare(
                "INSERT INTO changes (account_id, ledger_id, author, entity, hlc, deleted, blob, size, created_at)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            )?;
            for change in changes {
                stmt.execute(params![
                    account_id,
                    ledger,
                    author,
                    change.entity,
                    change.hlc,
                    change.deleted,
                    change.blob,
                    change_size(change),
                    now
                ])?;
                last = tx.last_insert_rowid();
            }
        }
        // The author has its own changes; nothing to send back to it. One that
        // missed expired changes keeps its place until a pull told it so.
        let cursor = ledger_cursor(&tx, account_id, author, ledger)?;
        let missed = expired_through(&tx, account_id, ledger)? > cursor;
        let waiting: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM changes
                 WHERE account_id = ?1 AND ledger_id = ?2 AND author <> ?3 AND seq > ?4)",
            params![account_id, ledger, author, cursor],
            |r| r.get(0),
        )?;
        if !waiting && !missed {
            set_ledger_cursor(&tx, account_id, author, ledger, last)?;
        }
        tx.commit()?;
        Ok(last)
    }

    /// Changes of `ledger` after `since` from other devices, at most `limit`
    /// and about [`MAX_PAGE_BYTES`].
    /// Returns them with the cursor to ask from next (past this device's own
    /// changes too) and whether more are waiting.
    pub fn changes_since(
        &self,
        account_id: &str,
        device_id: &str,
        ledger: &str,
        since: i64,
        limit: usize,
    ) -> StoreResult<(Vec<StoredChange>, i64, bool)> {
        let conn = self.conn();
        let mut stmt = conn.prepare(
            "SELECT seq, author, entity, hlc, deleted, blob FROM changes
             WHERE account_id = ?1 AND ledger_id = ?2 AND seq > ?3 ORDER BY seq LIMIT ?4",
        )?;
        let fetch = i64::try_from(limit).unwrap_or(i64::MAX).saturating_add(1);
        let mut rows = stmt.query(params![account_id, ledger, since, fetch])?;
        let (mut theirs, mut next, mut more) = (Vec::new(), since, false);
        let (mut read, mut bytes) = (0, 0);
        while let Some(r) = rows.next()? {
            if read == limit {
                more = true;
                break;
            }
            let change = StoredChange {
                seq: r.get(0)?,
                author: r.get(1)?,
                entity: r.get(2)?,
                hlc: r.get(3)?,
                deleted: r.get(4)?,
                blob: r.get(5)?,
            };
            read += 1;
            if change.author == device_id {
                next = change.seq;
                continue;
            }
            let size = change.entity.len() + change.hlc.len() + change.blob.len();
            if !theirs.is_empty() && bytes + size > MAX_PAGE_BYTES {
                more = true;
                break;
            }
            bytes += size;
            next = change.seq;
            theirs.push(change);
        }
        Ok((theirs, next, more))
    }

    /// The last change of `ledger` that expired before this device took it, if
    /// any did after `since`. Asked after [`Self::changes_since`], so changes that
    /// expire between the two are reported rather than skipped.
    pub fn missed_through(
        &self,
        account_id: &str,
        device_id: &str,
        ledger: &str,
        since: i64,
    ) -> StoreResult<Option<i64>> {
        let conn = self.conn();
        let expired = expired_through(&conn, account_id, ledger)?;
        let taken = ledger_cursor(&conn, account_id, device_id, ledger)?.max(since);
        Ok((expired > taken).then_some(expired))
    }

    /// The device confirms it applied everything of `ledger` up to `seq`.
    pub fn ack(
        &self,
        account_id: &str,
        device_id: &str,
        ledger: &str,
        seq: i64,
    ) -> StoreResult<()> {
        {
            let conn = self.conn();
            let known: bool = conn.query_row(
                "SELECT EXISTS(SELECT 1 FROM devices WHERE account_id = ?1 AND id = ?2)",
                params![account_id, device_id],
                |r| r.get(0),
            )?;
            if known {
                check_ledger(&conn, account_id, ledger)?;
                set_ledger_cursor(&conn, account_id, device_id, ledger, seq)?;
            }
        }
        self.purge_confirmed(account_id, ledger)
    }

    /// Drops changes of `ledger` every device of the account has confirmed. A
    /// device that confirmed nothing of it yet counts from where it joined.
    fn purge_confirmed(&self, account_id: &str, ledger: &str) -> StoreResult<()> {
        let conn = self.conn();
        let floor: Option<i64> = conn.query_row(
            "SELECT MIN(COALESCE(l.cursor, d.cursor)) FROM devices d
             LEFT JOIN ledger_cursors l
               ON l.account_id = d.account_id AND l.device_id = d.id AND l.ledger_id = ?2
             WHERE d.account_id = ?1",
            params![account_id, ledger],
            |r| r.get(0),
        )?;
        // With no device left, nothing waits for these changes.
        let floor = floor.unwrap_or(i64::MAX);
        conn.execute(
            "DELETE FROM changes WHERE account_id = ?1 AND ledger_id = ?2 AND seq <= ?3",
            params![account_id, ledger, floor],
        )?;
        Ok(())
    }

    /// Housekeeping: changes past retention, dead codes, tokens and messages.
    pub fn purge_expired(
        &self,
        now: i64,
        retention_days: i64,
        message_ttl_s: i64,
    ) -> StoreResult<usize> {
        let mut guard = self.conn();
        let conn = guard.transaction()?;
        let cutoff = now - retention_days * 24 * 60 * 60;
        conn.execute(
            "INSERT INTO ledger_expiry (account_id, ledger_id, seq)
             SELECT account_id, ledger_id, MAX(seq) FROM changes WHERE created_at < ?1
             GROUP BY account_id, ledger_id
             ON CONFLICT(account_id, ledger_id) DO UPDATE SET seq = MAX(seq, excluded.seq)",
            [cutoff],
        )?;
        let mut removed = conn.execute("DELETE FROM changes WHERE created_at < ?1", [cutoff])?;
        removed += conn.execute("DELETE FROM logins WHERE expires_at <= ?1", [now])?;
        removed += conn.execute("DELETE FROM access_tokens WHERE expires_at <= ?1", [now])?;
        removed += conn.execute(
            "DELETE FROM messages WHERE created_at < ?1",
            [now - message_ttl_s],
        )?;
        conn.commit()?;
        Ok(removed)
    }

    // ----- device-to-device messages ------------------------------------

    pub fn send_message(
        &self,
        account_id: &str,
        sender: &str,
        recipient: &str,
        body: &str,
        now: i64,
        ttl_s: i64,
    ) -> StoreResult<i64> {
        let conn = self.conn();
        let known: i64 = conn.query_row(
            "SELECT COUNT(*) FROM devices WHERE account_id = ?1 AND id = ?2",
            params![account_id, recipient],
            |r| r.get(0),
        )?;
        // `*` reaches every other device of the account (a new device looking for one to pair with).
        if known == 0 && recipient != "*" {
            return Err(StoreError::NotFound);
        }
        // The hourly housekeeping is too rare for a limit on what waits now.
        conn.execute(
            "DELETE FROM messages WHERE account_id = ?1 AND created_at < ?2",
            params![account_id, now - ttl_s],
        )?;
        let (count, bytes): (i64, i64) = conn.query_row(
            "SELECT COUNT(*), COALESCE(SUM(LENGTH(CAST(body AS BLOB))), 0)
             FROM messages WHERE account_id = ?1",
            [account_id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if count >= MAX_WAITING_MESSAGES || bytes + body.len() as i64 > MAX_WAITING_MESSAGE_BYTES {
            return Err(StoreError::TooManyMessages);
        }
        conn.execute(
            "INSERT INTO messages (account_id, sender, recipient, body, created_at) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![account_id, sender, recipient, body, now],
        )?;
        Ok(conn.last_insert_rowid())
    }

    /// Messages for this device, removed as they are handed out. Messages to
    /// `*` stay until they expire, so every device sees them.
    pub fn take_messages(
        &self,
        account_id: &str,
        device_id: &str,
        since_id: i64,
    ) -> StoreResult<Vec<Message>> {
        let mut conn = self.conn();
        let tx = conn.transaction()?;
        let messages: Vec<Message> = {
            let mut stmt = tx.prepare(
                "SELECT id, sender, body, created_at FROM messages
                 WHERE account_id = ?1 AND sender <> ?2 AND (recipient = ?2 OR (recipient = '*' AND id > ?3))
                 ORDER BY id",
            )?;
            stmt.query_map(params![account_id, device_id, since_id], |r| {
                Ok(Message {
                    id: r.get(0)?,
                    sender: r.get(1)?,
                    body: r.get(2)?,
                    created_at: r.get(3)?,
                })
            })?
            .collect::<Result<_, _>>()?
        };
        tx.execute(
            "DELETE FROM messages WHERE account_id = ?1 AND recipient = ?2",
            params![account_id, device_id],
        )?;
        tx.commit()?;
        Ok(messages)
    }
}

/// Bytes counted against the quota: waiting changes and the key backups.
fn used_bytes(conn: &Connection, account_id: &str) -> StoreResult<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE((SELECT SUM(size) FROM changes WHERE account_id = ?1), 0)
              + COALESCE((SELECT SUM(LENGTH(blob)) FROM key_backups WHERE account_id = ?1), 0)",
        [account_id],
        |r| r.get(0),
    )?)
}

/// Refuses a ledger the account has not used before once it has [`MAX_LEDGERS`].
fn check_ledger(conn: &Connection, account_id: &str, ledger: &str) -> StoreResult<()> {
    if ledger.is_empty() {
        return Ok(());
    }
    let known: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM ledger_cursors WHERE account_id = ?1 AND ledger_id = ?2)
             OR EXISTS(SELECT 1 FROM changes WHERE account_id = ?1 AND ledger_id = ?2)
             OR EXISTS(SELECT 1 FROM key_backups WHERE account_id = ?1 AND ledger_id = ?2)
             OR EXISTS(SELECT 1 FROM ledger_expiry WHERE account_id = ?1 AND ledger_id = ?2)",
        params![account_id, ledger],
        |r| r.get(0),
    )?;
    if known {
        return Ok(());
    }
    let count: i64 = conn.query_row(
        "SELECT COUNT(*) FROM (
             SELECT ledger_id FROM ledger_cursors WHERE account_id = ?1
             UNION SELECT ledger_id FROM changes WHERE account_id = ?1
             UNION SELECT ledger_id FROM key_backups WHERE account_id = ?1
             UNION SELECT ledger_id FROM ledger_expiry WHERE account_id = ?1)
         WHERE ledger_id <> ''",
        [account_id],
        |r| r.get(0),
    )?;
    if count >= MAX_LEDGERS {
        return Err(StoreError::LedgerLimit);
    }
    Ok(())
}

/// The device's cursor in `ledger` (where it joined the feed, before it confirmed anything).
fn ledger_cursor(
    conn: &Connection,
    account_id: &str,
    device_id: &str,
    ledger: &str,
) -> StoreResult<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(
             (SELECT cursor FROM ledger_cursors WHERE account_id = ?1 AND device_id = ?2 AND ledger_id = ?3),
             (SELECT cursor FROM devices WHERE account_id = ?1 AND id = ?2),
             0)",
        params![account_id, device_id, ledger],
        |r| r.get(0),
    )?)
}

fn not_erased(
    conn: &Connection,
    account_id: &str,
    device_id: &str,
    ledger: &str,
) -> StoreResult<()> {
    let erased: bool = conn.query_row(
        "SELECT EXISTS(SELECT 1 FROM erased_ledgers
             WHERE account_id = ?1 AND device_id = ?2 AND ledger_id = ?3)",
        params![account_id, device_id, ledger],
        |r| r.get(0),
    )?;
    if erased {
        Err(StoreError::LedgerErased)
    } else {
        Ok(())
    }
}

/// The last change of `ledger` dropped by age, 0 when none was.
fn expired_through(conn: &Connection, account_id: &str, ledger: &str) -> StoreResult<i64> {
    Ok(conn.query_row(
        "SELECT COALESCE(
             (SELECT seq FROM ledger_expiry WHERE account_id = ?1 AND ledger_id = ?2), 0)",
        params![account_id, ledger],
        |r| r.get(0),
    )?)
}

/// Moves the device's cursor in `ledger` forward (never back).
fn set_ledger_cursor(
    conn: &Connection,
    account_id: &str,
    device_id: &str,
    ledger: &str,
    seq: i64,
) -> StoreResult<()> {
    let current = ledger_cursor(conn, account_id, device_id, ledger)?;
    conn.execute(
        "INSERT INTO ledger_cursors (account_id, device_id, ledger_id, cursor) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT(account_id, device_id, ledger_id) DO UPDATE SET cursor = MAX(cursor, ?4)",
        params![account_id, device_id, ledger, current.max(seq)],
    )?;
    Ok(())
}

fn change_size(change: &NewChange) -> i64 {
    (change.entity.len() + change.hlc.len() + change.blob.len()) as i64
}

fn constant_time_eq(left: &[u8], right: &[u8]) -> bool {
    left.len() == right.len()
        && left
            .iter()
            .zip(right)
            .fold(0_u8, |acc, (a, b)| acc | (a ^ b))
            == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(entity: &str) -> NewChange {
        NewChange {
            entity: entity.into(),
            hlc: "0000000000001-0000-a".into(),
            deleted: false,
            blob: "x".repeat(10),
        }
    }

    fn store_with_devices() -> (Store, String) {
        let store = Store::open(":memory:").unwrap();
        let account = store
            .account_for_email("me@example.com", "acc1", 0)
            .unwrap();
        store
            .register_device(&account, "laptop", "Laptop", "t1", 0, 5)
            .unwrap();
        store
            .register_device(&account, "phone", "Phone", "t2", 0, 5)
            .unwrap();
        (store, account)
    }

    #[test]
    fn waiting_messages_are_limited_in_number_and_size() {
        let (store, account) = store_with_devices();
        let send = |body: &str, now| store.send_message(&account, "laptop", "*", body, now, 600);
        for _ in 0..MAX_WAITING_MESSAGES {
            send("m", 0).unwrap();
        }
        assert_eq!(send("m", 600), Err(StoreError::TooManyMessages));
        // They expired: there is room again, up to the size.
        let big = "x".repeat(MAX_WAITING_MESSAGE_BYTES as usize / 2);
        send(&big, 601).unwrap();
        send(&big, 601).unwrap();
        assert_eq!(send("m", 601), Err(StoreError::TooManyMessages));
    }

    #[test]
    fn invented_ledgers_are_refused_past_the_limit() {
        let (store, account) = store_with_devices();
        for n in 0..MAX_LEDGERS {
            store.ack(&account, "phone", &format!("l{n}"), 1).unwrap();
        }
        assert_eq!(
            store.ack(&account, "phone", "one-more", 1),
            Err(StoreError::LedgerLimit)
        );
        assert_eq!(
            store.push_changes(&account, "phone", "one-more", &[change("e")], 0, 1 << 20),
            Err(StoreError::LedgerLimit)
        );
        assert_eq!(
            store.set_key_backup(&account, "one-more", Some("b"), 1 << 20),
            Err(StoreError::LedgerLimit)
        );
        // Known ledgers and the default one keep working.
        store.ack(&account, "phone", "l0", 2).unwrap();
        store.ack(&account, "phone", "", 2).unwrap();
    }

    #[test]
    fn a_page_ends_by_size_and_the_next_one_goes_on() {
        let (store, account) = store_with_devices();
        let big = NewChange {
            blob: "x".repeat(MAX_PAGE_BYTES / 2),
            ..change("big")
        };
        let huge = NewChange {
            blob: "x".repeat(MAX_PAGE_BYTES + 1),
            ..change("huge")
        };
        for one in [&big, &big, &huge, &big] {
            store
                .push_changes(
                    &account,
                    "laptop",
                    "",
                    std::slice::from_ref(one),
                    0,
                    1 << 30,
                )
                .unwrap();
        }
        let (mut since, mut sizes) = (0, Vec::new());
        loop {
            let (page, next, more) = store
                .changes_since(&account, "phone", "", since, 100)
                .unwrap();
            sizes.push(page.len());
            since = next;
            if !more {
                break;
            }
        }
        assert_eq!(sizes, [1, 1, 1, 1]);
        let (page, _, more) = store.changes_since(&account, "laptop", "", 0, 100).unwrap();
        assert!(page.is_empty() && !more, "own changes do not fill a page");
    }

    #[test]
    fn ledgers_of_one_account_keep_their_own_feeds_and_backups() {
        let (store, account) = store_with_devices();
        let home = store
            .push_changes(&account, "laptop", "home", &[change("h1")], 10, 1 << 20)
            .unwrap();
        let work = store
            .push_changes(
                &account,
                "laptop",
                "work",
                &[change("w1"), change("w2")],
                10,
                1 << 20,
            )
            .unwrap();
        let (seen, _, _) = store
            .changes_since(&account, "phone", "home", 0, 100)
            .unwrap();
        assert_eq!(
            seen.iter().map(|c| c.entity.as_str()).collect::<Vec<_>>(),
            ["h1"]
        );
        let (seen, _, _) = store
            .changes_since(&account, "phone", "work", 0, 100)
            .unwrap();
        assert_eq!(seen.len(), 2);
        assert!(
            store
                .changes_since(&account, "phone", "", 0, 100)
                .unwrap()
                .0
                .is_empty()
        );

        // Confirming one ledger frees only that one.
        store.ack(&account, "phone", "home", home).unwrap();
        assert!(
            store
                .changes_since(&account, "laptop", "home", 0, 100)
                .unwrap()
                .1
                == 0
        );
        assert_eq!(
            store
                .changes_since(&account, "phone", "work", 0, 100)
                .unwrap()
                .0
                .len(),
            2
        );
        store.ack(&account, "phone", "work", work).unwrap();
        assert_eq!(store.used_bytes(&account).unwrap(), 0);

        store
            .set_key_backup(&account, "home", Some("kh"), 1 << 20)
            .unwrap();
        store
            .set_key_backup(&account, "work", Some("kw"), 1 << 20)
            .unwrap();
        assert_eq!(
            store.key_backup(&account, "home").unwrap().as_deref(),
            Some("kh")
        );
        assert_eq!(store.key_backup(&account, "").unwrap(), None);
        assert_eq!(store.used_bytes(&account).unwrap(), 4);
        store
            .set_key_backup(&account, "home", None, 1 << 20)
            .unwrap();
        assert!(store.has_key_backup(&account).unwrap());
    }

    #[test]
    fn an_older_relay_database_moves_into_the_default_ledger() {
        let path = std::env::temp_dir().join(format!(
            "ledgera-relay-migrate-{}-{}.db",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos())
        ));
        let path = path.to_string_lossy().into_owned();
        {
            let conn = Connection::open(&path).unwrap();
            conn.execute_batch(
                "CREATE TABLE accounts (id TEXT PRIMARY KEY, email TEXT NOT NULL UNIQUE,
                     created_at INTEGER NOT NULL, key_backup TEXT);
                 CREATE TABLE devices (account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                     id TEXT NOT NULL, name TEXT NOT NULL, token_hash TEXT NOT NULL UNIQUE,
                     created_at INTEGER NOT NULL, last_seen INTEGER NOT NULL,
                     cursor INTEGER NOT NULL DEFAULT 0, PRIMARY KEY (account_id, id));
                 CREATE TABLE changes (seq INTEGER PRIMARY KEY AUTOINCREMENT,
                     account_id TEXT NOT NULL REFERENCES accounts(id) ON DELETE CASCADE,
                     author TEXT NOT NULL, entity TEXT NOT NULL, hlc TEXT NOT NULL,
                     deleted INTEGER NOT NULL, blob TEXT NOT NULL, size INTEGER NOT NULL,
                     created_at INTEGER NOT NULL);
                 INSERT INTO accounts VALUES ('acc', 'me@example.com', 0, 'wrapped');
                 INSERT INTO devices VALUES ('acc', 'laptop', 'Laptop', 't1', 0, 0, 1);
                 INSERT INTO devices VALUES ('acc', 'phone', 'Phone', 't2', 0, 0, 0);
                 INSERT INTO changes (account_id, author, entity, hlc, deleted, blob, size, created_at)
                     VALUES ('acc', 'laptop', 'e1', 'h', 0, 'b', 3, 0);",
            )
            .unwrap();
        }
        let store = Store::open(&path).unwrap();
        assert_eq!(
            store.key_backup("acc", "").unwrap().as_deref(),
            Some("wrapped")
        );
        let (changes, next, _) = store.changes_since("acc", "phone", "", 0, 10).unwrap();
        assert_eq!(changes.len(), 1);
        store.ack("acc", "phone", "", next).unwrap();
        assert!(
            store
                .changes_since("acc", "phone", "", 0, 10)
                .unwrap()
                .0
                .is_empty()
        );
        drop(store);
        // Opening it again changes nothing.
        let store = Store::open(&path).unwrap();
        assert_eq!(
            store.key_backup("acc", "").unwrap().as_deref(),
            Some("wrapped")
        );
        drop(store);
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn feed_skips_own_changes_and_purges_what_everyone_confirmed() {
        let (store, account) = store_with_devices();
        let last = store
            .push_changes(
                &account,
                "laptop",
                "",
                &[change("e1"), change("e2")],
                10,
                1 << 20,
            )
            .unwrap();
        let (mine, next, more) = store.changes_since(&account, "laptop", "", 0, 100).unwrap();
        assert!(mine.is_empty());
        assert_eq!(next, last);
        assert!(!more);
        let (theirs, next, _) = store.changes_since(&account, "phone", "", 0, 1).unwrap();
        assert_eq!(theirs.len(), 1);
        assert_eq!(theirs[0].entity, "e1");
        let (rest, _, more) = store.changes_since(&account, "phone", "", next, 1).unwrap();
        assert_eq!(rest[0].entity, "e2");
        assert!(!more);
        store.ack(&account, "phone", "", last).unwrap();
        assert_eq!(
            store.used_bytes(&account).unwrap(),
            0,
            "both devices have them now"
        );
    }

    #[test]
    fn quota_and_device_limit() {
        let (store, account) = store_with_devices();
        assert_eq!(
            store.push_changes(&account, "laptop", "", &[change("e1")], 0, 5),
            Err(StoreError::QuotaExceeded)
        );
        assert_eq!(
            store.register_device(&account, "tablet", "Tablet", "t3", 0, 2),
            Err(StoreError::DeviceLimit)
        );
        // The same device signing in again is not a new one.
        store
            .register_device(&account, "phone", "Phone", "t4", 0, 2)
            .unwrap();
        assert!(store.session_for_device_token("t2").unwrap().is_none());
    }

    #[test]
    fn login_codes_expire_and_count_attempts() {
        let store = Store::open(":memory:").unwrap();
        let start = |id: &str, now| store.start_login(id, "a@b", "ip", "h", now, 600).unwrap();
        let verify = |id: &str, code: &str, now| store.verify_login(id, "a@b", code, now, 3);
        start("one", 0);
        assert_eq!(
            store.check_resend("a@b", "ip", 30, 60),
            Err(StoreError::TooSoon(30))
        );
        assert_eq!(store.check_resend("a@b", "other ip", 30, 60), Ok(()));
        assert_eq!(verify("one", "bad", 1), Err(StoreError::CodeInvalid));
        assert_eq!(verify("one", "bad", 1), Err(StoreError::CodeInvalid));
        assert_eq!(verify("one", "bad", 1), Err(StoreError::TooManyAttempts));
        assert_eq!(
            verify("one", "h", 1),
            Err(StoreError::CodeInvalid),
            "the code is gone"
        );
        start("two", 100);
        assert_eq!(verify("two", "h", 800), Err(StoreError::CodeExpired));
        start("three", 900);
        assert_eq!(
            store.verify_login("three", "c@d", "h", 901, 3),
            Err(StoreError::CodeInvalid),
            "a sign-in belongs to its email"
        );
        verify("three", "h", 901).unwrap();
        assert_eq!(verify("three", "h", 902), Err(StoreError::CodeInvalid));
    }

    #[test]
    fn removing_a_device_releases_changes_only_it_waited_for() {
        let (store, account) = store_with_devices();
        store
            .push_changes(&account, "laptop", "", &[change("e1")], 0, 1 << 20)
            .unwrap();
        assert!(store.used_bytes(&account).unwrap() > 0);
        store.remove_device(&account, "phone").unwrap();
        assert_eq!(store.used_bytes(&account).unwrap(), 0);
        assert_eq!(
            store.remove_device(&account, "phone"),
            Err(StoreError::NotFound)
        );
    }

    #[test]
    fn retention_drops_old_changes() {
        let (store, account) = store_with_devices();
        store
            .push_changes(&account, "laptop", "", &[change("e1")], 0, 1 << 20)
            .unwrap();
        store.purge_expired(91 * 86_400, 90, 600).unwrap();
        assert_eq!(store.used_bytes(&account).unwrap(), 0);
    }

    #[test]
    fn a_device_learns_that_changes_expired_before_it_took_them() {
        let (store, account) = store_with_devices();
        let last = store
            .push_changes(&account, "laptop", "", &[change("e1")], 0, 1 << 20)
            .unwrap();
        let missed =
            |device: &str, since: i64| store.missed_through(&account, device, "", since).unwrap();
        assert_eq!(missed("phone", 0), None, "it can still take them");
        store.purge_expired(91 * 86_400, 90, 600).unwrap();
        assert_eq!(missed("phone", 0), Some(last));
        assert_eq!(missed("laptop", 0), None, "its own changes");
        assert_eq!(
            store.missed_through(&account, "phone", "work", 0).unwrap(),
            None,
            "another ledger"
        );

        // Sending its own changes first does not hide what it missed.
        store
            .push_changes(&account, "phone", "", &[change("e2")], 91 * 86_400, 1 << 20)
            .unwrap();
        assert_eq!(missed("phone", 0), Some(last));

        // A device that joins now gets the ledger by pairing: it missed nothing.
        store
            .register_device(&account, "tablet", "Tablet", "t3", 91 * 86_400, 5)
            .unwrap();
        assert_eq!(missed("tablet", 0), None);

        store.ack(&account, "phone", "", last).unwrap();
        assert_eq!(missed("phone", 0), None, "told once");
    }

    #[test]
    fn a_device_that_took_everything_misses_nothing_when_it_expires() {
        let (store, account) = store_with_devices();
        store
            .register_device(&account, "tablet", "Tablet", "t3", 0, 5)
            .unwrap();
        let last = store
            .push_changes(&account, "laptop", "", &[change("e1")], 0, 1 << 20)
            .unwrap();
        store.ack(&account, "phone", "", last).unwrap();
        store.purge_expired(91 * 86_400, 90, 600).unwrap();
        let missed = |device: &str| store.missed_through(&account, device, "", 0).unwrap();
        assert_eq!(missed("phone"), None);
        assert_eq!(missed("tablet"), Some(last));
    }

    #[test]
    fn messages_reach_one_device_or_all() {
        let (store, account) = store_with_devices();
        store
            .send_message(&account, "laptop", "phone", "hi", 0, 600)
            .unwrap();
        let id = store
            .send_message(&account, "phone", "*", "anyone?", 0, 600)
            .unwrap();
        assert_eq!(
            store.send_message(&account, "laptop", "ghost", "x", 0, 600),
            Err(StoreError::NotFound)
        );
        let phone = store.take_messages(&account, "phone", 0).unwrap();
        assert_eq!(
            phone.iter().map(|m| m.body.as_str()).collect::<Vec<_>>(),
            ["hi"]
        );
        assert!(
            store
                .take_messages(&account, "phone", 0)
                .unwrap()
                .is_empty()
        );
        let laptop = store.take_messages(&account, "laptop", 0).unwrap();
        assert_eq!(laptop[0].body, "anyone?");
        assert!(
            store
                .take_messages(&account, "laptop", id)
                .unwrap()
                .is_empty()
        );
    }
}
