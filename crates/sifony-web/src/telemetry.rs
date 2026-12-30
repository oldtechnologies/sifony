//! Pure telemetry validation, allowlisting, and download routing helpers.
//!
//! Kept free of `worker` / WASM dependencies so unit tests run natively via
//! `cargo test --no-default-features`.

use serde::{Deserialize, Serialize};

/// Maximum accepted JSON request body size for `/api/event` (bytes).
pub const MAX_EVENT_BODY_BYTES: usize = 4096;

/// Allowed component identifiers (prevents unbounded cardinality / arbitrary strings).
pub const ALLOWED_COMPONENTS: &[&str] = &[
    "web",
    "cli-rust",
    "cli-py",
    "vscode",
    "hermes",
    "hook",
    "mcp",
];

/// Allowed operating system buckets.
pub const ALLOWED_OS: &[&str] = &["macos", "linux", "windows", "web", "unknown"];

/// Allowed event names covering page analytics, downloads, CLI metrics, and crashes.
pub const ALLOWED_EVENTS: &[&str] = &[
    "page_view",
    "download",
    "copy_install",
    "hook_call",
    "record_ok",
    "record_err",
    "record_skip",
    "recall_hit",
    "recall_miss",
    "search_hit",
    "search_miss",
    "pin_ok",
    "pin_err",
    "unpin_ok",
    "unpin_err",
    "profile_ok",
    "profile_err",
    "export_ok",
    "export_err",
    "import_ok",
    "import_err",
    "digest_ok",
    "digest_err",
    "install_ok",
    "install_err",
    "uninstall_ok",
    "uninstall_err",
    "clean_ok",
    "clean_err",
    "error",
    "crash",
];

/// Incoming anonymous event payload. Unknown fields are ignored by default.
#[derive(Debug, Clone, Deserialize)]
pub struct IncomingEvent {
    pub component: String,
    #[serde(default)]
    pub version: String,
    #[serde(default)]
    pub os: String,
    pub event: String,
    #[serde(default)]
    pub error_type: String,
    #[serde(default = "default_count")]
    pub count: u32,
}

fn default_count() -> u32 {
    1
}

/// Validated, scrubbed event ready to increment in `events_daily`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NormalizedEvent {
    pub component: String,
    pub version: String,
    pub os: String,
    pub event: String,
    pub error_type: String,
    pub count: u32,
}

/// Validation errors returned with HTTP 400.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidationError {
    InvalidComponent,
    InvalidEvent,
    InvalidCount,
}

impl ValidationError {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::InvalidComponent => "invalid_component",
            Self::InvalidEvent => "invalid_event",
            Self::InvalidCount => "invalid_count",
        }
    }
}

/// Sanitize a compact ASCII identifier (`[a-zA-Z0-9._-]`) with a max length.
pub fn sanitize_token(raw: &str, max_len: usize, fallback: &str) -> String {
    let cleaned: String = raw
        .trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        .take(max_len)
        .collect();
    if cleaned.is_empty() {
        fallback.to_string()
    } else {
        cleaned.to_ascii_lowercase()
    }
}

/// Validate and normalize an incoming event before writing to D1.
///
/// Drops any potential PII, paths, or unbounded strings by allowlisting
/// `component`, `os`, and `event`, and scrubbing `version` and `error_type`.
pub fn normalize_event(raw: IncomingEvent) -> Result<NormalizedEvent, ValidationError> {
    let component = raw.component.trim().to_ascii_lowercase();
    if !ALLOWED_COMPONENTS.contains(&component.as_str()) {
        return Err(ValidationError::InvalidComponent);
    }

    let event = raw.event.trim().to_ascii_lowercase();
    if !ALLOWED_EVENTS.contains(&event.as_str()) {
        return Err(ValidationError::InvalidEvent);
    }

    // Cap single-request batch increments to keep abuse bounded.
    if raw.count == 0 || raw.count > 10_000 {
        return Err(ValidationError::InvalidCount);
    }

    let os_candidate = raw.os.trim().to_ascii_lowercase();
    let os = if ALLOWED_OS.contains(&os_candidate.as_str()) {
        os_candidate
    } else {
        "unknown".to_string()
    };

const ALLOWED_ERROR_TYPES: &[&str] = &[
    "invalid_input",
    "permission_denied",
    "io_error",
    "write_error",
    "not_found",
    "install_failed",
    "network_error",
    "timeout",
    "parse_error",
    "unknown",
    "other",
];

fn normalize_semver(raw: &str) -> String {
    let s = raw.trim();
    if s.is_empty() || s.len() > 24 {
        return "unknown".to_string();
    }
    // Reject arbitrary prerelease/suffix strings on unauthenticated /api/event to bound D1 cardinality.
    let mut parts = s.split('.');
    let ok = matches!(
        (parts.next(), parts.next(), parts.next(), parts.next()),
        (Some(a), Some(b), Some(c), None)
            if !a.is_empty()
                && !b.is_empty()
                && !c.is_empty()
                && a.len() <= 3
                && b.len() <= 3
                && c.len() <= 3
                && a.chars().all(|ch| ch.is_ascii_digit())
                && b.chars().all(|ch| ch.is_ascii_digit())
                && c.chars().all(|ch| ch.is_ascii_digit())
    );
    if ok {
        sanitize_token(s, 11, "unknown")
    } else {
        "unknown".to_string()
    }
}

    let version = normalize_semver(&raw.version);
    let error_type = if raw.error_type.trim().is_empty() {
        String::new()
    } else {
        let candidate = sanitize_token(&raw.error_type, 40, "other");
        if ALLOWED_ERROR_TYPES.contains(&candidate.as_str()) {
            candidate
        } else {
            "other".to_string()
        }
    };

    Ok(NormalizedEvent {
        component,
        version,
        os,
        event,
        error_type,
        count: raw.count,
    })
}

/// Parse and clamp requested lookback window (`days` query param) to `[1, 365]`.
pub fn parse_days_param(raw: Option<&str>) -> u32 {
    raw.and_then(|v| v.trim().parse::<u32>().ok())
        .map(|d| d.clamp(1, 365))
        .unwrap_or(30)
}

/// Constant-time string comparison for bearer token verification.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in ab.iter().zip(bb.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Extract bearer token from an `Authorization` header value.
pub fn extract_bearer(header: Option<&str>) -> Option<&str> {
    let val = header?.trim();
    let token = val.strip_prefix("Bearer ").or_else(|| val.strip_prefix("bearer "))?;
    let trimmed = token.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed)
    }
}

/// Resolve a safe redirect URL for `/download/:target`.
pub fn download_target_url(target: &str, repo: &str) -> Option<(String, &'static str)> {
    let clean_repo = repo.trim().trim_matches('/');
    match target.trim().to_ascii_lowercase().as_str() {
        "install" | "sh" => Some((
            format!("https://raw.githubusercontent.com/{clean_repo}/master/install.sh"),
            "install_sh",
        )),
        "clean" => Some((
            format!("https://raw.githubusercontent.com/{clean_repo}/master/clean.sh"),
            "clean_sh",
        )),
        "github" | "release" | "latest" => Some((
            format!("https://github.com/{clean_repo}/releases/latest"),
            "github_release",
        )),
        "pypi" => Some(("https://pypi.org/project/sifony/".to_string(), "pypi")),
        "crates" | "cargo" => Some(("https://crates.io/crates/sifony-cli".to_string(), "crates_io")),
        "vscode" => Some((
            "https://marketplace.visualstudio.com/items?itemName=oldtechnologies.sifony".to_string(),
            "vscode_marketplace",
        )),
        _ => None,
    }
}

/// Convert Unix timestamp (seconds) into UTC `YYYY-MM-DD` without extra crates.
/// Uses Howard Hinnant's civil_from_days algorithm.
pub fn unix_secs_to_date(secs: u64) -> String {
    let z = (secs / 86_400) as i64 + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if m <= 2 { y + 1 } else { y };
    format!("{year:04}-{m:02}-{d:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_valid_event_and_scrubs_error() {
        let ev = normalize_event(IncomingEvent {
            component: "VSCode".into(),
            version: "0.1.4".into(),
            os: "macOS".into(),
            event: "CRASH".into(),
            error_type: "TypeError: /Users/alice/secret".into(),
            count: 2,
        })
        .expect("should accept valid event");

        assert_eq!(ev.component, "vscode");
        assert_eq!(ev.os, "macos");
        assert_eq!(ev.event, "crash");
        assert_eq!(ev.count, 2);
        // Spaces and slashes stripped so raw paths/messages cannot persist.
        assert!(!ev.error_type.contains('/'));
        assert!(!ev.error_type.contains(' '));
    }

    #[test]
    fn rejects_invalid_component_event_or_count() {
        assert_eq!(
            normalize_event(IncomingEvent {
                component: "evil".into(),
                version: "0.1.4".into(),
                os: "linux".into(),
                event: "page_view".into(),
                error_type: "".into(),
                count: 1,
            }),
            Err(ValidationError::InvalidComponent)
        );
        assert_eq!(
            normalize_event(IncomingEvent {
                component: "web".into(),
                version: "0.1.4".into(),
                os: "web".into(),
                event: "sql_drop".into(),
                error_type: "".into(),
                count: 1,
            }),
            Err(ValidationError::InvalidEvent)
        );
        assert_eq!(
            normalize_event(IncomingEvent {
                component: "cli-rust".into(),
                version: "0.1.4".into(),
                os: "linux".into(),
                event: "record_ok".into(),
                error_type: "".into(),
                count: 0,
            }),
            Err(ValidationError::InvalidCount)
        );
    }

    #[test]
    fn falls_back_unknown_os_and_version() {
        let ev = normalize_event(IncomingEvent {
            component: "hermes".into(),
            version: "   ".into(),
            os: "freebsd".into(),
            event: "hook_call".into(),
            error_type: "".into(),
            count: 1,
        })
        .unwrap();
        assert_eq!(ev.os, "unknown");
        assert_eq!(ev.version, "unknown");
        assert_eq!(ev.error_type, "");
    }

    #[test]
    fn clamps_days_param() {
        assert_eq!(parse_days_param(None), 30);
        assert_eq!(parse_days_param(Some("0")), 1);
        assert_eq!(parse_days_param(Some("9999")), 365);
        assert_eq!(parse_days_param(Some("7")), 7);
        assert_eq!(parse_days_param(Some("bad")), 30);
    }

    #[test]
    fn bearer_and_constant_time_eq() {
        assert_eq!(extract_bearer(Some("Bearer abc123")), Some("abc123"));
        assert_eq!(extract_bearer(Some("Basic abc")), None);
        assert_eq!(extract_bearer(Some("Bearer   ")), None);
        assert!(constant_time_eq("secret-token", "secret-token"));
        assert!(!constant_time_eq("secret-token", "secret-tokeN"));
        assert!(!constant_time_eq("short", "longer"));
    }

    #[test]
    fn download_targets_resolve_safely() {
        let (url, label) = download_target_url("install", "oldtechnologies/sifony").unwrap();
        assert!(url.ends_with("/master/install.sh"));
        assert_eq!(label, "install_sh");
        assert!(download_target_url("../../etc/passwd", "oldtechnologies/sifony").is_none());
    }

    #[test]
    fn unix_secs_to_date_formats_utc() {
        assert_eq!(unix_secs_to_date(0), "1970-01-01");
        assert_eq!(unix_secs_to_date(1_735_689_600), "2025-01-01");
        assert_eq!(unix_secs_to_date(1_709_164_800), "2024-02-29");
    }
}
