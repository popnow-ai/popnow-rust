//! Data models for the PopNow `/api/v1` REST API.

use std::collections::HashMap;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Task state: accepted and waiting to run.
pub const STATE_QUEUED: &str = "queued";
/// Task state: currently executing.
pub const STATE_RUNNING: &str = "running";
/// Task state: finished successfully.
pub const STATE_SUCCEEDED: &str = "succeeded";
/// Task state: finished with an error.
pub const STATE_FAILED: &str = "failed";
/// Task state: canceled (legacy records).
pub const STATE_CANCELED: &str = "canceled";
/// Task state: exceeded execution deadline.
pub const STATE_EXPIRED: &str = "expired";

/// Failure code: request parameters were rejected.
pub const ERROR_CODE_INVALID_REQUEST: &str = "invalid_request";
/// Failure code: parameter combination is not supported by an active deployment.
pub const ERROR_CODE_UNSUPPORTED_COMBINATION: &str = "unsupported_combination";
/// Failure code: safety filter rejected the input or output.
pub const ERROR_CODE_CONTENT_REJECTED: &str = "content_rejected";
/// Failure code: upstream rate limit was hit.
pub const ERROR_CODE_RATE_LIMITED: &str = "rate_limited";
/// Failure code: upstream service was temporarily unavailable.
pub const ERROR_CODE_UPSTREAM_UNAVAILABLE: &str = "upstream_unavailable";
/// Failure code: model generation failed.
pub const ERROR_CODE_GENERATION_FAILED: &str = "generation_failed";
/// Failure code: task timed out before completion.
pub const ERROR_CODE_TIMEOUT: &str = "timeout";
/// Failure code: input media asset could not be processed.
pub const ERROR_CODE_INVALID_ASSET: &str = "invalid_asset";
/// Failure code: upstream model provider returned an error.
pub const ERROR_CODE_UPSTREAM_FAILED: &str = "upstream_failed";

/// Asset source: output of a finished PopNow task.
pub const ASSET_SOURCE_TASK_OUTPUT: &str = "task_output";
/// Asset source: committed upload (`popnow://f/...`).
pub const ASSET_SOURCE_UPLOAD: &str = "upload";
/// Asset source: public HTTP(S) media URL.
pub const ASSET_SOURCE_URL: &str = "url";

/// Content-Type used when uploading `.safetensors` LoRA weights.
pub const CONTENT_TYPE_LORA: &str = "application/octet-stream";

/// Result of `GET /healthz`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServiceStatus {
    /// Whether `GET /healthz` returned a 2xx HTTP status.
    pub operational: bool,
    /// HTTP status code received.
    pub status: u16,
    /// Raw response body (truncated to 512 bytes).
    pub body: String,
}

/// Duration-block billing metadata on a model's USD price.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelPriceBlocks {
    /// Block duration in seconds.
    pub seconds: i64,
    /// Minimum number of billed blocks, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<i64>,
    /// Maximum number of billed blocks, when set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cap: Option<i64>,
}

/// Long-context token pricing tier in USD per million tokens.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsdLongContext {
    /// Token threshold at which long-context pricing applies.
    #[serde(default)]
    pub threshold_tokens: i64,
    /// Whether the threshold is inclusive (`>=`).
    #[serde(default)]
    pub inclusive: bool,
    /// Input price in USD per million tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// Cached input price in USD per million tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_input: Option<String>,
    /// Cache-write price in USD per million tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write: Option<String>,
    /// Output price in USD per million tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
}

/// One conditional USD pricing tier for a model.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsdRule {
    /// Input parameter match map (`"*"` acts as a wildcard).
    #[serde(default)]
    pub when: HashMap<String, Value>,
    /// Exact USD price per unit for matching inputs.
    #[serde(default)]
    pub per_unit: String,
    /// Unit override for this tier, when present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
}

/// Model API pricing snapshot in exact USD decimal strings.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelUsd {
    /// Optional token-rate metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_million_tokens: Option<Value>,
    /// Pricing unit (`per_image`, `per_second`, `per_request`, etc.).
    #[serde(default)]
    pub unit: String,
    /// Starting USD price per unit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub per_unit: Option<String>,
    /// Block-rounding rules for duration-billed models.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blocks: Option<ModelPriceBlocks>,
    /// Input price per million tokens (chat models).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    /// Output price per million tokens (chat models).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<String>,
    /// Cached input price per million tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cached_input: Option<String>,
    /// Cache write price per million tokens.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_write: Option<String>,
    /// Long-context pricing rules, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub long_context: Option<ModelUsdLongContext>,
    /// Conditional price tiers.
    #[serde(default)]
    pub rules: Vec<ModelUsdRule>,
    /// Currency code (`"USD"`).
    #[serde(default)]
    pub currency: String,
}

/// Validated sample input for a catalog model.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelExample {
    /// Example identifier.
    #[serde(default)]
    pub id: String,
    /// Example input object matching the model's schema.
    #[serde(default)]
    pub input: Value,
    /// Display ordering weight.
    #[serde(default)]
    pub sort_weight: i64,
}

/// One callable model endpoint in the PopNow catalog.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Model {
    /// Exact model call ID in `<maker>/<model>/<task>` form.
    #[serde(default)]
    pub model: String,
    /// Model family identifier.
    #[serde(default)]
    pub family: String,
    /// Human-readable display name.
    #[serde(default)]
    pub display_name: String,
    /// Upstream lab or model creator.
    #[serde(default)]
    pub provider: String,
    /// Modality (`image`, `video`, `audio`, etc.).
    #[serde(default)]
    pub modality: String,
    /// Task classifications (`text-to-image`, `image-to-video`, etc.).
    #[serde(default)]
    pub tasks: Vec<String>,
    /// Whether execution is asynchronous.
    #[serde(default)]
    pub r#async: bool,
    /// Optional studio toolkit grouping.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub toolkit: Option<String>,
    /// Server-side execution timeout in seconds.
    #[serde(default)]
    pub task_timeout_seconds: i64,
    /// Maximum allowed output duration in seconds, when declared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_duration_seconds: Option<i64>,
    /// Whether the model is enabled on the platform.
    #[serde(default)]
    pub enabled: bool,
    /// Whether an active deployment is currently available.
    #[serde(default)]
    pub available: bool,
    /// Input field that scales billed quantity, when applicable.
    #[serde(default)]
    pub quantity_field: String,
    /// Exact USD pricing snapshot.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usd: Option<ModelUsd>,
    /// JSON Schema (2020-12) for the `input` payload.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input_schema: Option<Value>,
    /// Schema/metadata version string.
    #[serde(default)]
    pub version: String,
    /// Availability state label.
    #[serde(default)]
    pub availability: String,
    /// Feature badges.
    #[serde(default)]
    pub badges: Vec<String>,
    /// Related model identifiers.
    #[serde(default)]
    pub related_models: Vec<String>,
    /// Example payloads when requested via `include_examples`.
    #[serde(default)]
    pub examples: Vec<ModelExample>,
    /// Last metadata update timestamp (RFC 3339).
    #[serde(default)]
    pub updated_at: String,
}

/// Response from `GET /models`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ModelList {
    /// Total matching models.
    #[serde(default)]
    pub total: usize,
    /// Catalog entries.
    #[serde(default)]
    pub items: Vec<Model>,
}

/// Query filters for [`crate::Client::list_models`].
#[derive(Debug, Clone, Default)]
pub struct ListModelsOptions {
    /// Filter by modality (`image`, `video`, `audio`).
    pub modality: Option<String>,
    /// Filter by model creator.
    pub provider: Option<String>,
    /// Filter by task type (`text-to-image`, `image-to-video`, etc.).
    pub task: Option<String>,
    /// Free-text search query.
    pub search: Option<String>,
    /// Include full JSON Schema for each model.
    pub include_schema: bool,
    /// Include validated example inputs for each model.
    pub include_examples: bool,
}

/// Request payload shared by [`crate::Client::quote`] and [`crate::Client::create_task`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskInput {
    /// Exact catalog model identifier (`<maker>/<model>/<task>`).
    pub model: String,
    /// Model-specific input parameters (must be a JSON object).
    pub input: Value,
    /// Optional public `https://` callback URL for terminal webhook delivery.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub call_back_url: Option<String>,
    /// Optional quote ID from [`crate::Client::quote`] to lock in pricing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub quote_id: Option<String>,
    /// Exact USD maximum hold string confirmed from [`Quote::max_charge_usd`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_cost_usd: Option<String>,
}

impl CreateTaskInput {
    /// Creates a new task request for the given `model` and JSON object `input`.
    pub fn new(model: impl Into<String>, input: Value) -> Self {
        Self {
            model: model.into(),
            input,
            call_back_url: None,
            quote_id: None,
            expected_cost_usd: None,
        }
    }

    /// Sets the HTTPS webhook callback URL on a cloned input.
    pub fn with_callback_url(mut self, callback_url: impl Into<String>) -> Self {
        self.call_back_url = Some(callback_url.into());
        self
    }

    /// Returns a copy that locks in `quote`'s signed `quote_id` and `max_charge_usd`.
    pub fn with_quote(&self, quote: &Quote) -> Self {
        let mut cloned = self.clone();
        cloned.quote_id = Some(quote.quote_id.clone());
        let hold = if !quote.max_charge_usd.is_empty() {
            quote.max_charge_usd.clone()
        } else {
            quote.max_charge.clone()
        };
        if !hold.is_empty() {
            cloned.expected_cost_usd = Some(hold);
        }
        cloned
    }
}

/// Optional per-request headers and query options for [`crate::Client::create_task`].
#[derive(Debug, Clone, Default)]
pub struct CreateTaskOptions {
    /// Shortens stored output and prompt retention via `X-PopNow-Retention` (in seconds; `0` deletes upon completion).
    pub retention_seconds: Option<u64>,
    /// Optional synchronous wait budget (`?wait=N`) for fast generations.
    pub wait_seconds: Option<u64>,
}

/// Signed price quote returned by `POST /jobs/quote`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Quote {
    /// Signed quote token to pass back to `create_task`.
    #[serde(default)]
    pub quote_id: String,
    /// Resolved model identifier.
    #[serde(default)]
    pub model: String,
    /// Exact maximum USD amount held when the task is accepted.
    #[serde(default)]
    pub max_charge_usd: String,
    /// Informational typical USD charge (always `<= max_charge_usd`).
    #[serde(default)]
    pub expected_charge_usd: String,
    /// Legacy alias for `max_charge_usd`.
    #[serde(default)]
    pub estimated_cost: String,
    /// Legacy alias for `max_charge_usd`.
    #[serde(default)]
    pub max_charge: String,
    /// Legacy alias for `expected_charge_usd`.
    #[serde(default)]
    pub expected_charge: String,
    /// Currency code (`"USD"`).
    #[serde(default)]
    pub currency: String,
    /// Billed quantity expression.
    #[serde(default)]
    pub quantity: String,
    /// Billed pricing unit.
    #[serde(default)]
    pub unit: String,
    /// Quote expiration timestamp (RFC 3339).
    #[serde(default)]
    pub expires_at: String,
}

/// Acceptance receipt returned by `POST /jobs/createTask`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CreateTaskResult {
    /// Created (or idempotently replayed) task identifier.
    #[serde(default)]
    pub task_id: String,
    /// Current state (`queued` for a fresh 202 acceptance, or terminal for an inline 200 wait).
    #[serde(default)]
    pub state: String,
    /// Held USD estimate string (empty when `task` already completed synchronously).
    #[serde(default)]
    pub estimated_cost_usd: String,
    /// Legacy alias for `estimated_cost_usd`.
    #[serde(default)]
    pub estimated_cost: String,
    /// Server execution deadline (RFC 3339).
    #[serde(default)]
    pub deadline_at: String,
    /// Populated only when `wait_seconds` was set and the task finished within that budget.
    #[serde(skip)]
    pub task: Option<Task>,
}

impl CreateTaskResult {
    /// Returns `true` if the task is still `queued` or `running`.
    pub fn is_in_flight(&self) -> bool {
        self.state == STATE_QUEUED || self.state == STATE_RUNNING
    }
}

/// Result of `POST /jobs/retry`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RetryTaskResult {
    /// New task identifier.
    #[serde(default)]
    pub task_id: String,
    /// Original failed/expired task identifier.
    #[serde(default)]
    pub source_task_id: String,
    /// State of the newly created retry task.
    #[serde(default)]
    pub state: String,
    /// Held USD estimate string.
    #[serde(default)]
    pub estimated_cost_usd: String,
    /// Legacy alias for `estimated_cost_usd`.
    #[serde(default)]
    pub estimated_cost: String,
    /// Server execution deadline (RFC 3339).
    #[serde(default)]
    pub deadline_at: String,
}

/// Result of `POST /jobs/purge`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PurgeResult {
    /// Purged task identifier.
    #[serde(default)]
    pub task_id: String,
    /// Content retention status (`purged` after deletion).
    #[serde(default)]
    pub content_state: String,
    /// Timestamp of content purge (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purged_at: Option<String>,
    /// Actor that removed the content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub content_removed_by: Option<String>,
    /// Whether the billing ledger record remains retained (always `true`).
    #[serde(default)]
    pub billing_retained: bool,
    /// Whether background storage cleanup is still sweeping objects.
    #[serde(default)]
    pub media_deletion_pending: bool,
}

/// Layer metadata for layer-decomposition outputs.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssetLayer {
    /// Stacking order (`0` is the base image).
    #[serde(default)]
    pub z_index: i64,
    /// Model-provided layer name, when available.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Optional `[x1, y1, x2, y2]` bounding box in pixels.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bounding_box: Option<Vec<i64>>,
}

/// One generated media output of a task.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutputAsset {
    /// Output key for download URL signing or asset library saving.
    #[serde(default)]
    pub key: String,
    /// Short-lived signed URL (do not attach `Authorization` headers when fetching).
    #[serde(default)]
    pub url: String,
    /// Signed URL expiry (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// MIME type of the output.
    #[serde(default)]
    pub mime: String,
    /// Pixel width for images/video.
    #[serde(default)]
    pub width: i64,
    /// Pixel height for images/video.
    #[serde(default)]
    pub height: i64,
    /// Duration in seconds for video/audio.
    #[serde(default)]
    pub duration_seconds: f64,
    /// Size in bytes.
    #[serde(default)]
    pub bytes: i64,
    /// Media role (`image`, `video`, `audio`, etc.).
    #[serde(default)]
    pub role: String,
    /// `true` while the output is still copying into storage.
    #[serde(default)]
    pub pending: bool,
    /// `true` if the asset cannot be delivered.
    #[serde(default)]
    pub unavailable: bool,
    /// `true` if the asset was permanently deleted.
    #[serde(default)]
    pub deleted: bool,
    /// Optional layer metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub layer: Option<AssetLayer>,
}

/// Single embedding vector returned by an embedding task.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingVector {
    /// Input index corresponding to this vector.
    #[serde(default)]
    pub index: usize,
    /// Dense float embedding vector.
    #[serde(default)]
    pub embedding: Vec<f64>,
}

/// Embedding output batch with measured input token usage.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EmbeddingBatch {
    /// Returned vectors.
    #[serde(default)]
    pub data: Vec<EmbeddingVector>,
    /// Measured input token count.
    #[serde(default)]
    pub input_tokens: i64,
}

/// Timed word segment in a speech-to-text transcript.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaskTranscriptWord {
    /// Word text.
    #[serde(default)]
    pub text: String,
    /// Start offset in seconds.
    #[serde(default)]
    pub start: f64,
    /// End offset in seconds.
    #[serde(default)]
    pub end: f64,
    /// Segment type (`word`, `spacing`, etc.).
    #[serde(default, rename = "type")]
    pub kind: String,
    /// Optional diarized speaker label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speaker_id: Option<String>,
}

/// One audio channel in a multi-channel transcription.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaskTranscriptChannel {
    /// Zero-based channel index.
    #[serde(default)]
    pub index: usize,
    /// Channel transcript text.
    #[serde(default)]
    pub text: String,
    /// Detected language name or code.
    #[serde(default)]
    pub language: String,
    /// ISO 639-3 language code, when known.
    #[serde(default)]
    pub language_code: String,
    /// Timed words for this channel.
    #[serde(default)]
    pub words: Vec<TaskTranscriptWord>,
}

/// Structured transcription payload.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaskTranscript {
    /// Full transcript text.
    #[serde(default)]
    pub text: String,
    /// Detected language.
    #[serde(default)]
    pub language: String,
    /// ISO 639-3 language code.
    #[serde(default)]
    pub language_code: String,
    /// Language detection probability, when reported.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub language_probability: Option<f64>,
    /// Total audio duration in seconds.
    #[serde(default)]
    pub duration_seconds: f64,
    /// Timed words.
    #[serde(default)]
    pub words: Vec<TaskTranscriptWord>,
    /// Per-channel transcripts for multichannel audio.
    #[serde(default)]
    pub channels: Vec<TaskTranscriptChannel>,
}

/// Result payload of a finished task.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TaskOutput {
    /// Embedding output batch, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub embeddings: Option<EmbeddingBatch>,
    /// Plain-text output, when applicable.
    #[serde(default)]
    pub text: String,
    /// Structured transcription, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcript: Option<TaskTranscript>,
    /// Generated media assets.
    #[serde(default)]
    pub assets: Vec<OutputAsset>,
}

/// Effective retention deadlines for a task's outputs and prompt.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TaskRetention {
    /// Timestamp when output files expire (RFC 3339).
    #[serde(default)]
    pub outputs_expire_at: String,
    /// Timestamp when stored prompts expire (RFC 3339).
    #[serde(default)]
    pub prompts_expire_at: String,
    /// Policy layer that decided retention (`header`, `account`, or `platform`).
    #[serde(default)]
    pub source: String,
}

/// Complete task record returned by `GET /jobs/recordInfo`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Task {
    /// Unique task identifier.
    #[serde(default)]
    pub task_id: String,
    /// Source task ID when created via `retry_task`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_task_id: Option<String>,
    /// Model call identifier.
    #[serde(default)]
    pub model: String,
    /// Current state (`queued`, `running`, `succeeded`, `failed`, `expired`, `canceled`).
    #[serde(default)]
    pub state: String,
    /// Normalized input payload (redacted after prompt retention expires).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub input: Option<Value>,
    /// Generated outputs when terminal.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output: Option<TaskOutput>,
    /// Closed failure identifier when `state == "failed"`.
    #[serde(default)]
    pub error_code: String,
    /// Human-readable error explanation when failed.
    #[serde(default)]
    pub error_message: String,
    /// Exact USD cost string (final settled charge when `settled == true`, held estimate before).
    #[serde(default)]
    pub cost_usd: String,
    /// Legacy alias for `cost_usd`.
    #[serde(default)]
    pub cost: String,
    /// Whether final billing settlement has completed.
    #[serde(default)]
    pub settled: bool,
    /// Creation timestamp (RFC 3339).
    #[serde(default)]
    pub created_at: String,
    /// Execution deadline timestamp (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deadline_at: Option<String>,
    /// Completion timestamp (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
    /// Content retention state.
    #[serde(default)]
    pub content_state: String,
    /// Actor that purged content, if purged.
    #[serde(default)]
    pub content_removed_by: String,
    /// Purge timestamp (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub purged_at: Option<String>,
    /// Effective retention policy metadata.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retention: Option<TaskRetention>,
}

impl Task {
    /// Returns `true` when the task is still `queued` or `running`.
    pub fn is_in_flight(&self) -> bool {
        self.state == STATE_QUEUED || self.state == STATE_RUNNING
    }

    /// Returns all generated assets that currently carry a usable signed URL.
    pub fn ready_assets(&self) -> Vec<&OutputAsset> {
        match &self.output {
            Some(output) => output
                .assets
                .iter()
                .filter(|asset| !asset.url.is_empty() && !asset.unavailable)
                .collect(),
            None => Vec::new(),
        }
    }

    /// Returns `true` if any output asset is still copying into storage.
    pub fn has_pending_assets(&self) -> bool {
        match &self.output {
            Some(output) => output
                .assets
                .iter()
                .any(|asset| asset.pending && !asset.unavailable),
            None => false,
        }
    }
}

/// Summary row from `GET /jobs`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TaskListItem {
    /// Task identifier.
    #[serde(default)]
    pub task_id: String,
    /// Creation request ID, when recorded.
    #[serde(default)]
    pub request_id: String,
    /// Model call identifier.
    #[serde(default)]
    pub model: String,
    /// Task state.
    #[serde(default)]
    pub state: String,
    /// Exact USD cost string.
    #[serde(default)]
    pub cost: String,
    /// Whether settlement completed.
    #[serde(default)]
    pub settled: bool,
    /// Creation timestamp (RFC 3339).
    #[serde(default)]
    pub created_at: String,
    /// Execution deadline (RFC 3339).
    #[serde(default)]
    pub deadline_at: String,
    /// Completion timestamp (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at: Option<String>,
}

/// One page of task history from `GET /jobs`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TaskList {
    /// Task summaries on this page.
    #[serde(default)]
    pub items: Vec<TaskListItem>,
    /// Whether more pages exist.
    #[serde(default)]
    pub has_more: bool,
    /// Opaque pagination cursor.
    #[serde(default)]
    pub next_cursor: String,
}

/// Query filters for [`crate::Client::list_tasks`].
#[derive(Debug, Clone, Default)]
pub struct ListTasksOptions {
    /// Inclusive UTC start date (`YYYY-MM-DD`).
    pub from: Option<String>,
    /// Exclusive UTC end date (`YYYY-MM-DD`).
    pub to: Option<String>,
    /// Filter by task state.
    pub state: Option<String>,
    /// Filter by model identifier.
    pub model: Option<String>,
    /// Page size (`1..=100`).
    pub limit: Option<u32>,
    /// Cursor from a previous [`TaskList::next_cursor`].
    pub cursor: Option<String>,
}

/// Polling parameters for [`crate::Client::wait_for_terminal`].
#[derive(Debug, Clone, Default)]
pub struct WaitOptions {
    /// Overall local wait budget (defaults to [`crate::DEFAULT_WAIT_TIMEOUT`]).
    pub timeout: Option<Duration>,
    /// Initial poll interval (defaults to [`crate::DEFAULT_POLL_INTERVAL`]).
    pub interval: Option<Duration>,
    /// Maximum backoff poll interval (defaults to [`crate::MAX_POLL_INTERVAL`]).
    pub max_interval: Option<Duration>,
    /// If `true`, returns immediately once terminal even if output assets are still copying.
    pub accept_pending_assets: bool,
}

/// Approved credit facility metadata on [`FundingOverview`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CreditFacility {
    /// Whether credit facility is active.
    #[serde(default)]
    pub enabled: bool,
    /// Approved ceiling in USD.
    #[serde(default)]
    pub limit_usd: String,
    /// Remaining available credit in USD.
    #[serde(default)]
    pub available_usd: String,
    /// Currently used credit in USD.
    #[serde(default)]
    pub used_usd: String,
    /// Currently held credit in USD.
    #[serde(default)]
    pub held_usd: String,
    /// Optional expiry timestamp (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// Facility status.
    #[serde(default)]
    pub status: String,
    /// Monotonic version counter.
    #[serde(default)]
    pub version: i64,
}

/// One promotional funding grant on [`FundingOverview`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FundingGrant {
    /// Grant identifier.
    #[serde(default)]
    pub id: String,
    /// Display name.
    #[serde(default)]
    pub name: String,
    /// Original grant amount in USD.
    #[serde(default)]
    pub amount_usd: String,
    /// Remaining available grant funds in USD.
    #[serde(default)]
    pub available_usd: String,
    /// Currently held grant funds in USD.
    #[serde(default)]
    pub held_usd: String,
    /// Settled spend drawn from this grant in USD.
    #[serde(default)]
    pub spent_usd: String,
    /// Grant status.
    #[serde(default)]
    pub status: String,
    /// Start timestamp (RFC 3339).
    #[serde(default)]
    pub starts_at: String,
    /// Optional expiry timestamp (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    /// Optional model restriction list (empty means all models).
    #[serde(default)]
    pub model_slugs: Vec<String>,
    /// Customer-facing note.
    #[serde(default)]
    pub customer_memo: String,
    /// Creation timestamp (RFC 3339).
    #[serde(default)]
    pub created_at: String,
}

/// Breakdown of funding sources behind the API balance.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FundingOverview {
    /// Net wallet balance in USD.
    #[serde(default)]
    pub balance_usd: String,
    /// Total active holds in USD.
    #[serde(default)]
    pub held_usd: String,
    /// Unrestricted prepaid balance in USD.
    #[serde(default)]
    pub prepaid_available_usd: String,
    /// Promotional grant balance in USD.
    #[serde(default)]
    pub grant_available_usd: String,
    /// Payment recovery shortfall in USD.
    #[serde(default)]
    pub cash_shortfall_usd: String,
    /// Optional pay-later credit facility.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub credit: Option<CreditFacility>,
    /// Active grants.
    #[serde(default)]
    pub grants: Vec<FundingGrant>,
    /// Whether the grants list was truncated.
    #[serde(default)]
    pub grants_has_more: bool,
}

/// API USD wallet balance returned by `GET /chat/credit`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Balance {
    /// Available USD for new tasks.
    #[serde(default)]
    pub available_usd: String,
    /// USD currently held by in-flight tasks.
    #[serde(default)]
    pub held_usd: String,
    /// Total USD (`available_usd + held_usd`).
    #[serde(default)]
    pub total_usd: String,
    /// Legacy alias for `available_usd`.
    #[serde(default)]
    pub available: String,
    /// Legacy alias for `held_usd`.
    #[serde(default)]
    pub held: String,
    /// Legacy alias for `total_usd`.
    #[serde(default)]
    pub total: String,
    /// Detailed funding breakdown when grants or credit facilities are present.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub funding: Option<FundingOverview>,
}

/// Daily usage breakdown row from `GET /usage`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UsageDay {
    /// UTC date (`YYYY-MM-DD`).
    #[serde(default)]
    pub day: String,
    /// Total calls created on this day.
    #[serde(default)]
    pub calls: i64,
    /// Succeeded calls.
    #[serde(default)]
    pub succeeded: i64,
    /// Failed calls.
    #[serde(default)]
    pub failed: i64,
    /// Settled USD spend string.
    #[serde(default)]
    pub spend: String,
}

/// Per-model usage breakdown row from `GET /usage`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UsageModel {
    /// Model identifier.
    #[serde(default)]
    pub model: String,
    /// Total calls.
    #[serde(default)]
    pub calls: i64,
    /// Succeeded calls.
    #[serde(default)]
    pub succeeded: i64,
    /// Failed calls.
    #[serde(default)]
    pub failed: i64,
    /// Settled USD spend string.
    #[serde(default)]
    pub spend: String,
}

/// Settled spend report from `GET /usage`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UsageReport {
    /// Window start date (`YYYY-MM-DD`).
    #[serde(default)]
    pub from: String,
    /// Window end date (`YYYY-MM-DD`).
    #[serde(default)]
    pub to: String,
    /// Currency code (`"USD"`).
    #[serde(default)]
    pub currency: String,
    /// Total calls across the window.
    #[serde(default)]
    pub total_calls: i64,
    /// Total settled USD spend across the window.
    #[serde(default)]
    pub total_spend: String,
    /// Sparse daily rows.
    #[serde(default)]
    pub days: Vec<UsageDay>,
    /// Sparse per-model rows.
    #[serde(default)]
    pub models: Vec<UsageModel>,
}

/// Date range options for [`crate::Client::get_usage`].
#[derive(Debug, Clone, Default)]
pub struct UsageOptions {
    /// Inclusive UTC start date (`YYYY-MM-DD`).
    pub from: Option<String>,
    /// Exclusive UTC end date (`YYYY-MM-DD`).
    pub to: Option<String>,
}

/// Presigned upload slot returned by `POST /common/upload-url`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UploadTicket {
    /// File identifier to pass to `commit_upload`.
    #[serde(default)]
    pub file_id: String,
    /// Compatibility key alias.
    #[serde(default)]
    pub key: String,
    /// Presigned object storage upload URL.
    #[serde(default)]
    pub upload_url: String,
    /// HTTP method for uploading (`PUT`).
    #[serde(default)]
    pub method: String,
    /// Headers to forward verbatim on the upload request.
    #[serde(default)]
    pub headers: HashMap<String, String>,
    /// Ticket expiration timestamp (RFC 3339).
    #[serde(default)]
    pub expires_at: String,
    /// Authoritative maximum byte size for this upload.
    #[serde(default)]
    pub max_bytes: i64,
}

/// Committed upload returned by `POST /files/{file_id}/commit`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UploadedFile {
    /// File identifier.
    #[serde(default)]
    pub file_id: String,
    /// Commit status.
    #[serde(default)]
    pub status: String,
    /// Verified file size in bytes.
    #[serde(default)]
    pub bytes: i64,
    /// Verified MIME type.
    #[serde(default)]
    pub content_type: String,
    /// Hex SHA-256 digest.
    #[serde(default)]
    pub sha256: String,
    /// Stable `popnow://f/fil_...` URI for task inputs.
    #[serde(default)]
    pub uri: String,
    /// Expiry timestamp (RFC 3339).
    #[serde(default)]
    pub expires_at: String,
    /// Audio/video duration string, when applicable.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_seconds: Option<String>,
    /// Pixel width, when applicable.
    #[serde(default)]
    pub width: i64,
    /// Pixel height, when applicable.
    #[serde(default)]
    pub height: i64,
}

/// Short-lived download link returned by `POST /common/download-url`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DownloadTicket {
    /// Output asset key.
    #[serde(default)]
    pub key: String,
    /// Signed download URL (do not attach `Authorization` headers).
    #[serde(default)]
    pub url: String,
    /// Signed link expiration timestamp (RFC 3339).
    #[serde(default)]
    pub expires_at: String,
}

/// One file stored in the private PopNow asset library.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Asset {
    /// Asset identifier.
    #[serde(default)]
    pub id: String,
    /// Stable `popnow://a/ast_...` reference URI.
    #[serde(default)]
    pub uri: String,
    /// Display name.
    #[serde(default)]
    pub name: String,
    /// Media kind (`image`, `video`, `audio`).
    #[serde(default)]
    pub kind: String,
    /// MIME type.
    #[serde(default)]
    pub content_type: String,
    /// File size in bytes.
    #[serde(default)]
    pub bytes: i64,
    /// Pixel width.
    #[serde(default)]
    pub width: i64,
    /// Pixel height.
    #[serde(default)]
    pub height: i64,
    /// Duration in seconds.
    #[serde(default)]
    pub duration_seconds: f64,
    /// Origin source (`task_output`, `upload`, `url`).
    #[serde(default)]
    pub source: String,
    /// Source identifier.
    #[serde(default)]
    pub source_id: String,
    /// Creation timestamp (RFC 3339).
    #[serde(default)]
    pub created_at: String,
    /// Update timestamp (RFC 3339).
    #[serde(default)]
    pub updated_at: String,
    /// Temporary preview URL.
    #[serde(default)]
    pub preview_url: String,
    /// Preview URL expiry (RFC 3339).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preview_url_expires_at: Option<String>,
    /// Whether marked as a favorite.
    #[serde(default)]
    pub favorite: bool,
    /// Generating model ID, if created from a task.
    #[serde(default)]
    pub model: String,
    /// Generating model display name.
    #[serde(default)]
    pub model_name: String,
}

/// One page of assets from `GET /assets`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssetList {
    /// Assets on this page.
    #[serde(default)]
    pub items: Vec<Asset>,
    /// Next pagination cursor, empty on the last page.
    #[serde(default)]
    pub next_cursor: String,
}

/// Query filters for [`crate::Client::list_assets`].
#[derive(Debug, Clone, Default)]
pub struct ListAssetsOptions {
    /// Filter by media kind (`image`, `video`, `audio`).
    pub kind: Option<String>,
    /// Filter by sources (`task_output`, `upload`, `url`).
    pub sources: Vec<String>,
    /// Case-insensitive name substring filter.
    pub q: Option<String>,
    /// Filter by favorite flag.
    pub favorite: Option<bool>,
    /// Filter by collection ID.
    pub collection_id: Option<String>,
    /// Filter by character entity ID.
    pub entity_id: Option<String>,
    /// Sort order (`recent`, `oldest`, `name`, `size`).
    pub sort: Option<String>,
    /// Cursor from a previous page.
    pub cursor: Option<String>,
    /// Page size (`1..=100`).
    pub limit: Option<u32>,
}

/// Input payload for [`crate::Client::create_asset`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CreateAssetInput {
    /// Source type (`task_output`, `upload`, or `url`).
    pub source: String,
    /// Task ID (required when `source == "task_output"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_id: Option<String>,
    /// Output asset key (for `source == "task_output"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub key: Option<String>,
    /// Zero-based output asset index (for `source == "task_output"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    /// Committed file ID or `popnow://f/...` URI (for `source == "upload"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_id: Option<String>,
    /// Public HTTP(S) URL (for `source == "url"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Optional display name (up to 80 characters).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Input payload for [`crate::Client::update_asset`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct UpdateAssetInput {
    /// New asset display name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Updated favorite flag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub favorite: Option<bool>,
}

/// Confirmation returned by `DELETE /assets/{asset_id}`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssetDeleted {
    /// Deleted asset identifier.
    #[serde(default)]
    pub id: String,
    /// Deletion confirmation flag.
    #[serde(default)]
    pub deleted: bool,
}

/// Asset library storage plan tier.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssetPlan {
    /// Plan identifier.
    #[serde(default)]
    pub id: String,
    /// Plan display name.
    #[serde(default)]
    pub name: String,
    /// Minimum lifetime top-up in USD required for this tier.
    #[serde(default)]
    pub min_topup_usd: String,
    /// Maximum total stored bytes.
    #[serde(default)]
    pub max_bytes: i64,
    /// Maximum asset count.
    #[serde(default)]
    pub max_count: i64,
    /// Maximum single-file bytes.
    #[serde(default)]
    pub max_file_bytes: i64,
}

/// Asset library workspace scope.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssetScope {
    /// Workspace identifier.
    #[serde(default)]
    pub workspace_id: String,
    /// Whether this is a personal library.
    #[serde(default)]
    pub personal: bool,
    /// Caller role in the workspace.
    #[serde(default)]
    pub role: String,
    /// Whether this key can write assets.
    #[serde(default)]
    pub can_write: bool,
    /// Whether this key can top up the workspace.
    #[serde(default)]
    pub can_top_up: bool,
}

/// Current usage statistics inside [`AssetQuota`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssetUsageStats {
    /// Stored asset count.
    #[serde(default)]
    pub count: i64,
    /// Stored byte total.
    #[serde(default)]
    pub bytes: i64,
}

/// Storage limits inside [`AssetQuota`].
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssetLimits {
    /// Current tier identifier.
    #[serde(default)]
    pub tier: String,
    /// Maximum asset count.
    #[serde(default)]
    pub max_count: i64,
    /// Maximum stored bytes.
    #[serde(default)]
    pub max_bytes: i64,
    /// Maximum per-file bytes.
    #[serde(default)]
    pub max_file_bytes: i64,
    /// Global platform byte limit.
    #[serde(default)]
    pub global_max_bytes: i64,
    /// Maximum asset name length.
    #[serde(default)]
    pub name_max_chars: usize,
}

/// Asset library quota and plan overview returned by `GET /assets/usage`.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssetQuota {
    /// Active plan tier.
    #[serde(default)]
    pub tier: AssetPlan,
    /// Current storage utilization.
    #[serde(default)]
    pub usage: AssetUsageStats,
    /// Effective limits.
    #[serde(default)]
    pub limits: AssetLimits,
    /// Whether storage is full.
    #[serde(default)]
    pub full: bool,
    /// Next higher plan tier, if any.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_tier: Option<AssetPlan>,
    /// USD top-up required to unlock the next tier.
    #[serde(default)]
    pub topup_to_next_tier_usd: String,
    /// Lifetime top-up total in USD.
    #[serde(default)]
    pub lifetime_topup_usd: String,
    /// All available tiers.
    #[serde(default)]
    pub tiers: Vec<AssetPlan>,
    /// Maximum daily asset creations.
    #[serde(default)]
    pub daily_create_limit: i64,
    /// Assets created today.
    #[serde(default)]
    pub created_today: i64,
    /// Workspace scope metadata.
    #[serde(default)]
    pub scope: AssetScope,
}
