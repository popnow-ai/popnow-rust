# Contributing to popnow-rust

Thank you for your interest in contributing to the PopNow Rust SDK.

## Local Development

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
cargo publish --dry-run
```

Please ensure all unit tests pass with zero warnings before opening a pull request.
