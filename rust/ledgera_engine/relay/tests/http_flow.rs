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
        let (status, _) = self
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
                Some(json!({ "email": "me@example.com", "code": code, "device_id": device, "device_name": device })),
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
    // Each code can be asked for once a minute.
    let (_, laptop) = relay.sign_in("laptop").await;
    relay.state.store.cancel_login("me@example.com").unwrap();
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
    relay.state.store.cancel_login("me@example.com").unwrap();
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
    let relay = Relay::private();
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

    relay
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

    let wrong = json!({ "email": "me@example.com", "code": "000000", "device_id": "laptop", "device_name": "Laptop" });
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
    relay.state.store.cancel_login("me@example.com").unwrap();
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
        quota_bytes: 200,
        ..Config::default()
    });
    let (_, laptop) = relay.sign_in("laptop").await;
    relay.state.store.cancel_login("me@example.com").unwrap();

    relay
        .call(
            "POST",
            "/v1/auth/email/start",
            None,
            Some(json!({ "email": "me@example.com" })),
        )
        .await;
    let code = relay.last_code();
    let (status, body) = relay
        .call("POST", "/v1/auth/email/verify", None, Some(json!({ "email": "me@example.com", "code": code, "device_id": "phone", "device_name": "Phone" })))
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
    relay.state.store.cancel_login("me@example.com").unwrap();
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
