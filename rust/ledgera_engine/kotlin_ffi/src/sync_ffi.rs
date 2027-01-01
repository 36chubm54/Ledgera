//! UniFFI surface of peer-to-peer sync (`ledgera_engine_sync::p2p`).
//!
//! Sync runs as one background service per process for the engine's ledger.
//! The group key never touches SQLite: Kotlin keeps it in secure storage,
//! passes it to `sync_start`, and stores the key returned by pairing.

use std::fmt;

use ledgera_engine_sync::{ErrorCode as SyncErrorCode, OtherLedger, SyncError, p2p, relay};

use crate::LedgeraEngine;

#[derive(uniffi::Record)]
pub struct SyncStartRequest {
    pub device_name: String,
    /// 0 = default port (53319), falling back to a free one.
    pub port: i64,
    pub discovery: bool,
    pub group_key: Option<String>,
    /// Exchange on its own after edits and when a peer has news.
    pub auto_sync: bool,
    /// This installation's id from the app's settings: a ledger file copied
    /// from another computer then syncs as a new device. `None` skips the check.
    pub install_id: Option<String>,
}

#[derive(uniffi::Record)]
pub struct SyncStatusDto {
    pub running: bool,
    pub device_id: String,
    pub device_name: String,
    pub port: i64,
    pub paired: bool,
    pub pairing_open: bool,
    pub pairing_expires_in_s: i64,
    pub discovery_active: bool,
    pub last_error: Option<SyncErrorCode>,
    pub changes_received: i64,
    /// Short TLS fingerprint of this device (`7F3A-91C2`), to compare by eye.
    pub fingerprint: String,
    pub auto_sync: bool,
    /// An exchange with a peer is running right now.
    pub syncing: bool,
    /// Changes a peer still has for this device in that exchange; 0 = unknown.
    pub syncing_left: i64,
    /// Unix time (s) of the last successful exchange; 0 = none yet.
    pub last_sync_s: i64,
    /// The number of the ledger, empty for one from before profiles.
    pub ledger: String,
    pub base_currency: Option<String>,
    /// Received changes not applied yet.
    pub pending_changes: i64,
    /// Of those, held back because the sending device's clock is a day ahead.
    pub pending_clock_ahead: i64,
}

#[derive(uniffi::Record)]
pub struct SyncPairingDto {
    pub code: String,
    pub expires_in_s: i64,
    pub group_key: String,
    /// Short TLS fingerprint of this device (`7F3A-91C2`), shown next to the code.
    pub fingerprint: String,
}

#[derive(uniffi::Record)]
pub struct SyncJoinResultDto {
    pub group_key: String,
    pub peer_device_id: String,
    pub peer_name: String,
    pub received: i64,
    /// Short TLS fingerprint of the peer; must match the one it showed. Empty for an older build.
    pub peer_fingerprint: String,
    /// Backup of the entries the group's data replaced (`sync_join_replacing`).
    pub backup_path: Option<String>,
    /// Paired, but the first exchange broke off; a later one brings the entries.
    pub unfinished: bool,
}

#[derive(uniffi::Record)]
pub struct SyncNearbyDeviceDto {
    pub device_id: String,
    pub name: String,
    pub address: String,
    pub same_group: bool,
    pub pairing_open: bool,
    /// Its build pairs with one tap (`sync_ask_look`); otherwise only by code.
    pub asks: bool,
}

/// Which way the ledger goes, seen from the device that asks.
#[derive(Clone, Copy, uniffi::Enum)]
pub enum SyncAskWant {
    Take,
    Give,
    Merge,
}

impl From<p2p::ask::Want> for SyncAskWant {
    fn from(want: p2p::ask::Want) -> Self {
        match want {
            p2p::ask::Want::Take => Self::Take,
            p2p::ask::Want::Give => Self::Give,
            p2p::ask::Want::Merge => Self::Merge,
        }
    }
}

impl From<SyncAskWant> for p2p::ask::Want {
    fn from(want: SyncAskWant) -> Self {
        match want {
            SyncAskWant::Take => Self::Take,
            SyncAskWant::Give => Self::Give,
            SyncAskWant::Merge => Self::Merge,
        }
    }
}

/// What a person has to know before asking a device.
#[derive(uniffi::Record)]
pub struct SyncAskLookDto {
    pub device_id: String,
    pub name: String,
    /// `None` when both devices have entries: the person says.
    pub want: Option<SyncAskWant>,
    pub can_merge: bool,
    pub key_only: bool,
    /// Devices this one leaves by taking the other's ledger or merging.
    pub leaves: Vec<String>,
}

#[derive(uniffi::Record)]
pub struct SyncAskStartedDto {
    /// Both screens show it (`482 913`), to compare by eye.
    pub number: String,
    pub expires_in_s: i64,
}

#[derive(uniffi::Enum)]
pub enum SyncAskProgressDto {
    Waiting { seconds_left: i64 },
    Allowed,
    Declined,
    Expired,
}

/// A whole ledger is on its way to this device or from it.
#[derive(uniffi::Record)]
pub struct SyncLoadingDto {
    /// Counted by changes; `None` while their number is unknown.
    pub percent: Option<i64>,
}

/// The question another device put on this screen.
#[derive(uniffi::Record)]
pub struct SyncAskedDto {
    pub id: String,
    pub name: String,
    pub number: String,
    pub want: SyncAskWant,
    pub expires_in_s: i64,
    /// The entries here make way for the other's, after a backup.
    pub replaces: bool,
    pub key_only: bool,
    pub leaves: Vec<String>,
}

/// Changes of one table in an exchange (`records`, `wallets`, ...).
#[derive(uniffi::Record)]
pub struct SyncTableCountDto {
    pub table_name: String,
    pub count: i64,
}

#[derive(uniffi::Record)]
pub struct SyncPeerDto {
    pub device_id: String,
    pub name: String,
    pub address: String,
    pub last_sync_at: Option<String>,
    pub online: bool,
    /// `direct`, `inbound` (only the peer can connect: a guest behind NAT) or `offline`.
    pub reach: String,
    /// Changes of this ledger the peer does not have yet; `None` while unknown.
    pub pending: Option<i64>,
    pub last_exchange_at: Option<String>,
    pub last_received: i64,
    pub last_sent: i64,
    pub last_received_by_table: Vec<SyncTableCountDto>,
    pub last_sent_by_table: Vec<SyncTableCountDto>,
}

#[derive(uniffi::Record)]
pub struct SyncPeerResultDto {
    pub device_id: String,
    pub name: String,
    pub received: i64,
    pub sent: i64,
    pub received_by_table: Vec<SyncTableCountDto>,
    pub sent_by_table: Vec<SyncTableCountDto>,
    pub error: Option<SyncErrorCode>,
    /// The peer cannot be reached from here but connects by itself: not an error.
    pub waits_for_peer: bool,
}

/// Outcome of "Restore all mine".
#[derive(uniffi::Record)]
pub struct SyncRestoreAllDto {
    pub restored: i64,
    /// Referring to entries deleted since: they stay in the list.
    pub failed: i64,
}

/// An edit of this device that a later version from a peer replaced.
#[derive(uniffi::Record)]
pub struct SyncConflictDto {
    pub id: i64,
    pub table_name: String,
    pub uuid: String,
    pub lost_hlc: String,
    pub won_hlc: String,
    pub recorded_at: String,
    /// Device id and name (empty when unknown) of the replacing version's author.
    pub won_by: String,
    pub won_by_name: String,
    pub lost_label: String,
    /// `None` when the entry was deleted.
    pub won_label: Option<String>,
}

/// Another ledger of this installation: joining the group it is in answers
/// `LedgerElsewhere`.
#[derive(uniffi::Record)]
pub struct OtherLedgerDto {
    pub profile_id: String,
    pub ledger: String,
    /// `None` when it is in no group.
    pub group_key: Option<String>,
}

pub(crate) fn other_ledgers(others: Vec<OtherLedgerDto>) -> Vec<OtherLedger> {
    others
        .into_iter()
        .map(|other| OtherLedger {
            id: other.profile_id,
            number: other.ledger,
            group_key: other
                .group_key
                .and_then(|key| p2p::crypto::b64d(&key).ok()),
        })
        .collect()
}

fn count(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn table_counts(counts: p2p::TableCounts) -> Vec<SyncTableCountDto> {
    counts
        .into_iter()
        .map(|(table_name, count)| SyncTableCountDto {
            table_name,
            count: i64::from(count),
        })
        .collect()
}

fn join_result_dto(result: p2p::JoinResult) -> SyncJoinResultDto {
    SyncJoinResultDto {
        group_key: result.group_key,
        peer_device_id: result.peer_device_id,
        peer_name: result.peer_name,
        received: count(result.received),
        peer_fingerprint: result.peer_fingerprint,
        backup_path: result.backup,
        unfinished: result.unfinished,
    }
}

fn peer_result_dto(result: p2p::PeerSyncResult) -> SyncPeerResultDto {
    SyncPeerResultDto {
        device_id: result.device_id,
        name: result.name,
        received: count(result.received),
        sent: count(result.sent),
        received_by_table: table_counts(result.received_by_table),
        sent_by_table: table_counts(result.sent_by_table),
        error: result.error.map(|error| error.code),
        waits_for_peer: result.waits_for_peer,
    }
}

fn status_dto(status: p2p::P2pStatus) -> SyncStatusDto {
    SyncStatusDto {
        running: status.running,
        device_id: status.device_id,
        device_name: status.device_name,
        port: i64::from(status.port),
        paired: status.paired,
        pairing_open: status.pairing_open,
        pairing_expires_in_s: count(status.pairing_expires_in_s),
        discovery_active: status.discovery_active,
        last_error: status.last_error.map(|error| error.code),
        changes_received: count(status.changes_received),
        fingerprint: p2p::tls::short_fingerprint(&status.cert_fingerprint),
        auto_sync: status.auto_sync,
        syncing: status.syncing,
        syncing_left: count(status.syncing_left),
        last_sync_s: status.last_sync_s,
        ledger: status.ledger,
        base_currency: status.base_currency,
        pending_changes: count(status.pending_changes),
        pending_clock_ahead: count(status.pending_clock_ahead),
    }
}

#[uniffi::export]
impl LedgeraEngine {
    pub fn sync_start(&self, request: SyncStartRequest) -> Result<SyncStatusDto, SyncFailure> {
        let name = request.device_name.trim();
        if name.is_empty() {
            return Err(SyncError::from("device name is required").into());
        }
        let port = match request.port {
            0 => p2p::transport::DEFAULT_PORT,
            value => u16::try_from(value).map_err(|_| SyncError::from("invalid sync port"))?,
        };
        p2p::start(p2p::P2pConfig {
            port,
            discovery: request.discovery,
            group_key: request.group_key,
            auto_sync: request.auto_sync,
            install_id: request.install_id,
            ..p2p::P2pConfig::new(&self.db_path, name)
        })
        .map(status_dto)
        .map_err(SyncFailure::from)
    }

    /// Turn automatic exchanges on or off without restarting sync.
    pub fn sync_set_auto(&self, enabled: bool) -> Result<(), SyncFailure> {
        p2p::set_auto_sync(enabled).map_err(SyncFailure::from)
    }

    /// The app is in front of the person again: look for the devices and exchange now.
    pub fn sync_wake(&self) {
        p2p::wake();
    }

    pub fn sync_stop(&self) {
        p2p::stop();
    }

    pub fn sync_status(&self) -> Option<SyncStatusDto> {
        p2p::status().map(status_dto)
    }

    pub fn sync_open_pairing(&self) -> Result<SyncPairingDto, SyncFailure> {
        p2p::open_pairing()
            .map(|pairing| SyncPairingDto {
                code: pairing.code,
                expires_in_s: count(pairing.expires_in_s),
                group_key: pairing.group_key,
                fingerprint: pairing.fingerprint,
            })
            .map_err(SyncFailure::from)
    }

    pub fn sync_close_pairing(&self) -> Result<(), SyncFailure> {
        p2p::close_pairing().map_err(SyncFailure::from)
    }

    pub fn sync_join(
        &self,
        address: String,
        code: String,
    ) -> Result<SyncJoinResultDto, SyncFailure> {
        // An empty code connects to an already paired device at this address.
        if address.trim().is_empty() {
            return Err(SyncFailure::from(
                SyncErrorCode::AddressRequired.because("device address is required"),
            ));
        }
        p2p::join(address.trim(), &code)
            .map(join_result_dto)
            .map_err(SyncFailure::from)
    }

    /// Joins the group of the device showing `code`, replacing this ledger's
    /// entries with the group's; a backup of them is saved first.
    pub fn sync_join_replacing(
        &self,
        address: String,
        code: String,
    ) -> Result<SyncJoinResultDto, SyncFailure> {
        if address.trim().is_empty() {
            return Err(SyncFailure::from(
                SyncErrorCode::AddressRequired.because("device address is required"),
            ));
        }
        p2p::join_replacing(address.trim(), &code)
            .map(join_result_dto)
            .map_err(SyncFailure::from)
    }

    /// Whether this ledger holds entries a person made: joining a group then
    /// asks whether to merge them with the group's or replace them.
    pub fn sync_ledger_has_entries(&self) -> Result<bool, SyncFailure> {
        p2p::ledger_has_entries(&self.db_path).map_err(SyncFailure::from)
    }

    pub fn sync_now(&self) -> Result<Vec<SyncPeerResultDto>, SyncFailure> {
        p2p::sync_all()
            .map(|results| results.into_iter().map(peer_result_dto).collect())
            .map_err(SyncFailure::from)
    }

    /// Exchange changes with one paired device now: receive its changes, then send ours.
    pub fn sync_with_peer(&self, device_id: String) -> Result<SyncPeerResultDto, SyncFailure> {
        p2p::sync_peer(&device_id)
            .map(peer_result_dto)
            .map_err(SyncFailure::from)
    }

    pub fn sync_nearby_devices(&self) -> Result<Vec<SyncNearbyDeviceDto>, SyncFailure> {
        p2p::nearby()
            .map(|devices| {
                devices
                    .into_iter()
                    .map(|device| SyncNearbyDeviceDto {
                        device_id: device.device_id,
                        name: device.name,
                        address: device.address,
                        same_group: device.same_group,
                        pairing_open: device.pairing_open,
                        asks: device.asks,
                    })
                    .collect()
            })
            .map_err(SyncFailure::from)
    }

    /// Pairing by one tap: reads what decides which way the ledger goes.
    /// Nothing shows on the other device yet.
    pub fn sync_ask_look(&self, address: String) -> Result<SyncAskLookDto, SyncFailure> {
        p2p::ask_look(address.trim())
            .map(|look| SyncAskLookDto {
                device_id: look.device_id,
                name: look.name,
                want: look.want.map(SyncAskWant::from),
                can_merge: look.can_merge,
                key_only: look.key_only,
                leaves: look.leaves,
            })
            .map_err(SyncFailure::from)
    }

    /// Puts the question on the screen of the device looked at last.
    pub fn sync_ask_start(&self, want: SyncAskWant) -> Result<SyncAskStartedDto, SyncFailure> {
        p2p::ask_start(want.into())
            .map(|started| SyncAskStartedDto {
                number: started.number,
                expires_in_s: count(started.expires_in_s),
            })
            .map_err(SyncFailure::from)
    }

    pub fn sync_ask_progress(&self) -> Result<SyncAskProgressDto, SyncFailure> {
        p2p::ask_progress()
            .map(|progress| match progress {
                p2p::AskProgress::Waiting { seconds_left } => SyncAskProgressDto::Waiting {
                    seconds_left: count(seconds_left),
                },
                p2p::AskProgress::Allowed => SyncAskProgressDto::Allowed,
                p2p::AskProgress::Declined => SyncAskProgressDto::Declined,
                p2p::AskProgress::Expired => SyncAskProgressDto::Expired,
            })
            .map_err(SyncFailure::from)
    }

    /// After `Allowed`: enters the other device's group or hands this one's
    /// over. The key returned goes to secure storage.
    pub fn sync_ask_finish(&self) -> Result<SyncJoinResultDto, SyncFailure> {
        p2p::ask_finish()
            .map(join_result_dto)
            .map_err(SyncFailure::from)
    }

    /// The key of the group this device is in. A group is entered before its
    /// ledger is loaded, so the key can be stored meanwhile.
    pub fn sync_group_key(&self) -> Option<String> {
        p2p::group_key()
    }

    /// How far the first load of a whole ledger is, either way. `None`: none
    /// is under way.
    pub fn sync_loading(&self) -> Option<SyncLoadingDto> {
        p2p::loading().map(|percent| SyncLoadingDto {
            percent: percent.map(i64::from),
        })
    }

    /// Stops the first load the person began on this device. The call that
    /// waits for it ends with `LoadCancelled`.
    pub fn sync_cancel_load(&self) {
        p2p::cancel_load();
    }

    pub fn sync_ask_cancel(&self) -> Result<(), SyncFailure> {
        p2p::ask_cancel().map_err(SyncFailure::from)
    }

    pub fn sync_asked(&self) -> Result<Option<SyncAskedDto>, SyncFailure> {
        p2p::asked()
            .map(|asked| {
                asked.map(|asked| SyncAskedDto {
                    id: asked.id,
                    name: asked.name,
                    number: asked.number,
                    want: asked.want.into(),
                    expires_in_s: count(asked.expires_in_s),
                    replaces: asked.replaces,
                    key_only: asked.key_only,
                    leaves: asked.leaves,
                })
            })
            .map_err(SyncFailure::from)
    }

    /// Returns the group key for secure storage when the other device enters
    /// this one's group; the other way round it comes with `sync_take_given`.
    pub fn sync_answer_asked(&self, id: String, allow: bool) -> Result<Option<String>, SyncFailure> {
        p2p::answer_asked(&id, allow).map_err(SyncFailure::from)
    }

    /// Once: what came of the group another device handed over.
    pub fn sync_take_given(&self) -> Result<Option<SyncJoinResultDto>, SyncFailure> {
        p2p::take_given()
            .map(|given| given.map(join_result_dto))
            .map_err(SyncFailure::from)
    }

    /// The person looks for devices: this one says that it is here, and those
    /// declined earlier may ask again.
    pub fn sync_look_around(&self) -> Result<(), SyncFailure> {
        p2p::look_around().map_err(SyncFailure::from)
    }

    pub fn sync_peers(&self) -> Result<Vec<SyncPeerDto>, SyncFailure> {
        p2p::peers()
            .map(|peers| {
                peers
                    .into_iter()
                    .map(|peer| SyncPeerDto {
                        device_id: peer.device_id,
                        name: peer.name,
                        address: peer.address,
                        last_sync_at: peer.last_sync_at,
                        online: peer.online,
                        reach: peer.reach.as_str().to_owned(),
                        pending: peer.pending,
                        last_exchange_at: peer.last_exchange_at,
                        last_received: peer.last_received,
                        last_sent: peer.last_sent,
                        last_received_by_table: table_counts(peer.last_received_by_table),
                        last_sent_by_table: table_counts(peer.last_sent_by_table),
                    })
                    .collect()
            })
            .map_err(SyncFailure::from)
    }

    /// Starts a sync group of this device's own though the cloud account has
    /// other devices, and returns its key (base64) for secure storage.
    /// Without this choice `sync_open_pairing` answers `group_exists`.
    pub fn sync_start_group(&self) -> Result<String, SyncFailure> {
        p2p::start_group().map_err(SyncFailure::from)
    }

    /// Leaves the sync group, and the cloud with this ledger. The ledger
    /// stays, and nothing changes for the other devices. Kotlin then deletes
    /// the stored group key.
    pub fn sync_leave_group(&self) -> Result<(), SyncFailure> {
        relay::stop();
        p2p::leave_group(&self.db_path).map_err(SyncFailure::from)
    }

    /// Revokes a device of the group: it is forgotten and signed out of the
    /// cloud, and this one moves to a new group key, which is returned
    /// (base64) for secure storage; `None` when this device is in no group.
    pub fn sync_revoke_device(&self, device_id: String) -> Result<Option<String>, SyncFailure> {
        p2p::revoke_device(&device_id).map_err(SyncFailure::from)
    }

    /// Before `sync_start`: devices were revoked while another profile was
    /// open. Returns the new group key (base64); they never see it.
    pub fn sync_follow_revokes(
        &self,
        group_key: String,
        device_ids: Vec<String>,
    ) -> Result<Option<String>, SyncFailure> {
        p2p::follow_revokes(&self.db_path, &group_key, &device_ids).map_err(SyncFailure::from)
    }

    /// Before a group is joined: the other profiles.
    pub fn sync_know_others(&self, others: Vec<OtherLedgerDto>) -> Result<(), SyncFailure> {
        p2p::know_others(other_ledgers(others)).map_err(SyncFailure::from)
    }

    pub fn sync_conflicts(&self) -> Result<Vec<SyncConflictDto>, SyncFailure> {
        let rows = p2p::conflicts(&self.db_path).map_err(SyncFailure::from)?;
        let names = p2p::peer_names(&self.db_path).unwrap_or_default();
        Ok(rows
            .into_iter()
            .map(|row| SyncConflictDto {
                id: row.id,
                won_by_name: names.get(&row.won_by).cloned().unwrap_or_default(),
                won_by: row.won_by,
                table_name: row.table_name,
                uuid: row.uuid,
                lost_hlc: row.lost_hlc,
                won_hlc: row.won_hlc,
                recorded_at: row.recorded_at,
                lost_label: row.lost_label,
                won_label: row.won_label,
            })
            .collect())
    }

    /// Put back this device's replaced edit as a new edit; it reaches the
    /// other devices with the next exchange.
    pub fn sync_restore_conflict(&self, id: i64) -> Result<(), SyncFailure> {
        p2p::restore_conflict(&self.db_path, id).map_err(SyncFailure::from)
    }

    /// Keep the version in the ledger: drop a replaced edit from the list.
    pub fn sync_dismiss_conflict(&self, id: i64) -> Result<(), SyncFailure> {
        p2p::dismiss_conflict(&self.db_path, id).map_err(SyncFailure::from)
    }

    /// Replaced edits still listed; `sync_conflicts` returns the newest 100.
    pub fn sync_conflict_count(&self) -> Result<i64, SyncFailure> {
        p2p::conflict_count(&self.db_path).map_err(SyncFailure::from)
    }

    /// "Keep all as is": every replaced edit leaves the list. Returns how many.
    pub fn sync_dismiss_all_conflicts(&self) -> Result<i64, SyncFailure> {
        p2p::dismiss_all_conflicts(&self.db_path)
            .map(|count| i64::try_from(count).unwrap_or(i64::MAX))
            .map_err(SyncFailure::from)
    }

    /// "Restore all mine": the newest replaced version of every entry comes
    /// back as a new edit. Those referring to entries deleted since stay listed.
    pub fn sync_restore_all_conflicts(&self) -> Result<SyncRestoreAllDto, SyncFailure> {
        p2p::restore_all_conflicts(&self.db_path)
            .map(|(restored, failed)| SyncRestoreAllDto {
                restored: i64::try_from(restored).unwrap_or(i64::MAX),
                failed: i64::try_from(failed).unwrap_or(i64::MAX),
            })
            .map_err(SyncFailure::from)
    }
}

/// Why an exchange, a pairing or a sign-in failed; the app has its own words
/// for each. Mirrors [`ledgera_engine_sync::ErrorCode`]: a code missing here
/// does not compile.
#[uniffi::remote(Enum)]
pub enum SyncErrorCode {
    AddressRequired,
    SelfAddress,
    NeedsCode,
    WrongCode,
    PairingClosed,
    NotPaired,
    PeerLeft,
    KeyChanged,
    GroupExists,
    BaseCurrency,
    UpdateApp,
    PeerOutdated,
    ClockSkew,
    Certificate,
    Insecure,
    Unreachable,
    PeerStopping,
    OtherLedger,
    LedgerElsewhere,
    NoDiscovery,
    PortBusy,
    Stopped,
    LoadCancelled,
    RestoreDeleted,
    RestoreExpired,
    SignedOut,
    ServerAddress,
    ServerUnreachable,
    ServerCertificate,
    CloudStopped,
    EmailNotAllowed,
    EmailInvalid,
    MailFailed,
    SignInCodeWrong,
    SignInCodeExpired,
    SignInCodeAttempts,
    RateLimited,
    DeviceLimit,
    Quota,
    GoogleDisabled,
    GoogleCancelled,
    GoogleTimeout,
    GoogleRefused,
    GoogleEmailUnverified,
    GoogleUnavailable,
    RecoveryWrong,
    RecoveryInvalid,
    RecoveryMissing,
    LedgerErased,
    ServerOutdated,
    NoAnswer,
    CloudPairingClosed,
    OtherGroup,
    StaleDevice,
    GroupChanged,
    PeerBusy,
    AskDeclined,
    AskExpired,
    AskBusy,
    NotFound,
    Other,
}

/// A failed call of local-network or cloud sync.
#[derive(Debug, uniffi::Error)]
pub enum SyncFailure {
    /// The detail is English and only for diagnostics.
    Failed { code: SyncErrorCode, detail: String },
}

impl From<SyncError> for SyncFailure {
    fn from(error: SyncError) -> Self {
        Self::Failed {
            code: error.code,
            detail: error.detail,
        }
    }
}

impl fmt::Display for SyncFailure {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self::Failed { detail, .. } = self;
        formatter.write_str(detail)
    }
}

impl std::error::Error for SyncFailure {}
