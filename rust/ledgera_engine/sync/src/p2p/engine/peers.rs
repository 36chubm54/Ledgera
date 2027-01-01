//! The devices this ledger is exchanged with and how far each has come.

use super::*;

impl SyncEngine {
    pub fn peer_cursor(&self, device_id: &str) -> P2pResult<i64> {
        Ok(self
            .conn
            .query_row(
                "SELECT cursor FROM sync_peers WHERE device_id = ?1",
                [device_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_err)?
            .unwrap_or(0))
    }

    /// `address` does not lead to this peer; a newer one it has got stays.
    pub(crate) fn forget_address(&self, device_id: &str, address: &str) -> P2pResult<()> {
        self.conn
            .execute(
                "UPDATE sync_peers SET address = '' WHERE device_id = ?1 AND address = ?2",
                (device_id, address),
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    /// The feed of the peer is read from its start next time.
    pub(crate) fn read_peer_again(&self, device_id: &str) -> P2pResult<()> {
        self.conn
            .execute("UPDATE sync_peers SET cursor = 0 WHERE device_id = ?1", [device_id])
            .map(|_| ())
            .map_err(sql_err)
    }

    pub fn save_peer(
        &self,
        device_id: &str,
        name: Option<&str>,
        cursor: Option<i64>,
        address: Option<&str>,
    ) -> P2pResult<()> {
        self.conn
            .execute(
                "INSERT OR IGNORE INTO sync_peers (device_id) VALUES (?1)",
                [device_id],
            )
            .map_err(sql_err)?;
        if let Some(name) = name {
            self.conn
                .execute(
                    "UPDATE sync_peers SET name = ?1 WHERE device_id = ?2",
                    (name, device_id),
                )
                .map_err(sql_err)?;
        }
        if let Some(address) = address {
            self.conn
                .execute(
                    "UPDATE sync_peers SET address = ?1 WHERE device_id = ?2",
                    (address, device_id),
                )
                .map_err(sql_err)?;
        }
        if let Some(cursor) = cursor {
            self.conn
                .execute(
                    &format!(
                        "UPDATE sync_peers SET cursor = ?1, last_sync_at = {NOW_SQL} WHERE device_id = ?2"
                    ),
                    (cursor, device_id),
                )
                .map_err(sql_err)?;
        }
        Ok(())
    }

    /// The TLS fingerprint pinned for a peer, `None` while it has never
    /// been reached over TLS.
    pub fn peer_cert(&self, device_id: &str) -> P2pResult<Option<String>> {
        Ok(self
            .conn
            .query_row(
                "SELECT cert FROM sync_peers WHERE device_id = ?1",
                [device_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(sql_err)?
            .filter(|cert| !cert.is_empty()))
    }

    /// Pin a peer's TLS fingerprint. From then on this device talks to it only
    /// over TLS with this certificate, or one the group signature vouches for.
    pub fn save_peer_cert(&self, device_id: &str, cert: &str) -> P2pResult<()> {
        self.conn
            .execute(
                "INSERT OR IGNORE INTO sync_peers (device_id) VALUES (?1)",
                [device_id],
            )
            .map_err(sql_err)?;
        self.conn
            .execute(
                "UPDATE sync_peers SET cert = ?1 WHERE device_id = ?2",
                (cert, device_id),
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    /// Ties this ledger file to the installation that syncs it. `install_id`
    /// is kept by the app outside the database (user settings), so a copy of
    /// the file opened on another computer arrives with a different one. Then
    /// the copy becomes a new device: a new device id and TLS identity, and no
    /// paired devices (the group key stayed on the original computer).
    /// Returns true when that happened. The first claim only records the id.
    pub fn claim_install(&self, install_id: &str) -> P2pResult<bool> {
        let install_id = install_id.trim();
        if install_id.is_empty() {
            return Ok(false);
        }
        self.in_tx(|engine| {
            let stored: Option<String> = engine
                .conn
                .query_row(
                    "SELECT value FROM sync_state WHERE key = 'install_id'",
                    [],
                    |row| row.get(0),
                )
                .optional()
                .map_err(sql_err)?;
            let copied = stored.as_deref().is_some_and(|stored| stored != install_id);
            if copied {
                assign_new_device_id(&engine.conn).map_err(|error| error.to_string())?;
                engine
                    .conn
                    .execute_batch(
                        "DELETE FROM sync_state WHERE key IN ('tls_cert', 'tls_key');
                         DELETE FROM sync_peers;",
                    )
                    .map_err(sql_err)?;
            }
            if copied || stored.is_none() {
                engine
                    .conn
                    .execute(
                        "INSERT OR REPLACE INTO sync_state (key, value) VALUES ('install_id', ?1)",
                        [install_id],
                    )
                    .map_err(sql_err)?;
            }
            Ok(copied)
        })
    }

    /// Whether this device has synced (or paired) with `device_id`.
    pub fn knows_peer(&self, device_id: &str) -> P2pResult<bool> {
        self.conn
            .query_row(
                "SELECT 1 FROM sync_peers WHERE device_id = ?1",
                [device_id],
                |_| Ok(()),
            )
            .optional()
            .map(|found| found.is_some())
            .map_err(sql_err)
    }

    pub fn forget_peer(&self, device_id: &str) -> P2pResult<()> {
        self.conn
            .execute("DELETE FROM sync_peers WHERE device_id = ?1", [device_id])
            .map(|_| ())
            .map_err(sql_err)
    }

    pub fn peers(&self) -> P2pResult<Vec<PeerRow>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT device_id, name, cursor, address, last_sync_at, cert, sent_lseq,
                        last_exchange_at, last_received, last_sent, last_breakdown
                 FROM sync_peers ORDER BY name",
            )
            .map_err(sql_err)?;
        stmt.query_map([], |row| {
            Ok(PeerRow {
                device_id: row.get(0)?,
                name: row.get(1)?,
                cursor: row.get(2)?,
                address: row.get(3)?,
                last_sync_at: row.get(4)?,
                cert: row.get(5)?,
                sent_lseq: row.get(6)?,
                last_exchange_at: row.get(7)?,
                last_received: row.get(8)?,
                last_sent: row.get(9)?,
                last_breakdown: row.get(10)?,
            })
        })
        .map_err(sql_err)?
        .collect::<Result<_, _>>()
        .map_err(sql_err)
    }

    /// Remember what one exchange with a peer carried, in both directions.
    pub fn save_exchange(
        &self,
        device_id: &str,
        received: &TableCounts,
        sent: &TableCounts,
    ) -> P2pResult<()> {
        let total = |counts: &TableCounts| i64::from(counts.values().sum::<u32>());
        let breakdown = json!({"received": received, "sent": sent}).to_string();
        self.conn
            .execute(
                "INSERT OR IGNORE INTO sync_peers (device_id) VALUES (?1)",
                [device_id],
            )
            .map_err(sql_err)?;
        self.conn
            .execute(
                &format!(
                    "UPDATE sync_peers SET last_exchange_at = {NOW_SQL}, last_received = ?1,
                        last_sent = ?2, last_breakdown = ?3 WHERE device_id = ?4"
                ),
                (total(received), total(sent), breakdown, device_id),
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    /// The peer holds this device's journal up to `lseq` (it pulled or
    /// accepted a push up to there).
    pub fn mark_sent(&self, device_id: &str, lseq: i64) -> P2pResult<()> {
        self.conn
            .execute(
                "UPDATE sync_peers SET sent_lseq = MAX(COALESCE(sent_lseq, 0), ?1)
                 WHERE device_id = ?2",
                (lseq, device_id),
            )
            .map(|_| ())
            .map_err(sql_err)
    }

    /// Changes of this ledger the peer does not have yet: journal entries
    /// after what it holds (except its own versions coming back) and local
    /// edits not in the journal yet. `None` while that is unknown.
    pub fn pending_for(&self, device_id: &str) -> P2pResult<Option<i64>> {
        self.pending_after(device_id, None)
    }

    /// The same while an exchange runs in which it came to `reached`: that is
    /// written down only at the end.
    pub(crate) fn pending_after(
        &self,
        device_id: &str,
        reached: Option<i64>,
    ) -> P2pResult<Option<i64>> {
        let sent: Option<i64> = self
            .conn
            .query_row(
                "SELECT sent_lseq FROM sync_peers WHERE device_id = ?1",
                [device_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(sql_err)?
            .flatten();
        let Some(sent) = sent.max(reached) else {
            return Ok(None);
        };
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM (
                    SELECT uuid FROM sync_entities WHERE lseq > ?1 AND hlc NOT LIKE ?2
                    UNION
                    SELECT uuid FROM sync_outbox WHERE synced_at IS NULL
                 )",
                (sent, format!("%-{device_id}")),
                |row| row.get(0),
            )
            .map(Some)
            .map_err(sql_err)
    }

    /// Local edits waiting to enter the journal (cheap: an index lookup).
    pub fn unsent_edits(&self) -> P2pResult<i64> {
        self.conn
            .query_row(
                "SELECT COUNT(*) FROM sync_outbox WHERE synced_at IS NULL",
                [],
                |row| row.get(0),
            )
            .map_err(sql_err)
    }
}
