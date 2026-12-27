# Security Policy

## Reporting a Vulnerability

Please report security issues privately to **support@popnow.ai** rather than opening a public GitHub issue.

Include a clear description of the issue, steps to reproduce, and affected crate version. We acknowledge reports within 2 business days and coordinate fixes promptly.

## Security Practices

- API keys are read from `POPNOW_API_KEY` or `ClientBuilder::api_key` and never logged.
- Non-loopback HTTP base URLs are rejected to protect bearer credentials in transit.
- Presigned object storage uploads never forward the `Authorization` header.
- Webhook signatures are verified in constant time using `subtle::ConstantTimeEq` before timestamp freshness checks.
