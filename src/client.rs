//! Async HTTP client for the PopNow `/api/v1` REST API.

use std::collections::HashMap;
use std::env;
use std::fmt;
use std::time::{Duration, Instant};

use reqwest::header::{
    HeaderMap, HeaderName, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, AUTHORIZATION, CONTENT_TYPE,
    RETRY_AFTER, USER_AGENT as HEADER_USER_AGENT,
};
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::{json, Value};
use tokio::time::sleep;
use url::Url;
use uuid::Uuid;

use crate::error::{ApiError, PopNowError, CODE_SUCCESS};
use crate::types::{
    Asset, AssetDeleted, AssetList, AssetQuota, Balance, CreateAssetInput, CreateTaskInput,
    CreateTaskOptions, CreateTaskResult, DownloadTicket, ListAssetsOptions, ListModelsOptions,
    ListTasksOptions, Model, ModelList, PurgeResult, Quote, RetryTaskResult, ServiceStatus, Task,
    TaskList, UpdateAssetInput, UploadTicket, UploadedFile, UsageOptions, UsageReport, WaitOptions,
    ASSET_SOURCE_TASK_OUTPUT, ASSET_SOURCE_UPLOAD, ASSET_SOURCE_URL, CONTENT_TYPE_LORA,
};

/// Crate version, kept in sync with `Cargo.toml`.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Production API root for PopNow `/api/v1` endpoints.
pub const API_BASE_URL: &str = "https://api.popnow.ai/api/v1";

/// Environment variable read by [`Client::from_env`].
pub const API_KEY_ENV: &str = "POPNOW_API_KEY";

/// Default `User-Agent` header sent on every API request.
pub const USER_AGENT: &str = concat!(
    "popnow-rust/",
    env!("CARGO_PKG_VERSION"),
    " (+https://github.com/popnow-ai/popnow-rust)"
);

/// Default per-attempt JSON API request timeout.
pub const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
/// Default presigned object storage upload timeout.
pub const DEFAULT_UPLOAD_TIMEOUT: Duration = Duration::from_secs(30 * 60);
/// Default local timeout for [`Client::wait_for_terminal`].
pub const DEFAULT_WAIT_TIMEOUT: Duration = Duration::from_secs(10 * 60);
/// Initial polling interval for [`Client::wait_for_terminal`].
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(2);
/// Maximum polling interval after exponential backoff.
pub const MAX_POLL_INTERVAL: Duration = Duration::from_secs(15);
/// Default retry count for replayable requests.
pub const DEFAULT_MAX_RETRIES: u32 = 3;

const BASE_RETRY_DELAY: Duration = Duration::from_millis(500);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(8);
const MAX_IDEMPOTENCY_KEY_LEN: usize = 128;

const ACCEPTED_UPLOAD_TYPES: &[&str] = &[
    "image/jpeg",
    "image/png",
    "image/webp",
    "image/gif",
    "video/mp4",
    "video/webm",
    "audio/mpeg",
    "audio/wav",
    "application/pdf",
    "application/msword",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    "application/vnd.ms-excel",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.ms-powerpoint",
    "application/vnd.openxmlformats-officedocument.presentationml.presentation",
    "application/vnd.apple.keynote",
    "application/vnd.apple.pages",
    "application/vnd.apple.numbers",
    "text/plain",
    "text/markdown",
    CONTENT_TYPE_LORA,
];

/// Generates a unique `Idempotency-Key` suitable for [`Client::create_task`],
/// [`Client::retry_task`], and [`Client::create_asset`].
pub fn new_idempotency_key() -> String {
    format!("popnow-{}", Uuid::new_v4().simple())
}

/// Builder for configuring a [`Client`].
#[derive(Clone)]
pub struct ClientBuilder {
    api_key: Option<String>,
    base_url: String,
    user_agent: String,
    accept_language: Option<String>,
    request_timeout: Duration,
    upload_timeout: Duration,
    wait_timeout: Duration,
    max_retries: u32,
    http_client: Option<reqwest::Client>,
}

// Avoid printing credentials, user-supplied URLs or custom HTTP headers.
impl fmt::Debug for ClientBuilder {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ClientBuilder")
            .field("request_timeout", &self.request_timeout)
            .field("max_retries", &self.max_retries)
            .finish_non_exhaustive()
    }
}

impl Default for ClientBuilder {
    fn default() -> Self {
        Self {
            api_key: None,
            base_url: API_BASE_URL.to_string(),
            user_agent: USER_AGENT.to_string(),
            accept_language: None,
            request_timeout: DEFAULT_REQUEST_TIMEOUT,
            upload_timeout: DEFAULT_UPLOAD_TIMEOUT,
            wait_timeout: DEFAULT_WAIT_TIMEOUT,
            max_retries: DEFAULT_MAX_RETRIES,
            http_client: None,
        }
    }
}

impl ClientBuilder {
    /// Sets the PopNow API key (overrides `POPNOW_API_KEY`).
    pub fn api_key(mut self, api_key: impl Into<String>) -> Self {
        self.api_key = Some(api_key.into());
        self
    }

    /// Sets the API base URL (must use `https://`, except loopback addresses for local tests).
    pub fn base_url(mut self, base_url: impl Into<String>) -> Self {
        self.base_url = base_url.into();
        self
    }

    /// Overrides the `User-Agent` header sent on API requests.
    pub fn user_agent(mut self, user_agent: impl Into<String>) -> Self {
        self.user_agent = user_agent.into();
        self
    }

    /// Sets the `Accept-Language` header for localized error messages (for example `"ja"` or `"de"`).
    pub fn accept_language(mut self, language: impl Into<String>) -> Self {
        self.accept_language = Some(language.into());
        self
    }

    /// Sets the per-attempt timeout for ordinary JSON API calls.
    pub fn request_timeout(mut self, timeout: Duration) -> Self {
        self.request_timeout = timeout;
        self
    }

    /// Sets the timeout for presigned uploads and server-side imports.
    pub fn upload_timeout(mut self, timeout: Duration) -> Self {
        self.upload_timeout = timeout;
        self
    }

    /// Sets the default local wait timeout used by [`Client::wait_for_terminal`].
    pub fn wait_timeout(mut self, timeout: Duration) -> Self {
        self.wait_timeout = timeout;
        self
    }

    /// Sets the maximum number of automatic retries for replayable requests (`0` disables retries).
    pub fn max_retries(mut self, max_retries: u32) -> Self {
        self.max_retries = max_retries;
        self
    }

    /// Supplies a custom [`reqwest::Client`].
    pub fn http_client(mut self, http_client: reqwest::Client) -> Self {
        self.http_client = Some(http_client);
        self
    }

    /// Validates settings and constructs a [`Client`].
    pub fn build(self) -> Result<Client, PopNowError> {
        let key = match self.api_key {
            Some(k) => k.trim().to_string(),
            None => env::var(API_KEY_ENV).unwrap_or_default().trim().to_string(),
        };
        if key.is_empty() {
            return Err(PopNowError::InvalidConfig(format!(
                "an API key is required; set {API_KEY_ENV} or call ClientBuilder::api_key"
            )));
        }

        if !key.bytes().all(|b| b.is_ascii_graphic()) {
            return Err(PopNowError::InvalidConfig(
                "invalid characters in API key".to_string(),
            ));
        }

        let trimmed_base = self.base_url.trim().trim_end_matches('/').to_string();
        let parsed = Url::parse(&trimmed_base).map_err(|err| {
            PopNowError::InvalidConfig(format!("base_url must be an absolute URL: {err}"))
        })?;
        let host = parsed.host_str().unwrap_or("");
        if host.is_empty() {
            return Err(PopNowError::InvalidConfig(
                "base_url must include a host".to_string(),
            ));
        }
        if !parsed.username().is_empty()
            || parsed.password().is_some()
            || parsed.query().is_some()
            || parsed.fragment().is_some()
        {
            return Err(PopNowError::InvalidConfig(
                "base_url must not contain credentials, a query or a fragment".to_string(),
            ));
        }
        let is_https = parsed.scheme() == "https";
        let is_loopback_http = parsed.scheme() == "http" && is_loopback(host);
        if !is_https && !is_loopback_http {
            return Err(PopNowError::InvalidConfig(
                "base_url must use HTTPS (HTTP is permitted only for loopback)".to_string(),
            ));
        }

        let user_agent = if self.user_agent.trim().is_empty() {
            USER_AGENT.to_string()
        } else {
            self.user_agent.trim().to_string()
        };

        let http = match self.http_client {
            Some(client) => client,
            None => reqwest::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .build()
                .map_err(PopNowError::Http)?,
        };

        Ok(Client {
            api_key: key,
            base_url: trimmed_base,
            user_agent,
            accept_language: self.accept_language.and_then(|v| {
                let s = v.trim().to_string();
                if s.is_empty() {
                    None
                } else {
                    Some(s)
                }
            }),
            request_timeout: self.request_timeout,
            upload_timeout: self.upload_timeout,
            wait_timeout: self.wait_timeout,
            max_retries: self.max_retries,
            http,
        })
    }
}

/// Async client for calling the PopNow API. Cheap to clone (`Arc`-backed internally).
#[derive(Clone)]
pub struct Client {
    api_key: String,
    base_url: String,
    user_agent: String,
    accept_language: Option<String>,
    request_timeout: Duration,
    upload_timeout: Duration,
    wait_timeout: Duration,
    max_retries: u32,
    http: reqwest::Client,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Client")
            .field("request_timeout", &self.request_timeout)
            .field("max_retries", &self.max_retries)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, serde::Deserialize)]
struct Envelope {
    #[serde(default)]
    code: i64,
    #[serde(default)]
    msg: String,
    #[serde(default)]
    data: Value,
    #[serde(default)]
    request_id: String,
}

impl Client {
    /// Creates a client using `POPNOW_API_KEY` from the environment and default production settings.
    pub fn from_env() -> Result<Self, PopNowError> {
        Self::builder().build()
    }

    /// Creates a client with an explicit API key and default production settings.
    pub fn new(api_key: impl Into<String>) -> Result<Self, PopNowError> {
        Self::builder().api_key(api_key).build()
    }

    /// Returns a [`ClientBuilder`] for customizing timeouts, base URL, retries, or HTTP client.
    pub fn builder() -> ClientBuilder {
        ClientBuilder::default()
    }

    /// Returns the configured API base URL (without trailing slash).
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// Checks API reachability via `GET /healthz` on the configured origin.
    pub async fn health(&self) -> Result<ServiceStatus, PopNowError> {
        let parsed = Url::parse(&self.base_url)
            .map_err(|err| PopNowError::InvalidConfig(err.to_string()))?;
        let origin = parsed.origin().ascii_serialization();
        let health_url = format!("{origin}/healthz");
        let resp = self
            .http
            .get(&health_url)
            .header(ACCEPT, "application/json")
            .header(HEADER_USER_AGENT, &self.user_agent)
            .timeout(self.request_timeout)
            .send()
            .await?;
        let status = resp.status();
        let text = resp.text().await.unwrap_or_default();
        let trimmed: String = text.trim().chars().take(512).collect();
        Ok(ServiceStatus {
            operational: status.is_success(),
            status: status.as_u16(),
            body: trimmed,
        })
    }

    /// Lists callable models from `GET /models`.
    pub async fn list_models(&self, opts: &ListModelsOptions) -> Result<ModelList, PopNowError> {
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(v) = non_empty(opts.modality.as_deref()) {
            params.push(("modality", v));
        }
        if let Some(v) = non_empty(opts.provider.as_deref()) {
            params.push(("provider", v));
        }
        if let Some(v) = non_empty(opts.task.as_deref()) {
            params.push(("task", v));
        }
        if let Some(v) = non_empty(opts.search.as_deref()) {
            params.push(("search", v));
        }
        if opts.include_schema {
            params.push(("includeSchema", "1".to_string()));
        }
        if opts.include_examples {
            params.push(("includeExamples", "1".to_string()));
        }
        let path = append_query("/models", &params);
        self.request_json(Method::GET, &path, None::<&()>, None, true, None)
            .await
    }

    /// Fetches a single model including its JSON Schema (`GET /models/{escaped_model}`).
    pub async fn get_model(&self, model: &str) -> Result<Model, PopNowError> {
        let model = require_non_empty("model", model)?;
        let path = format!("/models/{}", percent_encode_segment(&model));
        self.request_json(Method::GET, &path, None::<&()>, None, true, None)
            .await
    }

    /// Prices a generation request in exact USD without creating a task or holding funds (`POST /jobs/quote`).
    pub async fn quote(&self, input: &CreateTaskInput) -> Result<Quote, PopNowError> {
        validate_task_input(input)?;
        let body = CreateTaskInput {
            model: input.model.clone(),
            input: input.input.clone(),
            call_back_url: input.call_back_url.clone(),
            quote_id: None,
            expected_cost_usd: None,
        };
        self.request_json(Method::POST, "/jobs/quote", Some(&body), None, true, None)
            .await
    }

    /// Submits an asynchronous generation task (`POST /jobs/createTask`) with a mandatory `Idempotency-Key`.
    ///
    /// When `opts.wait_seconds` is set and the task finishes within that window (HTTP 200),
    /// [`CreateTaskResult::task`] is populated with the terminal [`Task`].
    pub async fn create_task(
        &self,
        input: &CreateTaskInput,
        idempotency_key: &str,
        opts: &CreateTaskOptions,
    ) -> Result<CreateTaskResult, PopNowError> {
        validate_task_input(input)?;
        let key = check_idempotency_key(idempotency_key)?;

        let mut headers = HashMap::new();
        headers.insert("Idempotency-Key".to_string(), key);
        if let Some(retention) = opts.retention_seconds {
            headers.insert("X-PopNow-Retention".to_string(), retention.to_string());
        }

        let (path, timeout_override) = match opts.wait_seconds {
            Some(wait_s) => (
                format!("/jobs/createTask?wait={wait_s}"),
                Some(Duration::from_secs(wait_s) + self.request_timeout),
            ),
            None => ("/jobs/createTask".to_string(), None),
        };

        let (status, raw_data) = self
            .request_raw(
                Method::POST,
                &path,
                Some(serde_json::to_value(input)?),
                Some(&headers),
                true,
                timeout_override,
            )
            .await?;

        let mut result: CreateTaskResult = serde_json::from_value(raw_data.clone())?;
        if status == StatusCode::OK {
            if let Ok(task) = serde_json::from_value::<Task>(raw_data) {
                if !task.is_in_flight() {
                    result.task = Some(task);
                }
            }
        }
        Ok(result)
    }

    /// Reads the current state and outputs of a task (`GET /jobs/recordInfo?taskId=...`).
    pub async fn get_task(&self, task_id: &str) -> Result<Task, PopNowError> {
        let task_id = require_non_empty("task_id", task_id)?;
        let path = append_query("/jobs/recordInfo", &[("taskId", task_id)]);
        self.request_json(Method::GET, &path, None::<&()>, None, true, None)
            .await
    }

    /// Polls a task with exponential backoff until it reaches a terminal state (and has no
    /// pending assets unless `opts.accept_pending_assets` is `true`).
    ///
    /// A local timeout returns [`PopNowError::WaitTimeout`]; it never cancels the remote task.
    pub async fn wait_for_terminal(
        &self,
        task_id: &str,
        opts: &WaitOptions,
    ) -> Result<Task, PopNowError> {
        let task_id = require_non_empty("task_id", task_id)?;
        let timeout = opts.timeout.unwrap_or(self.wait_timeout);
        let mut interval = opts.interval.unwrap_or(DEFAULT_POLL_INTERVAL);
        let max_interval = opts.max_interval.unwrap_or(MAX_POLL_INTERVAL);
        let started = Instant::now();
        let mut last_state = String::new();

        loop {
            match self.get_task(&task_id).await {
                Ok(task) => {
                    last_state = task.state.clone();
                    if !task.is_in_flight()
                        && (opts.accept_pending_assets || !task.has_pending_assets())
                    {
                        return Ok(task);
                    }
                }
                Err(PopNowError::Http(err)) if err.is_timeout() => {
                    if started.elapsed() >= timeout {
                        return Err(PopNowError::WaitTimeout {
                            task_id,
                            timeout,
                            last_state,
                        });
                    }
                }
                Err(err) => return Err(err),
            }

            let elapsed = started.elapsed();
            if elapsed >= timeout {
                return Err(PopNowError::WaitTimeout {
                    task_id,
                    timeout,
                    last_state,
                });
            }
            let remaining = timeout.saturating_sub(elapsed);
            let sleep_for = interval.min(remaining);
            sleep(sleep_for).await;

            if started.elapsed() >= timeout {
                return Err(PopNowError::WaitTimeout {
                    task_id,
                    timeout,
                    last_state,
                });
            }

            let next_ms = (interval.as_millis() as u64).saturating_mul(3) / 2;
            interval = Duration::from_millis(next_ms.max(1)).min(max_interval);
        }
    }

    /// Lists task history pages for this API key (`GET /jobs`).
    pub async fn list_tasks(&self, opts: &ListTasksOptions) -> Result<TaskList, PopNowError> {
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(v) = non_empty(opts.from.as_deref()) {
            params.push(("from", v));
        }
        if let Some(v) = non_empty(opts.to.as_deref()) {
            params.push(("to", v));
        }
        if let Some(v) = non_empty(opts.state.as_deref()) {
            params.push(("state", v));
        }
        if let Some(v) = non_empty(opts.model.as_deref()) {
            params.push(("model", v));
        }
        if let Some(v) = non_empty(opts.cursor.as_deref()) {
            params.push(("cursor", v));
        }
        if let Some(limit) = opts.limit {
            if limit > 0 {
                params.push(("limit", limit.to_string()));
            }
        }
        let path = append_query("/jobs", &params);
        self.request_json(Method::GET, &path, None::<&()>, None, true, None)
            .await
    }

    /// Creates a fresh task from a failed or expired task (`POST /jobs/retry`).
    pub async fn retry_task(
        &self,
        task_id: &str,
        idempotency_key: &str,
    ) -> Result<RetryTaskResult, PopNowError> {
        let task_id = require_non_empty("task_id", task_id)?;
        let key = check_idempotency_key(idempotency_key)?;
        let mut headers = HashMap::new();
        headers.insert("Idempotency-Key".to_string(), key);
        let body = json!({ "taskId": task_id });
        self.request_json(
            Method::POST,
            "/jobs/retry",
            Some(&body),
            Some(&headers),
            true,
            None,
        )
        .await
    }

    /// Purges stored outputs and prompts of a finished task while keeping billing records (`POST /jobs/purge`).
    pub async fn purge_task(&self, task_id: &str) -> Result<PurgeResult, PopNowError> {
        let task_id = require_non_empty("task_id", task_id)?;
        let body = json!({ "taskId": task_id });
        self.request_json(Method::POST, "/jobs/purge", Some(&body), None, true, None)
            .await
    }

    /// Reads the current API USD balance (`GET /chat/credit`).
    pub async fn get_balance(&self) -> Result<Balance, PopNowError> {
        self.request_json(Method::GET, "/chat/credit", None::<&()>, None, true, None)
            .await
    }

    /// Reads settled USD spend and call counts over a UTC date window (`GET /usage`).
    pub async fn get_usage(&self, opts: &UsageOptions) -> Result<UsageReport, PopNowError> {
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(v) = non_empty(opts.from.as_deref()) {
            params.push(("from", v));
        }
        if let Some(v) = non_empty(opts.to.as_deref()) {
            params.push(("to", v));
        }
        let path = append_query("/usage", &params);
        self.request_json(Method::GET, &path, None::<&()>, None, true, None)
            .await
    }

    /// Requests a presigned upload slot (`POST /common/upload-url`).
    pub async fn create_upload_url(
        &self,
        content_type: &str,
        bytes: u64,
    ) -> Result<UploadTicket, PopNowError> {
        if !ACCEPTED_UPLOAD_TYPES.contains(&content_type) {
            return Err(PopNowError::InvalidInput(format!(
                "unsupported upload content_type {content_type:?}"
            )));
        }
        if bytes == 0 {
            return Err(PopNowError::InvalidInput(
                "upload byte size must be greater than zero".to_string(),
            ));
        }
        let body = json!({ "contentType": content_type, "bytes": bytes });
        self.request_json(
            Method::POST,
            "/common/upload-url",
            Some(&body),
            None,
            false,
            None,
        )
        .await
    }

    /// Commits a presigned upload (`POST /files/{file_id}/commit`) and returns its `popnow://f/` URI.
    pub async fn commit_upload(&self, file_id: &str) -> Result<UploadedFile, PopNowError> {
        let file_id = require_non_empty("file_id", file_id)?;
        let path = format!("/files/{}/commit", percent_encode_segment(&file_id));
        self.request_json(Method::POST, &path, None::<&()>, None, true, None)
            .await
    }

    /// Performs the complete three-step upload flow (ticket, direct PUT without API key, commit)
    /// for in-memory bytes and returns the committed [`UploadedFile`].
    pub async fn upload_bytes(
        &self,
        data: Vec<u8>,
        content_type: &str,
    ) -> Result<UploadedFile, PopNowError> {
        if data.is_empty() {
            return Err(PopNowError::InvalidInput(
                "refusing to upload an empty file".to_string(),
            ));
        }
        let size = data.len() as u64;
        let ticket = self.create_upload_url(content_type, size).await?;
        if ticket.max_bytes > 0 && size > ticket.max_bytes as u64 {
            return Err(PopNowError::InvalidInput(format!(
                "file is {size} bytes, exceeding ticket max_bytes of {}",
                ticket.max_bytes
            )));
        }

        let method = if ticket.method.trim().is_empty() {
            Method::PUT
        } else {
            Method::from_bytes(ticket.method.trim().as_bytes()).map_err(|_| {
                PopNowError::InvalidInput(format!("invalid upload HTTP method {:?}", ticket.method))
            })?
        };

        let mut req = self
            .http
            .request(method, &ticket.upload_url)
            .header(HEADER_USER_AGENT, &self.user_agent)
            .timeout(self.upload_timeout)
            .body(data);

        for (name, value) in &ticket.headers {
            if name.eq_ignore_ascii_case("content-length") {
                continue;
            }
            if let (Ok(hn), Ok(hv)) = (
                HeaderName::from_bytes(name.as_bytes()),
                HeaderValue::from_str(value),
            ) {
                req = req.header(hn, hv);
            }
        }

        let resp = req.send().await.map_err(reqwest::Error::without_url)?;
        if !resp.status().is_success() {
            return Err(PopNowError::Api(ApiError {
                status: resp.status().as_u16(),
                code: 0,
                message: "presigned upload was rejected by object storage".to_string(),
                request_id: String::new(),
                retry_after: None,
            }));
        }

        self.commit_upload(&ticket.file_id).await
    }

    /// Generates a fresh signed download link for a finished task output (`POST /common/download-url`).
    pub async fn create_download_url(
        &self,
        task_id: &str,
        key: Option<&str>,
    ) -> Result<DownloadTicket, PopNowError> {
        let task_id = require_non_empty("task_id", task_id)?;
        let mut map = serde_json::Map::new();
        map.insert("taskId".to_string(), Value::String(task_id));
        if let Some(k) = non_empty(key) {
            map.insert("key".to_string(), Value::String(k));
        }
        let body = Value::Object(map);
        self.request_json(
            Method::POST,
            "/common/download-url",
            Some(&body),
            None,
            true,
            None,
        )
        .await
    }

    /// Lists assets in the key's private asset library (`GET /assets`).
    pub async fn list_assets(&self, opts: &ListAssetsOptions) -> Result<AssetList, PopNowError> {
        let mut params: Vec<(&str, String)> = Vec::new();
        if let Some(v) = non_empty(opts.kind.as_deref()) {
            params.push(("kind", v));
        }
        if !opts.sources.is_empty() {
            params.push(("source", opts.sources.join(",")));
        }
        if let Some(v) = non_empty(opts.q.as_deref()) {
            params.push(("q", v));
        }
        if let Some(fav) = opts.favorite {
            params.push(("favorite", fav.to_string()));
        }
        if let Some(v) = non_empty(opts.collection_id.as_deref()) {
            params.push(("collectionId", v));
        }
        if let Some(v) = non_empty(opts.entity_id.as_deref()) {
            params.push(("entityId", v));
        }
        if let Some(v) = non_empty(opts.sort.as_deref()) {
            params.push(("sort", v));
        }
        if let Some(v) = non_empty(opts.cursor.as_deref()) {
            params.push(("cursor", v));
        }
        if let Some(limit) = opts.limit {
            if limit > 0 {
                params.push(("limit", limit.to_string()));
            }
        }
        let path = append_query("/assets", &params);
        self.request_json(Method::GET, &path, None::<&()>, None, true, None)
            .await
    }

    /// Saves a file into the private asset library (`POST /assets`) with a mandatory `Idempotency-Key`.
    pub async fn create_asset(
        &self,
        input: &CreateAssetInput,
        idempotency_key: &str,
    ) -> Result<Asset, PopNowError> {
        validate_asset_input(input)?;
        let key = check_idempotency_key(idempotency_key)?;
        let mut headers = HashMap::new();
        headers.insert("Idempotency-Key".to_string(), key);
        self.request_json(
            Method::POST,
            "/assets",
            Some(input),
            Some(&headers),
            true,
            Some(self.upload_timeout),
        )
        .await
    }

    /// Reads one saved asset (`GET /assets/{asset_id}`).
    pub async fn get_asset(&self, asset_id: &str) -> Result<Asset, PopNowError> {
        let asset_id = require_non_empty("asset_id", asset_id)?;
        let path = format!("/assets/{}", percent_encode_segment(&asset_id));
        self.request_json(Method::GET, &path, None::<&()>, None, true, None)
            .await
    }

    /// Updates an asset's name or favorite mark (`PATCH /assets/{asset_id}`).
    pub async fn update_asset(
        &self,
        asset_id: &str,
        input: &UpdateAssetInput,
    ) -> Result<Asset, PopNowError> {
        let asset_id = require_non_empty("asset_id", asset_id)?;
        if input.name.is_none() && input.favorite.is_none() {
            return Err(PopNowError::InvalidInput(
                "set name, favorite, or both when updating an asset".to_string(),
            ));
        }
        if let Some(ref name) = input.name {
            if name.trim().is_empty() {
                return Err(PopNowError::InvalidInput(
                    "asset name must not be empty".to_string(),
                ));
            }
        }
        let path = format!("/assets/{}", percent_encode_segment(&asset_id));
        self.request_json(Method::PATCH, &path, Some(input), None, true, None)
            .await
    }

    /// Permanently deletes an asset from the library (`DELETE /assets/{asset_id}`).
    pub async fn delete_asset(&self, asset_id: &str) -> Result<AssetDeleted, PopNowError> {
        let asset_id = require_non_empty("asset_id", asset_id)?;
        let path = format!("/assets/{}", percent_encode_segment(&asset_id));
        self.request_json(Method::DELETE, &path, None::<&()>, None, true, None)
            .await
    }

    /// Reads asset library storage usage and tier limits (`GET /assets/usage`).
    pub async fn get_asset_usage(&self) -> Result<AssetQuota, PopNowError> {
        self.request_json(Method::GET, "/assets/usage", None::<&()>, None, true, None)
            .await
    }

    async fn request_json<B: Serialize, T: DeserializeOwned>(
        &self,
        method: Method,
        path: &str,
        body: Option<&B>,
        extra_headers: Option<&HashMap<String, String>>,
        replayable: bool,
        timeout_override: Option<Duration>,
    ) -> Result<T, PopNowError> {
        let body_value = match body {
            Some(b) => Some(serde_json::to_value(b)?),
            None => None,
        };
        let (_, raw_data) = self
            .request_raw(
                method,
                path,
                body_value,
                extra_headers,
                replayable,
                timeout_override,
            )
            .await?;
        Ok(serde_json::from_value(raw_data)?)
    }

    async fn request_raw(
        &self,
        method: Method,
        path: &str,
        body: Option<Value>,
        extra_headers: Option<&HashMap<String, String>>,
        replayable: bool,
        timeout_override: Option<Duration>,
    ) -> Result<(StatusCode, Value), PopNowError> {
        let url = format!("{}{}", self.base_url, path);
        let timeout = timeout_override.unwrap_or(self.request_timeout);
        let max_attempts = if replayable {
            self.max_retries.saturating_add(1)
        } else {
            1
        };

        let mut last_err: Option<PopNowError> = None;

        for attempt in 0..max_attempts {
            let mut headers = HeaderMap::new();
            headers.insert(ACCEPT, HeaderValue::from_static("application/json"));
            headers.insert(
                HEADER_USER_AGENT,
                HeaderValue::from_str(&self.user_agent).map_err(|err| {
                    PopNowError::InvalidConfig(format!("invalid User-Agent header: {err}"))
                })?,
            );
            let mut auth = HeaderValue::from_str(&format!("Bearer {}", self.api_key))
                .map_err(|_| PopNowError::InvalidConfig("invalid API key header".to_string()))?;
            auth.set_sensitive(true);
            headers.insert(AUTHORIZATION, auth);
            if let Some(ref lang) = self.accept_language {
                if let Ok(val) = HeaderValue::from_str(lang) {
                    headers.insert(ACCEPT_LANGUAGE, val);
                }
            }
            if body.is_some() {
                headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
            }
            if let Some(extra) = extra_headers {
                for (k, v) in extra {
                    let hn = HeaderName::from_bytes(k.as_bytes()).map_err(|err| {
                        PopNowError::InvalidInput(format!("invalid header name {k:?}: {err}"))
                    })?;
                    let hv = HeaderValue::from_str(v).map_err(|err| {
                        PopNowError::InvalidInput(format!("invalid header value for {k:?}: {err}"))
                    })?;
                    headers.insert(hn, hv);
                }
            }

            let mut req = self
                .http
                .request(method.clone(), &url)
                .headers(headers)
                .timeout(timeout);
            if let Some(ref payload) = body {
                req = req.json(payload);
            }

            match req.send().await {
                Ok(resp) => {
                    let status = resp.status();
                    let retry_after = parse_retry_after(resp.headers().get(RETRY_AFTER));
                    let resp_bytes = resp.bytes().await.map_err(reqwest::Error::without_url)?;

                    if let Ok(env) = serde_json::from_slice::<Envelope>(&resp_bytes) {
                        if env.code == CODE_SUCCESS && status.is_success() {
                            return Ok((status, env.data));
                        }
                        if env.code != 0 {
                            let api_err = ApiError {
                                status: status.as_u16(),
                                code: env.code,
                                message: if env.msg.is_empty() {
                                    status.canonical_reason().unwrap_or("API error").to_string()
                                } else {
                                    env.msg.replace(&self.api_key, "[REDACTED]")
                                },
                                request_id: env.request_id.replace(&self.api_key, "[REDACTED]"),
                                retry_after,
                            };
                            if replayable && attempt + 1 < max_attempts && api_err.is_retryable() {
                                let delay = backoff_delay(attempt, api_err.retry_after);
                                last_err = Some(PopNowError::Api(api_err));
                                sleep(delay).await;
                                continue;
                            }
                            return Err(PopNowError::Api(api_err));
                        }
                    }

                    // A gateway may echo request headers. Redact before truncating.
                    let preview =
                        String::from_utf8_lossy(&resp_bytes).replace(&self.api_key, "[REDACTED]");
                    let api_err = ApiError {
                        status: status.as_u16(),
                        code: 0,
                        message: preview.trim().chars().take(256).collect(),
                        request_id: String::new(),
                        retry_after,
                    };
                    if replayable && attempt + 1 < max_attempts && api_err.is_retryable() {
                        let delay = backoff_delay(attempt, api_err.retry_after);
                        last_err = Some(PopNowError::Api(api_err));
                        sleep(delay).await;
                        continue;
                    }
                    return Err(PopNowError::Api(api_err));
                }
                Err(err) => {
                    let err = err.without_url();
                    if replayable
                        && attempt + 1 < max_attempts
                        && (err.is_timeout() || err.is_connect())
                    {
                        let delay = backoff_delay(attempt, None);
                        last_err = Some(PopNowError::Http(err));
                        sleep(delay).await;
                        continue;
                    }
                    return Err(PopNowError::Http(err));
                }
            }
        }

        Err(last_err.unwrap_or_else(|| {
            PopNowError::InvalidConfig("request failed without error details".to_string())
        }))
    }
}

fn is_loopback(host: &str) -> bool {
    let normalized = host.trim_matches(|c| c == '[' || c == ']');
    normalized.eq_ignore_ascii_case("localhost") || normalized == "127.0.0.1" || normalized == "::1"
}

fn non_empty(value: Option<&str>) -> Option<String> {
    value.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn require_non_empty(field: &str, value: &str) -> Result<String, PopNowError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return Err(PopNowError::InvalidInput(format!("{field} is required")));
    }
    Ok(trimmed.to_string())
}

fn check_idempotency_key(key: &str) -> Result<String, PopNowError> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Err(PopNowError::InvalidInput(
            "an Idempotency-Key is required; use new_idempotency_key()".to_string(),
        ));
    }
    if trimmed.len() > MAX_IDEMPOTENCY_KEY_LEN {
        return Err(PopNowError::InvalidInput(format!(
            "Idempotency-Key must be at most {MAX_IDEMPOTENCY_KEY_LEN} characters, got {}",
            trimmed.len()
        )));
    }
    Ok(trimmed.to_string())
}

fn is_valid_usd_decimal(value: &str) -> bool {
    let mut parts = value.split('.');
    let Some(whole) = parts.next() else {
        return false;
    };
    if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) {
        return false;
    }
    match parts.next() {
        None => true,
        Some(frac) => {
            parts.next().is_none()
                && !frac.is_empty()
                && frac.len() <= 9
                && frac.bytes().all(|b| b.is_ascii_digit())
        }
    }
}

fn validate_task_input(input: &CreateTaskInput) -> Result<(), PopNowError> {
    if input.model.trim().is_empty() {
        return Err(PopNowError::InvalidInput("model is required".to_string()));
    }
    match &input.input {
        Value::Object(map) if !map.is_empty() => {}
        _ => {
            return Err(PopNowError::InvalidInput(
                "input must be a non-empty JSON object".to_string(),
            ));
        }
    }
    if let Some(ref usd) = input.expected_cost_usd {
        if !usd.is_empty() && !is_valid_usd_decimal(usd) {
            return Err(PopNowError::InvalidInput(format!(
                "expected_cost_usd must be a non-negative USD decimal string with up to 9 decimals, got {usd:?}"
            )));
        }
    }
    if let Some(ref cb) = input.call_back_url {
        if !cb.is_empty() {
            let parsed = Url::parse(cb).map_err(|_| {
                PopNowError::InvalidInput(format!(
                    "call_back_url must be a public https:// URL, got {cb:?}"
                ))
            })?;
            if parsed.scheme() != "https" || parsed.host_str().unwrap_or("").is_empty() {
                return Err(PopNowError::InvalidInput(format!(
                    "call_back_url must be a public https:// URL, got {cb:?}"
                )));
            }
        }
    }
    Ok(())
}

fn validate_asset_input(input: &CreateAssetInput) -> Result<(), PopNowError> {
    match input.source.as_str() {
        ASSET_SOURCE_TASK_OUTPUT => {
            if input.task_id.as_deref().unwrap_or("").trim().is_empty() {
                return Err(PopNowError::InvalidInput(
                    "task_id is required for source task_output".to_string(),
                ));
            }
            if input.key.as_deref().unwrap_or("").trim().is_empty() && input.index.is_none() {
                return Err(PopNowError::InvalidInput(
                    "key or index is required for source task_output".to_string(),
                ));
            }
        }
        ASSET_SOURCE_UPLOAD => {
            if input.file_id.as_deref().unwrap_or("").trim().is_empty() {
                return Err(PopNowError::InvalidInput(
                    "file_id is required for source upload".to_string(),
                ));
            }
        }
        ASSET_SOURCE_URL => {
            let raw = input.url.as_deref().unwrap_or("");
            let parsed = Url::parse(raw).map_err(|_| {
                PopNowError::InvalidInput(format!(
                    "url must be a public http(s) URL for source url, got {raw:?}"
                ))
            })?;
            if (parsed.scheme() != "https" && parsed.scheme() != "http")
                || parsed.host_str().unwrap_or("").is_empty()
            {
                return Err(PopNowError::InvalidInput(format!(
                    "url must be a public http(s) URL for source url, got {raw:?}"
                )));
            }
        }
        other => {
            return Err(PopNowError::InvalidInput(format!(
                "unknown asset source {other:?}; expected task_output, upload, or url"
            )));
        }
    }
    Ok(())
}

fn append_query(path: &str, params: &[(&str, String)]) -> String {
    if params.is_empty() {
        return path.to_string();
    }
    let mut serializer = url::form_urlencoded::Serializer::new(String::new());
    for (k, v) in params {
        serializer.append_pair(k, v);
    }
    format!("{path}?{}", serializer.finish())
}

fn percent_encode_segment(segment: &str) -> String {
    let mut out = String::with_capacity(segment.len());
    for byte in segment.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char);
            }
            b => {
                out.push('%');
                out.push_str(&format!("{b:02X}"));
            }
        }
    }
    out
}

fn parse_retry_after(header: Option<&HeaderValue>) -> Option<Duration> {
    let raw = header?.to_str().ok()?.trim();
    let secs: u64 = raw.parse().ok()?;
    Some(Duration::from_secs(secs.min(60)))
}

fn backoff_delay(attempt: u32, retry_after: Option<Duration>) -> Duration {
    if let Some(server_delay) = retry_after {
        return server_delay.min(MAX_RETRY_DELAY);
    }
    let multiplier = 1u32.checked_shl(attempt).unwrap_or(u32::MAX);
    BASE_RETRY_DELAY
        .saturating_mul(multiplier)
        .min(MAX_RETRY_DELAY)
}
