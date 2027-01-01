//! Pairing by one tap: a device asks another one to connect, and the person
//! allows it there.
//!
//! No code is typed. Both screens show the same short number, made from the
//! certificates of both devices and a random part from each. The asking device
//! commits to its part before it learns the other's, so a machine in the
//! middle cannot steer the two numbers to be equal (the comparison Bluetooth
//! uses). Until the person allows it, the asked device gives away nothing but
//! what [`Side`] holds.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::time::{Duration, Instant};

use super::crypto;
use crate::{ErrorCode, SyncError};

/// How long the question stays on the other screen.
pub const ASK_TTL: Duration = Duration::from_secs(60);
/// A request that never showed its number makes way for another one.
const UNSHOWN_TTL: Duration = Duration::from_secs(10);
/// How long the asking device may take to fetch the answer.
const ANSWER_TTL: Duration = Duration::from_secs(120);

/// Whose entries stay, said from the asking device.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Want {
    /// The asking device takes the ledger of the other one.
    Take,
    /// The other device takes the ledger of the asking one.
    Give,
    /// The asking device joins with the entries it has.
    Merge,
}

/// What decides which way the ledger goes; each device tells the other its own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Side {
    pub device_id: String,
    pub name: String,
    /// The ledger holds entries a person made.
    pub entries: bool,
    pub base_currency: Option<String>,
    /// The hint of its group, as in its announcements.
    pub group: Option<String>,
    /// Fingerprints of the group's key and of those it had before.
    pub key: Option<String>,
    #[serde(default)]
    pub past: Vec<String>,
    /// The group has other devices.
    #[serde(default)]
    pub peers: bool,
    /// The payload version its build reads, and the one its ledger needs (see
    /// [`super::schema::PAYLOAD_VERSION`]).
    #[serde(default = "first_version")]
    pub reads: i64,
    #[serde(default = "first_version")]
    pub needs: i64,
}

fn first_version() -> i64 {
    1
}

impl Side {
    /// The same group, which moved to a new key without this device: it needs
    /// the key and nothing else.
    pub fn left_behind_by(&self, other: &Side) -> bool {
        self.key
            .as_ref()
            .is_some_and(|key| other.past.contains(key))
    }

    pub fn same_group(&self, other: &Side) -> bool {
        self.key.is_some() && self.key == other.key
    }

    /// Which way the ledger goes when this device asks `other`, or `None`
    /// when both have entries and the person has to say.
    pub fn plan(&self, other: &Side) -> Option<Want> {
        if self.same_group(other) || self.left_behind_by(other) {
            return Some(Want::Take);
        }
        if other.left_behind_by(self) {
            return Some(Want::Give);
        }
        match (self.entries, other.entries) {
            (true, true) => None,
            (true, false) => Some(Want::Give),
            (false, true) => Some(Want::Take),
            (false, false) if self.peers && !other.peers => Some(Want::Give),
            (false, false) => Some(Want::Take),
        }
    }

    pub fn same_currency(&self, other: &Side) -> bool {
        match (&self.base_currency, &other.base_currency) {
            (Some(own), Some(theirs)) => own.eq_ignore_ascii_case(theirs),
            _ => true,
        }
    }
}

/// One device as the number sees it.
#[derive(Debug, Clone, Copy)]
pub struct Party<'a> {
    pub device_id: &'a str,
    pub cert: &'a str,
    pub nonce: &'a str,
}

/// The short number both screens show, such as `482 913`.
pub fn number(asking: Party<'_>, asked: Party<'_>, want: Want) -> String {
    let want = match want {
        Want::Take => "take",
        Want::Give => "give",
        Want::Merge => "merge",
    };
    let mut digest = Sha256::new();
    for part in [
        "ledgera-ask/v1",
        asking.device_id,
        asking.cert,
        asking.nonce,
        asked.device_id,
        asked.cert,
        asked.nonce,
        want,
    ] {
        digest.update(u64::try_from(part.len()).unwrap_or(u64::MAX).to_be_bytes());
        digest.update(part.as_bytes());
    }
    let digest = digest.finalize();
    let value = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]) % 1_000_000;
    format!("{:03} {:03}", value / 1000, value % 1000)
}

/// What the asking device sends before it learns the other's random part.
pub fn commitment(nonce: &str) -> String {
    crypto::b64e(&Sha256::digest(
        [b"ledgera-ask-commit/v1\0".as_slice(), nonce.as_bytes()].concat(),
    ))
}

pub fn new_nonce() -> String {
    crypto::b64e(&crypto::random_bytes::<16>())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// The asking device has not shown its random part yet.
    Opening,
    /// The question is on this screen.
    Shown,
    Allowed,
    Declined,
    /// The person allowed it, and then it failed here.
    Failed(ErrorCode),
    /// The asking device has what it asked for.
    Done,
}

/// A request another device made to this one.
#[derive(Debug, Clone)]
pub struct Asked {
    /// Known to the two devices only: whoever names it is the asking one.
    pub id: String,
    pub from: Side,
    pub cert: String,
    pub ip: String,
    pub want: Want,
    pub commitment: String,
    /// This device's random part.
    pub nonce: String,
    pub number: String,
    pub phase: Phase,
    pub until: Instant,
}

impl Asked {
    pub fn alive(&self) -> bool {
        Instant::now() < self.until
    }
}

/// The desk where requests of other devices wait: one at a time.
#[derive(Debug, Default)]
pub struct Desk {
    current: Option<Asked>,
    /// Devices and addresses told "no"; they may ask again once the person
    /// opens the page of nearby devices.
    declined: HashSet<String>,
}

pub fn declined() -> SyncError {
    ErrorCode::AskDeclined.because("the request was declined")
}

pub fn expired() -> SyncError {
    ErrorCode::AskExpired.because("the request has expired")
}

impl Desk {
    /// A new request, unless the person said no to this device or has another
    /// one on the screen.
    pub fn take(&mut self, asked: Asked) -> Result<(), SyncError> {
        if self.declined.contains(&asked.from.device_id) || self.declined.contains(&asked.ip) {
            return Err(declined());
        }
        let busy = self.current.as_ref().is_some_and(|current| {
            current.alive()
                && matches!(current.phase, Phase::Shown | Phase::Allowed)
                && (current.from.device_id != asked.from.device_id || current.ip != asked.ip)
        });
        if busy {
            return Err(ErrorCode::AskBusy.because("another request is being answered"));
        }
        self.current = Some(Asked {
            until: Instant::now() + UNSHOWN_TTL,
            ..asked
        });
        Ok(())
    }

    pub fn find(&mut self, id: &str) -> Result<&mut Asked, SyncError> {
        self.current
            .as_mut()
            .filter(|asked| asked.id == id && asked.alive())
            .ok_or_else(expired)
    }

    /// The asking device shows its random part: the question goes on the screen.
    pub fn show(&mut self, id: &str, nonce: &str, own: (&str, &str)) -> Result<(), SyncError> {
        let asked = self.find(id)?;
        if asked.phase != Phase::Opening || commitment(nonce) != asked.commitment {
            self.current = None;
            return Err("the request does not match what was announced".into());
        }
        asked.number = number(
            Party {
                device_id: &asked.from.device_id,
                cert: &asked.cert,
                nonce,
            },
            Party {
                device_id: own.0,
                cert: own.1,
                nonce: &asked.nonce,
            },
            asked.want,
        );
        asked.phase = Phase::Shown;
        asked.until = Instant::now() + ASK_TTL;
        Ok(())
    }

    /// The request on the screen now.
    pub fn shown(&self) -> Option<&Asked> {
        self.current
            .as_ref()
            .filter(|asked| asked.phase == Phase::Shown && asked.alive())
    }

    /// The person answered.
    pub fn answer(&mut self, id: &str, allow: bool) -> Result<Asked, SyncError> {
        let asked = self.find(id)?;
        if asked.phase != Phase::Shown {
            return Err(expired());
        }
        asked.until = Instant::now() + ANSWER_TTL;
        asked.phase = if allow {
            Phase::Allowed
        } else {
            Phase::Declined
        };
        let asked = asked.clone();
        if !allow {
            self.declined.insert(asked.from.device_id.clone());
            self.declined.insert(asked.ip.clone());
        }
        Ok(asked)
    }

    pub fn set_phase(&mut self, id: &str, phase: Phase) {
        if let Ok(asked) = self.find(id) {
            asked.phase = phase;
        }
    }

    /// The asking device changed its mind.
    pub fn withdraw(&mut self, id: &str) {
        self.current.take_if(|asked| {
            asked.id == id && matches!(asked.phase, Phase::Opening | Phase::Shown)
        });
    }

    /// The person looks for devices: those told "no" may ask again.
    pub fn forgive(&mut self) {
        self.declined.clear();
    }

    pub fn clear(&mut self) {
        self.current = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn side(entries: bool, key: Option<&str>, past: &[&str], peers: bool) -> Side {
        Side {
            entries,
            key: key.map(str::to_owned),
            past: past.iter().map(|&key| key.to_owned()).collect(),
            peers,
            ..Side::default()
        }
    }

    #[test]
    fn the_ledger_goes_to_the_device_without_one() {
        let (empty, full) = (side(false, None, &[], false), side(true, None, &[], false));
        assert_eq!(empty.plan(&full), Some(Want::Take));
        assert_eq!(full.plan(&empty), Some(Want::Give));
        assert_eq!(full.plan(&full), None);
        assert_eq!(empty.plan(&empty), Some(Want::Take));
        let grouped = side(false, Some("a"), &[], true);
        assert_eq!(grouped.plan(&empty), Some(Want::Give));
        assert_eq!(empty.plan(&grouped), Some(Want::Take));
    }

    #[test]
    fn a_build_that_does_not_say_what_it_reads_is_an_old_one() {
        let mut told = serde_json::to_value(side(true, None, &[], false)).unwrap();
        for field in ["reads", "needs"] {
            told.as_object_mut().unwrap().remove(field);
        }
        let old: Side = serde_json::from_value(told).unwrap();
        assert_eq!((old.reads, old.needs), (1, 1));
    }

    #[test]
    fn a_device_left_behind_by_its_group_only_needs_the_key() {
        let old = side(true, Some("old"), &[], true);
        let new = side(true, Some("new"), &["old"], true);
        assert_eq!(old.plan(&new), Some(Want::Take));
        assert_eq!(new.plan(&old), Some(Want::Give));
        assert!(!new.left_behind_by(&old));
    }

    #[test]
    fn the_number_tells_a_machine_in_the_middle() {
        let party = |device_id, cert, nonce| Party {
            device_id,
            cert,
            nonce,
        };
        let honest = number(party("a", "A", "1"), party("b", "B", "2"), Want::Take);
        assert_eq!(honest.len(), 7);
        for other in [
            number(party("a", "M", "1"), party("b", "B", "2"), Want::Take),
            number(party("a", "A", "1"), party("b", "M", "2"), Want::Take),
            number(party("a", "A", "1"), party("b", "B", "2"), Want::Give),
        ] {
            assert_ne!(honest, other);
        }
    }

    fn asked(id: &str, device: &str, nonce: &str) -> Asked {
        Asked {
            id: id.to_owned(),
            from: Side {
                device_id: device.to_owned(),
                ..Side::default()
            },
            cert: "cert".to_owned(),
            ip: format!("ip-of-{device}"),
            want: Want::Take,
            commitment: commitment(nonce),
            nonce: "own".to_owned(),
            number: String::new(),
            phase: Phase::Opening,
            until: Instant::now(),
        }
    }

    #[test]
    fn one_question_at_a_time_and_a_no_lasts() {
        let mut desk = Desk::default();
        desk.take(asked("1", "phone", "n")).unwrap();
        assert!(desk.shown().is_none());
        desk.show("1", "n", ("me", "own-cert")).unwrap();
        assert_eq!(desk.shown().unwrap().number.len(), 7);
        let busy = desk.take(asked("2", "tablet", "n")).unwrap_err();
        assert_eq!(busy.code, ErrorCode::AskBusy);
        desk.answer("1", false).unwrap();
        assert!(desk.shown().is_none());
        let again = desk.take(asked("3", "phone", "n")).unwrap_err();
        assert_eq!(again.code, ErrorCode::AskDeclined);
        desk.take(asked("4", "tablet", "n")).unwrap();
        desk.forgive();
        desk.take(asked("5", "phone", "n")).unwrap();
    }

    #[test]
    fn a_random_part_chosen_afterwards_is_refused() {
        let mut desk = Desk::default();
        desk.take(asked("1", "phone", "n")).unwrap();
        assert!(desk.show("1", "other", ("me", "own-cert")).is_err());
        assert!(desk.shown().is_none());
        assert!(desk.answer("1", true).is_err());
    }
}
