//! HTTP API of the relay (JSON over HTTP/1.1; TLS is the reverse proxy's job).
//!
//! | Method and path | Who | What |
//! | --- | --- | --- |
//! | `GET /v1/health` | anyone | liveness |
//! | `POST /v1/auth/email/start` | anyone | mail a 6-digit code |
//! | `POST /v1/auth/email/verify` | anyone | code → device token + access token |
//! | `GET /v1/auth/methods` | anyone | sign-in methods (Google's client id when it is on) |
//! | `POST /v1/auth/google` | anyone | Google authorization code → device token + access token |
//! | `POST /v1/auth/refresh` | device token | new access token |
//! | `POST /v1/auth/logout` | access | sign this device out |
//! | `GET /v1/account`, `DELETE /v1/account` | access | account, devices, usage; delete all |
//! | `DELETE /v1/devices/{id}` | access | revoke another device |
//! | `GET/PUT/DELETE /v1/account/key-backup` | access | wrapped group key (recovery key), per ledger |
//! | `GET /v1/account/key-backups` | access | those of all ledgers |
//! | `PUT/DELETE /v1/account/ledger` | access | bring an erased ledger back on this device; erase one ledger |
//! | `POST /v1/changes`, `GET /v1/changes`, `POST /v1/changes/ack` | access | encrypted change feed, per ledger |
//!
//! An account may sync several ledgers (profiles), each with its own group
//! key; the feed, cursors and key backups take an opaque `ledger` id (in the
//! body, or the query for GET/DELETE). Leaving it out means the ledger `""`.
//! | `POST /v1/messages`, `GET /v1/messages` | access | short-lived device-to-device messages |

use crate::config::{Config, normalize_email};
use crate::google::{Google, GoogleError};
use crate::limits::{self, RateLimiter};
use crate::mail::Mailer;
use crate::store::{NewChange, Session, Store, StoreError};
use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Query, State};
use axum::http::request::Parts;
use axum::http::{HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{delete, get, post, put};
use axum::{Json, Router};
use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::Notify;

/// Largest request body: a page of changes stays well under it.
pub const MAX_BODY_BYTES: usize = 1024 * 1024;
pub const MAX_PAGE: usize = 500;
const MAX_WAIT_S: u64 = 30;
const MAX_MESSAGE_BYTES: usize = 64 * 1024;
const MAX_KEY_BACKUP_BYTES: usize = 4 * 1024;

#[derive(Clone)]
pub struct AppState {
    pub config: Arc<Config>,
    pub store: Arc<Store>,
    pub mailer: Mailer,
    pub limiter: Arc<RateLimiter>,
    pub google: Option<Google>,
    waiters: Arc<Mutex<HashMap<String, Arc<Notify>>>>,
}

impl AppState {
    pub fn new(config: Config, store: Store, mailer: Mailer) -> Self {
        let google = config.google.clone().map(Google::new);
        Self {
            google,
            config: Arc::new(config),
            store: Arc::new(store),
            mailer,
            limiter: Arc::default(),
            waiters: Arc::default(),
        }
    }

    /// Wakes long polls of the account (new changes or messages).
    fn waiter(&self, account_id: &str) -> Arc<Notify> {
        let mut waiters = self.waiters.lock().unwrap_or_else(|p| p.into_inner());
        waiters.entry(account_id.to_owned()).or_default().clone()
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .route(
            "/v1/health",
            get(|| async { Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") })) }),
        )
        .route("/v1/auth/email/start", post(email_start))
        .route("/v1/auth/email/verify", post(email_verify))
        .route("/v1/auth/methods", get(auth_methods))
        .route("/v1/auth/google", post(google_sign_in))
        .route("/v1/auth/refresh", post(refresh))
        .route("/v1/auth/logout", post(logout))
        .route("/v1/account", get(account).delete(delete_account))
        .route(
            "/v1/account/key-backup",
            get(get_key_backup)
                .put(put_key_backup)
                .delete(delete_key_backup),
        )
        .route("/v1/account/key-backups", get(list_key_backups))
        .route(
            "/v1/account/ledger",
            put(resume_ledger).delete(erase_ledger),
        )
        .route("/v1/devices/{id}", delete(revoke_device))
        .route("/v1/changes", post(push_changes).get(pull_changes))
        .route("/v1/changes/ack", post(ack_changes))
        .route("/v1/messages", post(send_message).get(take_messages))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        .with_state(state)
}

pub fn now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64)
}

// ----- errors -------------------------------------------------------------

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    code: &'static str,
    retry_after: Option<i64>,
}

impl ApiError {
    fn new(status: StatusCode, code: &'static str) -> Self {
        Self {
            status,
            code,
            retry_after: None,
        }
    }

    fn bad(code: &'static str) -> Self {
        Self::new(StatusCode::BAD_REQUEST, code)
    }

    fn too_many(retry_after: i64) -> Self {
        Self {
            status: StatusCode::TOO_MANY_REQUESTS,
            code: "rate_limited",
            retry_after: Some(retry_after),
        }
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let mut body = json!({ "error": self.code });
        let mut response = if let Some(seconds) = self.retry_after {
            body["retry_after"] = json!(seconds);
            (
                self.status,
                [("retry-after", seconds.to_string())],
                Json(body),
            )
                .into_response()
        } else {
            (self.status, Json(body)).into_response()
        };
        response
            .headers_mut()
            .insert("cache-control", "no-store".parse().expect("static header"));
        response
    }
}

impl From<StoreError> for ApiError {
    fn from(error: StoreError) -> Self {
        match error {
            StoreError::TooSoon(seconds) => Self {
                retry_after: Some(seconds),
                ..Self::new(StatusCode::TOO_MANY_REQUESTS, "code_sent_recently")
            },
            StoreError::CodeInvalid => Self::new(StatusCode::UNAUTHORIZED, "code_invalid"),
            StoreError::CodeExpired => Self::new(StatusCode::UNAUTHORIZED, "code_expired"),
            StoreError::TooManyAttempts => {
                Self::new(StatusCode::UNAUTHORIZED, "code_attempts_exceeded")
            }
            StoreError::DeviceLimit => Self::new(StatusCode::CONFLICT, "device_limit"),
            StoreError::QuotaExceeded => Self::new(StatusCode::PAYLOAD_TOO_LARGE, "quota_exceeded"),
            // The oldest messages expire within minutes.
            StoreError::TooManyMessages => Self::too_many(60),
            StoreError::LedgerLimit => Self::new(StatusCode::CONFLICT, "ledger_limit"),
            StoreError::LedgerErased => Self::new(StatusCode::GONE, "ledger_erased"),
            StoreError::NotFound => Self::new(StatusCode::NOT_FOUND, "not_found"),
            StoreError::Sql(message) => {
                tracing::error!("storage: {message}");
                Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal")
            }
        }
    }
}

type ApiResult<T> = Result<T, ApiError>;

// ----- extractors ---------------------------------------------------------

/// The client's address, for limits. Behind a proxy, the last address of
/// `X-Forwarded-For`: the proxy wrote that one itself, while anything before it
/// may have come with the request.
pub struct ClientIp(pub String);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        if state.config.trust_forwarded_for
            && let Some(last) = parts
                .headers
                .get_all("x-forwarded-for")
                .iter()
                .next_back()
                .and_then(|v| v.to_str().ok())
                .and_then(|v| v.rsplit(',').next())
                .and_then(|v| v.trim().parse().ok())
        {
            return Ok(Self(limit_address(last)));
        }
        let address = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map_or_else(|| "unknown".to_owned(), |info| limit_address(info.0.ip()));
        Ok(Self(address))
    }
}

/// The part of an address the limits count: a home or a server gets a whole
/// IPv6 /64, so its single addresses would be a limit each.
fn limit_address(address: IpAddr) -> String {
    match address.to_canonical() {
        IpAddr::V4(v4) => v4.to_string(),
        IpAddr::V6(v6) => {
            let [a, b, c, d, ..] = v6.segments();
            format!("{a:x}:{b:x}:{c:x}:{d:x}::/64")
        }
    }
}

/// A signed-in device, from `Authorization: Bearer <access token>`.
pub struct Device(pub Session);

impl FromRequestParts<AppState> for Device {
    type Rejection = ApiError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = bearer(&parts.headers)
            .ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "unauthorized"))?;
        let now = now();
        let session = state
            .store
            .session_for_access_token(&hash_secret(&token), now)?
            .ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "unauthorized"))?;
        state
            .limiter
            .check(
                &format!("device:{}:{}", session.account_id, session.device_id),
                limits::PER_DEVICE,
                now,
            )
            .map_err(ApiError::too_many)?;
        Ok(Self(session))
    }
}

/// After a long poll: a device revoked while it waited gets nothing more.
fn still_signed_in(state: &AppState, session: &Session) -> ApiResult<()> {
    if state.store.is_signed_in(session)? {
        Ok(())
    } else {
        Err(ApiError::new(StatusCode::UNAUTHORIZED, "unauthorized"))
    }
}

fn bearer(headers: &HeaderMap) -> Option<String> {
    let value = headers.get("authorization")?.to_str().ok()?;
    let token = value
        .strip_prefix("Bearer ")
        .or_else(|| value.strip_prefix("bearer "))?
        .trim();
    (!token.is_empty()).then(|| token.to_owned())
}

// ----- secrets ------------------------------------------------------------

/// Only hashes of tokens and codes are stored: a copy of the database does not sign anyone in.
pub fn hash_secret(secret: &str) -> String {
    Sha256::digest(secret.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn code_hash(email: &str, code: &str) -> String {
    hash_secret(&format!("login-code\0{email}\0{code}"))
}

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut bytes = [0_u8; N];
    getrandom::fill(&mut bytes).expect("the OS random source is available");
    bytes
}

fn new_token() -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(random_bytes::<32>())
}

/// Six uniformly random digits.
fn new_code() -> String {
    loop {
        let value = u32::from_le_bytes(random_bytes::<4>());
        // Reject the top slice so every code is equally likely.
        if value < u32::MAX - (u32::MAX % 1_000_000) {
            return format!("{:06}", value % 1_000_000);
        }
    }
}

fn valid_email(email: &str) -> bool {
    let mut parts = email.split('@');
    matches!((parts.next(), parts.next(), parts.next()), (Some(user), Some(domain), None)
        if !user.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.'))
        && email.len() <= 254
        && !email.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn valid_device_id(id: &str) -> bool {
    (1..=64).contains(&id.len())
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

// ----- auth ---------------------------------------------------------------

#[derive(Deserialize)]
struct EmailStart {
    email: String,
}

async fn email_start(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<EmailStart>,
) -> ApiResult<impl IntoResponse> {
    let now = now();
    state
        .limiter
        .check(&format!("ip:{}", ip.0), limits::AUTH_PER_IP, now)
        .map_err(ApiError::too_many)?;
    let email = normalize_email(&body.email);
    if !valid_email(&email) {
        return Err(ApiError::bad("email_invalid"));
    }
    // A private relay says so plainly: the person can ask its owner to add them.
    if !state.config.email_allowed(&email) {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "email_not_allowed"));
    }
    let config = &state.config;
    let requester = hash_secret(&format!("login-from\0{email}\0{}", ip.0));
    // Before the limits, so that asking too soon does not use them up.
    state
        .store
        .check_resend(&email, &requester, now, config.code_resend_s)?;
    for (key, rule) in [
        (
            format!("codes:{email}:{}", ip.0),
            limits::CODES_PER_EMAIL_AND_IP,
        ),
        (format!("codes:{email}"), limits::CODES_PER_EMAIL),
    ] {
        state
            .limiter
            .check(&key, rule, now)
            .map_err(ApiError::too_many)?;
    }
    let code = new_code();
    let login_id = new_token();
    state.store.start_login(
        &hash_secret(&login_id),
        &email,
        &requester,
        &code_hash(&email, &code),
        now,
        config.code_ttl_s,
    )?;
    if let Err(error) = state
        .mailer
        .send_code(&email, &code, config.code_ttl_s / 60)
        .await
    {
        tracing::error!("could not send a login code: {error}");
        state.store.cancel_login(&hash_secret(&login_id))?;
        return Err(ApiError::new(StatusCode::BAD_GATEWAY, "mail_failed"));
    }
    Ok((
        StatusCode::ACCEPTED,
        Json(json!({
            "login_id": login_id,
            "expires_in": config.code_ttl_s,
            "resend_after": config.code_resend_s,
        })),
    ))
}

#[derive(Deserialize)]
struct EmailVerify {
    email: String,
    /// From `email/start`: only the device that asked for the code knows it.
    #[serde(default)]
    login_id: String,
    code: String,
    /// The device's sync id, so the relay and local-network sync name it the same way.
    device_id: String,
    device_name: String,
}

#[derive(Serialize)]
struct SignedIn {
    account_id: String,
    email: String,
    device_id: String,
    /// Long-lived: keep it in the OS secure storage; trade it for access tokens.
    device_token: String,
    access_token: String,
    expires_in: i64,
}

async fn email_verify(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<EmailVerify>,
) -> ApiResult<Json<SignedIn>> {
    let now = now();
    state
        .limiter
        .check(&format!("ip:{}", ip.0), limits::AUTH_PER_IP, now)
        .map_err(ApiError::too_many)?;
    let email = normalize_email(&body.email);
    if body.login_id.is_empty() {
        return Err(ApiError::bad("login_id_missing"));
    }
    let code: String = body.code.chars().filter(char::is_ascii_digit).collect();
    let name = body.device_name.trim();
    if !valid_device_id(&body.device_id) {
        return Err(ApiError::bad("device_id_invalid"));
    }
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::bad("device_name_invalid"));
    }
    if code.len() != 6 {
        return Err(ApiError::new(StatusCode::UNAUTHORIZED, "code_invalid"));
    }
    state.store.verify_login(
        &hash_secret(&body.login_id),
        &email,
        &code_hash(&email, &code),
        now,
        state.config.code_attempts,
    )?;
    // The allow-list may have changed while the code was on its way.
    if !state.config.email_allowed(&email) {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "email_not_allowed"));
    }
    finish_sign_in(&state, email, body.device_id, name, now).map(Json)
}

/// Signs `device_id` in to the account of `email` (created on first sign-in).
fn finish_sign_in(
    state: &AppState,
    email: String,
    device_id: String,
    name: &str,
    now: i64,
) -> ApiResult<SignedIn> {
    let account_id = state.store.account_for_email(&email, &new_token(), now)?;
    let device_token = new_token();
    state.store.register_device(
        &account_id,
        &device_id,
        name,
        &hash_secret(&device_token),
        now,
        state.config.max_devices,
    )?;
    let session = Session {
        account_id: account_id.clone(),
        device_id: device_id.clone(),
    };
    let access_token = issue_access(state, &session, now)?;
    Ok(SignedIn {
        account_id,
        email,
        device_id,
        device_token,
        access_token,
        expires_in: state.config.access_ttl_s,
    })
}

async fn auth_methods(State(state): State<AppState>) -> Json<serde_json::Value> {
    Json(json!({
        "email": true,
        "google": state.google.as_ref().map(|google| json!({
            "client_id": google.client_id(),
            "auth_url": crate::google::AUTH_URL,
        })),
    }))
}

#[derive(Deserialize)]
struct GoogleSignIn {
    code: String,
    code_verifier: String,
    redirect_uri: String,
    device_id: String,
    device_name: String,
}

async fn google_sign_in(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<GoogleSignIn>,
) -> ApiResult<Json<SignedIn>> {
    let now = now();
    state
        .limiter
        .check(&format!("ip:{}", ip.0), limits::AUTH_PER_IP, now)
        .map_err(ApiError::too_many)?;
    let Some(google) = state.google.as_ref() else {
        return Err(ApiError::new(StatusCode::NOT_FOUND, "google_disabled"));
    };
    let name = body.device_name.trim();
    if !valid_device_id(&body.device_id) {
        return Err(ApiError::bad("device_id_invalid"));
    }
    if name.is_empty() || name.chars().count() > 100 {
        return Err(ApiError::bad("device_name_invalid"));
    }
    // The app's own loopback listener is the only redirect it may name.
    let loopback = body
        .redirect_uri
        .strip_prefix("http://127.0.0.1:")
        .is_some_and(|rest| rest.chars().next().is_some_and(|c| c.is_ascii_digit()));
    if body.code.is_empty() || body.code.len() > 2048 || !loopback || body.code_verifier.len() < 43
    {
        return Err(ApiError::bad("google_request_invalid"));
    }
    let email = google
        .exchange(&body.code, &body.code_verifier, &body.redirect_uri, now)
        .await
        .map_err(|error| match error {
            GoogleError::Refused => ApiError::new(StatusCode::UNAUTHORIZED, "google_refused"),
            GoogleError::Unavailable => {
                ApiError::new(StatusCode::BAD_GATEWAY, "google_unavailable")
            }
            GoogleError::BadToken => ApiError::new(StatusCode::UNAUTHORIZED, "google_refused"),
            GoogleError::EmailUnverified => {
                ApiError::new(StatusCode::FORBIDDEN, "google_email_unverified")
            }
        })?;
    let email = normalize_email(&email);
    if !state.config.email_allowed(&email) {
        return Err(ApiError::new(StatusCode::FORBIDDEN, "email_not_allowed"));
    }
    finish_sign_in(&state, email, body.device_id, name, now).map(Json)
}

fn issue_access(state: &AppState, session: &Session, now: i64) -> ApiResult<String> {
    let token = new_token();
    state.store.add_access_token(
        session,
        &hash_secret(&token),
        now + state.config.access_ttl_s,
    )?;
    Ok(token)
}

#[derive(Deserialize)]
struct Refresh {
    device_token: String,
}

async fn refresh(
    State(state): State<AppState>,
    ip: ClientIp,
    Json(body): Json<Refresh>,
) -> ApiResult<impl IntoResponse> {
    let now = now();
    state
        .limiter
        .check(&format!("ip:{}", ip.0), limits::AUTH_PER_IP, now)
        .map_err(ApiError::too_many)?;
    // A revoked device or a deleted account lands here: the app signs out.
    let session = state
        .store
        .session_for_device_token(&hash_secret(&body.device_token))?
        .ok_or_else(|| ApiError::new(StatusCode::UNAUTHORIZED, "signed_out"))?;
    let access_token = issue_access(&state, &session, now)?;
    Ok(Json(
        json!({ "access_token": access_token, "expires_in": state.config.access_ttl_s }),
    ))
}

async fn logout(State(state): State<AppState>, Device(session): Device) -> ApiResult<StatusCode> {
    state
        .store
        .remove_device(&session.account_id, &session.device_id)?;
    Ok(StatusCode::NO_CONTENT)
}

// ----- account ------------------------------------------------------------

async fn account(
    State(state): State<AppState>,
    Device(session): Device,
) -> ApiResult<impl IntoResponse> {
    let store = &state.store;
    let devices: Vec<_> = store
        .devices(&session.account_id)?
        .into_iter()
        .map(|d| {
            json!({
                "id": d.id, "name": d.name, "created_at": d.created_at, "last_seen": d.last_seen,
                "current": d.id == session.device_id,
            })
        })
        .collect();
    Ok(Json(json!({
        "account_id": session.account_id,
        "email": store.account_email(&session.account_id)?,
        "devices": devices,
        "max_devices": state.config.max_devices,
        "used_bytes": store.used_bytes(&session.account_id)?,
        "quota_bytes": state.config.quota_bytes,
        "has_key_backup": store.has_key_backup(&session.account_id)?,
    })))
}

async fn delete_account(
    State(state): State<AppState>,
    Device(session): Device,
) -> ApiResult<StatusCode> {
    state.store.delete_account(&session.account_id)?;
    state.waiter(&session.account_id).notify_waiters();
    Ok(StatusCode::NO_CONTENT)
}

async fn revoke_device(
    State(state): State<AppState>,
    Device(session): Device,
    Path(device_id): Path<String>,
) -> ApiResult<StatusCode> {
    state.store.remove_device(&session.account_id, &device_id)?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct KeyBackup {
    blob: String,
    #[serde(default)]
    ledger: String,
}

#[derive(Deserialize)]
struct LedgerQuery {
    #[serde(default)]
    ledger: String,
}

/// An opaque ledger (profile) id: empty for the account's only ledger, else
/// up to 64 letters, digits, `-` and `_`. The relay never learns more of it.
fn ledger_id(ledger: &str) -> ApiResult<&str> {
    let valid = ledger.len() <= 64
        && ledger
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
    if valid {
        Ok(ledger)
    } else {
        Err(ApiError::bad("ledger_invalid"))
    }
}

async fn get_key_backup(
    State(state): State<AppState>,
    Device(session): Device,
    Query(query): Query<LedgerQuery>,
) -> ApiResult<impl IntoResponse> {
    let ledger = ledger_id(&query.ledger)?;
    Ok(Json(
        json!({ "blob": state.store.key_backup(&session.account_id, ledger)? }),
    ))
}

async fn put_key_backup(
    State(state): State<AppState>,
    Device(session): Device,
    Json(body): Json<KeyBackup>,
) -> ApiResult<StatusCode> {
    if body.blob.is_empty() || body.blob.len() > MAX_KEY_BACKUP_BYTES {
        return Err(ApiError::bad("blob_invalid"));
    }
    let ledger = ledger_id(&body.ledger)?;
    state.store.check_not_erased(&session, ledger)?;
    state.store.set_key_backup(
        &session.account_id,
        ledger,
        Some(&body.blob),
        state.config.quota_bytes,
    )?;
    Ok(StatusCode::NO_CONTENT)
}

async fn delete_key_backup(
    State(state): State<AppState>,
    Device(session): Device,
    Query(query): Query<LedgerQuery>,
) -> ApiResult<StatusCode> {
    state.store.set_key_backup(
        &session.account_id,
        ledger_id(&query.ledger)?,
        None,
        state.config.quota_bytes,
    )?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_key_backups(
    State(state): State<AppState>,
    Device(session): Device,
) -> ApiResult<impl IntoResponse> {
    let backups: Vec<_> = state
        .store
        .key_backups(&session.account_id)?
        .into_iter()
        .map(|(ledger, blob)| json!({ "ledger": ledger, "blob": blob }))
        .collect();
    Ok(Json(json!({ "backups": backups })))
}

// ----- one ledger -----------------------------------------------------------

async fn erase_ledger(
    State(state): State<AppState>,
    Device(session): Device,
    Query(query): Query<LedgerQuery>,
) -> ApiResult<StatusCode> {
    state
        .store
        .erase_ledger(&session.account_id, ledger_id(&query.ledger)?)?;
    state.waiter(&session.account_id).notify_waiters();
    Ok(StatusCode::NO_CONTENT)
}

async fn resume_ledger(
    State(state): State<AppState>,
    Device(session): Device,
    Json(body): Json<LedgerQuery>,
) -> ApiResult<impl IntoResponse> {
    let erased = state
        .store
        .resume_ledger(&session, ledger_id(&body.ledger)?)?;
    Ok(Json(json!({ "erased": erased })))
}

// ----- change feed ----------------------------------------------------------

#[derive(Deserialize)]
struct PushChanges {
    changes: Vec<NewChange>,
    #[serde(default)]
    ledger: String,
}

async fn push_changes(
    State(state): State<AppState>,
    Device(session): Device,
    Json(body): Json<PushChanges>,
) -> ApiResult<impl IntoResponse> {
    if body.changes.is_empty() || body.changes.len() > MAX_PAGE {
        return Err(ApiError::bad("page_size_invalid"));
    }
    if body.changes.iter().any(|c| {
        c.entity.is_empty() || c.entity.len() > 128 || c.hlc.is_empty() || c.hlc.len() > 128
    }) {
        return Err(ApiError::bad("change_invalid"));
    }
    let seq = state.store.push_changes(
        &session.account_id,
        &session.device_id,
        ledger_id(&body.ledger)?,
        &body.changes,
        now(),
        state.config.quota_bytes,
    )?;
    state.waiter(&session.account_id).notify_waiters();
    Ok(Json(json!({ "seq": seq })))
}

#[derive(Deserialize)]
struct PullQuery {
    #[serde(default)]
    since: i64,
    limit: Option<usize>,
    /// Seconds to hold the request open when nothing is new (long poll).
    #[serde(default)]
    wait: u64,
    #[serde(default)]
    ledger: String,
}

async fn pull_changes(
    State(state): State<AppState>,
    Device(session): Device,
    Query(query): Query<PullQuery>,
) -> ApiResult<impl IntoResponse> {
    let limit = query.limit.unwrap_or(MAX_PAGE).clamp(1, MAX_PAGE);
    let ledger = ledger_id(&query.ledger)?;
    state.store.check_not_erased(&session, ledger)?;
    let waiter = state.waiter(&session.account_id);
    let notified = waiter.notified();
    tokio::pin!(notified);
    // Registered before reading, so a push between the read and the wait is not missed.
    notified.as_mut().enable();
    let mut page = state.store.changes_since(
        &session.account_id,
        &session.device_id,
        ledger,
        query.since,
        limit,
    )?;
    let missed = |state: &AppState| {
        state
            .store
            .missed_through(&session.account_id, &session.device_id, ledger, query.since)
    };
    let mut expired = missed(&state)?;
    if page.0.is_empty() && !page.2 && expired.is_none() && query.wait > 0 {
        let wait = Duration::from_secs(query.wait.min(MAX_WAIT_S));
        if tokio::time::timeout(wait, notified).await.is_ok() {
            still_signed_in(&state, &session)?;
            state.store.check_not_erased(&session, ledger)?;
            page = state.store.changes_since(
                &session.account_id,
                &session.device_id,
                ledger,
                query.since,
                limit,
            )?;
            expired = missed(&state)?;
        }
    }
    let (changes, mut next, more) = page;
    // Confirming the last page also gets the device past what expired.
    if !more {
        next = next.max(expired.unwrap_or(0));
    }
    Ok(Json(json!({
        "changes": changes, "next": next, "more": more, "missed": expired.is_some(),
    })))
}

#[derive(Deserialize)]
struct Ack {
    seq: i64,
    #[serde(default)]
    ledger: String,
}

async fn ack_changes(
    State(state): State<AppState>,
    Device(session): Device,
    Json(body): Json<Ack>,
) -> ApiResult<StatusCode> {
    state.store.ack(
        &session.account_id,
        &session.device_id,
        ledger_id(&body.ledger)?,
        body.seq,
    )?;
    Ok(StatusCode::NO_CONTENT)
}

// ----- messages -----------------------------------------------------------

#[derive(Deserialize)]
struct SendMessage {
    /// A device id of the account, or `*` for every other device.
    to: String,
    /// Opaque to the relay (pairing messages are encrypted by the devices).
    body: String,
}

async fn send_message(
    State(state): State<AppState>,
    Device(session): Device,
    Json(body): Json<SendMessage>,
) -> ApiResult<impl IntoResponse> {
    if body.body.is_empty() || body.body.len() > MAX_MESSAGE_BYTES {
        return Err(ApiError::bad("message_invalid"));
    }
    if body.to != "*" && !valid_device_id(&body.to) {
        return Err(ApiError::bad("device_id_invalid"));
    }
    let id = state.store.send_message(
        &session.account_id,
        &session.device_id,
        &body.to,
        &body.body,
        now(),
        state.config.message_ttl_s,
    )?;
    state.waiter(&session.account_id).notify_waiters();
    Ok((StatusCode::CREATED, Json(json!({ "id": id }))))
}

#[derive(Deserialize)]
struct MessagesQuery {
    /// Last broadcast message already seen.
    #[serde(default)]
    since: i64,
    #[serde(default)]
    wait: u64,
}

async fn take_messages(
    State(state): State<AppState>,
    Device(session): Device,
    Query(query): Query<MessagesQuery>,
) -> ApiResult<impl IntoResponse> {
    let waiter = state.waiter(&session.account_id);
    let notified = waiter.notified();
    tokio::pin!(notified);
    notified.as_mut().enable();
    let mut messages =
        state
            .store
            .take_messages(&session.account_id, &session.device_id, query.since)?;
    if messages.is_empty() && query.wait > 0 {
        let wait = Duration::from_secs(query.wait.min(MAX_WAIT_S));
        if tokio::time::timeout(wait, notified).await.is_ok() {
            still_signed_in(&state, &session)?;
            messages =
                state
                    .store
                    .take_messages(&session.account_id, &session.device_id, query.since)?;
        }
    }
    Ok(Json(json!({ "messages": messages })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codes_are_six_digits() {
        for _ in 0..200 {
            let code = new_code();
            assert_eq!(code.len(), 6);
            assert!(code.chars().all(|c| c.is_ascii_digit()));
        }
    }

    #[test]
    fn limits_count_an_ipv6_network_as_one_address() {
        let key = |address: &str| limit_address(address.parse().unwrap());
        assert_eq!(key("2001:db8:1:2::1"), key("2001:db8:1:2:ffff::9"));
        assert_ne!(key("2001:db8:1:2::1"), key("2001:db8:1:3::1"));
        assert_eq!(key("::ffff:192.0.2.1"), "192.0.2.1");
    }

    #[test]
    fn validates_emails_and_device_ids() {
        assert!(valid_email("me@example.com"));
        assert!(!valid_email("me@example"));
        assert!(!valid_email("a b@example.com"));
        assert!(!valid_email("a@b@example.com"));
        assert!(valid_device_id("0193a1b2-7f3a-4c00-9e1f-123456789abc"));
        assert!(!valid_device_id("../etc"));
    }
}
