//! What a ledger knows about itself besides its entries: its number, its name
//! and the device it belongs to. All of it lies in `schema_meta`, so it comes
//! along with the file and is not part of a backup or of sync.
//!
//! The **number** keeps the ledgers of one person apart where their devices
//! meet. A ledger from before profiles has none, for ever; a new one gets a
//! random number, and a ledger that joins a sync group takes the group's.

use rusqlite::{Connection, OptionalExtension};

use crate::sync_metadata::{new_random_id, sync_metadata_enabled};
use crate::{StorageResult, open_ledger, sqlite_err, storage_release_ledger, write_unit};

const NUMBER_KEY: &str = "ledger_id";
const NAME_KEY: &str = "profile_name";
/// Until sync is switched on here, and `sync_state` takes them over.
pub(crate) const DEVICE_KEY: &str = "sync_device_id";
pub(crate) const INSTALL_KEY: &str = "sync_install_id";

/// Which device writes into a ledger. It is one for all ledgers of an
/// installation: the cloud knows the device, not each of its ledgers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceIdentity {
    pub device_id: String,
    /// Kept outside the ledgers too: tells a copied file from the original.
    pub install_id: String,
}

/// The number of the ledger, empty for one from before profiles.
pub fn ledger_number(conn: &Connection) -> StorageResult<String> {
    Ok(read(conn, NUMBER_KEY)?.unwrap_or_default())
}

pub fn set_ledger_number(conn: &Connection, number: &str) -> StorageResult<()> {
    if number.is_empty() {
        return conn
            .execute("DELETE FROM schema_meta WHERE key = ?1", [NUMBER_KEY])
            .map(drop)
            .map_err(sqlite_err);
    }
    if !is_number(number) {
        return Err("the number of the ledger is damaged".to_owned());
    }
    write(conn, NUMBER_KEY, number)
}

/// The ledger left its group: a number of its own again, so that it is not
/// taken for the one its former group shares. One without a number keeps none.
pub fn renew_ledger_number(conn: &Connection) -> StorageResult<String> {
    if !ledger_number(conn)?.is_empty() {
        set_ledger_number(conn, &new_random_id(conn)?)?;
    }
    ledger_number(conn)
}

/// What the relay accepts as well.
fn is_number(text: &str) -> bool {
    let known = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_';
    text.len() <= 64 && text.bytes().all(known)
}

/// The name of the profile as the ledger remembers it; `None` when it has none.
pub fn ledger_name(db_path: &str) -> StorageResult<Option<String>> {
    let conn = open_ledger(db_path).map_err(sqlite_err)?;
    Ok(read(&conn, NAME_KEY)?.filter(|name| !name.is_empty()))
}

pub fn set_ledger_name(db_path: &str, name: &str) -> StorageResult<()> {
    write_unit::write(db_path, |tx| write(tx, NAME_KEY, name))?;
    // It may be a profile nobody has open: leave no idle connection to its file.
    storage_release_ledger(db_path);
    Ok(())
}

/// The identity a new ledger of this installation shares with the one at
/// `db_path`. When sync never ran there, an identity is set aside in it for
/// the day it does.
pub fn device_identity(db_path: &str, install_id: &str) -> StorageResult<DeviceIdentity> {
    // Mostly only a look: it must not wait for a writer, nor fail in an archived ledger.
    let conn = open_ledger(db_path).map_err(sqlite_err)?;
    match known_device(&conn, install_id)? {
        KnownDevice::Here(identity) => return Ok(identity),
        // A file copied from another computer gets its new identity from sync.
        KnownDevice::Elsewhere => return new_identity(&conn, install_id),
        KnownDevice::None => drop(conn),
    }
    let committed = write_unit::write(db_path, |tx| {
        // Sync may have been switched on since.
        match known_device(tx, install_id)? {
            KnownDevice::Here(identity) => Ok(identity),
            KnownDevice::Elsewhere => new_identity(tx, install_id),
            KnownDevice::None => {
                let identity = new_identity(tx, install_id)?;
                set_aside(tx, &identity)?;
                Ok(identity)
            }
        }
    })?;
    Ok(committed.value)
}

enum KnownDevice {
    Here(DeviceIdentity),
    /// The file belongs to another installation.
    Elsewhere,
    None,
}

fn known_device(conn: &Connection, install_id: &str) -> StorageResult<KnownDevice> {
    let (device_id, bound_to) = if sync_metadata_enabled(conn)? {
        let state = |key: &str| {
            conn.query_row(
                "SELECT value FROM sync_state WHERE key = ?1",
                [key],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(sqlite_err)
        };
        (state("device_id")?, state("install_id")?)
    } else {
        (read(conn, DEVICE_KEY)?, read(conn, INSTALL_KEY)?)
    };
    if bound_to.is_some_and(|bound_to| bound_to != install_id) {
        return Ok(KnownDevice::Elsewhere);
    }
    Ok(device_id.map_or(KnownDevice::None, |device_id| {
        KnownDevice::Here(DeviceIdentity {
            device_id,
            install_id: install_id.to_owned(),
        })
    }))
}

fn new_identity(conn: &Connection, install_id: &str) -> StorageResult<DeviceIdentity> {
    Ok(DeviceIdentity {
        device_id: new_random_id(conn)?,
        install_id: install_id.to_owned(),
    })
}

/// Give a ledger that was just created its number, its name and its device.
pub fn describe_new_ledger(
    db_path: &str,
    name: &str,
    identity: &DeviceIdentity,
) -> StorageResult<()> {
    write_unit::write(db_path, |tx| {
        set_ledger_number(tx, &new_random_id(tx)?)?;
        write(tx, NAME_KEY, name)?;
        set_aside(tx, identity)
    })
    .map(drop)
}

fn set_aside(conn: &Connection, identity: &DeviceIdentity) -> StorageResult<()> {
    write(conn, DEVICE_KEY, &identity.device_id)?;
    write(conn, INSTALL_KEY, &identity.install_id)
}

/// `None` also for a ledger so old that it has no such table yet.
pub(crate) fn read(conn: &Connection, key: &str) -> StorageResult<Option<String>> {
    let known: bool = conn
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = 'schema_meta')",
            [],
            |row| row.get(0),
        )
        .map_err(sqlite_err)?;
    if !known {
        return Ok(None);
    }
    conn.query_row(
        "SELECT value FROM schema_meta WHERE key = ?1",
        [key],
        |row| row.get(0),
    )
    .optional()
    .map_err(sqlite_err)
}

pub(crate) fn write(conn: &Connection, key: &str, value: &str) -> StorageResult<()> {
    conn.execute(
        "INSERT INTO schema_meta (key, value) VALUES (?1, ?2)
         ON CONFLICT(key) DO UPDATE SET value = excluded.value",
        (key, value),
    )
    .map(drop)
    .map_err(sqlite_err)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sync_metadata::{ensure_sync_metadata, local_device_id};
    use crate::test_support::temp_test_path;

    fn ledger(name: &str) -> String {
        let path = temp_test_path(name, "db").to_str().unwrap().to_owned();
        crate::initialize_database(&path).unwrap();
        path
    }

    fn device_after_sync_is_on(path: &str) -> String {
        let mut conn = open_ledger(path).unwrap();
        ensure_sync_metadata(&mut conn).unwrap();
        local_device_id(&conn).unwrap().unwrap()
    }

    #[test]
    fn ledgers_of_one_installation_are_one_device_whichever_syncs_first() {
        let (first, second) = (ledger("identity_first"), ledger("identity_second"));
        let identity = device_identity(&first, "install").unwrap();
        assert_eq!(device_identity(&first, "install").unwrap(), identity);
        describe_new_ledger(&second, "Spain", &identity).unwrap();
        assert_eq!(device_after_sync_is_on(&second), identity.device_id);
        assert_eq!(device_after_sync_is_on(&first), identity.device_id);
        // Sync is on now: the same answer from the other table.
        assert_eq!(device_identity(&first, "install").unwrap(), identity);
        let install: String = open_ledger(&second)
            .unwrap()
            .query_row(
                "SELECT value FROM sync_state WHERE key = 'install_id'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(install, "install");
    }

    #[test]
    fn a_ledger_copied_from_another_computer_does_not_pass_its_device_on() {
        let first = ledger("identity_copied");
        let identity = device_identity(&first, "there").unwrap();
        let here = device_identity(&first, "here").unwrap();
        assert_ne!(here.device_id, identity.device_id);
        assert_eq!(device_identity(&first, "there").unwrap(), identity);
    }

    #[test]
    fn an_archived_ledger_tells_its_device_and_takes_no_name() {
        let path = ledger("identity_view_only");
        let identity = device_identity(&path, "install").unwrap();
        crate::ledger_access::set_view_only(&path, true);
        assert_eq!(device_identity(&path, "install").unwrap(), identity);
        assert!(set_ledger_name(&path, "Spain").is_err());
        crate::ledger_access::set_view_only(&path, false);
        set_ledger_name(&path, "Spain").unwrap();
        assert_eq!(ledger_name(&path).unwrap().as_deref(), Some("Spain"));
    }

    #[test]
    fn only_a_new_ledger_has_a_number() {
        let (old, new) = (ledger("identity_old"), ledger("identity_new"));
        let number = |path: &str| ledger_number(&open_ledger(path).unwrap()).unwrap();
        let identity = device_identity(&old, "install").unwrap();
        describe_new_ledger(&new, "Spain", &identity).unwrap();
        assert_eq!(number(&old), "");
        assert_eq!(number(&new).len(), 36);
        assert_eq!(ledger_name(&new).unwrap().as_deref(), Some("Spain"));
        assert_eq!(ledger_name(&old).unwrap(), None);
        let conn = open_ledger(&new).unwrap();
        assert!(set_ledger_number(&conn, "../x").is_err());
        set_ledger_number(&conn, "").unwrap();
        assert_eq!(number(&new), "");
    }
}
