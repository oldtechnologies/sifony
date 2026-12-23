# Security Policy

## Reporting a Vulnerability
If you find a security issue, please **do not** open a public GitHub issue.

Instead, report it privately via **GitHub Security Advisories** (`Security` tab -> `Report a vulnerability`) or contact the maintainer directly.

Please include:
- What happened and how to reproduce it
- Your Sifony version (`sifony version`) and OS

## What Sifony Protects By Default
- **Local only:** all data stays in `~/.sifony/` on your computer.
- **Secret redaction:** common API keys and tokens are scrubbed before writing logs.
- **Ignore rules:** `.sifonyignore` blocks sensitive files like `.env`, `*.pem`, and `*.key`.
- **Safe paths:** dates and paths are validated against traversal attacks.
- **No external runtime deps:** Python core uses only the standard library.
