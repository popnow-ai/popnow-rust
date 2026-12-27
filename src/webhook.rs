//! Constant-time webhook signature verification for PopNow task callbacks and account endpoints.

use std::collections::HashMap;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use hmac::{Hmac, Mac};
use serde::Deserialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

use crate::error::WebhookError;
use crate::types::Task;

type HmacSha256 = Hmac<Sha256>;

/// Default accepted clock skew when verifying webhook timestamps (5 minutes).
pub const DEFAULT_WEBHOOK_TOLERANCE: Duration = Duration::from_secs(5 * 60);

/// Verified task callback delivery (`callBackUrl`).
#[derive(Debug, Clone, PartialEq)]
pub struct WebhookDelivery {
    /// Verified task identifier.
    pub task_id: String,
    /// Envelope `request_id` (stable across retries for deduplication).
    pub delivery_id: String,
    /// Payload version header (`"1"` or `"2"`).
    pub payload_version: String,
    /// Decoded task record for version 2 deliveries.
    pub task: Option<Task>,
}

/// Verified Standard Webhooks delivery to an account endpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct EndpointEvent {
    /// `webhook-id` header (stable across retries for deduplication).
    pub id: String,
    /// Event type (`task.completed`, `task.succeeded`, `task.failed`, etc.).
    pub event_type: String,
    /// Task snapshot carried in `data.object`, when present.
    pub task: Option<Task>,
    /// Raw verified JSON payload.
    pub raw: Value,
}

#[derive(Debug, Deserialize)]
struct CallbackEnvelope {
    #[serde(default)]
    task_id: String,
    #[serde(default)]
    request_id: String,
    #[serde(default)]
    data: Value,
}

#[derive(Debug, Deserialize)]
struct EndpointPayload {
    #[serde(default, rename = "type")]
    event_type: String,
    #[serde(default)]
    data: EndpointPayloadData,
}

#[derive(Debug, Default, Deserialize)]
struct EndpointPayloadData {
    #[serde(default)]
    object: Option<Task>,
}

/// Authenticates a PopNow task callback (`callBackUrl`) using `X-Webhook-*` headers.
///
/// The expected signature is:
/// `base64(HMAC-SHA256(secret, "<taskId>.<timestamp>.<sha256_hex(raw_body)>"))`
///
/// Pass the exact raw HTTP body bytes received on the wire; re-serializing JSON changes
/// whitespace/key order and invalidates the SHA-256 digest.
pub fn verify_task_callback(
    secret: &str,
    headers: &HashMap<String, String>,
    raw_body: &[u8],
    tolerance: Option<Duration>,
) -> Result<WebhookDelivery, WebhookError> {
    verify_task_callback_at(secret, headers, raw_body, tolerance, current_unix_seconds())
}

/// Same as [`verify_task_callback`] with an explicit reference Unix timestamp for deterministic testing.
pub fn verify_task_callback_at(
    secret: &str,
    headers: &HashMap<String, String>,
    raw_body: &[u8],
    tolerance: Option<Duration>,
    now_unix_seconds: i64,
) -> Result<WebhookDelivery, WebhookError> {
    if secret.is_empty() {
        return Err(WebhookError::Rejected(
            "no signing secret configured".to_string(),
        ));
    }

    let version = get_header_ci(headers, "x-webhook-payload-version").unwrap_or_default();
    let timestamp = get_header_ci(headers, "x-webhook-timestamp").unwrap_or_default();
    let signature = get_header_ci(headers, "x-webhook-signature").unwrap_or_default();

    if version != "1" && version != "2" {
        return Err(WebhookError::Rejected(format!(
            "unsupported payload version {version:?}"
        )));
    }
    if timestamp.is_empty() || signature.is_empty() {
        return Err(WebhookError::Rejected(
            "missing X-Webhook-Timestamp or X-Webhook-Signature header".to_string(),
        ));
    }
    let ts_seconds: i64 = timestamp.parse().map_err(|_| {
        WebhookError::Rejected(format!("timestamp {timestamp:?} is not unix seconds"))
    })?;

    let body: CallbackEnvelope = serde_json::from_slice(raw_body)
        .map_err(|_| WebhookError::Rejected("body is not valid JSON".to_string()))?;

    let task_id = if version == "2" {
        body.data
            .get("taskId")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string()
    } else {
        body.task_id
    };
    if task_id.is_empty() {
        return Err(WebhookError::Rejected(format!(
            "body carries no task ID for payload version {version}"
        )));
    }

    let body_hash = hex::encode(Sha256::digest(raw_body));
    let signed_input = format!("{task_id}.{timestamp}.{body_hash}");
    let mut mac = HmacSha256::new_from_slice(secret.as_bytes())
        .map_err(|_| WebhookError::Rejected("invalid HMAC key".to_string()))?;
    mac.update(signed_input.as_bytes());
    let expected = BASE64.encode(mac.finalize().into_bytes());

    if !constant_time_eq(expected.as_bytes(), signature.as_bytes()) {
        return Err(WebhookError::InvalidSignature);
    }

    check_freshness(ts_seconds, now_unix_seconds, tolerance)?;

    let task = if version == "2" && !body.data.is_null() {
        serde_json::from_value::<Task>(body.data).ok()
    } else {
        None
    };

    Ok(WebhookDelivery {
        task_id,
        delivery_id: body.request_id,
        payload_version: version,
        task,
    })
}

/// Authenticates a PopNow account endpoint delivery using Standard Webhooks headers
/// (`webhook-id`, `webhook-timestamp`, `webhook-signature`) and a `whsec_` signing secret.
///
/// Multiple space-separated `v1,<base64>` signatures (during secret rotation) are all evaluated
/// in constant time without short-circuiting.
pub fn verify_endpoint_webhook(
    secret: &str,
    headers: &HashMap<String, String>,
    raw_body: &[u8],
    tolerance: Option<Duration>,
) -> Result<EndpointEvent, WebhookError> {
    verify_endpoint_webhook_at(secret, headers, raw_body, tolerance, current_unix_seconds())
}

/// Same as [`verify_endpoint_webhook`] with an explicit reference Unix timestamp for deterministic testing.
pub fn verify_endpoint_webhook_at(
    secret: &str,
    headers: &HashMap<String, String>,
    raw_body: &[u8],
    tolerance: Option<Duration>,
    now_unix_seconds: i64,
) -> Result<EndpointEvent, WebhookError> {
    let trimmed_secret = secret.trim();
    let encoded_key = trimmed_secret
        .strip_prefix("whsec_")
        .unwrap_or(trimmed_secret);
    if encoded_key.is_empty() {
        return Err(WebhookError::Rejected(
            "no endpoint secret configured".to_string(),
        ));
    }
    let key = BASE64.decode(encoded_key).map_err(|_| {
        WebhookError::Rejected("endpoint secret is not valid Base64 after whsec_".to_string())
    })?;

    let id = get_header_ci(headers, "webhook-id").unwrap_or_default();
    let timestamp = get_header_ci(headers, "webhook-timestamp").unwrap_or_default();
    let signatures = get_header_ci(headers, "webhook-signature").unwrap_or_default();
    if id.is_empty() || timestamp.is_empty() || signatures.is_empty() {
        return Err(WebhookError::Rejected(
            "missing webhook-id, webhook-timestamp, or webhook-signature header".to_string(),
        ));
    }
    let ts_seconds: i64 = timestamp.parse().map_err(|_| {
        WebhookError::Rejected(format!("timestamp {timestamp:?} is not unix seconds"))
    })?;

    let mut mac = HmacSha256::new_from_slice(&key)
        .map_err(|_| WebhookError::Rejected("invalid HMAC key".to_string()))?;
    mac.update(format!("{id}.{timestamp}.").as_bytes());
    mac.update(raw_body);
    let expected = BASE64.encode(mac.finalize().into_bytes());

    let mut matched = false;
    for candidate in signatures.split_whitespace() {
        if let Some((scheme, value)) = candidate.split_once(',') {
            if scheme == "v1" && constant_time_eq(expected.as_bytes(), value.as_bytes()) {
                matched = true;
            }
        }
    }
    if !matched {
        return Err(WebhookError::InvalidSignature);
    }

    check_freshness(ts_seconds, now_unix_seconds, tolerance)?;

    let raw: Value = serde_json::from_slice(raw_body)
        .map_err(|_| WebhookError::Rejected("body is not valid JSON".to_string()))?;
    let payload: EndpointPayload = serde_json::from_value(raw.clone())
        .map_err(|_| WebhookError::Rejected("body does not match event shape".to_string()))?;

    Ok(EndpointEvent {
        id,
        event_type: payload.event_type,
        task: payload.data.object,
        raw,
    })
}

fn get_header_ci(headers: &HashMap<String, String>, name: &str) -> Option<String> {
    headers
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(name))
        .map(|(_, v)| v.trim().to_string())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && bool::from(a.ct_eq(b))
}

fn current_unix_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

fn check_freshness(
    ts_seconds: i64,
    now_unix_seconds: i64,
    tolerance: Option<Duration>,
) -> Result<(), WebhookError> {
    let tol = tolerance
        .filter(|d| !d.is_zero())
        .unwrap_or(DEFAULT_WEBHOOK_TOLERANCE)
        .as_secs() as i64;
    let skew = now_unix_seconds.saturating_sub(ts_seconds);
    if skew.abs() > tol {
        return Err(WebhookError::StaleTimestamp { skew_seconds: skew });
    }
    Ok(())
}
