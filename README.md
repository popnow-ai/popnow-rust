# PopNow Rust SDK (`popnow`)

Official async Rust SDK for the [PopNow AI](https://popnow.ai) multimodal API (`https://api.popnow.ai/api/v1`) covering AI video, image, music, speech, transcription, and embedding models with direct USD pay-as-you-go billing.

[![crates.io](https://img.shields.io/crates/v/popnow.svg)](https://crates.io/crates/popnow)
[![docs.rs](https://docs.rs/popnow/badge.svg)](https://docs.rs/popnow)
[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)

## Features

- **Full `/api/v1` coverage**: model catalog & schemas, exact USD quoting, asynchronous task creation with idempotency keys, exponential-backoff polling, task history/retry/purge, presigned file uploads, private asset library (`popnow://a/`), balance & settled usage reports, and health checks.
- **Exact USD money semantics**: all amounts (`max_charge_usd`, `cost_usd`, `available_usd`) stay exact decimal strings rather than floats.
- **Safe retries**: automatically retries replayable requests on transient `429`/`500`/`503`/`50301` errors while honoring `Retry-After` and never replaying `50302` (`CODE_GENERATION_REFUNDED`).
- **Constant-time webhook verification**: supports both task callback signatures (`X-Webhook-*`) and Standard Webhooks account endpoints (`whsec_*`).
- **Pure Rust TLS**: uses `rustls` via `reqwest` with zero system OpenSSL requirement.

## Installation

```toml
[dependencies]
popnow = "0.1"
tokio = { version = "1", features = ["macros", "rt-multi-thread"] }
serde_json = "1"
```

## Quickstart

Create an API key at [popnow.ai/api/console/keys](https://popnow.ai/api/console/keys) and export `POPNOW_API_KEY`:

```bash
export POPNOW_API_KEY="sk-popnow-..."
```

```rust
use popnow::{Client, CreateTaskInput, CreateTaskOptions, WaitOptions, new_idempotency_key};
use serde_json::json;

#[tokio::main]
async fn main() -> Result<(), popnow::PopNowError> {
    let client = Client::from_env()?;

    let input = CreateTaskInput::new(
        "alibaba/z-image-turbo/text-to-image",
        json!({ "prompt": "A small red fox curled up in a ceramic teacup, soft morning light" }),
    );

    // 1. Price the exact request in USD before spending anything
    let quote = client.quote(&input).await?;
    println!("Max hold: ${} USD", quote.max_charge_usd);

    // 2. Lock in the quoted price and submit with an idempotency key
    let guarded = input.with_quote(&quote);
    let accepted = client
        .create_task(&guarded, &new_idempotency_key(), &CreateTaskOptions::default())
        .await?;

    // 3. Poll until terminal state and ready asset URLs
    let task = client
        .wait_for_terminal(&accepted.task_id, &WaitOptions::default())
        .await?;

    println!("State: {} | Settled cost: ${} USD", task.state, task.cost_usd);
    for asset in task.ready_assets() {
        println!("Output: {}", asset.url);
    }

    Ok(())
}
```

## Webhook Verification

```rust
use std::collections::HashMap;
use popnow::webhook::{verify_endpoint_webhook, verify_task_callback};

# fn verify(secret: &str, headers: &HashMap<String, String>, raw_body: &[u8]) -> Result<(), popnow::WebhookError> {
// Per-task callBackUrl delivery (X-Webhook-* headers)
let delivery = verify_task_callback(secret, headers, raw_body, None)?;
println!("Verified task {}", delivery.task_id);

// Account Standard Webhooks delivery (whsec_* secret)
let event = verify_endpoint_webhook("whsec_...", headers, raw_body, None)?;
println!("Verified event {} ({})", event.id, event.event_type);
# Ok(())
# }
```

## Documentation & Links

- Website: [https://popnow.ai](https://popnow.ai)
- API Documentation: [https://popnow.ai/docs](https://popnow.ai/docs)
- Crate Docs: [https://docs.rs/popnow](https://docs.rs/popnow)
- Billing Console: [https://popnow.ai/api/console/billing](https://popnow.ai/api/console/billing)
- Support: [support@popnow.ai](mailto:support@popnow.ai)

## License

MIT — see [LICENSE](LICENSE).
