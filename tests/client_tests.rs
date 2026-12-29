use std::collections::HashMap;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use hmac::{Hmac, Mac};
use popnow::webhook::{verify_endpoint_webhook_at, verify_task_callback_at};
use popnow::{
    new_idempotency_key, Client, CreateAssetInput, CreateTaskInput, CreateTaskOptions,
    ListAssetsOptions, ListModelsOptions, ListTasksOptions, PopNowError, UsageOptions, WaitOptions,
    WebhookError, ASSET_SOURCE_TASK_OUTPUT, CODE_GENERATION_REFUNDED, CODE_INSUFFICIENT_BALANCE,
    STATE_SUCCEEDED,
};
use serde_json::json;
use sha2::{Digest, Sha256};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

type HmacSha256 = Hmac<Sha256>;

struct RecordedRequest {
    method: String,
    path: String,
    headers: HashMap<String, String>,
    body: Vec<u8>,
}

struct MockResponse {
    status: u16,
    headers: Vec<(String, String)>,
    body: String,
}

impl MockResponse {
    fn json(status: u16, body: serde_json::Value) -> Self {
        Self {
            status,
            headers: vec![("Content-Type".to_string(), "application/json".to_string())],
            body: body.to_string(),
        }
    }
}

async fn start_mock_server<F>(handler: F) -> String
where
    F: Fn(RecordedRequest) -> MockResponse + Send + Sync + 'static,
{
    let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = listener.local_addr().expect("local_addr");
    let handler = Arc::new(handler);

    tokio::spawn(async move {
        loop {
            let Ok((mut stream, _)) = listener.accept().await else {
                break;
            };
            let handler = Arc::clone(&handler);
            tokio::spawn(async move {
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let header_end;
                loop {
                    let n = match stream.read(&mut chunk).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => n,
                    };
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        header_end = pos + 4;
                        break;
                    }
                }
                let header_text = String::from_utf8_lossy(&buf[..header_end - 4]);
                let mut lines = header_text.lines();
                let first = lines.next().unwrap_or("");
                let mut parts = first.split_whitespace();
                let method = parts.next().unwrap_or("GET").to_string();
                let path = parts.next().unwrap_or("/").to_string();

                let mut headers = HashMap::new();
                let mut content_length = 0usize;
                for line in lines {
                    if let Some((k, v)) = line.split_once(':') {
                        let k_lower = k.trim().to_ascii_lowercase();
                        let v_trim = v.trim().to_string();
                        if k_lower == "content-length" {
                            content_length = v_trim.parse().unwrap_or(0);
                        }
                        headers.insert(k_lower, v_trim);
                    }
                }

                let mut body = buf[header_end..].to_vec();
                while body.len() < content_length {
                    let n = match stream.read(&mut chunk).await {
                        Ok(0) | Err(_) => break,
                        Ok(n) => n,
                    };
                    body.extend_from_slice(&chunk[..n]);
                }
                body.truncate(content_length);

                let resp = handler(RecordedRequest {
                    method,
                    path,
                    headers,
                    body,
                });

                let mut raw = format!(
                    "HTTP/1.1 {} OK\r\nContent-Length: {}\r\nConnection: close\r\n",
                    resp.status,
                    resp.body.len()
                );
                for (k, v) in resp.headers {
                    raw.push_str(&format!("{k}: {v}\r\n"));
                }
                raw.push_str("\r\n");
                raw.push_str(&resp.body);
                let _ = stream.write_all(raw.as_bytes()).await;
                let _ = stream.shutdown().await;
            });
        }
    });

    format!("http://127.0.0.1:{}", addr.port())
}

#[test]
fn rejects_non_https_non_loopback_base_url() {
    let err = Client::builder()
        .api_key("test-key")
        .base_url("http://api.popnow.ai/api/v1")
        .build()
        .unwrap_err();
    assert!(matches!(err, PopNowError::InvalidConfig(_)));
}

#[test]
fn idempotency_key_has_prefix_and_valid_length() {
    let key = new_idempotency_key();
    assert!(key.starts_with("popnow-"));
    assert!(key.len() <= 128);
}

#[tokio::test]
async fn list_and_get_models_and_escape_model_slashes() {
    let base = start_mock_server(|req| {
        assert_eq!(
            req.headers.get("authorization").map(String::as_str),
            Some("Bearer test-key")
        );
        assert!(req
            .headers
            .get("user-agent")
            .map(|ua| ua.starts_with("popnow-rust/"))
            .unwrap_or(false));

        if req.path == "/api/v1/models?modality=image&includeSchema=1" {
            return MockResponse::json(
                200,
                json!({
                    "code": 200,
                    "msg": "ok",
                    "request_id": "req_1",
                    "data": {
                        "total": 1,
                        "items": [{
                            "model": "alibaba/z-image-turbo/text-to-image",
                            "displayName": "Z-Image Turbo",
                            "provider": "alibaba",
                            "modality": "image",
                            "tasks": ["text-to-image"],
                            "enabled": true,
                            "available": true,
                            "usd": { "unit": "per_image", "perUnit": "0.015", "currency": "USD" }
                        }]
                    }
                }),
            );
        }
        if req.path == "/api/v1/models/alibaba%2Fz-image-turbo%2Ftext-to-image" {
            return MockResponse::json(
                200,
                json!({
                    "code": 200,
                    "msg": "ok",
                    "request_id": "req_2",
                    "data": {
                        "model": "alibaba/z-image-turbo/text-to-image",
                        "displayName": "Z-Image Turbo",
                        "modality": "image",
                        "enabled": true,
                        "available": true
                    }
                }),
            );
        }
        MockResponse::json(
            404,
            json!({ "code": 404, "msg": format!("unexpected path {}", req.path), "request_id": "req_err" }),
        )
    })
    .await;

    let client = Client::builder()
        .api_key("test-key")
        .base_url(format!("{base}/api/v1"))
        .build()
        .expect("client");

    let list = client
        .list_models(&ListModelsOptions {
            modality: Some("image".to_string()),
            include_schema: true,
            ..Default::default()
        })
        .await
        .expect("list_models");
    assert_eq!(list.total, 1);
    assert_eq!(list.items[0].model, "alibaba/z-image-turbo/text-to-image");
    assert_eq!(
        list.items[0]
            .usd
            .as_ref()
            .and_then(|u| u.per_unit.as_deref()),
        Some("0.015")
    );

    let model = client
        .get_model("alibaba/z-image-turbo/text-to-image")
        .await
        .expect("get_model");
    assert_eq!(model.display_name, "Z-Image Turbo");
}

#[tokio::test]
async fn quote_create_and_wait_for_terminal_flow() {
    let poll_count = Arc::new(AtomicUsize::new(0));
    let poll_count_srv = Arc::clone(&poll_count);

    let base = start_mock_server(move |req| match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/api/v1/jobs/quote") => MockResponse::json(
            200,
            json!({
                "code": 200,
                "msg": "ok",
                "request_id": "req_q",
                "data": {
                    "quoteId": "q_123",
                    "model": "alibaba/z-image-turbo/text-to-image",
                    "maxChargeUsd": "0.0200",
                    "expectedChargeUsd": "0.0150",
                    "currency": "USD",
                    "quantity": "1",
                    "unit": "per_image"
                }
            }),
        ),
        ("POST", "/api/v1/jobs/createTask") => {
            assert_eq!(
                req.headers.get("idempotency-key").map(String::as_str),
                Some("idem-test-1")
            );
            assert_eq!(
                req.headers.get("x-popnow-retention").map(String::as_str),
                Some("3600")
            );
            let parsed: serde_json::Value = serde_json::from_slice(&req.body).expect("json body");
            assert_eq!(parsed["quoteId"], "q_123");
            assert_eq!(parsed["expectedCostUsd"], "0.0200");
            MockResponse::json(
                202,
                json!({
                    "code": 200,
                    "msg": "accepted",
                    "request_id": "req_c",
                    "data": {
                        "taskId": "job_abc",
                        "state": "queued",
                        "estimatedCostUsd": "0.0200"
                    }
                }),
            )
        }
        ("GET", "/api/v1/jobs/recordInfo?taskId=job_abc") => {
            let n = poll_count_srv.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                MockResponse::json(
                    200,
                    json!({
                        "code": 200,
                        "msg": "ok",
                        "request_id": "req_p1",
                        "data": {
                            "taskId": "job_abc",
                            "model": "alibaba/z-image-turbo/text-to-image",
                            "state": "running",
                            "costUsd": "0.0200",
                            "settled": false
                        }
                    }),
                )
            } else {
                MockResponse::json(
                    200,
                    json!({
                        "code": 200,
                        "msg": "ok",
                        "request_id": "req_p2",
                        "data": {
                            "taskId": "job_abc",
                            "model": "alibaba/z-image-turbo/text-to-image",
                            "state": "succeeded",
                            "costUsd": "0.0150",
                            "settled": true,
                            "output": {
                                "assets": [{
                                    "key": "out_0",
                                    "url": "https://cdn.popnow.ai/signed/out.png",
                                    "mime": "image/png",
                                    "role": "image"
                                }]
                            }
                        }
                    }),
                )
            }
        }
        _ => MockResponse::json(404, json!({ "code": 404, "msg": "not found" })),
    })
    .await;

    let client = Client::builder()
        .api_key("test-key")
        .base_url(format!("{base}/api/v1"))
        .build()
        .expect("client");

    let input = CreateTaskInput::new(
        "alibaba/z-image-turbo/text-to-image",
        json!({ "prompt": "a peaceful mountain lake" }),
    );
    let quote = client.quote(&input).await.expect("quote");
    assert_eq!(quote.max_charge_usd, "0.0200");

    let guarded = input.with_quote(&quote);
    let accepted = client
        .create_task(
            &guarded,
            "idem-test-1",
            &CreateTaskOptions {
                retention_seconds: Some(3600),
                wait_seconds: None,
            },
        )
        .await
        .expect("create_task");
    assert_eq!(accepted.task_id, "job_abc");
    assert!(accepted.is_in_flight());

    let task = client
        .wait_for_terminal(
            &accepted.task_id,
            &WaitOptions {
                timeout: Some(Duration::from_secs(5)),
                interval: Some(Duration::from_millis(20)),
                max_interval: Some(Duration::from_millis(50)),
                accept_pending_assets: false,
            },
        )
        .await
        .expect("wait_for_terminal");
    assert_eq!(task.state, STATE_SUCCEEDED);
    assert_eq!(task.cost_usd, "0.0150");
    assert_eq!(task.ready_assets().len(), 1);
    assert_eq!(poll_count.load(Ordering::SeqCst), 2);
}

#[tokio::test]
async fn retries_transient_503_but_never_retries_50302() {
    let attempts_503 = Arc::new(AtomicUsize::new(0));
    let attempts_503_srv = Arc::clone(&attempts_503);
    let attempts_50302 = Arc::new(AtomicUsize::new(0));
    let attempts_50302_srv = Arc::clone(&attempts_50302);

    let base = start_mock_server(move |req| match req.path.as_str() {
        "/api/v1/chat/credit" => {
            let n = attempts_503_srv.fetch_add(1, Ordering::SeqCst);
            if n == 0 {
                MockResponse {
                    status: 503,
                    headers: vec![
                        ("Content-Type".to_string(), "application/json".to_string()),
                        ("Retry-After".to_string(), "0".to_string()),
                    ],
                    body: json!({
                        "code": 503,
                        "msg": "temporarily unavailable",
                        "request_id": "req_retry"
                    })
                    .to_string(),
                }
            } else {
                MockResponse::json(
                    200,
                    json!({
                        "code": 200,
                        "msg": "ok",
                        "request_id": "req_bal",
                        "data": {
                            "availableUsd": "12.5000",
                            "heldUsd": "0.0000",
                            "totalUsd": "12.5000"
                        }
                    }),
                )
            }
        }
        "/api/v1/jobs/createTask" => {
            attempts_50302_srv.fetch_add(1, Ordering::SeqCst);
            MockResponse::json(
                503,
                json!({
                    "code": CODE_GENERATION_REFUNDED,
                    "msg": "generation failed and refunded",
                    "request_id": "req_refunded"
                }),
            )
        }
        "/api/v1/usage" => MockResponse::json(
            402,
            json!({
                "code": CODE_INSUFFICIENT_BALANCE,
                "msg": "insufficient balance",
                "request_id": "req_402"
            }),
        ),
        _ => MockResponse::json(404, json!({ "code": 404, "msg": "not found" })),
    })
    .await;

    let client = Client::builder()
        .api_key("test-key")
        .base_url(format!("{base}/api/v1"))
        .max_retries(2)
        .build()
        .expect("client");

    let bal = client.get_balance().await.expect("balance after retry");
    assert_eq!(bal.available_usd, "12.5000");
    assert_eq!(attempts_503.load(Ordering::SeqCst), 2);

    let err = client
        .create_task(
            &CreateTaskInput::new(
                "alibaba/z-image-turbo/text-to-image",
                json!({"prompt": "hi"}),
            ),
            "idem-50302",
            &CreateTaskOptions::default(),
        )
        .await
        .unwrap_err();
    match err {
        PopNowError::Api(api_err) => {
            assert_eq!(api_err.code, CODE_GENERATION_REFUNDED);
            assert!(!api_err.is_retryable());
        }
        other => panic!("expected ApiError, got {other:?}"),
    }
    assert_eq!(attempts_50302.load(Ordering::SeqCst), 1);

    let err2 = client
        .get_usage(&UsageOptions::default())
        .await
        .unwrap_err();
    match err2 {
        PopNowError::Api(api_err) => assert_eq!(api_err.code, CODE_INSUFFICIENT_BALANCE),
        other => panic!("expected ApiError, got {other:?}"),
    }
}

#[tokio::test]
async fn upload_bytes_and_assets_roundtrip() {
    let base_holder = Arc::new(std::sync::Mutex::new(String::new()));
    let base_holder_srv = Arc::clone(&base_holder);

    let base = start_mock_server(move |req| match (req.method.as_str(), req.path.as_str()) {
        ("POST", "/api/v1/common/upload-url") => {
            let origin = base_holder_srv.lock().expect("lock").clone();
            MockResponse::json(
                200,
                json!({
                    "code": 200,
                    "msg": "ok",
                    "request_id": "req_u1",
                    "data": {
                        "fileId": "fil_123",
                        "uploadUrl": format!("{origin}/storage/fil_123"),
                        "method": "PUT",
                        "headers": { "Content-Type": "image/png" },
                        "maxBytes": 1048576
                    }
                }),
            )
        }
        ("PUT", "/storage/fil_123") => {
            assert!(
                !req.headers.contains_key("authorization"),
                "presigned upload must never forward Authorization"
            );
            assert_eq!(req.body, b"png-bytes");
            MockResponse {
                status: 200,
                headers: vec![],
                body: String::new(),
            }
        }
        ("POST", "/api/v1/files/fil_123/commit") => MockResponse::json(
            200,
            json!({
                "code": 200,
                "msg": "ok",
                "request_id": "req_u2",
                "data": {
                    "fileId": "fil_123",
                    "status": "committed",
                    "bytes": 9,
                    "contentType": "image/png",
                    "uri": "popnow://f/fil_123"
                }
            }),
        ),
        ("POST", "/api/v1/assets") => MockResponse::json(
            200,
            json!({
                "code": 200,
                "msg": "ok",
                "request_id": "req_a1",
                "data": {
                    "id": "ast_1",
                    "uri": "popnow://a/ast_1",
                    "name": "Hero Frame",
                    "kind": "image",
                    "source": "task_output"
                }
            }),
        ),
        ("GET", "/api/v1/assets?kind=image&limit=10") => MockResponse::json(
            200,
            json!({
                "code": 200,
                "msg": "ok",
                "request_id": "req_a2",
                "data": {
                    "items": [{
                        "id": "ast_1",
                        "uri": "popnow://a/ast_1",
                        "name": "Hero Frame",
                        "kind": "image"
                    }]
                }
            }),
        ),
        ("GET", "/api/v1/jobs?limit=5") => MockResponse::json(
            200,
            json!({
                "code": 200,
                "msg": "ok",
                "request_id": "req_j1",
                "data": {
                    "items": [],
                    "hasMore": false
                }
            }),
        ),
        ("DELETE", "/api/v1/assets/ast_1") => MockResponse::json(
            200,
            json!({
                "code": 200,
                "msg": "ok",
                "request_id": "req_a3",
                "data": { "id": "ast_1", "deleted": true }
            }),
        ),
        _ => MockResponse::json(404, json!({ "code": 404, "msg": "not found" })),
    })
    .await;

    *base_holder.lock().expect("lock") = base.clone();

    let client = Client::builder()
        .api_key("test-key")
        .base_url(format!("{base}/api/v1"))
        .build()
        .expect("client");

    let uploaded = client
        .upload_bytes(b"png-bytes".to_vec(), "image/png")
        .await
        .expect("upload_bytes");
    assert_eq!(uploaded.uri, "popnow://f/fil_123");

    let created = client
        .create_asset(
            &CreateAssetInput {
                source: ASSET_SOURCE_TASK_OUTPUT.to_string(),
                task_id: Some("job_abc".to_string()),
                index: Some(0),
                name: Some("Hero Frame".to_string()),
                ..Default::default()
            },
            "idem-asset-1",
        )
        .await
        .expect("create_asset");
    assert_eq!(created.uri, "popnow://a/ast_1");

    let assets = client
        .list_assets(&ListAssetsOptions {
            kind: Some("image".to_string()),
            limit: Some(10),
            ..Default::default()
        })
        .await
        .expect("list_assets");
    assert_eq!(assets.items.len(), 1);

    let jobs = client
        .list_tasks(&ListTasksOptions {
            limit: Some(5),
            ..Default::default()
        })
        .await
        .expect("list_tasks");
    assert!(!jobs.has_more);

    let deleted = client.delete_asset("ast_1").await.expect("delete_asset");
    assert!(deleted.deleted);
}

#[test]
fn verifies_task_callback_and_rejects_bad_sig_or_stale_timestamp() {
    let secret = "test-webhook-secret";
    let now = 1_760_000_000i64;
    let body = br#"{"request_id":"req_wh_1","data":{"taskId":"job_42","model":"alibaba/z-image-turbo/text-to-image","state":"succeeded","costUsd":"0.015"}}"#;

    let body_hash = hex::encode(Sha256::digest(body));
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes()).expect("hmac");
    mac.update(format!("job_42.{now}.{body_hash}").as_bytes());
    let sig = BASE64.encode(mac.finalize().into_bytes());

    let mut headers = HashMap::new();
    headers.insert("X-Webhook-Payload-Version".to_string(), "2".to_string());
    headers.insert("X-Webhook-Timestamp".to_string(), now.to_string());
    headers.insert("X-Webhook-Signature".to_string(), sig);

    let delivery = verify_task_callback_at(secret, &headers, body, None, now + 30).expect("valid");
    assert_eq!(delivery.task_id, "job_42");
    assert_eq!(delivery.delivery_id, "req_wh_1");
    assert_eq!(delivery.task.expect("task").state, "succeeded");

    let stale = verify_task_callback_at(
        secret,
        &headers,
        body,
        Some(Duration::from_secs(60)),
        now + 120,
    )
    .unwrap_err();
    assert!(matches!(stale, WebhookError::StaleTimestamp { .. }));

    headers.insert("X-Webhook-Signature".to_string(), "invalid".to_string());
    let bad = verify_task_callback_at(secret, &headers, body, None, now).unwrap_err();
    assert_eq!(bad, WebhookError::InvalidSignature);
}

#[test]
fn verifies_endpoint_standard_webhook_with_rotation_signatures() {
    let raw_key = b"super-secret-32-byte-key-for-test";
    let secret = format!("whsec_{}", BASE64.encode(raw_key));
    let now = 1_760_000_000i64;
    let id = "msg_01JXYZ";
    let body = br#"{"type":"task.succeeded","data":{"object":{"taskId":"job_99","state":"succeeded","costUsd":"0.05"}}}"#;

    let mut mac = HmacSha256::new_from_slice(raw_key).expect("hmac");
    mac.update(format!("{id}.{now}.").as_bytes());
    mac.update(body);
    let sig = BASE64.encode(mac.finalize().into_bytes());

    let mut headers = HashMap::new();
    headers.insert("webhook-id".to_string(), id.to_string());
    headers.insert("webhook-timestamp".to_string(), now.to_string());
    headers.insert(
        "webhook-signature".to_string(),
        format!("v1,oldinvalid== v1,{sig}"),
    );

    let event = verify_endpoint_webhook_at(&secret, &headers, body, None, now + 10).expect("valid");
    assert_eq!(event.id, id);
    assert_eq!(event.event_type, "task.succeeded");
    assert_eq!(event.task.expect("task").task_id, "job_99");
}

#[test]
fn credentials_are_absent_from_debug_output_and_validation_failures() {
    let key = "test-redaction-value";
    let builder = Client::builder().api_key(key);
    assert!(!format!("{builder:?}").contains(key));
    assert!(!format!("{:#?}", builder.build().unwrap()).contains(key));
    let err = Client::new(format!("{key}\ninvalid")).unwrap_err();
    assert!(!format!("{err:?}").contains(key));
    for url in [
        format!("https://user:{key}@example.test"),
        format!("https://example.test/?key={key}"),
        format!("https://example.test/#{key}"),
        format!("http://example.test/{key}"),
    ] {
        let err = Client::builder()
            .api_key(key)
            .base_url(url)
            .build()
            .unwrap_err();
        assert!(matches!(err, PopNowError::InvalidConfig(_)));
        assert!(!format!("{err:?}").contains(key));
    }
}

#[tokio::test]
async fn normalizes_prefix_and_redacts_echoed_auth_in_message_and_request_id() {
    let key = "test-echo-value";
    let base = start_mock_server(move |req| {
        assert_eq!(req.path, "/tenant/api/v1/chat/credit");
        let auth = &req.headers["authorization"];
        assert_eq!(auth, &format!("Bearer {key}"));
        MockResponse::json(401, json!({"code":401, "msg": format!("{auth} rejected: {key}"), "request_id":format!("req-{key}")}))
    }).await;
    let client = Client::builder()
        .api_key(format!("  {key}  "))
        .base_url(format!(" {base}/tenant/api/v1/// "))
        .build()
        .unwrap();
    let err = client.get_balance().await.unwrap_err();
    assert!(!format!("{err:?} {err}").contains(key));
    let PopNowError::Api(api) = err else {
        panic!("expected an API rejection")
    };
    assert_eq!((api.status, api.code), (401, 401));
    assert!(api.message.contains("rejected"));
    assert!(api.request_id.starts_with("req-"));
}

#[tokio::test]
async fn limits_retries_for_plain_text_rate_limit_responses() {
    let attempts = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&attempts);
    let base = start_mock_server(move |req| {
        count.fetch_add(1, Ordering::SeqCst);
        MockResponse {
            status: 429,
            headers: vec![("Retry-After".into(), "0".into())],
            body: format!("gateway echoed {}", req.headers["authorization"]),
        }
    })
    .await;
    let client = Client::builder()
        .api_key("test-plain-value")
        .base_url(base)
        .max_retries(1)
        .build()
        .unwrap();
    let err = client.get_balance().await.unwrap_err();
    assert_eq!(attempts.load(Ordering::SeqCst), 2);
    assert!(!format!("{err:?} {err}").contains("test-plain-value"));
    let PopNowError::Api(api) = err else {
        panic!("expected an API rejection")
    };
    assert_eq!((api.status, api.code), (429, 0));
    assert_eq!(api.retry_after, Some(Duration::ZERO));
    assert!(api.is_retryable());
}

#[tokio::test]
async fn stalled_request_times_out_without_leaking_the_request_url() {
    // The local listener accepts connections into its backlog but sends no response.
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let client = Client::builder()
        .api_key("test-timeout-value")
        .base_url(format!("http://{}", listener.local_addr().unwrap()))
        .request_timeout(Duration::from_millis(75))
        .max_retries(0)
        .build()
        .unwrap();
    let err = client.get_task("private-task-id").await.unwrap_err();
    assert!(!format!("{err:?} {err}").contains("test-timeout-value"));
    assert!(!format!("{err:?} {err}").contains("private-task-id"));
    assert!(matches!(err, PopNowError::Http(e) if e.is_timeout()));
}

#[tokio::test]
async fn does_not_replay_bearer_requests_on_redirect() {
    let count = Arc::new(AtomicUsize::new(0));
    let seen = Arc::clone(&count);
    let base = start_mock_server(move |_| {
        seen.fetch_add(1, Ordering::SeqCst);
        MockResponse {
            status: 307,
            headers: vec![("Location".into(), "/other".into())],
            body: String::new(),
        }
    })
    .await;
    let client = Client::builder()
        .api_key("test-redirect-value")
        .base_url(base)
        .build()
        .unwrap();
    assert!(matches!(client.get_balance().await, Err(PopNowError::Api(e)) if e.status == 307));
    assert_eq!(count.load(Ordering::SeqCst), 1);
}
