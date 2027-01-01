//! Pairing by one tap over the network; the rules are in [`super::super::ask`].
//!
//! The asking device looks at the other (`GET /v1/ask`), makes a request
//! (`POST /v1/ask`), shows its random part (`/v1/ask/show`), asks how it goes
//! (`/v1/ask/state`) and, when it gives its own ledger, hands the group over
//! (`/v1/ask/give`). Everything runs over TLS on the certificate the number
//! was made from, and the key goes out only after the person allowed it.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use super::super::ask::{self, Asked, Party, Phase, Side, Want};
use super::super::http;
use super::super::schema::{PAYLOAD_VERSION, said_to_read};
use super::super::transport::{PairAnswer, PeerClient, text_list};
use super::super::{P2pResult, SyncEngine, crypto, tls};
use super::{Exchange, JoinResult, P2pService, Shared, check_peer_reads, lock, own_address};
use crate::group::{Entered, Entry};
use crate::{ErrorCode, SyncError};
use ledgera_engine_storage::{LedgerBefore, hold_ledger_writes};

/// Taking a ledger over there means a backup first.
const GIVE_TIME: Duration = Duration::from_secs(150);

/// What a person has to know before asking a device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskLook {
    pub device_id: String,
    pub name: String,
    /// Which way the ledger goes; `None` when both have entries.
    pub want: Option<Want>,
    /// The ledgers can become one: their base currencies are the same.
    pub can_merge: bool,
    /// One of the two only missed the new key of their group.
    pub key_only: bool,
    /// Devices this one leaves by taking the other's ledger or joining it.
    pub leaves: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskStarted {
    pub number: String,
    pub expires_in_s: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum AskProgress {
    Waiting { seconds_left: u64 },
    Allowed,
    Declined,
    Expired,
}

/// A request of another device, for this screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AskedInfo {
    pub id: String,
    pub name: String,
    pub number: String,
    pub want: Want,
    pub expires_in_s: u64,
    /// The entries of this device make way for the other's, after a backup.
    pub replaces: bool,
    pub key_only: bool,
    /// Devices this one leaves by allowing it.
    pub leaves: Vec<String>,
}

/// The request this device makes.
pub(super) struct Asking {
    client: PeerClient,
    address: String,
    own: Side,
    other: Side,
    sent: Option<Sent>,
}

#[derive(Clone)]
struct Sent {
    id: String,
    want: Want,
    until: Instant,
    /// What the other device answered once the person allowed it.
    answer: Option<Value>,
}

fn seconds_left(until: Instant) -> u64 {
    until.saturating_duration_since(Instant::now()).as_secs()
}

fn text<'a>(body: &'a Value, key: &str) -> &'a str {
    body.get(key).and_then(Value::as_str).unwrap_or_default()
}

fn not_asked() -> SyncError {
    ErrorCode::AskExpired.because("no request is being made")
}

impl Shared {
    fn side(&self) -> P2pResult<Side> {
        let key = self.group.key();
        Ok(Side {
            device_id: self.device_id.clone(),
            name: self.name.clone(),
            entries: ledgera_engine_storage::ledger_has_user_data(&self.db_path)?,
            base_currency: self.base_currency(),
            group: self.keys().map(|keys| keys.group_hint()),
            key: key.as_deref().map(crypto::key_fingerprint),
            past: if key.is_some() {
                self.group.past_keys()
            } else {
                Vec::new()
            },
            peers: key.is_some() && !self.read(SyncEngine::peers)?.is_empty(),
            reads: PAYLOAD_VERSION,
            needs: self.read(SyncEngine::needs_version)?,
        })
    }

    /// Names of the devices this one leaves by entering the group of `other`.
    fn leaves(&self, own: &Side, other: &Side) -> P2pResult<Vec<String>> {
        if own.key.is_none() || own.same_group(other) || own.left_behind_by(other) {
            return Ok(Vec::new());
        }
        Ok(self
            .read(SyncEngine::peers)?
            .into_iter()
            .filter(|peer| peer.device_id != other.device_id)
            .map(|peer| peer.name)
            .collect())
    }

    /// `/v1/ask…`: requests of devices that are not in the group.
    pub(super) fn answer_ask(
        self: &Arc<Self>,
        request: &http::Request,
        ip: &str,
    ) -> (u16, Value) {
        let body: Value = serde_json::from_slice(&request.body).unwrap_or(Value::Null);
        if (request.method.as_str(), request.path()) == ("POST", "/v1/ask")
            && body.get("want") != Some(&json!(Want::Give))
            && let Some(refusal) =
                self.too_new_for(said_to_read(body.get("from").and_then(|from| from.get("reads"))))
        {
            return (409, refusal);
        }
        let done = match (request.method.as_str(), request.path()) {
            ("GET", "/v1/ask") => self.side().map(|side| json!(side)),
            ("POST", "/v1/ask") => self.take_ask(&body, ip),
            ("POST", "/v1/ask/show") => lock(&self.desk)
                .show(
                    text(&body, "id"),
                    text(&body, "nonce"),
                    (&self.device_id, self.identity.fingerprint()),
                )
                .map(|()| json!({"ok": true})),
            ("POST", "/v1/ask/state") => self.tell_ask(text(&body, "id")),
            ("POST", "/v1/ask/give") => self.take_group(&body),
            ("POST", "/v1/ask/cancel") => {
                lock(&self.desk).withdraw(text(&body, "id"));
                Ok(json!({"ok": true}))
            }
            _ => return (404, json!({"error": "not found"})),
        };
        match done {
            Ok(answer) => (200, answer),
            Err(error) => (409, error.body()),
        }
    }

    fn take_ask(&self, body: &Value, ip: &str) -> P2pResult<Value> {
        let from: Side = body
            .get("from")
            .cloned()
            .and_then(|from| serde_json::from_value(from).ok())
            .ok_or("the request names no device")?;
        let want: Want = body
            .get("want")
            .cloned()
            .and_then(|want| serde_json::from_value(want).ok())
            .ok_or("the request does not say what it wants")?;
        let (cert, commitment) = (text(body, "cert"), text(body, "commit"));
        if from.device_id.is_empty() || cert.is_empty() || commitment.is_empty() {
            return Err("the request is incomplete".into());
        }
        if want == Want::Merge && !self.side()?.same_currency(&from) {
            return Err(ErrorCode::BaseCurrency.because("the devices use different base currencies"));
        }
        if want == Want::Give
            && let Some(hint) = &from.group
        {
            self.group.check_hint(hint)?;
        }
        let asked = Asked {
            id: ask::new_nonce(),
            from,
            cert: cert.to_owned(),
            ip: ip.to_owned(),
            want,
            commitment: commitment.to_owned(),
            nonce: ask::new_nonce(),
            number: String::new(),
            phase: Phase::Opening,
            until: Instant::now(),
        };
        let answer = json!({"id": asked.id, "nonce": asked.nonce});
        lock(&self.desk).take(asked)?;
        Ok(answer)
    }

    /// How the request goes; once allowed, with the group for a device that
    /// enters it.
    fn tell_ask(&self, id: &str) -> P2pResult<Value> {
        let asked = lock(&self.desk).find(id)?.clone();
        let state = |state: &str| Ok(json!({"state": state}));
        match asked.phase {
            Phase::Opening | Phase::Shown => state("waiting"),
            Phase::Declined => state("declined"),
            Phase::Failed(code) => Err(code.because("the other device could not do it")),
            Phase::Allowed | Phase::Done if asked.want == Want::Give => state("allowed"),
            Phase::Allowed | Phase::Done => {
                let key = self.group.key().ok_or_else(ask::expired)?;
                {
                    let _held = lock(&self.sync_lock);
                    let engine = SyncEngine::attach(&self.db_path)?;
                    engine.save_peer(&asked.from.device_id, Some(&asked.from.name), None, None)?;
                    self.save_pin(&engine, &asked.from.device_id, &asked.cert)?;
                }
                lock(&self.desk).set_phase(id, Phase::Done);
                Ok(json!({
                    "state": "allowed",
                    "group_key": crypto::b64e(&key),
                    "ledger": self.group.ledger(),
                    "past": self.group.past_keys(),
                }))
            }
        }
    }

    /// The asking device hands its group over: this one enters it.
    fn take_group(&self, body: &Value) -> P2pResult<Value> {
        let id = text(body, "id");
        let asked = lock(&self.desk).find(id)?.clone();
        if asked.phase != Phase::Allowed || asked.want != Want::Give {
            return Err(ask::expired());
        }
        // Once: a second one would replace the ledger it has just brought.
        lock(&self.desk).set_phase(id, Phase::Done);
        let done = self.enter_given(&asked, body);
        match done {
            Ok(result) => {
                *lock(&self.given) = Some(Ok(result));
                Ok(json!({"ok": true}))
            }
            Err(error) => {
                lock(&self.desk).set_phase(id, Phase::Failed(error.code));
                *lock(&self.given) = Some(Err(error.clone()));
                Err(error)
            }
        }
    }

    fn enter_given(&self, asked: &Asked, body: &Value) -> P2pResult<JoinResult> {
        let key = crypto::b64d(text(body, "group_key"))?;
        let past = text_list(body.get("past"));
        let own = self.side()?;
        let replace = own.entries && !own.same_group(&asked.from) && !own.left_behind_by(&asked.from);
        let base = self.group.check_base(
            own.base_currency.as_deref(),
            asked.from.base_currency.as_deref(),
            replace,
        )?;
        let port = body.get("port").and_then(Value::as_u64).unwrap_or(0);
        let address = format!("{}:{port}", asked.ip);
        let entered = {
            let held = lock(&self.sync_lock);
            let _writes = hold_ledger_writes();
            let old_key = self.group.key();
            // Without room for a copy the device enters all the same.
            let copy = LedgerBefore::keep(&self.db_path).ok();
            let enter = || -> P2pResult<Entered> {
                let entered = self.group.enter(
                    &held,
                    &Entry {
                        key: &key,
                        base: base.as_deref(),
                        replace,
                        past: &past,
                        host: Some(&asked.from.device_id),
                        ledger: text(body, "ledger"),
                        own_name: &self.name,
                    },
                )?;
                if entered.moved {
                    self.forget_old_group();
                }
                let engine = SyncEngine::attach(&self.db_path)?;
                engine.save_peer(
                    &asked.from.device_id,
                    Some(&asked.from.name),
                    None,
                    (port != 0).then_some(address.as_str()),
                )?;
                self.save_pin(&engine, &asked.from.device_id, &asked.cert)?;
                Ok(entered)
            };
            match (enter(), copy) {
                (Ok(entered), _) => entered,
                (Err(error), copy) => {
                    // The old entries may be cleared already.
                    if let Some(copy) = copy {
                        self.go_back(&held, copy, old_key)?;
                    }
                    return Err(error);
                }
            }
        };
        // The other device sends its ledger next, in requests of its own.
        let new = self.read(|engine| engine.peer_cursor(&asked.from.device_id))? == 0;
        if new && asked.from.entries {
            self.expect_load(&asked.from.device_id);
        }
        Ok(JoinResult {
            group_key: crypto::b64e(&key),
            peer_device_id: asked.from.device_id.clone(),
            peer_name: asked.from.name.clone(),
            received: 0,
            peer_fingerprint: tls::short_fingerprint(&asked.cert),
            backup: entered.backup,
            unfinished: false,
        })
    }

    /// What was known of the devices of the group this one left.
    pub(super) fn forget_old_group(&self) {
        lock(&self.pins).clear();
        lock(&self.announce_ts).clear();
        lock(&self.seen_heads).clear();
        lock(&self.backoff).clear();
        lock(&self.outbound).clear();
        lock(&self.inbound).clear();
        lock(&self.stages).clear();
    }
}

impl P2pService {
    /// Reads what decides which way the ledger goes. Nothing shows on the
    /// other device yet.
    pub fn ask_look(&self, address: &str) -> P2pResult<AskLook> {
        let shared = &self.shared;
        let client = PeerClient::new(address, &shared.device_id, None);
        let answer = client.ask("GET", "/v1/ask", None).inspect_err(|error| {
            // It closed Ledgera or its page: it leaves the list now, not when its last word gets old.
            if error.code == ErrorCode::Unreachable {
                lock(&shared.nearby).retain(|_, seen| seen.known || seen.address != address);
            }
        })?;
        let other: Side = serde_json::from_value(answer).map_err(|error| error.to_string())?;
        if other.device_id == shared.device_id {
            return Err(own_address());
        }
        let own = shared.side()?;
        let look = AskLook {
            device_id: other.device_id.clone(),
            name: other.name.clone(),
            want: own.plan(&other),
            can_merge: own.same_currency(&other),
            key_only: own.same_group(&other)
                || own.left_behind_by(&other)
                || other.left_behind_by(&own),
            leaves: shared.leaves(&own, &other)?,
        };
        *lock(&shared.asking) = Some(Asking {
            client,
            address: address.to_owned(),
            own,
            other,
            sent: None,
        });
        Ok(look)
    }

    /// Puts the question on the other screen; the number is for this one.
    pub fn ask_start(&self, want: Want) -> P2pResult<AskStarted> {
        let shared = &self.shared;
        // The address is held for the whole call: a person asks one device.
        let mut slot = lock(&shared.asking);
        let asking = slot.as_mut().ok_or_else(not_asked)?;
        if want != Want::Give
            && let Some(hint) = &asking.other.group
        {
            shared.group.check_hint(hint)?;
        }
        if want == Want::Merge && !asking.own.same_currency(&asking.other) {
            return Err(ErrorCode::BaseCurrency.because("the devices use different base currencies"));
        }
        // Before the question is on the other screen.
        if want != Want::Give && asking.other.needs > PAYLOAD_VERSION {
            return Err(ErrorCode::UpdateApp
                .because("the other device runs a newer Ledgera: update the app here"));
        }
        if want != Want::Take {
            check_peer_reads(asking.other.reads, asking.own.needs)?;
        }
        let nonce = ask::new_nonce();
        let own_cert = shared.identity.fingerprint();
        let opened = asking.client.ask(
            "POST",
            "/v1/ask",
            Some(&json!({
                "from": asking.own,
                "want": want,
                "cert": own_cert,
                "commit": ask::commitment(&nonce),
            })),
        )?;
        let (id, theirs) = (text(&opened, "id").to_owned(), text(&opened, "nonce"));
        let cert = asking
            .client
            .cert()
            .ok_or_else(|| ErrorCode::Insecure.because("no secure connection to the device"))?;
        asking.client.ask(
            "POST",
            "/v1/ask/show",
            Some(&json!({"id": id, "nonce": nonce})),
        )?;
        let number = ask::number(
            Party {
                device_id: &asking.own.device_id,
                cert: own_cert,
                nonce: &nonce,
            },
            Party {
                device_id: &asking.other.device_id,
                cert: &cert,
                nonce: theirs,
            },
            want,
        );
        asking.sent = Some(Sent {
            id,
            want,
            until: Instant::now() + ask::ASK_TTL,
            answer: None,
        });
        Ok(AskStarted {
            number,
            expires_in_s: ask::ASK_TTL.as_secs(),
        })
    }

    /// Asks the other device whether the person has answered.
    pub fn ask_progress(&self) -> P2pResult<AskProgress> {
        let mut slot = lock(&self.shared.asking);
        let asking = slot.as_mut().ok_or_else(not_asked)?;
        let sent = asking.sent.as_mut().ok_or_else(not_asked)?;
        if sent.answer.is_some() {
            return Ok(AskProgress::Allowed);
        }
        let answer = match asking
            .client
            .ask("POST", "/v1/ask/state", Some(&json!({"id": sent.id})))
        {
            Ok(answer) => answer,
            Err(error) if error.code == ErrorCode::AskExpired => return Ok(AskProgress::Expired),
            // A lost packet is no answer; the time runs out by itself.
            Err(error) if error.code == ErrorCode::Unreachable && Instant::now() < sent.until => {
                return Ok(AskProgress::Waiting {
                    seconds_left: seconds_left(sent.until),
                });
            }
            Err(error) => return Err(error),
        };
        Ok(match text(&answer, "state") {
            "allowed" => {
                sent.answer = Some(answer);
                AskProgress::Allowed
            }
            "declined" => AskProgress::Declined,
            _ if Instant::now() >= sent.until => AskProgress::Expired,
            _ => AskProgress::Waiting {
                seconds_left: seconds_left(sent.until),
            },
        })
    }

    /// After [`AskProgress::Allowed`]: enters the other device's group, or
    /// hands this one's over.
    pub fn ask_finish(&self) -> P2pResult<JoinResult> {
        let asking = lock(&self.shared.asking).take().ok_or_else(not_asked)?;
        let sent = asking.sent.clone().ok_or_else(not_asked)?;
        let answer = sent.answer.clone().ok_or_else(not_asked)?;
        if sent.want == Want::Give {
            self.give(asking, &sent)
        } else {
            self.take(&asking, &sent, &answer)
        }
    }

    fn take(&self, asking: &Asking, sent: &Sent, answer: &Value) -> P2pResult<JoinResult> {
        let (own, other) = (self.shared.side()?, &asking.other);
        let replace = sent.want == Want::Take
            && own.entries
            && !own.same_group(other)
            && !own.left_behind_by(other);
        let adopt = self.shared.group.check_base(
            own.base_currency.as_deref(),
            other.base_currency.as_deref(),
            replace,
        )?;
        self.settle(
            PairAnswer {
                group_key: crypto::b64d(text(answer, "group_key"))?,
                device_id: other.device_id.clone(),
                name: other.name.clone(),
                cert: asking.client.cert(),
                past: text_list(answer.get("past")),
                ledger: text(answer, "ledger").to_owned(),
            },
            adopt.as_deref(),
            replace,
            &asking.address,
        )
    }

    fn give(&self, mut asking: Asking, sent: &Sent) -> P2pResult<JoinResult> {
        let shared = &self.shared;
        asking.client = asking.client.with_patience(GIVE_TIME);
        let key = shared.group.start()?;
        asking.client.ask(
            "POST",
            "/v1/ask/give",
            Some(&json!({
                "id": sent.id,
                "group_key": crypto::b64e(&key),
                "ledger": shared.group.ledger(),
                "past": shared.group.past_keys(),
                "port": shared.port.load(Ordering::SeqCst),
            })),
        )?;
        let cert = asking.client.cert().unwrap_or_default();
        {
            let _held = lock(&shared.sync_lock);
            let engine = SyncEngine::attach(&shared.db_path)?;
            engine.save_peer(
                &asking.other.device_id,
                Some(&asking.other.name),
                None,
                Some(&asking.address),
            )?;
            shared.save_pin(&engine, &asking.other.device_id, &cert)?;
        }
        let peer_lock = shared.peer_lock(&asking.other.device_id);
        let _peer = lock(&peer_lock);
        let received = self.first_exchange(
            &asking.other.device_id,
            &asking.address,
            &asking.other.name,
            Exchange::Give,
        );
        Ok(JoinResult {
            group_key: crypto::b64e(&key),
            peer_device_id: asking.other.device_id.clone(),
            peer_name: asking.other.name.clone(),
            unfinished: received.is_err(),
            received: received.unwrap_or(0),
            peer_fingerprint: tls::short_fingerprint(&cert),
            backup: None,
        })
    }

    /// The key of the group this device is in, for secure storage: also while
    /// the first load after entering it still runs.
    pub fn group_key(&self) -> Option<String> {
        self.shared.group.key().map(|key| crypto::b64e(&key))
    }

    /// How far the first load of a ledger is, either way: `None` when there is
    /// none, `Some(None)` while its size is unknown, else percent.
    pub fn loading(&self) -> Option<Option<u8>> {
        self.shared.loading.percent()
    }

    /// The person changed their mind: the question leaves the other screen.
    pub fn ask_cancel(&self) {
        let Some(asking) = lock(&self.shared.asking).take() else {
            return;
        };
        if let Some(sent) = asking.sent {
            let _ = asking.client.ask(
                "POST",
                "/v1/ask/cancel",
                Some(&json!({"id": sent.id})),
            );
        }
    }

    /// The question another device put on this screen.
    pub fn asked(&self) -> P2pResult<Option<AskedInfo>> {
        let shared = &self.shared;
        let Some(asked) = lock(&shared.desk).shown().cloned() else {
            return Ok(None);
        };
        let own = shared.side()?;
        let enters = asked.want == Want::Give;
        let key_only = own.same_group(&asked.from)
            || own.left_behind_by(&asked.from)
            || asked.from.left_behind_by(&own);
        Ok(Some(AskedInfo {
            replaces: enters && own.entries && !key_only,
            leaves: if enters {
                shared.leaves(&own, &asked.from)?
            } else {
                Vec::new()
            },
            expires_in_s: seconds_left(asked.until),
            id: asked.id,
            name: asked.from.name,
            number: asked.number,
            want: asked.want,
            key_only,
        }))
    }

    /// The person's answer. Returns the group key to keep in secure storage
    /// (base64) when the other device enters this one's group; when it is the
    /// other way round, the key comes with [`Self::take_given`].
    pub fn answer_asked(&self, id: &str, allow: bool) -> P2pResult<Option<String>> {
        let shared = &self.shared;
        let asked = lock(&shared.desk).answer(id, allow)?;
        if !allow || asked.want == Want::Give {
            return Ok(None);
        }
        match shared.group.start() {
            Ok(key) => Ok(Some(crypto::b64e(&key))),
            Err(error) => {
                lock(&shared.desk).set_phase(id, Phase::Failed(error.code));
                Err(error)
            }
        }
    }

    /// Once: what came of the group another device handed over.
    pub fn take_given(&self) -> P2pResult<Option<JoinResult>> {
        lock(&self.shared.given).take().transpose()
    }

    /// The person looks for devices nearby: this one says that it is here, and
    /// those declined earlier may ask again.
    pub fn look_around(&self) {
        lock(&self.shared.desk).forgive();
        if let Some(discovery) = lock(&self.discovery).as_ref() {
            discovery.announce();
        }
    }
}
