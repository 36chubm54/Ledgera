//! The relay over HTTP, end to end: sign in by code on two devices, exchange
//! changes, long-poll, messages, quotas and revocation.

use axum::Router;
use axum::body::Body;
use axum::http::{Request, StatusCode};
use http_body_util::BodyExt;
use ledgera_relay::{AppState, Config, MailConfig};
use serde_json::{Value, json};
use std::time::Duration;
use tower::ServiceExt;

struct Relay {
    state: AppState,
    app: Router,
}

impl Relay {
    fn new(config: Config) -> Self {
        let (state, app) = ledgera_relay::build(Config {
            db_path: ":memory:".into(),
            mail: MailConfig::Memory,
            ..config
        })
        .unwrap();
        Self { state, app }
    }

    fn private() -> Self {
        Self::new(Config {
            allowed_emails: vec!["me@example.com".into()],
            // Tests sign in back to back.
            code_resend_s: 0,
            ..Config::default()
        })
    }

    async fn call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut request = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            request = request.header("authorization", format!("Bearer {token}"));
        }
        let request = match body {
            Some(body) => request
                .header("content-type", "application/json")
                .body(Body::from(body.to_string())),
            None => request.body(Body::empty()),
        }
        .unwrap();
        let response = self.app.clone().oneshot(request).await.unwrap();
        let status = response.status();
        let bytes = response.into_body().collect().await.unwrap().to_bytes();
        let value = if bytes.is_empty() {
            Value::Null
        } else {
            serde_json::from_slice(&bytes).unwrap()
        };
        (status, value)
    }

    fn last_code(&self) -> String {
        self.state.mailer.sent().last().unwrap().1.clone()
    }

    /// Signs `device` in and returns (device token, access token).
    async fn sign_in(&self, device: &str) -> (String, String) {
        let (status, started) = self
            .call(
                "POST",
                "/v1/auth/email/start",
                None,
                Some(json!({ "email": " Me@Example.com " })),
            )
            .await;
        assert_eq!(status, StatusCode::ACCEPTED);
        let code = self.last_code();
        let (status, body) = self
            .call(
                "POST",
                "/v1/auth/email/verify",
                None,
                Some(json!({ "email": "me@example.com", "login_id": started["login_id"], "code": code, "device_id": device, "device_name": device })),
            )
            .await;
        assert_eq!(status, StatusCode::OK, "{body}");
        assert_eq!(body["email"], "me@example.com");
        (
            body["device_token"].as_str().unwrap().into(),
            body["access_token"].as_str().unwrap().into(),
        )
    }
}

fn change(entity: &str) -> Value {
    json!({ "entity": entity, "hlc": "1766400000000-0000-dev", "deleted": false, "blob": "c2VhbGVk" })
}

#[tokio::test]
async fn two_devices_exchange_changes_through_the_relay() {
    let relay = Relay::private();
    let (_, laptop) = relay.sign_in("laptop").await;
    let (_, phone) = relay.sign_in("phone").await;

    let (status, body) = relay
        .call(
            "POST",
            "/v1/changes",
            Some(&laptop),
            Some(json!({ "changes": [change("e1"), change("e2")] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let seq = body["seq"].as_i64().unwrap();

    let (_, mine) = relay
        .call("GET", "/v1/changes?since=0", Some(&laptop), None)
        .await;
    assert_eq!(
        mine["changes"].as_array().unwrap().len(),
        0,
        "a device does not get its own changes back"
    );

    let (_, page) = relay
        .call("GET", "/v1/changes?since=0&limit=1", Some(&phone), None)
        .await;
    assert_eq!(page["changes"][0]["entity"], "e1");
    assert_eq!(page["changes"][0]["author"], "laptop");
    assert_eq!(page["more"], true);
    let next = page["next"].as_i64().unwrap();
    let (_, page) = relay
        .call(
            "GET",
            &format!("/v1/changes?since={next}"),
            Some(&phone),
            None,
        )
        .await;
    assert_eq!(page["changes"][0]["entity"], "e2");
    assert_eq!(page["next"].as_i64().unwrap(), seq);

    let (status, _) = relay
        .call(
            "POST",
            "/v1/changes/ack",
            Some(&phone),
            Some(json!({ "seq": seq })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, account) = relay.call("GET", "/v1/account", Some(&laptop), None).await;
    assert_eq!(
        account["used_bytes"], 0,
        "confirmed by every device, so dropped"
    );
    assert_eq!(account["devices"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn long_poll_wakes_on_a_new_change() {
    let relay = Relay::private();
    let (_, laptop) = relay.sign_in("laptop").await;
    let (_, phone) = relay.sign_in("phone").await;

    let waiting = {
        let relay_app = relay.app.clone();
        let phone = phone.clone();
        tokio::spawn(async move {
            let request = Request::get("/v1/changes?since=0&wait=10")
                .header("authorization", format!("Bearer {phone}"))
                .body(Body::empty())
                .unwrap();
            let response = relay_app.oneshot(request).await.unwrap();
            let bytes = response.into_body().collect().await.unwrap().to_bytes();
            serde_json::from_slice::<Value>(&bytes).unwrap()
        })
    };
    tokio::time::sleep(Duration::from_millis(100)).await;
    relay
        .call(
            "POST",
            "/v1/changes",
            Some(&laptop),
            Some(json!({ "changes": [change("e1")] })),
        )
        .await;
    let page = tokio::time::timeout(Duration::from_secs(5), waiting)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(page["changes"][0]["entity"], "e1");
}

#[tokio::test]
async fn sign_in_rules() {
    let relay = Relay::new(Config {
        allowed_emails: vec!["me@example.com".into()],
        ..Config::default()
    });
    let (status, body) = relay
        .call(
            "POST",
            "/v1/auth/email/start",
            None,
            Some(json!({ "email": "stranger@example.com" })),
        )
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::FORBIDDEN, Some("email_not_allowed"))
    );

    let (_, started) = relay
        .call(
            "POST",
            "/v1/auth/email/start",
            None,
            Some(json!({ "email": "me@example.com" })),
        )
        .await;
    let (status, body) = relay
        .call(
            "POST",
            "/v1/auth/email/start",
            None,
            Some(json!({ "email": "me@example.com" })),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(body["retry_after"].as_i64().unwrap() > 0);

    let wrong = json!({ "email": "me@example.com", "login_id": started["login_id"], "code": "000000", "device_id": "laptop", "device_name": "Laptop" });
    let right_code = relay.last_code();
    if right_code != "000000" {
        let (status, body) = relay
            .call("POST", "/v1/auth/email/verify", None, Some(wrong))
            .await;
        assert_eq!(
            (status, body["error"].as_str()),
            (StatusCode::UNAUTHORIZED, Some("code_invalid"))
        );
    }
    let (status, _) = relay
        .call("GET", "/v1/account", Some("nonsense"), None)
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn refresh_logout_and_revoke() {
    let relay = Relay::private();
    let (laptop_device, laptop) = relay.sign_in("laptop").await;
    let (phone_device, _) = relay.sign_in("phone").await;

    let (status, body) = relay
        .call(
            "POST",
            "/v1/auth/refresh",
            None,
            Some(json!({ "device_token": laptop_device })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert!(body["access_token"].as_str().is_some());

    let (status, _) = relay
        .call("DELETE", "/v1/devices/phone", Some(&laptop), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = relay
        .call(
            "POST",
            "/v1/auth/refresh",
            None,
            Some(json!({ "device_token": phone_device })),
        )
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("signed_out"))
    );

    let (status, _) = relay
        .call("POST", "/v1/auth/logout", Some(&laptop), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = relay.call("GET", "/v1/account", Some(&laptop), None).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn quota_device_limit_and_key_backup() {
    let relay = Relay::new(Config {
        allowed_emails: vec!["me@example.com".into()],
        max_devices: 1,
        code_resend_s: 0,
        quota_bytes: 200,
        ..Config::default()
    });
    let (_, laptop) = relay.sign_in("laptop").await;

    let (_, started) = relay
        .call(
            "POST",
            "/v1/auth/email/start",
            None,
            Some(json!({ "email": "me@example.com" })),
        )
        .await;
    let code = relay.last_code();
    let (status, body) = relay
        .call("POST", "/v1/auth/email/verify", None, Some(json!({ "email": "me@example.com", "login_id": started["login_id"], "code": code, "device_id": "phone", "device_name": "Phone" })))
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::CONFLICT, Some("device_limit"))
    );

    let big = json!({ "changes": [{ "entity": "e", "hlc": "h", "blob": "x".repeat(300) }] });
    let (status, body) = relay
        .call("POST", "/v1/changes", Some(&laptop), Some(big))
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::PAYLOAD_TOO_LARGE, Some("quota_exceeded"))
    );

    let (status, _) = relay
        .call(
            "PUT",
            "/v1/account/key-backup",
            Some(&laptop),
            Some(json!({ "blob": "wrapped" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = relay
        .call("GET", "/v1/account/key-backup", Some(&laptop), None)
        .await;
    assert_eq!(body["blob"], "wrapped");

    let (status, _) = relay
        .call("DELETE", "/v1/account", Some(&laptop), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = relay.call("GET", "/v1/account", Some(&laptop), None).await;
    assert_eq!(
        status,
        StatusCode::UNAUTHORIZED,
        "the account and its tokens are gone"
    );
}

#[tokio::test]
async fn messages_between_devices() {
    let relay = Relay::private();
    let (_, laptop) = relay.sign_in("laptop").await;
    let (_, phone) = relay.sign_in("phone").await;

    let (status, _) = relay
        .call(
            "POST",
            "/v1/messages",
            Some(&phone),
            Some(json!({ "to": "*", "body": "pair-request" })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let (_, inbox) = relay.call("GET", "/v1/messages", Some(&laptop), None).await;
    assert_eq!(inbox["messages"][0]["body"], "pair-request");
    assert_eq!(inbox["messages"][0]["sender"], "phone");

    relay
        .call(
            "POST",
            "/v1/messages",
            Some(&laptop),
            Some(json!({ "to": "phone", "body": "pair-answer" })),
        )
        .await;
    let (_, inbox) = relay.call("GET", "/v1/messages", Some(&phone), None).await;
    assert_eq!(inbox["messages"][0]["body"], "pair-answer");
    let (_, inbox) = relay.call("GET", "/v1/messages", Some(&phone), None).await;
    assert!(
        inbox["messages"].as_array().unwrap().is_empty(),
        "handed out once"
    );
}

/// The proxy adds the real address last; what a client wrote before it does not
/// give it a fresh limit.
#[tokio::test]
async fn a_forged_forwarded_address_does_not_pass_the_limit() {
    let relay = Relay::new(Config {
        trust_forwarded_for: true,
        ..Config::default()
    });
    let mut refused = 0;
    for n in 0..40 {
        let request = Request::builder()
            .method("POST")
            .uri("/v1/auth/email/start")
            .header("content-type", "application/json")
            .header("x-forwarded-for", format!("10.0.0.{n}, 192.0.2.7"))
            .body(Body::from(json!({ "email": "a@example.com" }).to_string()))
            .unwrap();
        let response = relay.app.clone().oneshot(request).await.unwrap();
        refused += usize::from(response.status() == StatusCode::TOO_MANY_REQUESTS);
    }
    assert_eq!(refused, 20);
}

#[tokio::test]
async fn a_device_revoked_while_it_waits_gets_nothing() {
    for path in [
        "/v1/changes?since=0&wait=20",
        "/v1/messages?since=0&wait=20",
    ] {
        let relay = Relay::private();
        let (_, laptop) = relay.sign_in("laptop").await;
        let (_, phone) = relay.sign_in("phone").await;
        let act = async {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let (status, _) = relay
                .call("DELETE", "/v1/devices/phone", Some(&laptop), None)
                .await;
            assert_eq!(status, StatusCode::NO_CONTENT);
            let (status, _) = relay
                .call(
                    "POST",
                    "/v1/changes",
                    Some(&laptop),
                    Some(json!({ "changes": [change("secret")] })),
                )
                .await;
            assert_eq!(status, StatusCode::OK);
        };
        let ((status, body), ()) = tokio::join!(relay.call("GET", path, Some(&phone), None), act);
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{path}: {body}");
    }
}

/// A stand-in for Google's token endpoint on 127.0.0.1: the code decides the
/// answer ("me", "stranger", "unverified"; anything else is refused).
async fn fake_google() -> String {
    use base64::Engine as _;
    async fn token(body: String) -> (StatusCode, axum::Json<Value>) {
        let field = |name: &str| {
            body.split('&')
                .find_map(|pair| pair.strip_prefix(&format!("{name}=")))
                .unwrap_or_default()
                .to_owned()
        };
        if field("client_secret") != "secret" || field("code_verifier").len() < 43 {
            return (
                StatusCode::BAD_REQUEST,
                axum::Json(json!({ "error": "invalid_client" })),
            );
        }
        let (email, verified) = match field("code").as_str() {
            "me" => ("Me@Example.com", true),
            "stranger" => ("stranger@example.com", true),
            "unverified" => ("me@example.com", false),
            _ => {
                return (
                    StatusCode::BAD_REQUEST,
                    axum::Json(json!({ "error": "invalid_grant" })),
                );
            }
        };
        let b64 = |v: Value| base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(v.to_string());
        let id_token = format!(
            "{}.{}.sig",
            b64(json!({ "alg": "RS256" })),
            b64(json!({
                "iss": "https://accounts.google.com",
                "aud": "client.apps.googleusercontent.com",
                "exp": ledgera_relay::api::now() + 3600,
                "email": email,
                "email_verified": verified,
            }))
        );
        (
            StatusCode::OK,
            axum::Json(json!({ "id_token": id_token, "access_token": "x" })),
        )
    }
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/token", listener.local_addr().unwrap());
    let app = Router::new().route("/token", axum::routing::post(token));
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    url
}

#[tokio::test]
async fn google_sign_in_joins_the_email_account() {
    let (status, body) = Relay::private()
        .call("GET", "/v1/auth/methods", None, None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body["google"], Value::Null);

    let relay = Relay::new(Config {
        allowed_emails: vec!["me@example.com".into()],
        google: Some(ledgera_relay::GoogleConfig {
            client_id: "client.apps.googleusercontent.com".into(),
            client_secret: "secret".into(),
            token_url: fake_google().await,
        }),
        ..Config::default()
    });
    let (_, body) = relay.call("GET", "/v1/auth/methods", None, None).await;
    assert_eq!(
        body["google"]["client_id"],
        "client.apps.googleusercontent.com"
    );

    let google = |code: &str, device: &str, redirect: &str| {
        json!({
            "code": code,
            "code_verifier": "v".repeat(43),
            "redirect_uri": redirect,
            "device_id": device,
            "device_name": device,
        })
    };
    let loopback = "http://127.0.0.1:51234";
    // The same person by email on one device and by Google on another: one account.
    let (_, access) = relay.sign_in("laptop").await;
    let (status, body) = relay
        .call(
            "POST",
            "/v1/auth/google",
            None,
            Some(google("me", "phone", loopback)),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{body}");
    assert_eq!(body["email"], "me@example.com");
    assert!(body["device_token"].as_str().is_some_and(|t| !t.is_empty()));
    let (_, account) = relay.call("GET", "/v1/account", Some(&access), None).await;
    assert_eq!(account["devices"].as_array().unwrap().len(), 2, "{account}");

    for (code, redirect, status, error) in [
        (
            "wrong",
            loopback,
            StatusCode::UNAUTHORIZED,
            "google_refused",
        ),
        (
            "unverified",
            loopback,
            StatusCode::FORBIDDEN,
            "google_email_unverified",
        ),
        (
            "stranger",
            loopback,
            StatusCode::FORBIDDEN,
            "email_not_allowed",
        ),
        (
            "me",
            "https://evil.example/callback",
            StatusCode::BAD_REQUEST,
            "google_request_invalid",
        ),
    ] {
        let (got, body) = relay
            .call(
                "POST",
                "/v1/auth/google",
                None,
                Some(google(code, "tablet", redirect)),
            )
            .await;
        assert_eq!(
            (got, body["error"].as_str()),
            (status, Some(error)),
            "{code}"
        );
    }
}

#[tokio::test]
async fn ledgers_are_named_in_the_body_or_the_query() {
    let relay = Relay::private();
    let (_, laptop) = relay.sign_in("laptop").await;
    let (_, phone) = relay.sign_in("phone").await;
    let (status, _) = relay
        .call(
            "POST",
            "/v1/changes",
            Some(&laptop),
            Some(json!({ "ledger": "home-1", "changes": [change("e1")] })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (_, body) = relay
        .call("GET", "/v1/changes?since=0", Some(&phone), None)
        .await;
    assert_eq!(
        body["changes"].as_array().unwrap().len(),
        0,
        "other clients see the default ledger"
    );
    let (_, body) = relay
        .call(
            "GET",
            "/v1/changes?since=0&ledger=home-1",
            Some(&phone),
            None,
        )
        .await;
    assert_eq!(body["changes"].as_array().unwrap().len(), 1);
    let (status, body) = relay
        .call(
            "GET",
            "/v1/changes?since=0&ledger=no%20spaces",
            Some(&phone),
            None,
        )
        .await;
    assert_eq!(
        (status, body["error"].as_str()),
        (StatusCode::BAD_REQUEST, Some("ledger_invalid"))
    );
    let (status, _) = relay
        .call(
            "PUT",
            "/v1/account/key-backup",
            Some(&phone),
            Some(json!({ "ledger": "home-1", "blob": "wrapped" })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, body) = relay
        .call("GET", "/v1/account/key-backup", Some(&phone), None)
        .await;
    assert_eq!(body["blob"], Value::Null);
    let (_, body) = relay
        .call(
            "GET",
            "/v1/account/key-backup?ledger=home-1",
            Some(&phone),
            None,
        )
        .await;
    assert_eq!(body["blob"], "wrapped");
}

#[tokio::test]
async fn an_erased_ledger_is_refused_until_each_device_brings_it_back() {
    let relay = Relay::private();
    let (_, laptop) = relay.sign_in("laptop").await;
    let (_, phone) = relay.sign_in("phone").await;
    let push = |ledger: &str| Some(json!({ "ledger": ledger, "changes": [change("e1")] }));
    for ledger in ["", "home-1"] {
        let (status, _) = relay
            .call("POST", "/v1/changes", Some(&laptop), push(ledger))
            .await;
        assert_eq!(status, StatusCode::OK);
        let backup = json!({ "ledger": ledger, "blob": format!("wrapped-{ledger}") });
        relay
            .call("PUT", "/v1/account/key-backup", Some(&laptop), Some(backup))
            .await;
    }
    let (_, list) = relay
        .call("GET", "/v1/account/key-backups", Some(&phone), None)
        .await;
    assert_eq!(
        list["backups"],
        json!([{ "ledger": "", "blob": "wrapped-" }, { "ledger": "home-1", "blob": "wrapped-home-1" }])
    );

    // The phone waits for news of the ledger while the laptop erases it.
    let waiting = {
        let (app, phone) = (relay.app.clone(), phone.clone());
        tokio::spawn(async move {
            let request = Request::get("/v1/changes?since=9&wait=10&ledger=home-1")
                .header("authorization", format!("Bearer {phone}"))
                .body(Body::empty())
                .unwrap();
            app.oneshot(request).await.unwrap().status()
        })
    };
    tokio::time::sleep(Duration::from_millis(200)).await;
    let (status, _) = relay
        .call(
            "DELETE",
            "/v1/account/ledger?ledger=home-1",
            Some(&laptop),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(waiting.await.unwrap(), StatusCode::GONE);

    // Nothing on its way brings it back, not even from the device that erased it.
    for token in [&laptop, &phone] {
        let (status, body) = relay
            .call("POST", "/v1/changes", Some(token), push("home-1"))
            .await;
        assert_eq!((status, &body["error"]), (StatusCode::GONE, &json!("ledger_erased")));
    }
    let backup = json!({ "ledger": "home-1", "blob": "again" });
    let (status, _) = relay
        .call("PUT", "/v1/account/key-backup", Some(&phone), Some(backup))
        .await;
    assert_eq!(status, StatusCode::GONE);

    // The other ledger is untouched.
    let (_, page) = relay
        .call("GET", "/v1/changes?since=0", Some(&phone), None)
        .await;
    assert_eq!(page["changes"].as_array().unwrap().len(), 1);
    let (_, list) = relay
        .call("GET", "/v1/account/key-backups", Some(&phone), None)
        .await;
    assert_eq!(list["backups"].as_array().unwrap().len(), 1);

    // Turned on again by hand, on one device only.
    for erased in [true, false] {
        let (status, body) = relay
            .call(
                "PUT",
                "/v1/account/ledger",
                Some(&phone),
                Some(json!({ "ledger": "home-1" })),
            )
            .await;
        assert_eq!((status, body), (StatusCode::OK, json!({ "erased": erased })));
    }
    let (status, _) = relay
        .call("POST", "/v1/changes", Some(&phone), push("home-1"))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = relay
        .call("GET", "/v1/changes?since=0&ledger=home-1", Some(&laptop), None)
        .await;
    assert_eq!(status, StatusCode::GONE);
}
