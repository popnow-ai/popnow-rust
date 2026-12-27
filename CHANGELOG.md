# Changelog

All notable changes to this project will be documented in this file.

## [0.1.0] - 2026-12-27

### Added

- Initial release of the official `popnow` Rust SDK for `https://api.popnow.ai/api/v1`.
- Async client with `rustls` TLS, envelope error decoding, safe replayable retries, and `Retry-After` support.
- Model catalog (`list_models`, `get_model`), USD quoting (`quote`), idempotent task submission (`create_task`), exponential-backoff polling (`wait_for_terminal`), task history/retry/purge, account balance and usage, presigned uploads, private asset library CRUD, and constant-time webhook verifiers.
