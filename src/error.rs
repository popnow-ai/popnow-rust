//! Error types and PopNow API business codes.

use std::fmt;
use std::time::Duration;

use thiserror::Error;

/// Business code for a successful `/api/v1` response.
pub const CODE_SUCCESS: i64 = 200;
/// Generic bad request.
pub const CODE_BAD_REQUEST: i64 = 400;
/// Uploaded bytes did not match the upload ticket (size, MIME type, or signature).
pub const CODE_UPLOAD_MISMATCH: i64 = 40003;
/// Valid parameters individually, but no deployment serves the requested combination.
pub const CODE_UNSUPPORTED_COMBINATION: i64 = 40004;
/// Missing or invalid API key.
pub const CODE_UNAUTHORIZED: i64 = 401;
/// Available USD API balance cannot cover the requested hold.
pub const CODE_INSUFFICIENT_BALANCE: i64 = 40201;
/// Per-key spend cap was reached.
pub const CODE_SPEND_CAP_REACHED: i64 = 40202;
/// Generic forbidden response.
pub const CODE_FORBIDDEN: i64 = 403;
/// This API key is not allowed to call the requested model.
pub const CODE_MODEL_NOT_ALLOWED: i64 = 40301;
/// Caller IP address is outside this key's IP allow-list.
pub const CODE_IP_NOT_ALLOWED: i64 = 40302;
/// Service is not available in the caller's region.
pub const CODE_REGION_UNAVAILABLE: i64 = 40303;
/// Account email address has not been verified yet.
pub const CODE_EMAIL_NOT_VERIFIED: i64 = 40310;
/// Resource not found.
pub const CODE_NOT_FOUND: i64 = 404;
/// Conflict (for example, retrying a task that has not settled yet).
pub const CODE_CONFLICT: i64 = 409;
/// Quote expired or price/request changed since the quote was signed.
pub const CODE_QUOTE_REJECTED: i64 = 40901;
/// Request payload exceeded size limits.
pub const CODE_PAYLOAD_TOO_LARGE: i64 = 413;
/// Rate limit exceeded; inspect [`ApiError::retry_after`].
pub const CODE_RATE_LIMITED: i64 = 429;
/// Internal server error.
pub const CODE_SERVER_ERROR: i64 = 500;
/// Supporting dependency is briefly unavailable.
pub const CODE_DEPENDENCY_UNAVAILABLE: i64 = 503;
/// No usable deployment or effective price is currently available for this model.
pub const CODE_MODEL_UNAVAILABLE: i64 = 50301;
/// Synchronous generation failed and was refunded; resend under a fresh idempotency key.
pub const CODE_GENERATION_REFUNDED: i64 = 50302;

/// An error returned by the PopNow API or edge transport layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApiError {
    /// HTTP status code received from the server.
    pub status: u16,
    /// PopNow business code from the JSON envelope (`0` if the response was not a JSON envelope).
    pub code: i64,
    /// Human-readable error message from the server.
    pub message: String,
    /// Request identifier for support and debugging, when present.
    pub request_id: String,
    /// Optional server-requested retry delay parsed from the `Retry-After` header.
    pub retry_after: Option<Duration>,
}

impl ApiError {
    /// Returns `true` when this error is safe and worthwhile to retry for replayable requests.
    ///
    /// Note that [`CODE_GENERATION_REFUNDED`] (`50302`) returns `false` because replaying the
    /// same idempotency key returns the recorded failure rather than starting a new run.
    pub fn is_retryable(&self) -> bool {
        if self.code != 0 {
            return matches!(
                self.code,
                CODE_RATE_LIMITED
                    | CODE_SERVER_ERROR
                    | CODE_DEPENDENCY_UNAVAILABLE
                    | CODE_MODEL_UNAVAILABLE
            );
        }
        matches!(
            self.status,
            408 | 429 | 500 | 502 | 503 | 504 | 520 | 521 | 522 | 523 | 524
        )
    }
}

impl fmt::Display for ApiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "popnow API error (status {}, code {}): {}",
            self.status, self.code, self.message
        )?;
        if !self.request_id.is_empty() {
            write!(f, " [request_id={}]", self.request_id)?;
        }
        Ok(())
    }
}

impl std::error::Error for ApiError {}

/// Failure reason when authenticating a webhook delivery.
#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum WebhookError {
    /// Required headers, secret, or payload fields were missing or malformed.
    #[error("webhook rejected: {0}")]
    Rejected(String),
    /// Computed HMAC-SHA256 digest did not match the supplied signature header.
    #[error("webhook signature verification failed")]
    InvalidSignature,
    /// Delivery timestamp exceeded the configured clock-skew tolerance.
    #[error("webhook timestamp is outside tolerance ({skew_seconds}s off)")]
    StaleTimestamp {
        /// Signed difference in seconds between current time and webhook timestamp.
        skew_seconds: i64,
    },
}

/// Top-level error type returned by the PopNow Rust SDK.
#[derive(Debug, Error)]
pub enum PopNowError {
    /// Client configuration was invalid (missing API key, non-HTTPS base URL, etc.).
    #[error("invalid client configuration: {0}")]
    InvalidConfig(String),
    /// Request parameters failed local validation before hitting the network.
    #[error("invalid input: {0}")]
    InvalidInput(String),
    /// The API rejected the request or returned a non-success business code.
    #[error(transparent)]
    Api(#[from] ApiError),
    /// Transport-level HTTP error.
    #[error("HTTP transport error: {0}")]
    Http(#[from] reqwest::Error),
    /// JSON encoding or decoding failure.
    #[error("JSON serialization error: {0}")]
    Serialization(#[from] serde_json::Error),
    /// Local wait budget elapsed while polling a task; the remote task continues running.
    #[error("timed out after {timeout:?} waiting for task {task_id} (last state: {last_state})")]
    WaitTimeout {
        /// Task identifier to resume polling with [`crate::Client::get_task`].
        task_id: String,
        /// Configured local wait timeout that elapsed.
        timeout: Duration,
        /// Last observed task state, if any poll succeeded.
        last_state: String,
    },
    /// Webhook signature or freshness validation failed.
    #[error(transparent)]
    Webhook(#[from] WebhookError),
}
