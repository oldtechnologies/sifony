# Security Policy

## Reporting a Vulnerability
Do **not** open a public GitHub issue for security vulnerabilities.

Use GitHub **Private Vulnerability Reporting**:
https://github.com/oldtecky/sifony/security/advisories/new

Include:
- Affected version / commit SHA
- Minimal reproduction steps
- Impact (e.g., secret leak, path traversal, hook failure)

We aim to acknowledge reports within 48 hours and ship a fix on `beta` and `master` promptly.

## Security Guarantees
- Core capture runs 100% locally with zero LLM calls and automatic secret redaction.
- `.sifonyignore` excludes `.env*`, keys, certs, and `*secret*` paths by default.
- Release artifacts include SHA-256 checksums.
