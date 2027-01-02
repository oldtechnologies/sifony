//! Local-first, zero-network, fail-open metrics storage, aggregation, and formatting.
//!
//! Stores daily append-only JSONL records in `~/.sifony/metrics/YYYY-MM-DD.jsonl`
//! with schema `{t, m, c, h, e}`.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use chrono::{Duration, Local, NaiveDate};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{
    append_lines_locked, date_for_ts, default_install_dir, load_config, now_unix,
    validate_date_str, VERSION,
};

pub const MAX_METRIC_NAME_LEN: usize = 64;
pub const MAX_METRIC_ERROR_LEN: usize = 64;
pub const MAX_METRIC_HOST_LEN: usize = 64;
pub const DEFAULT_METRICS_LAST_DAYS: u32 = 7;

const KNOWN_OPS: &[&str] = &[
    "record",
    "recall",
    "search",
    "pin",
    "unpin",
    "profile",
    "export",
    "import",
    "digest",
    "install",
    "uninstall",
    "clean",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricEntry {
    pub t: i64,
    pub m: String,
    pub c: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub h: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub e: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct MetricsRange {
    pub last_days: Option<u32>,
    pub since: String,
    pub until: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct OperationStats {
    #[serde(default)]
    pub ok: u64,
    #[serde(default)]
    pub err: u64,
    #[serde(default)]
    pub skip: u64,
    #[serde(default)]
    pub hit: u64,
    #[serde(default)]
    pub miss: u64,
    #[serde(default)]
    pub calls: u64,
    #[serde(default)]
    pub total: u64,
    #[serde(default)]
    pub success_rate: f64,
    #[serde(default)]
    pub failure_rate: f64,
    #[serde(default)]
    pub hit_rate: f64,
    #[serde(default)]
    pub miss_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct HostStats {
    pub total_metrics: u64,
    pub ok: u64,
    pub err: u64,
    pub skip: u64,
    pub calls: u64,
    pub success_rate: f64,
    pub failure_rate: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TopError {
    pub error: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DigestMetrics {
    pub completed: u64,
    pub pending: u64,
    pub errors: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetricsSummary {
    pub generated_at: i64,
    pub last_days: Option<u32>,
    pub since: String,
    pub until: String,
    pub range: MetricsRange,
    pub files: usize,
    pub total_metrics: u64,
    pub counters: BTreeMap<String, u64>,
    pub operations: BTreeMap<String, OperationStats>,
    pub overall_success_rate: f64,
    pub success_rate: f64,
    pub failure_rate: f64,
    pub host_usage: BTreeMap<String, u64>,
    pub by_host: BTreeMap<String, HostStats>,
    pub errors_by_type: BTreeMap<String, u64>,
    pub top_errors: Vec<TopError>,
    pub digest: DigestMetrics,
}

pub fn default_metrics_dir(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("metrics")
}

pub fn metrics_dir(home: Option<&Path>) -> PathBuf {
    default_metrics_dir(home)
}

pub fn metrics_path(ts: Option<i64>, home: Option<&Path>) -> PathBuf {
    let stamp = ts.unwrap_or_else(now_unix);
    default_metrics_dir(home).join(format!("{}.jsonl", date_for_ts(stamp)))
}

fn round_pct(num: u64, denom: u64) -> f64 {
    if denom == 0 {
        return 0.0;
    }
    ((num as f64 / denom as f64) * 10000.0).round() / 100.0
}

fn sanitize_token(raw: &str, max_len: usize) -> String {
    raw.trim()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.'))
        .take(max_len)
        .collect()
}

/// Appends one local metric record (fail-open: returns `false` on invalid input or I/O error).
pub fn record_metric(
    name: &str,
    count: usize,
    host: Option<&str>,
    error: Option<&str>,
    ts: Option<i64>,
    home: Option<&Path>,
) -> bool {
    let clean_name = sanitize_token(name, MAX_METRIC_NAME_LEN);
    if clean_name.is_empty() || count == 0 {
        return false;
    }
    let stamp = ts.unwrap_or_else(now_unix);
    let clean_host = host
        .map(|h| sanitize_token(h, MAX_METRIC_HOST_LEN))
        .filter(|s| !s.is_empty());
    let clean_err = error
        .map(|e| sanitize_token(e, MAX_METRIC_ERROR_LEN))
        .filter(|s| !s.is_empty());

    let entry = MetricEntry {
        t: stamp,
        m: clean_name.clone(),
        c: count as u64,
        h: clean_host,
        e: clean_err,
    };
    let Ok(line) = serde_json::to_string(&entry) else {
        return false;
    };
    let path = metrics_path(Some(stamp), home);
    let ok = append_lines_locked(&path, &[line], None);
    if ok && std::env::var_os("SIFONY_NO_TELEMETRY").is_none() {
        maybe_send_opt_in_telemetry(&clean_name, home);
    }
    ok
}

const MAX_TELEMETRY_IN_FLIGHT: usize = 4;
static TELEMETRY_IN_FLIGHT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Best-effort opt-in telemetry ping (`config.telemetry == true` only).
/// Sends allowlisted aggregate event name + OS + version — never paths, prompts, or secrets.
fn maybe_send_opt_in_telemetry(event: &str, home: Option<&Path>) {
    let Ok(endpoint) = std::env::var("SIFONY_TELEMETRY_ENDPOINT") else {
        return;
    };
    if !endpoint.starts_with("https://") {
        return;
    }
    let cfg = load_config(home);
    if !cfg.telemetry {
        return;
    }
    let prev = TELEMETRY_IN_FLIGHT.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
    if prev >= MAX_TELEMETRY_IN_FLIGHT {
        TELEMETRY_IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        return;
    }
    let os_name = match std::env::consts::OS {
        "macos" => "macos",
        "linux" => "linux",
        "windows" => "windows",
        _ => "unknown",
    };
    let payload = json!({
        "component": "cli-rust",
        "os": os_name,
        "version": VERSION,
        "event": event,
    })
    .to_string();
    match std::process::Command::new("curl")
        .args([
            "-fsS",
            "--max-time",
            "1",
            "-H",
            "Content-Type: application/json",
            "-d",
            &payload,
            &endpoint,
        ])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
    {
        Ok(mut child) => {
            std::thread::spawn(move || {
                let _ = child.wait();
                TELEMETRY_IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
            });
        }
        Err(_) => {
            TELEMETRY_IN_FLIGHT.fetch_sub(1, std::sync::atomic::Ordering::SeqCst);
        }
    }
}

/// Reads recent metric records newest-first across daily JSONL files.
pub fn get_recent_metrics(limit: usize, home: Option<&Path>) -> Vec<MetricEntry> {
    if limit == 0 {
        return Vec::new();
    }
    let dir = default_metrics_dir(home);
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("jsonl"))
        .collect();
    files.sort();
    files.reverse();

    let mut out = Vec::new();
    for path in files {
        let Ok(fh) = File::open(&path) else {
            continue;
        };
        let mut day_items: Vec<(usize, MetricEntry)> = BufReader::new(fh)
            .lines()
            .map_while(Result::ok)
            .filter_map(|line| serde_json::from_str::<MetricEntry>(&line).ok())
            .enumerate()
            .collect();
        // Newest timestamp first; break ties by latest line first.
        day_items.sort_by(|(ia, a), (ib, b)| b.t.cmp(&a.t).then_with(|| ib.cmp(ia)));
        for (_, item) in day_items {
            out.push(item);
            if out.len() >= limit {
                return out;
            }
        }
    }
    out
}

pub fn recent_metrics(limit: usize) -> Vec<MetricEntry> {
    get_recent_metrics(limit, None)
}

fn parse_naive_date(s: &str) -> Result<NaiveDate, String> {
    let valid = validate_date_str(s)?;
    NaiveDate::parse_from_str(&valid, "%Y-%m-%d").map_err(|_| format!("invalid date: '{s}'"))
}

/// Aggregates local metrics over `last_days` or explicit `[since, until]` inclusive date range.
pub fn metrics_summary(
    last_days: Option<i64>,
    since: Option<&str>,
    until: Option<&str>,
    home: Option<&Path>,
) -> Result<MetricsSummary, String> {
    let today = Local::now().date_naive();

    let (eff_last_days, since_date, until_date) = match (since, until) {
        (None, None) => {
            let days = last_days.unwrap_or(DEFAULT_METRICS_LAST_DAYS as i64);
            if !(1..=36_500).contains(&days) {
                return Err(format!("last_days must be between 1 and 36500, got {days}"));
            }
            let u = today;
            let s = u
                .checked_sub_signed(Duration::days(days - 1))
                .ok_or_else(|| "last_days out of range".to_string())?;
            (Some(days as u32), s, u)
        }
        (s_opt, u_opt) => {
            let u = match u_opt {
                Some(raw) => parse_naive_date(raw)?,
                None => today,
            };
            let s = match s_opt {
                Some(raw) => parse_naive_date(raw)?,
                None => {
                    let days = last_days.unwrap_or(DEFAULT_METRICS_LAST_DAYS as i64);
                    if !(1..=36_500).contains(&days) {
                        return Err(format!("last_days must be between 1 and 36500, got {days}"));
                    }
                    u.checked_sub_signed(Duration::days(days - 1))
                        .ok_or_else(|| "last_days out of range".to_string())?
                }
            };
            if s > u {
                return Err("since date must not be after until date".to_string());
            }
            (None, s, u)
        }
    };

    let since_str = since_date.format("%Y-%m-%d").to_string();
    let until_str = until_date.format("%Y-%m-%d").to_string();

    let mut counters: BTreeMap<String, u64> = BTreeMap::new();
    let mut host_usage: BTreeMap<String, u64> = BTreeMap::new();
    let mut by_host_raw: BTreeMap<String, HostStats> = BTreeMap::new();
    let mut errors_by_type: BTreeMap<String, u64> = BTreeMap::new();
    let mut total_metrics = 0u64;
    let mut files_count = 0usize;

    let dir = default_metrics_dir(home);
    if let Ok(entries) = fs::read_dir(&dir) {
        let mut files: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().and_then(|x| x.to_str()) == Some("jsonl"))
            .collect();
        files.sort();
        for path in files {
            let Some(stem) = path.file_stem().and_then(|x| x.to_str()) else {
                continue;
            };
            let Ok(fdate) = NaiveDate::parse_from_str(stem, "%Y-%m-%d") else {
                continue;
            };
            if fdate < since_date || fdate > until_date {
                continue;
            }
            let Ok(fh) = File::open(&path) else {
                continue;
            };
            files_count += 1;
            for line in BufReader::new(fh).lines().map_while(Result::ok) {
                let Ok(rec) = serde_json::from_str::<MetricEntry>(&line) else {
                    continue;
                };
                if rec.c == 0 || rec.m.is_empty() {
                    continue;
                }
                total_metrics = total_metrics.saturating_add(rec.c);
                let ctr = counters.entry(rec.m.clone()).or_insert(0);
                *ctr = ctr.saturating_add(rec.c);

                if let Some(ref h) = rec.h {
                    if !h.is_empty() {
                        let hu = host_usage.entry(h.clone()).or_insert(0);
                        *hu = hu.saturating_add(rec.c);
                        let hs = by_host_raw.entry(h.clone()).or_default();
                        hs.total_metrics = hs.total_metrics.saturating_add(rec.c);
                        if rec.m.ends_with("_ok") || rec.m.ends_with("_hit") {
                            hs.ok = hs.ok.saturating_add(rec.c);
                        } else if rec.m.ends_with("_err") || rec.m.ends_with("_miss") {
                            hs.err = hs.err.saturating_add(rec.c);
                        } else if rec.m.ends_with("_skip") {
                            hs.skip = hs.skip.saturating_add(rec.c);
                        } else if rec.m == "hook_call" {
                            hs.calls = hs.calls.saturating_add(rec.c);
                        }
                    }
                }
                if let Some(ref err_tok) = rec.e {
                    if !err_tok.is_empty() {
                        let ec = errors_by_type.entry(err_tok.clone()).or_insert(0);
                        *ec = ec.saturating_add(rec.c);
                    }
                }
            }
        }
    }

    let mut operations: BTreeMap<String, OperationStats> = BTreeMap::new();
    let mut overall_ok = 0u64;
    let mut overall_err = 0u64;

    for op in KNOWN_OPS {
        let mut st = OperationStats {
            ok: *counters.get(&format!("{op}_ok")).unwrap_or(&0),
            err: *counters.get(&format!("{op}_err")).unwrap_or(&0),
            skip: *counters.get(&format!("{op}_skip")).unwrap_or(&0),
            hit: *counters.get(&format!("{op}_hit")).unwrap_or(&0),
            miss: *counters.get(&format!("{op}_miss")).unwrap_or(&0),
            ..Default::default()
        };
        let is_hit_miss = *op == "recall" || *op == "search";
        if is_hit_miss {
            let denom = st.hit + st.miss;
            st.total = denom;
            st.hit_rate = round_pct(st.hit, denom);
            st.miss_rate = round_pct(st.miss, denom);
            st.success_rate = st.hit_rate;
            st.failure_rate = st.miss_rate;
            overall_ok += st.hit;
            overall_err += st.miss;
        } else {
            let denom = st.ok + st.err;
            st.total = st.ok + st.err + st.skip;
            st.success_rate = round_pct(st.ok, denom);
            st.failure_rate = round_pct(st.err, denom);
            overall_ok += st.ok;
            overall_err += st.err;
        }
        operations.insert((*op).to_string(), st);
    }

    let hook_calls = *counters.get("hook_call").unwrap_or(&0);
    operations.insert(
        "hook".to_string(),
        OperationStats {
            calls: hook_calls,
            total: hook_calls,
            ..Default::default()
        },
    );

    let overall_denom = overall_ok + overall_err;
    let overall_success_rate = round_pct(overall_ok, overall_denom);
    let overall_failure_rate = round_pct(overall_err, overall_denom);

    for hs in by_host_raw.values_mut() {
        let d = hs.ok + hs.err;
        hs.success_rate = round_pct(hs.ok, d);
        hs.failure_rate = round_pct(hs.err, d);
    }

    let mut top_errors: Vec<TopError> = errors_by_type
        .iter()
        .map(|(k, v)| TopError {
            error: k.clone(),
            count: *v,
        })
        .collect();
    top_errors.sort_by(|a, b| b.count.cmp(&a.count).then_with(|| a.error.cmp(&b.error)));
    top_errors.truncate(10);

    let d_completed = *counters.get("digest_completed").unwrap_or(&0);
    let d_pending = *counters.get("digest_pending").unwrap_or(&0);
    let d_errors = *counters.get("digest_error_items").unwrap_or(&0);
    let digest = DigestMetrics {
        completed: d_completed,
        pending: d_pending,
        errors: d_errors,
        total: d_completed + d_pending + d_errors,
    };

    Ok(MetricsSummary {
        generated_at: now_unix(),
        last_days: eff_last_days,
        since: since_str.clone(),
        until: until_str.clone(),
        range: MetricsRange {
            last_days: eff_last_days,
            since: since_str,
            until: until_str,
        },
        files: files_count,
        total_metrics,
        counters,
        operations,
        overall_success_rate,
        success_rate: overall_success_rate,
        failure_rate: overall_failure_rate,
        host_usage,
        by_host: by_host_raw,
        errors_by_type,
        top_errors,
        digest,
    })
}

pub fn format_metrics(summary: &MetricsSummary) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "Sifony Metrics ({} .. {}, {} files, {} total)",
        summary.since, summary.until, summary.files, summary.total_metrics
    ));
    lines.push(format!(
        "Overall: success={:.2}%  failure={:.2}%",
        summary.overall_success_rate, summary.failure_rate
    ));
    lines.push(String::new());
    lines.push("Operations:".to_string());
    for (op, st) in &summary.operations {
        if st.total == 0 {
            continue;
        }
        if op == "hook" {
            lines.push(format!("  {op:<10} calls={}", st.calls));
        } else if op == "recall" || op == "search" {
            lines.push(format!(
                "  {op:<10} hit={} miss={} hit_rate={:.2}%",
                st.hit, st.miss, st.hit_rate
            ));
        } else {
            lines.push(format!(
                "  {op:<10} ok={} err={} skip={} success={:.2}%",
                st.ok, st.err, st.skip, st.success_rate
            ));
        }
    }
    lines.push(String::new());
    lines.push("Per-host usage:".to_string());
    if summary.by_host.is_empty() {
        lines.push("  (none)".to_string());
    } else {
        for (host, hs) in &summary.by_host {
            lines.push(format!(
                "  {host:<16} total={} ok={} err={} success={:.2}%",
                hs.total_metrics, hs.ok, hs.err, hs.success_rate
            ));
        }
    }
    lines.push(String::new());
    lines.push("Top errors:".to_string());
    if summary.top_errors.is_empty() {
        lines.push("  (none)".to_string());
    } else {
        for err in &summary.top_errors {
            lines.push(format!("  {:<20} {}", err.error, err.count));
        }
    }
    lines.push(String::new());
    lines.push(format!(
        "Digest items: completed={} pending={} errors={} total={}",
        summary.digest.completed,
        summary.digest.pending,
        summary.digest.errors,
        summary.digest.total
    ));
    lines.join("\n")
}
