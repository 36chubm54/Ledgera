//! The sync group: the devices that share one group key.
//!
//! This is the only place that decides who is in the group: starting one,
//! entering, entering again after the key changed, revoking a device and
//! leaving. The local network ([`crate::p2p`]) and the cloud
//! ([`crate::relay`]) only bring a key here and carry out what follows. The
//! key itself is kept by the app in secure storage; the ledger file holds only
//! fingerprints of keys and flags, never a key. See `docs/adr/0011-sync-group.md`.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard, PoisonError};

use ledgera_engine_storage::{
    AUTOMATIC_PREFIX, adopt_group_base_currency, automatic_backup_folder, export_automatic_backup,
    ledger_has_user_data, ledger_number, renew_ledger_number, set_ledger_number,
};
use rusqlite::OptionalExtension;

use crate::ErrorCode;
use crate::p2p::crypto::{self, GroupKeys, KEY_BYTES};
use crate::p2p::{P2pResult, SyncEngine, transport};
use crate::relay::position;

/// "1" while the group moved to a key this device does not have.
const LEFT_OUT_KEY: &str = "relay_left_out";
/// Fingerprints of the keys this group had before, one a line, oldest first.
const PAST_KEYS_KEY: &str = "group_past_keys";
const PAST_KEYS_LIMIT: usize = 50;
/// Fingerprints of the keys of groups this ledger left, one a line. Whoever
/// comes back already shares its rows with the group.
const LEFT_KEYS_KEY: &str = "group_left_keys";
/// The fingerprint of the key in use, for the time when it is gone.
const CURRENT_KEY_KEY: &str = "group_current_key";
/// Revoked devices the relay has not signed out yet, one id a line.
const SIGN_OUTS_KEY: &str = "group_sign_outs";
/// "1" while the cloud account has other devices.
const ACCOUNT_SHARED_KEY: &str = "group_account_shared";

/// Proof that the caller holds the lock that serialises writes to the ledger.
pub(crate) type Held<'a> = MutexGuard<'a, ()>;

/// A group key and how it came.
pub(crate) struct Entry<'a> {
    pub key: &'a [u8],
    /// The base currency this ledger takes with it, from [`Group::check_base`].
    pub base: Option<&'a str>,
    /// Swap this ledger's entries for the group's, after a backup.
    pub replace: bool,
    /// Fingerprints of the group's earlier keys, as its device told them.
    pub past: &'a [String],
    /// The device that gave the key, if one did.
    pub host: Option<&'a str>,
    /// The number of the group's ledger: every ledger in a group has the same.
    pub ledger: &'a str,
    /// How this device is called; its own main wallet is named after it when
    /// the ledgers are merged.
    pub own_name: &'a str,
}

/// Another ledger of this installation and the group it is in.
#[derive(Debug, Clone)]
pub struct OtherLedger {
    /// How the app calls it.
    pub id: String,
    pub number: String,
    /// `None` when it is in no group.
    pub group_key: Option<Vec<u8>>,
}

impl OtherLedger {
    /// Whether it is in the group `entry` leads to: two ledgers of one device
    /// in one group would take each other's changes for their own.
    fn is_of(&self, entry: &Entry<'_>) -> bool {
        let same_key = self.group_key.as_deref().is_some_and(|key| {
            key == entry.key || entry.past.contains(&crypto::key_fingerprint(key))
        });
        same_key || (!self.number.is_empty() && self.number == entry.ledger)
    }
}

/// What entering a group did.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Entered {
    /// Where the replaced entries were saved.
    pub backup: Option<String>,
    /// It was this device's own group with a new key: the ledgers already
    /// share their rows, so only the key was taken.
    pub again: bool,
    /// This device was in another group and left it: its devices are forgotten.
    pub moved: bool,
}

/// This device's membership.
pub(crate) struct Group {
    db_path: String,
    key: Mutex<Option<Vec<u8>>>,
    /// The number of this ledger, empty for one from before profiles.
    ledger: Mutex<String>,
    left_out: AtomicBool,
    others: Mutex<Vec<OtherLedger>>,
    /// The one of `others` that kept this ledger out of a group last.
    elsewhere: Mutex<Option<String>>,
}

impl Group {
    pub fn open(db_path: &str, engine: &SyncEngine, key: Option<Vec<u8>>) -> P2pResult<Self> {
        if let Some(key) = &key {
            set(engine, CURRENT_KEY_KEY, &crypto::key_fingerprint(key))?;
        }
        Ok(Self {
            db_path: db_path.to_owned(),
            key: Mutex::new(key),
            ledger: Mutex::new(ledger_number(engine.connection())?),
            left_out: AtomicBool::new(get(engine, LEFT_OUT_KEY)?.as_deref() == Some("1")),
            others: Mutex::new(Vec::new()),
            elsewhere: Mutex::new(None),
        })
    }

    fn lock_key(&self) -> MutexGuard<'_, Option<Vec<u8>>> {
        self.key.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn key(&self) -> Option<Vec<u8>> {
        self.lock_key().clone()
    }

    pub fn ledger(&self) -> String {
        self.ledger
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set_ledger(&self, number: &str) {
        number.clone_into(&mut self.ledger.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// The other ledgers of this installation, none of which may be in the
    /// same group as this one.
    pub fn know_others(&self, others: Vec<OtherLedger>) {
        *self.others.lock().unwrap_or_else(PoisonError::into_inner) = others;
    }

    fn refuse_elsewhere(&self, is_in: impl Fn(&OtherLedger) -> bool) -> P2pResult<()> {
        let others = self.others.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(other) = others.iter().find(|other| is_in(other)) else {
            return Ok(());
        };
        *self
            .elsewhere
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(other.id.clone());
        Err(ErrorCode::LedgerElsewhere
            .because("another ledger of this installation is in this group"))
    }

    /// The same check before a pairing code is spent, by the hint of the group
    /// at the other end: pairing would make that device forget the certificate
    /// of the ledger that is in the group.
    pub fn check_hint(&self, hint: &str) -> P2pResult<()> {
        self.refuse_elsewhere(|other| {
            other
                .group_key
                .as_deref()
                .and_then(|key| GroupKeys::from_group_key(key).ok())
                .is_some_and(|keys| keys.group_hint() == hint)
        })
    }

    /// Which ledger the last [`ErrorCode::LedgerElsewhere`] was about.
    pub fn elsewhere(&self) -> Option<String> {
        self.elsewhere
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn keys(&self) -> Option<GroupKeys> {
        self.lock_key()
            .as_deref()
            .and_then(|key| GroupKeys::from_group_key(key).ok())
    }

    /// The group moved to a new key without this device: it enters again.
    pub fn left_out(&self) -> bool {
        self.left_out.load(Ordering::SeqCst)
    }

    /// Fingerprints a device that enters this group is told, so that one
    /// that was in it before knows it for its own.
    pub fn past_keys(&self) -> Vec<String> {
        SyncEngine::attach(&self.db_path)
            .and_then(|engine| past_keys(&engine))
            .unwrap_or_default()
    }

    /// The group key, starting a group when this device is in none. Refused
    /// while the cloud account has other devices whose group may have this very
    /// ledger: see [`Group::start_anew`]. A ledger with a number of its own
    /// that never was in the cloud cannot be there.
    pub fn start(&self) -> P2pResult<Vec<u8>> {
        let mut key = self.lock_key();
        if let Some(key) = key.as_ref() {
            return Ok(key.clone());
        }
        let engine = SyncEngine::attach(&self.db_path)?;
        if account_shared(&engine)?
            && (self.ledger().is_empty() || position::has_announced(&engine)?)
        {
            return Err(ErrorCode::GroupExists
                .because("other devices of this account already sync: join their group"));
        }
        let new = crypto::new_group_key().to_vec();
        set(&engine, CURRENT_KEY_KEY, &crypto::key_fingerprint(&new))?;
        *key = Some(new.clone());
        Ok(new)
    }

    /// Starts a group of this device's own: the person chose that because the
    /// account's other devices are gone or have another ledger. A device the
    /// group moved on without gets a new key too; one that is in its group
    /// keeps it. The ledger gets a number where another group may have its
    /// place in the cloud.
    pub fn start_anew(&self, held: &Held<'_>) -> P2pResult<Vec<u8>> {
        let engine = SyncEngine::attach(&self.db_path)?;
        let shared = account_shared(&engine)?;
        if let Some(key) = self.key().filter(|_| !self.left_out()) {
            if shared && self.ledger().is_empty() {
                self.renumber(held)?;
            }
            return Ok(key);
        }
        position::drop_key_moves(&engine)?;
        position::send_all_again(&engine)?;
        set_past_keys(&engine, &[])?;
        self.set_left_out(&engine, held, false)?;
        let key = crypto::new_group_key().to_vec();
        set(&engine, CURRENT_KEY_KEY, &crypto::key_fingerprint(&key))?;
        *self.lock_key() = Some(key.clone());
        if shared || !self.ledger().is_empty() {
            self.renumber(held)?;
        }
        Ok(key)
    }

    /// The ledger takes the number that follows from the group key. The other
    /// devices of the group work it out when they meet one that has it.
    pub fn renumber(&self, _held: &Held<'_>) -> P2pResult<()> {
        let Some(number) = self.keys().map(|keys| keys.ledger_number()) else {
            return Ok(());
        };
        if number == self.ledger() {
            return Ok(());
        }
        let engine = SyncEngine::attach(&self.db_path)?;
        set_ledger_number(engine.connection(), &number)?;
        position::feed_changed(&engine)?;
        self.set_ledger(&number);
        Ok(())
    }

    /// Whether this ledger has the number of [`Self::renumber`].
    pub fn renumbered(&self) -> bool {
        self.keys()
            .is_some_and(|keys| keys.ledger_number() == self.ledger())
    }

    /// Whether a ledger in `local` base currency may enter a group in
    /// `group`'s, and the currency it takes for that. Known when both are:
    /// then the first launch has nothing to ask. Amounts are stored in
    /// the base currency, so an empty ledger takes the group's, and one with
    /// entries of its own is refused unless they are replaced.
    pub fn check_base(
        &self,
        local: Option<&str>,
        group: Option<&str>,
        replace: bool,
    ) -> P2pResult<Option<String>> {
        match (local, group) {
            (Some(local), Some(group)) => {
                let differ = !local.eq_ignore_ascii_case(group);
                if differ && !replace && ledger_has_user_data(&self.db_path)? {
                    transport::check_base_currency(Some(local), Some(group))?;
                }
                Ok(Some(group.to_owned()))
            }
            _ => Ok(None),
        }
    }

    /// Takes the group key another device or the recovery key gave.
    pub fn enter(&self, held: &Held<'_>, entry: &Entry<'_>) -> P2pResult<Entered> {
        if entry.key.len() != KEY_BYTES {
            return Err("group key must be 32 bytes".into());
        }
        let engine = SyncEngine::attach(&self.db_path)?;
        let current = self.key();
        // The same group: its devices remember the key this one still has, or
        // a marker signed with that key said that the group moved on.
        let same_group = current.as_deref().is_some_and(|current| {
            current == entry.key
                || entry.past.contains(&crypto::key_fingerprint(current))
                || (self.left_out() && entry.past.is_empty())
        });
        if !same_group {
            self.refuse_elsewhere(|other| other.is_of(entry))?;
        }
        let known_host = match entry.host {
            Some(host) => engine.knows_peer(host)?,
            None => false,
        };
        // Only a ledger that never was in this group has a main wallet of its own.
        let own_wallet = !same_group && !known_host && !entry.replace && {
            let left = lines(&engine, LEFT_KEYS_KEY)?;
            let came_back = left.contains(&crypto::key_fingerprint(entry.key))
                || entry.past.iter().any(|past| left.contains(past));
            // A build before this one did not remember what it left.
            let unsure = left.is_empty() && current.is_none() && engine.has_rows_of_others()?;
            !came_back && !unsure
        };
        let moved = !same_group && current.is_some();
        if moved {
            for peer in engine.peers()? {
                if entry.host != Some(peer.device_id.as_str()) {
                    engine.forget_peer(&peer.device_id)?;
                }
            }
        }
        // The devices of one group set the same wallet aside, should they all
        // move to another group one after the other.
        let origin = match current.as_deref() {
            Some(key) => Some(
                past_keys(&engine)?
                    .into_iter()
                    .next()
                    .unwrap_or_else(|| crypto::key_fingerprint(key)),
            ),
            None => lines(&engine, LEFT_KEYS_KEY)?.pop(),
        };
        let mut backup = None;
        if entry.replace {
            let path = export_automatic_backup(&self.db_path, &backup_stem(&self.db_path)?)?;
            engine.clear_for_replace()?;
            backup = Some(path);
        }
        let mut past = if entry.past.is_empty() && same_group {
            past_keys(&engine)?
        } else {
            entry.past.to_vec()
        };
        if same_group {
            self.move_key(&engine, held, entry.key, &mut past)?;
        } else {
            // Another group's key says nothing to the devices of the old one.
            position::drop_key_moves(&engine)?;
            if let Some(current) = current.as_deref() {
                remember_left(&engine, &crypto::key_fingerprint(current))?;
            }
        }
        set_past_keys(&engine, &past)?;
        if entry.ledger != self.ledger() {
            set_ledger_number(engine.connection(), entry.ledger)?;
            position::feed_changed(&engine)?;
            self.set_ledger(entry.ledger);
        }
        *self.lock_key() = Some(entry.key.to_vec());
        set(&engine, CURRENT_KEY_KEY, &crypto::key_fingerprint(entry.key))?;
        self.set_left_out(&engine, held, false)?;
        if let Some(base) = entry.base {
            // Before join_existing_group, so the system wallet's change of
            // currency gets the floor stamp and the group's version wins.
            adopt_group_base_currency(&self.db_path, base)?;
        }
        let again = !entry.replace && (same_group || known_host);
        if !again {
            let engine = SyncEngine::attach(&self.db_path)?;
            if own_wallet {
                engine.set_main_wallet_aside(entry.own_name, origin.as_deref())?;
            }
            engine.join_existing_group()?;
        }
        // What went up sealed with the old key cannot be read any more.
        position::send_all_again(&engine)?;
        Ok(Entered {
            backup,
            again,
            moved,
        })
    }

    /// Forgets a lost or given-away device and moves the group to a new key it
    /// never gets. The relay signs it out as soon as it can be reached.
    /// Returns the new key, or `None` when this device is in no group.
    pub fn revoke(&self, held: &Held<'_>, device_id: &str) -> P2pResult<Option<Vec<u8>>> {
        let engine = SyncEngine::attach(&self.db_path)?;
        if device_id == engine.device_id() {
            return Err("a device cannot revoke itself".into());
        }
        let key = self.shut_out(held, &engine, &[device_id.to_owned()])?;
        let mut waiting = lines(&engine, SIGN_OUTS_KEY)?;
        if !waiting.iter().any(|id| id == device_id) {
            waiting.push(device_id.to_owned());
            set(&engine, SIGN_OUTS_KEY, &waiting.join("\n"))?;
        }
        Ok(key)
    }

    /// The devices were revoked while another ledger was open: this one gets a
    /// new key as well. Signing them out is left to that ledger, for they may
    /// have been let in there again.
    pub fn follow_revokes(
        &self,
        held: &Held<'_>,
        device_ids: &[String],
    ) -> P2pResult<Option<Vec<u8>>> {
        self.shut_out(held, &SyncEngine::attach(&self.db_path)?, device_ids)
    }

    fn shut_out(
        &self,
        held: &Held<'_>,
        engine: &SyncEngine,
        device_ids: &[String],
    ) -> P2pResult<Option<Vec<u8>>> {
        // The group has moved on: a new key from here would only split off a
        // group of this device's own.
        if self.left_out() {
            return Err(crate::p2p::transport::key_changed());
        }
        for device_id in device_ids {
            engine.forget_peer(device_id)?;
        }
        let Some(old) = self.key() else {
            return Ok(None);
        };
        let key = crypto::new_group_key().to_vec();
        let mut past = past_keys(engine)?;
        self.move_key(engine, held, &key, &mut past)?;
        set_past_keys(engine, &past)?;
        // Nobody can use a recovery copy of the old key any more.
        crate::relay::note_dead_copy(engine, &old)?;
        set(engine, CURRENT_KEY_KEY, &crypto::key_fingerprint(&key))?;
        *self.lock_key() = Some(key.clone());
        Ok(Some(key))
    }

    /// Leaves the group: forgets its devices and its key. The ledger stays,
    /// and nothing changes for the others.
    pub fn leave(&self, _held: &Held<'_>) -> P2pResult<()> {
        self.set_ledger(&leave_stored(&SyncEngine::attach(&self.db_path)?)?);
        *self.lock_key() = None;
        self.left_out.store(false, Ordering::SeqCst);
        Ok(())
    }

    /// The ledger is again what it was before [`Group::enter`]: so is the
    /// membership, with the `key` of that time.
    pub fn go_back(&self, _held: &Held<'_>, key: Option<Vec<u8>>) -> P2pResult<()> {
        let engine = SyncEngine::attach(&self.db_path)?;
        self.set_ledger(&ledger_number(engine.connection())?);
        self.left_out.store(
            get(&engine, LEFT_OUT_KEY)?.as_deref() == Some("1"),
            Ordering::SeqCst,
        );
        *self.lock_key() = key;
        Ok(())
    }

    pub fn set_left_out(
        &self,
        engine: &SyncEngine,
        _held: &Held<'_>,
        left_out: bool,
    ) -> P2pResult<()> {
        set(engine, LEFT_OUT_KEY, if left_out { "1" } else { "0" })?;
        self.left_out.store(left_out, Ordering::SeqCst);
        Ok(())
    }

    /// The old key vouches for the new one in the cloud, so the devices still
    /// on the old one can tell a real change from a forged one.
    fn move_key(
        &self,
        engine: &SyncEngine,
        _held: &Held<'_>,
        new: &[u8],
        past: &mut Vec<String>,
    ) -> P2pResult<()> {
        if let Some(old) = self.key().filter(|old| old != new) {
            crate::relay::note_key_move(engine, &old, new)?;
            let old = crypto::key_fingerprint(&old);
            if !past.contains(&old) {
                past.push(old);
            }
        }
        Ok(())
    }
}

/// [`Group::leave`] for a ledger whose sync is off. Returns the number the
/// ledger has now.
pub(crate) fn leave_stored(engine: &SyncEngine) -> P2pResult<String> {
    if let Some(current) = get(engine, CURRENT_KEY_KEY)?.filter(|key| !key.is_empty()) {
        remember_left(engine, &current)?;
    }
    for peer in engine.peers()? {
        engine.forget_peer(&peer.device_id)?;
    }
    for key in [CURRENT_KEY_KEY, PAST_KEYS_KEY, SIGN_OUTS_KEY, ACCOUNT_SHARED_KEY] {
        set(engine, key, "")?;
    }
    set(engine, LEFT_OUT_KEY, "0")?;
    position::group_left(engine)?;
    let before = ledger_number(engine.connection())?;
    let number = renew_ledger_number(engine.connection())?;
    if number != before {
        position::feed_changed(engine)?;
    }
    Ok(number)
}

/// The revoked devices the relay still has to sign out.
pub(crate) fn waiting_sign_outs(engine: &SyncEngine) -> P2pResult<Vec<String>> {
    lines(engine, SIGN_OUTS_KEY)
}

pub(crate) fn sign_out_done(engine: &SyncEngine, device_id: &str) -> P2pResult<()> {
    let mut waiting = lines(engine, SIGN_OUTS_KEY)?;
    waiting.retain(|id| id != device_id);
    set(engine, SIGN_OUTS_KEY, &waiting.join("\n"))
}

/// This ledger now belongs to another cloud account: its devices are others.
pub(crate) fn forget_account(engine: &SyncEngine) -> P2pResult<()> {
    set(engine, SIGN_OUTS_KEY, "")?;
    set(engine, ACCOUNT_SHARED_KEY, "0")
}

pub(crate) fn account_shared(engine: &SyncEngine) -> P2pResult<bool> {
    Ok(get(engine, ACCOUNT_SHARED_KEY)?.as_deref() == Some("1"))
}

/// Whether the cloud account has devices besides this one.
pub(crate) fn note_account(engine: &SyncEngine, shared: bool) -> P2pResult<()> {
    set(engine, ACCOUNT_SHARED_KEY, if shared { "1" } else { "0" })
}

fn past_keys(engine: &SyncEngine) -> P2pResult<Vec<String>> {
    lines(engine, PAST_KEYS_KEY)
}

fn set_past_keys(engine: &SyncEngine, past: &[String]) -> P2pResult<()> {
    let kept = &past[past.len().saturating_sub(PAST_KEYS_LIMIT)..];
    set(engine, PAST_KEYS_KEY, &kept.join("\n"))
}

/// Adds the group with `current` and its earlier keys to those left.
fn remember_left(engine: &SyncEngine, current: &str) -> P2pResult<()> {
    let mut left = lines(engine, LEFT_KEYS_KEY)?;
    let mut keys = past_keys(engine)?;
    keys.retain(|key| key != current);
    left.retain(|key| key != current && !keys.contains(key));
    // The oldest key goes last: it stands for the group.
    left.push(current.to_owned());
    left.extend(keys.into_iter().rev());
    let kept = &left[left.len().saturating_sub(PAST_KEYS_LIMIT)..];
    set(engine, LEFT_KEYS_KEY, &kept.join("\n"))
}

fn lines(engine: &SyncEngine, key: &str) -> P2pResult<Vec<String>> {
    Ok(get(engine, key)?
        .unwrap_or_default()
        .lines()
        .map(str::to_owned)
        .collect())
}

fn get(engine: &SyncEngine, key: &str) -> P2pResult<Option<String>> {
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
    engine
        .connection()
        .execute(
            "INSERT OR REPLACE INTO sync_state (key, value) VALUES (?1, ?2)",
            (key, value),
        )
        .map(|_| ())
        .map_err(|error| error.to_string().into())
}

/// `backups/ledgera-before-sync-<unix s>` next to the ledger file; the
/// extension says whether the copy is protected.
fn backup_stem(db_path: &str) -> P2pResult<String> {
    let dir = automatic_backup_folder(db_path);
    std::fs::create_dir_all(&dir)
        .map_err(|error| format!("cannot create {}: {error}", dir.display()))?;
    Ok(dir
        .join(format!("{AUTOMATIC_PREFIX}{}", transport::now_s()))
        .to_string_lossy()
        .into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backup_before_replacing_goes_next_to_the_ledger() {
        let dir = std::env::temp_dir().join(format!("ledgera-backup-path-{}", std::process::id()));
        let db = dir.join("finance-test.db");
        let path = backup_stem(&db.to_string_lossy()).unwrap();
        let path = std::path::Path::new(&path);
        assert_eq!(path.parent().unwrap(), dir.join("backups"));
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("ledgera-before-sync-"));
    }

    fn group(name: &str, key: &[u8]) -> (Group, SyncEngine) {
        let dir = std::env::temp_dir().join(format!("ledgera-group-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("ledger.db").to_string_lossy().into_owned();
        ledgera_engine_storage::initialize_database(&path).unwrap();
        let engine = SyncEngine::open(&path).unwrap();
        let group = Group::open(&path, &engine, Some(key.to_vec())).unwrap();
        (group, engine)
    }

    fn enter(group: &Group, key: &[u8], past: &[String]) -> Entered {
        let lock = Mutex::new(());
        let held = lock.lock().unwrap();
        group
            .enter(
                &held,
                &Entry {
                    key,
                    base: None,
                    replace: false,
                    past,
                    host: None,
                    ledger: "",
                    own_name: "Phone",
                },
            )
            .unwrap()
    }

    fn moves(engine: &SyncEngine) -> String {
        get(engine, "relay_key_moves").unwrap().unwrap_or_default()
    }

    #[test]
    fn the_own_group_is_known_after_any_number_of_new_keys() {
        let (old, new) = (crypto::new_group_key(), crypto::new_group_key());
        let (group, engine) = group("own", &old);
        let past = [
            crypto::key_fingerprint(&old),
            crypto::key_fingerprint(&crypto::new_group_key()),
        ];
        assert!(enter(&group, &new, &past).again);
        assert_eq!(group.key().as_deref(), Some(new.as_slice()));
        assert_eq!(group.past_keys(), past);
        // It passes the news on to those still on the old key.
        assert!(moves(&engine).contains(&crypto::key_fingerprint(&new)));
    }

    #[test]
    fn a_left_out_device_can_start_over() {
        let old = crypto::new_group_key();
        let (group, engine) = group("anew", &old);
        let lock = Mutex::new(());
        let held = lock.lock().unwrap();
        assert_eq!(group.start_anew(&held).unwrap(), old);
        group.set_left_out(&engine, &held, true).unwrap();
        assert!(group.revoke(&held, "other").is_err());
        assert_ne!(group.start_anew(&held).unwrap(), old);
        assert!(!group.left_out());
        assert_eq!(moves(&engine), "");
    }

    #[test]
    fn another_group_is_not_announced_to_the_old_one() {
        let (old, new) = (crypto::new_group_key(), crypto::new_group_key());
        let (group, engine) = group("other", &old);
        assert!(!enter(&group, &new, &[]).again);
        assert_eq!(moves(&engine), "");
        assert!(group.past_keys().is_empty());
    }
}
