# Security Policy

## Supported Versions

Use this table to get the supported long term support version of this project.

| Version | Supported          |
|---------|--------------------|
| 0.1.x   | :white_check_mark: |

## Reporting a Vulnerability

Please report security-related issues via the [GitHub Security Advisory]
format or by emailing [security@freebuff.com].

We will acknowledge receipt of your report within 5 business days and will
provide a status update within 10 business days.

## Security Updates

When a security vulnerability is confirmed, we will:

1. Release a patch in the next minor version
2. Credit the reporter in the release notes (unless requested otherwise)
3. Backport the fix to supported versions

## Preferred Languages

- Rust code: `cargo deny` for dependency checking
- Workflow security: code signing optional via WINREPAIR_CERT_BASE64

## References

- [cargo-deno](https://github.com/EmbarkStudios/cargo-deny) for license auditing
- [GitHub Security Advisories](https://github.com/security/advisories)