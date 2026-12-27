//! Official Rust SDK for the [PopNow AI](https://popnow.ai) multimodal API.
//!
//! PopNow provides a unified asynchronous REST API (`https://api.popnow.ai/api/v1`) for
//! AI video, image, music, speech, transcription, and embedding models with direct USD
//! pay-as-you-go billing and exact pre-flight price quotes.
//!
//! # Quickstart
//!
//! Set `POPNOW_API_KEY` in your environment (create one at
//! <https://popnow.ai/api/console/keys>), then quote, submit, and poll a task:
//!
//! ```no_run
//! use popnow::{Client, CreateTaskInput, CreateTaskOptions, WaitOptions, new_idempotency_key};
//! use serde_json::json;
//!
//! # async fn example() -> Result<(), popnow::PopNowError> {
//! let client = Client::from_env()?;
//!
//! let input = CreateTaskInput::new(
//!     "alibaba/z-image-turbo/text-to-image",
//!     json!({ "prompt": "A red fox curled up in a ceramic teacup, morning sunlight" }),
//! );
//!
//! // Price the exact request in USD before spending anything.
//! let quote = client.quote(&input).await?;
//! println!("Max hold: ${} USD", quote.max_charge_usd);
//!
//! // Lock in the quoted price and submit with an idempotency key.
//! let guarded = input.with_quote(&quote);
//! let accepted = client
//!     .create_task(&guarded, &new_idempotency_key(), &CreateTaskOptions::default())
//!     .await?;
//!
//! // Poll until the task reaches a terminal state and its output URLs are ready.
//! let task = client
//!     .wait_for_terminal(&accepted.task_id, &WaitOptions::default())
//!     .await?;
//!
//! for asset in task.ready_assets() {
//!     println!("Output URL: {}", asset.url);
//! }
//! # Ok(())
//! # }
//! ```
//!
//! # Key Guarantees
//!
//! - **Envelope-aware error handling**: every `/api/v1` response uses the
//!   `{ code, msg, data, request_id }` envelope. Branch on [`ApiError::code`] rather than
//!   HTTP status or message text.
//! - **Exact USD decimal strings**: prices and balances stay strings (`max_charge_usd`,
//!   `cost_usd`, `available_usd`) to avoid binary floating-point rounding.
//! - **Safe automatic retries**: only replayable calls (reads, quotes, and idempotent writes)
//!   are retried on transient failures; `50302` (`CODE_GENERATION_REFUNDED`) is never
//!   replayed automatically.
//! - **Constant-time webhook verification**: verify both task callbacks (`X-Webhook-*`) and
//!   account Standard Webhooks (`whsec_*`) via the [`webhook`] module.
//!
//! Full API documentation is available at <https://popnow.ai/docs>.

pub mod client;
pub mod error;
pub mod types;
pub mod webhook;

pub use client::{
    new_idempotency_key, Client, ClientBuilder, API_BASE_URL, API_KEY_ENV, DEFAULT_MAX_RETRIES,
    DEFAULT_POLL_INTERVAL, DEFAULT_REQUEST_TIMEOUT, DEFAULT_UPLOAD_TIMEOUT, DEFAULT_WAIT_TIMEOUT,
    MAX_POLL_INTERVAL, USER_AGENT, VERSION,
};
pub use error::{
    ApiError, PopNowError, WebhookError, CODE_BAD_REQUEST, CODE_CONFLICT,
    CODE_DEPENDENCY_UNAVAILABLE, CODE_EMAIL_NOT_VERIFIED, CODE_FORBIDDEN, CODE_GENERATION_REFUNDED,
    CODE_INSUFFICIENT_BALANCE, CODE_IP_NOT_ALLOWED, CODE_MODEL_NOT_ALLOWED, CODE_MODEL_UNAVAILABLE,
    CODE_NOT_FOUND, CODE_PAYLOAD_TOO_LARGE, CODE_QUOTE_REJECTED, CODE_RATE_LIMITED,
    CODE_REGION_UNAVAILABLE, CODE_SERVER_ERROR, CODE_SPEND_CAP_REACHED, CODE_SUCCESS,
    CODE_UNAUTHORIZED, CODE_UNSUPPORTED_COMBINATION, CODE_UPLOAD_MISMATCH,
};
pub use types::{
    Asset, AssetDeleted, AssetLayer, AssetList, AssetPlan, AssetQuota, AssetScope, Balance,
    CreateAssetInput, CreateTaskInput, CreateTaskOptions, CreateTaskResult, CreditFacility,
    DownloadTicket, EmbeddingBatch, EmbeddingVector, FundingGrant, FundingOverview,
    ListAssetsOptions, ListModelsOptions, ListTasksOptions, Model, ModelExample, ModelList,
    ModelPriceBlocks, ModelUsd, ModelUsdLongContext, ModelUsdRule, OutputAsset, PurgeResult, Quote,
    RetryTaskResult, ServiceStatus, Task, TaskList, TaskListItem, TaskOutput, TaskRetention,
    TaskTranscript, TaskTranscriptChannel, TaskTranscriptWord, UpdateAssetInput, UploadTicket,
    UploadedFile, UsageDay, UsageModel, UsageOptions, UsageReport, WaitOptions,
    ASSET_SOURCE_TASK_OUTPUT, ASSET_SOURCE_UPLOAD, ASSET_SOURCE_URL, CONTENT_TYPE_LORA,
    ERROR_CODE_CONTENT_REJECTED, ERROR_CODE_GENERATION_FAILED, ERROR_CODE_INVALID_ASSET,
    ERROR_CODE_INVALID_REQUEST, ERROR_CODE_RATE_LIMITED, ERROR_CODE_TIMEOUT,
    ERROR_CODE_UNSUPPORTED_COMBINATION, ERROR_CODE_UPSTREAM_FAILED,
    ERROR_CODE_UPSTREAM_UNAVAILABLE, STATE_CANCELED, STATE_EXPIRED, STATE_FAILED, STATE_QUEUED,
    STATE_RUNNING, STATE_SUCCEEDED,
};
