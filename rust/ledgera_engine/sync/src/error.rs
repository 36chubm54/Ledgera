//! What went wrong in an exchange, for the person and for the log.
//!
//! Whoever finds an error names its [`ErrorCode`] there and then. The app shows
//! its own words for the code; the detail is English and only for diagnostics,
//! so it may be reworded freely. Local-network and cloud sync share the list.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::fmt;

use crate::p2p::schema::PAYLOAD_VERSION;

/// Why an exchange, a pairing or a sign-in failed. Devices name it to each
/// other in snake case next to the text (`{"error": …, "code": …}`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    // Devices and groups.
    AddressRequired,
    /// The address leads back to this device.
    SelfAddress,
    /// The device at this address is not in the group: its code is needed.
    NeedsCode,
    WrongCode,
    /// The other device shows no pairing code.
    PairingClosed,
    /// This device has no group.
    NotPaired,
    /// The other device has no group any more.
    PeerLeft,
    /// The other device is on another key.
    KeyChanged,
    /// The account has other devices, whose group is the one to join.
    GroupExists,
    BaseCurrency,
    /// The other device runs a newer build with a table this one lacks.
    UpdateApp,
    /// The other device's build is the older one.
    PeerOutdated,
    ClockSkew,
    /// The other device's certificate is not the one the group vouches for.
    Certificate,
    /// The other device does not talk TLS.
    Insecure,
    Unreachable,
    /// The other device is just turning sync off.
    PeerStopping,
    /// The other device has another of its ledgers open.
    OtherLedger,
    /// Another ledger of this installation is in this group already.
    LedgerElsewhere,
    /// Devices on this network are not found by themselves.
    NoDiscovery,
    PortBusy,
    Stopped,
    /// The person stopped the first load of a ledger.
    LoadCancelled,
    /// The person at the other device said no.
    AskDeclined,
    /// Nobody answered the request in time, or it was withdrawn.
    AskExpired,
    /// The other device is answering a request of a third one.
    AskBusy,
    RestoreDeleted,
    RestoreExpired,

    // The cloud.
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
    /// Another device erased this ledger from the cloud.
    LedgerErased,
    /// The server is of a version that cannot do this yet.
    ServerOutdated,
    /// No device of the account answered the pairing code.
    NoAnswer,
    /// No device of the account shows a pairing code.
    CloudPairingClosed,
    /// This device missed the group's new key.
    OtherGroup,
    /// Changes of a device on an old key were skipped.
    StaleDevice,

    // For the engine itself.
    /// A person changed the group while the exchange ran; no fault.
    GroupChanged,
    /// Another exchange with the same device is running.
    PeerBusy,
    /// The cloud server does not have what was asked about.
    NotFound,
    /// A code of a newer build, or anything without one: damaged data, disk,
    /// a request nobody understood.
    #[serde(other)]
    Other,
}

impl ErrorCode {
    /// The error itself; `detail` is for diagnostics.
    pub fn because(self, detail: impl Into<String>) -> SyncError {
        SyncError {
            code: self,
            detail: detail.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncError {
    pub code: ErrorCode,
    pub detail: String,
}

impl SyncError {
    /// How this device tells another one: the text for builds without codes.
    pub(crate) fn body(&self) -> Value {
        json!({"error": self.detail, "code": self.code})
    }

    /// What another device answered to `request` instead of doing it. The
    /// answer is not always signed, so it only picks the words shown.
    pub(crate) fn from_peer(request: &str, status: u16, answer: &Value) -> Self {
        let text = answer
            .get("error")
            .and_then(Value::as_str)
            .unwrap_or("request failed");
        let code = answer
            .get("code")
            .and_then(|code| ErrorCode::deserialize(code).ok())
            .unwrap_or_else(|| said_without_code(text));
        // Its own state means something else seen from here, and what is none
        // of a peer's business says nothing.
        let code = match code {
            _ if answer.get("ledger").and_then(Value::as_str) == Some("other") => {
                ErrorCode::OtherLedger
            }
            _ if answer.get("needs").and_then(Value::as_i64) > Some(PAYLOAD_VERSION) => {
                ErrorCode::UpdateApp
            }
            ErrorCode::Stopped => ErrorCode::PeerStopping,
            ErrorCode::NotPaired => ErrorCode::PeerLeft,
            ErrorCode::UpdateApp => ErrorCode::PeerOutdated,
            // A device without a group names none in its refusal.
            _ if status == 401 && answer.get("group").is_some_and(Value::is_null) => {
                ErrorCode::PeerLeft
            }
            // Of the installation at the other end.
            ErrorCode::LedgerElsewhere => ErrorCode::OtherLedger,
            ErrorCode::WrongCode
            | ErrorCode::PairingClosed
            | ErrorCode::AskDeclined
            | ErrorCode::AskExpired
            | ErrorCode::AskBusy
            | ErrorCode::ClockSkew
            | ErrorCode::BaseCurrency
            | ErrorCode::Insecure => code,
            _ => ErrorCode::Other,
        };
        code.because(format!("{request} -> {status}: {text}"))
    }
}

/// This ledger has something the build of the asking device does not read. An
/// older one knows no better words for it than these, which ask to update both
/// devices; `needs` tells the others that they are the ones to update.
pub(crate) fn needs_newer_build(needs: i64) -> Value {
    json!({"error": "this ledger needs a newer Ledgera: update it on both devices",
        "code": ErrorCode::Insecure, "needs": needs})
}

/// A device that has another ledger open cannot answer, and nothing is wrong
/// with the group. A build from before profiles reads the same answer as "sync
/// is being turned off there, try later". `renumbered` proves to a device of
/// the same group that the ledger is the same one under a new number.
pub(crate) fn other_ledger_open(renumbered: Option<String>) -> Value {
    json!({"error": "sync is stopped", "code": ErrorCode::Stopped, "ledger": "other",
        "renumbered": renumbered})
}

/// The code of an answer from a build that sent only the text. Those texts
/// are fixed: nothing here changes when a message of this build does.
fn said_without_code(text: &str) -> ErrorCode {
    match text {
        "wrong code" => ErrorCode::WrongCode,
        "pairing is not open" => ErrorCode::PairingClosed,
        "sync is stopped" => ErrorCode::Stopped,
        _ if text.starts_with("this device is not paired") => ErrorCode::NotPaired,
        _ if text.starts_with("device clocks differ") => ErrorCode::ClockSkew,
        _ if text.starts_with("the devices use different base currencies") => {
            ErrorCode::BaseCurrency
        }
        _ if text.starts_with("a peer runs a newer Ledgera") => ErrorCode::UpdateApp,
        _ if text.starts_with("this device must connect over TLS") => ErrorCode::Insecure,
        _ => ErrorCode::Other,
    }
}

impl fmt::Display for SyncError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.detail)
    }
}

impl std::error::Error for SyncError {}

/// Errors of the storage, the disk and the like: nothing the person can act on.
impl From<String> for SyncError {
    fn from(detail: String) -> Self {
        ErrorCode::Other.because(detail)
    }
}

impl From<&str> for SyncError {
    fn from(detail: &str) -> Self {
        Self::from(detail.to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said(status: u16, answer: &Value) -> ErrorCode {
        SyncError::from_peer("GET /v1/changes", status, answer).code
    }

    #[test]
    fn a_peer_names_its_reason_whatever_the_words() {
        let mut answer = ErrorCode::ClockSkew.because("reworded").body();
        assert_eq!(answer["code"], "clock_skew");
        assert_eq!(said(401, &answer), ErrorCode::ClockSkew);
        // A code of a newer build.
        answer["code"] = json!("invented_later");
        assert_eq!(said(500, &answer), ErrorCode::Other);
    }

    #[test]
    fn a_ledger_of_a_newer_format_asks_for_an_update_here() {
        let mut answer = needs_newer_build(PAYLOAD_VERSION + 1);
        assert_eq!(said(409, &answer), ErrorCode::UpdateApp);
        // A build from before `needs` reads only the code.
        answer.as_object_mut().unwrap().remove("needs");
        assert_eq!(said(409, &answer), ErrorCode::Insecure);
    }

    #[test]
    fn another_open_ledger_reads_as_a_pause_where_it_is_not_known() {
        let mut answer = other_ledger_open(None);
        assert_eq!(said(503, &answer), ErrorCode::OtherLedger);
        answer.as_object_mut().unwrap().remove("ledger");
        assert_eq!(said(503, &answer), ErrorCode::PeerStopping);
    }

    #[test]
    fn a_peer_without_codes_is_understood_by_its_fixed_texts() {
        for (text, code) in [
            ("wrong code", ErrorCode::WrongCode),
            ("pairing is not open", ErrorCode::PairingClosed),
            (
                "device clocks differ by more than 5 minutes; set the correct time on both devices",
                ErrorCode::ClockSkew,
            ),
            (
                "the devices use different base currencies (USD here, KZT on the other device)",
                ErrorCode::BaseCurrency,
            ),
            (
                "this device must connect over TLS: update Ledgera on both devices",
                ErrorCode::Insecure,
            ),
            ("database is locked", ErrorCode::Other),
        ] {
            assert_eq!(said(400, &json!({"error": text})), code, "{text}");
        }
    }

    #[test]
    fn the_state_of_a_peer_is_not_taken_for_this_devices() {
        for (text, code) in [
            ("sync is stopped", ErrorCode::PeerStopping),
            ("this device is not paired", ErrorCode::PeerLeft),
            (
                "a peer runs a newer Ledgera: update the app before syncing",
                ErrorCode::PeerOutdated,
            ),
        ] {
            assert_eq!(said(500, &json!({"error": text})), code, "{text}");
        }
        let refused = |group: Value| json!({"error": "unauthorized", "group": group});
        assert_eq!(said(401, &refused(Value::Null)), ErrorCode::PeerLeft);
        assert_eq!(said(401, &refused(json!("ab12"))), ErrorCode::Other);
        // Nor can it make this device show something about its own account.
        let own = json!({"error": "x", "code": "signed_out"});
        assert_eq!(said(500, &own), ErrorCode::Other);
    }
}
