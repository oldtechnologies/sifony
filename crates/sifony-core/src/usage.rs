//! Local-first, zero-network, read-only cross-agent token & usage analytics.
//!
//! Aggregates exact token/cache/cost records from local agent stores:
//! - OpenCode (`~/.local/share/opencode/opencode.db`, table `session_v2`)
//! - Hermes (`~/.hermes/state.db`, table `session_model_usage`)
//! - Codex (`~/.codex/sessions/**/*.jsonl`, `event_msg` / `token_count`)
//! - Claude Code (`~/.claude/projects/**/*.jsonl`, `message.usage`)
//! - OpenClaw (`~/.openclaw/agents/*/sessions/*.jsonl`, `usage`)
//!
//! Falls back to estimated token counts (~4 chars/token) from Sifony's own
//! `~/.sifony/logs/YYYY-MM-DD.jsonl` for agents without exact local usage logs.
//! Never reads `.env`, `auth.json`, credentials, or prompt/message bodies.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;

use chrono::{DateTime, Duration, Local, NaiveDate, TimeZone};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{date_for_ts, default_install_dir, home_dir, now_unix};

pub const DEFAULT_USAGE_LAST_DAYS: i64 = 30;
pub const DEFAULT_USAGE_REQUEST_LIMIT: usize = 50;
pub const MAX_USAGE_REQUEST_LIMIT: usize = 10_000;
const CHARS_PER_TOKEN_EST: u64 = 4;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageEvent {
    pub ts: i64,
    pub date: String,
    pub agent: String,
    pub model: String,
    pub provider: String,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub reasoning_tokens: u64,
    pub requests: u64,
    pub cost_usd: f64,
    /// `"exact"` when read from agent usage logs/DB, `"estimated"` for heuristic fallback.
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub speed_tok_s: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_window: Option<u64>,
}

impl UsageEvent {
    pub fn total_tokens(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.output_tokens)
            .saturating_add(self.cache_read_tokens)
            .saturating_add(self.cache_write_tokens)
            .saturating_add(self.reasoning_tokens)
    }

    pub fn prompt_tokens(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.cache_read_tokens)
            .saturating_add(self.cache_write_tokens)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct UsageKpis {
    pub total_spend_usd: f64,
    pub prev_spend_usd: f64,
    pub spend_delta_pct: Option<f64>,
    pub requests: u64,
    pub prev_requests: u64,
    pub requests_delta_pct: Option<f64>,
    pub total_tokens: u64,
    pub prev_total_tokens: u64,
    pub tokens_delta_pct: Option<f64>,
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub reasoning_tokens: u64,
    pub cache_hit_rate: f64,
    pub prev_cache_hit_rate: f64,
    pub cache_delta_pct: Option<f64>,
    pub blended_per_1m: f64,
    pub prev_blended_per_1m: f64,
    pub blended_delta_pct: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageLeader {
    pub name: String,
    pub provider: String,
    pub tokens: u64,
    pub requests: u64,
    pub cost_usd: f64,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct DailyUsageBucket {
    pub date: String,
    pub cost_usd: f64,
    pub exact_cost_usd: f64,
    pub estimated_cost_usd: f64,
    pub requests: u64,
    pub input_tokens: u64,
    pub uncached_input_tokens: u64,
    pub cache_read_tokens: u64,
    pub cache_write_tokens: u64,
    pub output_tokens: u64,
    pub reasoning_tokens: u64,
    pub total_tokens: u64,
    pub cache_hit_rate: f64,
    pub blended_per_1m: f64,
    pub by_model_cost: BTreeMap<String, f64>,
    pub by_model_requests: BTreeMap<String, u64>,
    pub by_model_tokens: BTreeMap<String, u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UsageSummary {
    pub generated_at: i64,
    pub last_days: i64,
    pub since: String,
    pub until: String,
    pub agent_filter: Option<String>,
    pub model_filter: Option<String>,
    pub kpis: UsageKpis,
    pub top_agents: Vec<UsageLeader>,
    pub top_models: Vec<UsageLeader>,
    pub top_providers: Vec<UsageLeader>,
    pub series_models: Vec<String>,
    pub daily: Vec<DailyUsageBucket>,
    pub requests: Vec<UsageEvent>,
    pub total_request_rows: usize,
    pub has_more: bool,
    pub agents: Vec<String>,
    pub models: Vec<String>,
    pub exact_agents: Vec<String>,
    pub estimated_agents: Vec<String>,
}

#[derive(Debug, Clone, Default)]
struct WindowTotals {
    spend_usd: f64,
    requests: u64,
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    cache_write_tokens: u64,
    reasoning_tokens: u64,
}

impl WindowTotals {
    fn add(&mut self, e: &UsageEvent) {
        self.spend_usd += e.cost_usd;
        self.requests = self.requests.saturating_add(e.requests.max(1));
        self.input_tokens = self.input_tokens.saturating_add(e.input_tokens);
        self.output_tokens = self.output_tokens.saturating_add(e.output_tokens);
        self.cache_read_tokens = self.cache_read_tokens.saturating_add(e.cache_read_tokens);
        self.cache_write_tokens = self.cache_write_tokens.saturating_add(e.cache_write_tokens);
        self.reasoning_tokens = self.reasoning_tokens.saturating_add(e.reasoning_tokens);
    }

    fn total_tokens(&self) -> u64 {
        self.input_tokens
            .saturating_add(self.output_tokens)
            .saturating_add(self.cache_read_tokens)
            .saturating_add(self.cache_write_tokens)
            .saturating_add(self.reasoning_tokens)
    }

    fn cache_hit_rate(&self) -> f64 {
        let denom = self
            .input_tokens
            .saturating_add(self.cache_read_tokens)
            .saturating_add(self.cache_write_tokens);
        if denom == 0 {
            0.0
        } else {
            ((self.cache_read_tokens as f64 / denom as f64) * 1000.0).round() / 10.0
        }
    }

    fn blended_per_1m(&self) -> f64 {
        let total = self.total_tokens();
        if total == 0 {
            0.0
        } else {
            ((self.spend_usd / (total as f64 / 1_000_000.0)) * 1000.0).round() / 1000.0
        }
    }
}

fn pct_delta(curr: f64, prev: f64) -> Option<f64> {
    if prev <= 0.0 {
        return None;
    }
    Some((((curr - prev) / prev) * 1000.0).round() / 10.0)
}

fn normalize_ts(raw: f64) -> i64 {
    if !raw.is_finite() || raw <= 0.0 {
        return 0;
    }
    // OpenCode stores epoch milliseconds (> 1e12); Hermes stores epoch seconds.
    if raw > 1_000_000_000_000.0 {
        (raw / 1000.0) as i64
    } else {
        raw as i64
    }
}

fn parse_rfc3339_ts(s: &str) -> Option<i64> {
    DateTime::parse_from_rfc3339(s)
        .ok()
        .map(|dt| dt.timestamp())
}

fn infer_provider(model: &str, explicit: Option<&str>) -> String {
    if let Some(p) = explicit.map(str::trim).filter(|p| !p.is_empty()) {
        return p.to_string();
    }
    let m = model.to_ascii_lowercase();
    if let Some((prefix, _)) = m.split_once('/') {
        if !prefix.is_empty() {
            return prefix.to_string();
        }
    }
    if m.contains("claude") {
        "anthropic".to_string()
    } else if m.contains("gpt") || m.starts_with('o') && m.len() >= 2 || m.contains("codex") {
        "openai".to_string()
    } else if m.contains("gemini") {
        "google".to_string()
    } else if m.contains("nemotron") {
        "nvidia".to_string()
    } else if m.contains("deepseek") {
        "deepseek".to_string()
    } else if m.contains("qwen") {
        "qwen".to_string()
    } else if m.contains("llama") {
        "meta".to_string()
    } else if m.contains("grok") {
        "xai".to_string()
    } else {
        "local".to_string()
    }
}

/// Offline heuristic pricing ($ per 1M tokens) used only when an agent omits cost.
pub fn estimate_cost_usd(
    model: &str,
    input_tokens: u64,
    output_tokens: u64,
    cache_read_tokens: u64,
    cache_write_tokens: u64,
) -> f64 {
    let m = model.to_ascii_lowercase();
    let (in_rate, out_rate) = if m.contains("opus") {
        (15.0, 75.0)
    } else if m.contains("sonnet") || m.contains("claude") {
        (3.0, 15.0)
    } else if m.contains("haiku") {
        (0.8, 4.0)
    } else if m.contains("free") {
        (0.0, 0.0)
    } else if m.contains("gpt-5") || m.contains("codex") {
        (1.25, 10.0)
    } else if m.contains("gpt-4o-mini") {
        (0.15, 0.6)
    } else if m.contains("gpt-4") {
        (2.5, 10.0)
    } else if m.contains("gemini") && m.contains("pro") {
        (1.25, 5.0)
    } else if m.contains("gemini") {
        (0.15, 0.6)
    } else if m.contains("deepseek") {
        (0.27, 1.1)
    } else {
        (0.0, 0.0)
    };
    let cache_read_rate = in_rate * 0.1;
    let cache_write_rate = in_rate * 1.25;
    let cost = (input_tokens as f64 * in_rate
        + output_tokens as f64 * out_rate
        + cache_read_tokens as f64 * cache_read_rate
        + cache_write_tokens as f64 * cache_write_rate)
        / 1_000_000.0;
    (cost * 1_000_000.0).round() / 1_000_000.0
}

fn sqlite_query_json(db_path: &Path, sql: &str) -> Option<Vec<Value>> {
    if !db_path.is_file() {
        return None;
    }
    let out = Command::new("sqlite3")
        .args(["-readonly", "-json"])
        .arg(db_path)
        .arg(sql)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8(out.stdout).ok()?;
    let trimmed = stdout.trim();
    if trimmed.is_empty() {
        return Some(Vec::new());
    }
    serde_json::from_str::<Vec<Value>>(trimmed).ok()
}

fn val_u64(v: Option<&Value>) -> u64 {
    match v {
        Some(Value::Number(n)) => n
            .as_u64()
            .or_else(|| n.as_f64().map(|f| f.max(0.0) as u64))
            .unwrap_or(0),
        Some(Value::String(s)) => s.trim().parse::<u64>().unwrap_or(0),
        _ => 0,
    }
}

fn val_f64(v: Option<&Value>) -> f64 {
    match v {
        Some(Value::Number(n)) => n.as_f64().unwrap_or(0.0),
        Some(Value::String(s)) => s.trim().parse::<f64>().unwrap_or(0.0),
        _ => 0.0,
    }
}

fn val_str(v: Option<&Value>) -> String {
    v.and_then(Value::as_str).unwrap_or("").trim().to_string()
}

/// Read OpenCode per-request usage from `session_message` (real model, provider, tokens).
/// Falls back to `session_v2` only if `session_message` has no token-bearing rows.
pub fn read_opencode_usage(home: &Path) -> Vec<UsageEvent> {
    let db = home.join(".local/share/opencode/opencode.db");
    let msg_sql = "SELECT \
                   json_extract(data, '$.model.id') AS model_id, \
                   json_extract(data, '$.model.providerID') AS provider_id, \
                   COALESCE(json_extract(data, '$.cost'), 0) AS cost, \
                   COALESCE(json_extract(data, '$.tokens.input'), 0) AS tokens_input, \
                   COALESCE(json_extract(data, '$.tokens.output'), 0) AS tokens_output, \
                   COALESCE(json_extract(data, '$.tokens.reasoning'), 0) AS tokens_reasoning, \
                   COALESCE(json_extract(data, '$.tokens.cache.read'), 0) AS tokens_cache_read, \
                   COALESCE(json_extract(data, '$.tokens.cache.write'), 0) AS tokens_cache_write, \
                   time_created \
                   FROM session_message \
                   WHERE type = 'assistant' AND json_extract(data, '$.tokens') IS NOT NULL;";
    if let Some(rows) = sqlite_query_json(&db, msg_sql) {
        if !rows.is_empty() {
            let mut events = Vec::with_capacity(rows.len());
            for row in rows {
                let inp = val_u64(row.get("tokens_input"));
                let out = val_u64(row.get("tokens_output"));
                let reasoning = val_u64(row.get("tokens_reasoning"));
                let cread = val_u64(row.get("tokens_cache_read"));
                let cwrite = val_u64(row.get("tokens_cache_write"));
                if inp == 0 && out == 0 && reasoning == 0 && cread == 0 && cwrite == 0 {
                    continue;
                }
                let ts = normalize_ts(val_f64(row.get("time_created")));
                if ts <= 0 {
                    continue;
                }
                let model = {
                    let m = val_str(row.get("model_id"));
                    if m.is_empty() {
                        "unknown".to_string()
                    } else {
                        m
                    }
                };
                let provider_raw = val_str(row.get("provider_id"));
                let reported_cost = val_f64(row.get("cost"));
                let cost_usd = if reported_cost > 0.0 {
                    reported_cost
                } else {
                    estimate_cost_usd(&model, inp, out, cread, cwrite)
                };
                events.push(UsageEvent {
                    ts,
                    date: date_for_ts(ts),
                    agent: "opencode".to_string(),
                    provider: infer_provider(
                        &model,
                        if provider_raw.is_empty() {
                            None
                        } else {
                            Some(provider_raw.as_str())
                        },
                    ),
                    model,
                    input_tokens: inp,
                    output_tokens: out,
                    cache_read_tokens: cread,
                    cache_write_tokens: cwrite,
                    reasoning_tokens: reasoning,
                    requests: 1,
                    cost_usd,
                    source: "exact".to_string(),
                    speed_tok_s: None,
                    context_window: None,
                });
            }
            if !events.is_empty() {
                return events;
            }
        }
    }

    let sql = "SELECT model, cost, tokens_input, tokens_output, tokens_reasoning, \
               tokens_cache_read, tokens_cache_write, time_created, time_updated \
               FROM session_v2 \
               WHERE (tokens_input + tokens_output + tokens_cache_read + tokens_cache_write + tokens_reasoning) > 0;";
    let Some(rows) = sqlite_query_json(&db, sql) else {
        return Vec::new();
    };
    let mut events = Vec::with_capacity(rows.len());
    for row in rows {
        let raw_model = val_str(row.get("model"));
        let (model, explicit_provider) = if raw_model.starts_with('{') {
            match serde_json::from_str::<Value>(&raw_model) {
                Ok(obj) => {
                    let id = obj
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .trim()
                        .to_string();
                    let pid = obj
                        .get("providerID")
                        .and_then(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    (
                        if id.is_empty() {
                            "unknown".to_string()
                        } else {
                            id
                        },
                        pid,
                    )
                }
                Err(_) => (raw_model, None),
            }
        } else if raw_model.is_empty() {
            ("unknown".to_string(), None)
        } else {
            (raw_model, None)
        };
        let inp = val_u64(row.get("tokens_input"));
        let out = val_u64(row.get("tokens_output"));
        let reasoning = val_u64(row.get("tokens_reasoning"));
        let cread = val_u64(row.get("tokens_cache_read"));
        let cwrite = val_u64(row.get("tokens_cache_write"));
        let ts_raw = val_f64(row.get("time_updated")).max(val_f64(row.get("time_created")));
        let ts = normalize_ts(ts_raw);
        if ts <= 0 {
            continue;
        }
        let speed_tok_s = None;
        let reported_cost = val_f64(row.get("cost"));
        let cost_usd = if reported_cost > 0.0 {
            reported_cost
        } else {
            estimate_cost_usd(&model, inp, out, cread, cwrite)
        };
        events.push(UsageEvent {
            ts,
            date: date_for_ts(ts),
            agent: "opencode".to_string(),
            provider: infer_provider(&model, explicit_provider.as_deref()),
            model,
            input_tokens: inp,
            output_tokens: out,
            cache_read_tokens: cread,
            cache_write_tokens: cwrite,
            reasoning_tokens: reasoning,
            requests: 1,
            cost_usd,
            source: "exact".to_string(),
            speed_tok_s,
            context_window: None,
        });
    }
    events
}

/// Read Hermes model usage from `~/.hermes/state.db`.
pub fn read_hermes_usage(home: &Path) -> Vec<UsageEvent> {
    let db = home.join(".hermes/state.db");
    let sql = "SELECT model, billing_provider, api_call_count, input_tokens, output_tokens, \
               cache_read_tokens, cache_write_tokens, reasoning_tokens, \
               estimated_cost_usd, actual_cost_usd, first_seen, last_seen \
               FROM session_model_usage \
               WHERE (input_tokens + output_tokens + cache_read_tokens + cache_write_tokens + reasoning_tokens) > 0;";
    let Some(rows) = sqlite_query_json(&db, sql) else {
        return Vec::new();
    };
    let mut events = Vec::with_capacity(rows.len());
    for row in rows {
        let raw_model = val_str(row.get("model"));
        let (model, explicit_provider) = if raw_model.starts_with('{') {
            match serde_json::from_str::<Value>(&raw_model) {
                Ok(obj) => {
                    let id = obj
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or("unknown")
                        .trim()
                        .to_string();
                    let pid = obj
                        .get("providerID")
                        .and_then(Value::as_str)
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty());
                    (
                        if id.is_empty() {
                            "unknown".to_string()
                        } else {
                            id
                        },
                        pid,
                    )
                }
                Err(_) => (raw_model, None),
            }
        } else if raw_model.is_empty() {
            ("unknown".to_string(), None)
        } else {
            (raw_model, None)
        };
        let provider_raw = val_str(row.get("billing_provider"));
        let inp = val_u64(row.get("input_tokens"));
        let out = val_u64(row.get("output_tokens"));
        let cread = val_u64(row.get("cache_read_tokens"));
        let cwrite = val_u64(row.get("cache_write_tokens"));
        let reasoning = val_u64(row.get("reasoning_tokens"));
        let calls = val_u64(row.get("api_call_count")).max(1);
        let ts_raw = val_f64(row.get("last_seen")).max(val_f64(row.get("first_seen")));
        let ts = normalize_ts(ts_raw);
        if ts <= 0 {
            continue;
        }
        let act_cost = val_f64(row.get("actual_cost_usd"));
        let est_cost = val_f64(row.get("estimated_cost_usd"));
        let cost_usd = if act_cost > 0.0 {
            act_cost
        } else if est_cost > 0.0 {
            est_cost
        } else {
            estimate_cost_usd(&model, inp, out, cread, cwrite)
        };
        events.push(UsageEvent {
            ts,
            date: date_for_ts(ts),
            agent: "hermes".to_string(),
            provider: infer_provider(
                &model,
                if provider_raw.is_empty() {
                    explicit_provider.as_deref()
                } else {
                    Some(provider_raw.as_str())
                },
            ),
            model,
            input_tokens: inp,
            output_tokens: out,
            cache_read_tokens: cread,
            cache_write_tokens: cwrite,
            reasoning_tokens: reasoning,
            requests: calls,
            cost_usd,
            source: "exact".to_string(),
            speed_tok_s: None,
            context_window: None,
        });
    }
    events
}

fn collect_jsonl_files(dir: &Path, out: &mut Vec<PathBuf>, max_depth: usize) {
    if max_depth == 0 || !dir.is_dir() {
        return;
    }
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            collect_jsonl_files(&p, out, max_depth - 1);
        } else if p.extension().and_then(|e| e.to_str()) == Some("jsonl") {
            out.push(p);
        }
    }
}

/// Read Codex JSONL rollouts from `~/.codex/sessions/**/*.jsonl`.
pub fn read_codex_usage(home: &Path) -> Vec<UsageEvent> {
    let sessions_dir = home.join(".codex/sessions");
    let mut files = Vec::new();
    collect_jsonl_files(&sessions_dir, &mut files, 5);
    let mut events = Vec::new();

    for path in files {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        let mut current_model = "codex".to_string();
        let mut current_provider = "openai".to_string();
        let mut prev_total_sig: Option<(u64, u64, u64, u64)> = None;

        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty()
                || !trimmed.contains("token_count")
                    && !trimmed.contains("turn_context")
                    && !trimmed.contains("session_meta")
            {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            let typ = v.get("type").and_then(Value::as_str).unwrap_or("");
            let Some(payload) = v.get("payload").and_then(Value::as_object) else {
                continue;
            };
            if typ == "session_meta" {
                if let Some(mp) = payload.get("model_provider").and_then(Value::as_str) {
                    if !mp.trim().is_empty() {
                        current_provider = mp.trim().to_string();
                    }
                }
                continue;
            }
            if typ == "turn_context" {
                if let Some(m) = payload.get("model").and_then(Value::as_str) {
                    if !m.trim().is_empty() {
                        current_model = m.trim().to_string();
                    }
                }
                continue;
            }
            if typ == "event_msg"
                && payload.get("type").and_then(Value::as_str) == Some("token_count")
            {
                let Some(info) = payload.get("info").and_then(Value::as_object) else {
                    continue;
                };
                let Some(last) = info.get("last_token_usage").and_then(Value::as_object) else {
                    continue;
                };
                // Skip repeated snapshots emitted on rate-limit updates when cumulative totals do not advance.
                if let Some(tot) = info.get("total_token_usage").and_then(Value::as_object) {
                    let sig = (
                        val_u64(tot.get("input_tokens")),
                        val_u64(tot.get("cached_input_tokens")),
                        val_u64(tot.get("output_tokens")),
                        val_u64(tot.get("reasoning_output_tokens")),
                    );
                    if prev_total_sig == Some(sig) {
                        continue;
                    }
                    prev_total_sig = Some(sig);
                }
                let inp_total = val_u64(last.get("input_tokens"));
                let cread = val_u64(last.get("cached_input_tokens"));
                let out = val_u64(last.get("output_tokens"));
                let reasoning = val_u64(last.get("reasoning_output_tokens"));
                if inp_total == 0 && out == 0 && cread == 0 {
                    continue;
                }
                // Codex `input_tokens` includes cached tokens and `output_tokens` includes reasoning tokens.
                let uncached_inp = inp_total.saturating_sub(cread);
                let non_reasoning_out = out.saturating_sub(reasoning);
                let ts = v
                    .get("timestamp")
                    .and_then(Value::as_str)
                    .and_then(parse_rfc3339_ts)
                    .unwrap_or_else(now_unix);
                let ctx_win = info.get("model_context_window").and_then(Value::as_u64);
                let cost_usd = estimate_cost_usd(&current_model, uncached_inp, out, cread, 0);
                events.push(UsageEvent {
                    ts,
                    date: date_for_ts(ts),
                    agent: "codex".to_string(),
                    provider: infer_provider(&current_model, Some(current_provider.as_str())),
                    model: current_model.clone(),
                    input_tokens: uncached_inp,
                    output_tokens: non_reasoning_out,
                    cache_read_tokens: cread,
                    cache_write_tokens: 0,
                    reasoning_tokens: reasoning,
                    requests: 1,
                    cost_usd,
                    source: "exact".to_string(),
                    speed_tok_s: None,
                    context_window: ctx_win,
                });
            }
        }
    }
    events
}

/// Read Claude Code JSONL transcripts from `~/.claude/projects/**/*.jsonl`.
pub fn read_claude_usage(home: &Path) -> Vec<UsageEvent> {
    let projects_dir = home.join(".claude/projects");
    let mut files = Vec::new();
    collect_jsonl_files(&projects_dir, &mut files, 4);
    let mut events = Vec::new();
    let mut by_response_id: BTreeMap<String, usize> = BTreeMap::new();

    for path in files {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() || !trimmed.contains("\"usage\"") {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            let msg = match v.get("message").and_then(Value::as_object) {
                Some(m) => m,
                None => continue,
            };
            let Some(usage) = msg.get("usage").and_then(Value::as_object) else {
                continue;
            };
            let inp = val_u64(usage.get("input_tokens"));
            let out = val_u64(usage.get("output_tokens"));
            let cread = val_u64(usage.get("cache_read_input_tokens"));
            let cwrite = val_u64(usage.get("cache_creation_input_tokens"));
            if inp == 0 && out == 0 && cread == 0 && cwrite == 0 {
                continue;
            }
            let model = msg
                .get("model")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .unwrap_or("claude")
                .to_string();
            let ts = v
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(parse_rfc3339_ts)
                .unwrap_or_else(now_unix);
            let cost_usd = estimate_cost_usd(&model, inp, out, cread, cwrite);
            let ev = UsageEvent {
                ts,
                date: date_for_ts(ts),
                agent: "claude-code".to_string(),
                provider: infer_provider(&model, Some("anthropic")),
                model,
                input_tokens: inp,
                output_tokens: out,
                cache_read_tokens: cread,
                cache_write_tokens: cwrite,
                reasoning_tokens: 0,
                requests: 1,
                cost_usd,
                source: "exact".to_string(),
                speed_tok_s: None,
                context_window: None,
            };
            // Deduplicate multi-block streaming records sharing the same response ID.
            let resp_id = msg
                .get("id")
                .or_else(|| v.get("requestId"))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if let Some(id) = resp_id {
                if let Some(&idx) = by_response_id.get(id) {
                    events[idx] = ev;
                } else {
                    by_response_id.insert(id.to_string(), events.len());
                    events.push(ev);
                }
            } else {
                events.push(ev);
            }
        }
    }
    events
}

/// Read OpenClaw JSONL session files from `~/.openclaw/agents/*/sessions/*.jsonl`.
pub fn read_openclaw_usage(home: &Path) -> Vec<UsageEvent> {
    let agents_dir = home.join(".openclaw/agents");
    let mut files = Vec::new();
    collect_jsonl_files(&agents_dir, &mut files, 4);
    let mut events = Vec::new();

    for path in files {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() || !trimmed.contains("\"usage\"") {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            let usage = v
                .get("usage")
                .or_else(|| v.get("message").and_then(|m| m.get("usage")))
                .and_then(Value::as_object);
            let Some(u) = usage else {
                continue;
            };
            let inp = val_u64(
                u.get("input_tokens")
                    .or_else(|| u.get("prompt_tokens"))
                    .or_else(|| u.get("input")),
            );
            let out = val_u64(
                u.get("output_tokens")
                    .or_else(|| u.get("completion_tokens"))
                    .or_else(|| u.get("output")),
            );
            let cread = val_u64(
                u.get("cache_read_input_tokens")
                    .or_else(|| u.get("cacheRead")),
            );
            let cwrite = val_u64(
                u.get("cache_creation_input_tokens")
                    .or_else(|| u.get("cacheWrite")),
            );
            if inp == 0 && out == 0 && cread == 0 && cwrite == 0 {
                continue;
            }
            let model = v
                .get("model")
                .or_else(|| v.get("message").and_then(|m| m.get("model")))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .unwrap_or("openclaw")
                .to_string();
            let ts = v
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(parse_rfc3339_ts)
                .or_else(|| {
                    v.get("ts")
                        .map(|t| normalize_ts(val_f64(Some(t))))
                        .filter(|t| *t > 0)
                })
                .unwrap_or_else(now_unix);
            let cost_usd = u
                .get("cost")
                .and_then(|c| c.get("total").or(Some(c)))
                .and_then(Value::as_f64)
                .filter(|c| *c > 0.0)
                .unwrap_or_else(|| estimate_cost_usd(&model, inp, out, cread, cwrite));
            events.push(UsageEvent {
                ts,
                date: date_for_ts(ts),
                agent: "openclaw".to_string(),
                provider: infer_provider(&model, None),
                model,
                input_tokens: inp,
                output_tokens: out,
                cache_read_tokens: cread,
                cache_write_tokens: cwrite,
                reasoning_tokens: 0,
                requests: 1,
                cost_usd,
                source: "exact".to_string(),
                speed_tok_s: None,
                context_window: None,
            });
        }
    }
    events
}

/// Fallback: estimate tokens (~4 chars/token) from `~/.sifony/logs/YYYY-MM-DD.jsonl`
/// for agents that have no exact usage records.
pub fn read_sifony_estimated_usage(
    install_dir: &Path,
    exact_agents: &BTreeSet<String>,
) -> Vec<UsageEvent> {
    let logs_dir = install_dir.join("logs");
    let Ok(entries) = fs::read_dir(&logs_dir) else {
        return Vec::new();
    };
    let mut events = Vec::new();
    for entry in entries.flatten() {
        let p = entry.path();
        if p.extension().and_then(|e| e.to_str()) != Some("jsonl") {
            continue;
        }
        let Ok(file) = File::open(&p) else {
            continue;
        };
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            let host = v
                .get("h")
                .and_then(Value::as_str)
                .unwrap_or("unknown")
                .trim()
                .to_string();
            if host.is_empty() || exact_agents.contains(&host) {
                continue;
            }
            let ts = v.get("t").and_then(Value::as_i64).unwrap_or(0);
            if ts <= 0 {
                continue;
            }
            let payload_len = v
                .get("x")
                .and_then(Value::as_str)
                .map(str::len)
                .unwrap_or(0) as u64;
            let est_tokens = (payload_len / CHARS_PER_TOKEN_EST).max(16);
            events.push(UsageEvent {
                ts,
                date: date_for_ts(ts),
                agent: host.clone(),
                model: format!("{host}-estimated"),
                provider: "sifony-est".to_string(),
                input_tokens: est_tokens,
                output_tokens: 0,
                cache_read_tokens: 0,
                cache_write_tokens: 0,
                reasoning_tokens: 0,
                requests: 1,
                cost_usd: 0.0,
                source: "estimated".to_string(),
                speed_tok_s: None,
                context_window: None,
            });
        }
    }
    events
}

/// Read Grok Build / CLI JSONL session logs from `~/.grok/sessions/**/*.jsonl` or `~/.grok/logs/**/*.jsonl`.
pub fn read_grok_usage(home: &Path) -> Vec<UsageEvent> {
    let mut files = Vec::new();
    collect_jsonl_files(&home.join(".grok/sessions"), &mut files, 4);
    collect_jsonl_files(&home.join(".grok/logs"), &mut files, 3);
    let mut events = Vec::new();

    for path in files {
        let Ok(file) = File::open(&path) else {
            continue;
        };
        let reader = BufReader::new(file);
        for line in reader.lines().map_while(Result::ok) {
            let trimmed = line.trim();
            if trimmed.is_empty() || !trimmed.contains("\"usage\"") {
                continue;
            }
            let Ok(v) = serde_json::from_str::<Value>(trimmed) else {
                continue;
            };
            let usage = v
                .get("usage")
                .or_else(|| v.get("message").and_then(|m| m.get("usage")))
                .and_then(Value::as_object);
            let Some(u) = usage else {
                continue;
            };
            let inp = val_u64(
                u.get("input_tokens")
                    .or_else(|| u.get("prompt_tokens"))
                    .or_else(|| u.get("promptTokens")),
            );
            let out = val_u64(
                u.get("output_tokens")
                    .or_else(|| u.get("completion_tokens"))
                    .or_else(|| u.get("completionTokens")),
            );
            let cread = val_u64(
                u.get("cache_read_input_tokens")
                    .or_else(|| u.get("cached_tokens"))
                    .or_else(|| u.get("cached_input_tokens")),
            );
            let cwrite = val_u64(u.get("cache_creation_input_tokens"));
            let reasoning = val_u64(
                u.get("reasoning_tokens")
                    .or_else(|| u.get("reasoning_output_tokens")),
            );
            if inp == 0 && out == 0 && cread == 0 && cwrite == 0 && reasoning == 0 {
                continue;
            }
            let model = v
                .get("model")
                .or_else(|| v.get("message").and_then(|m| m.get("model")))
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|m| !m.is_empty())
                .unwrap_or("grok")
                .to_string();
            let ts = v
                .get("timestamp")
                .and_then(Value::as_str)
                .and_then(parse_rfc3339_ts)
                .or_else(|| {
                    v.get("ts")
                        .map(|t| normalize_ts(val_f64(Some(t))))
                        .filter(|t| *t > 0)
                })
                .unwrap_or_else(now_unix);
            let cost_usd = u
                .get("cost_usd")
                .or_else(|| u.get("cost"))
                .and_then(Value::as_f64)
                .filter(|c| *c > 0.0)
                .unwrap_or_else(|| estimate_cost_usd(&model, inp, out, cread, cwrite));
            events.push(UsageEvent {
                ts,
                date: date_for_ts(ts),
                agent: "grok".to_string(),
                provider: infer_provider(&model, Some("xai")),
                model,
                input_tokens: inp,
                output_tokens: out,
                cache_read_tokens: cread,
                cache_write_tokens: cwrite,
                reasoning_tokens: reasoning,
                requests: 1,
                cost_usd,
                source: "exact".to_string(),
                speed_tok_s: None,
                context_window: None,
            });
        }
    }
    events
}

/// Read Kilo Code per-request usage from `~/.local/share/kilo/kilo.db` (`message` table).
pub fn read_kilo_usage(home: &Path) -> Vec<UsageEvent> {
    let db = home.join(".local/share/kilo/kilo.db");
    let sql = "SELECT \
               json_extract(data, '$.modelID') AS model_id, \
               json_extract(data, '$.providerID') AS provider_id, \
               COALESCE(json_extract(data, '$.cost'), 0) AS cost, \
               COALESCE(json_extract(data, '$.tokens.input'), 0) AS tokens_input, \
               COALESCE(json_extract(data, '$.tokens.output'), 0) AS tokens_output, \
               COALESCE(json_extract(data, '$.tokens.reasoning'), 0) AS tokens_reasoning, \
               COALESCE(json_extract(data, '$.tokens.cache.read'), 0) AS tokens_cache_read, \
               COALESCE(json_extract(data, '$.tokens.cache.write'), 0) AS tokens_cache_write, \
               time_created \
               FROM message \
               WHERE json_extract(data, '$.tokens') IS NOT NULL;";
    let Some(rows) = sqlite_query_json(&db, sql) else {
        return Vec::new();
    };
    let mut events = Vec::with_capacity(rows.len());
    for row in rows {
        let inp = val_u64(row.get("tokens_input"));
        let out = val_u64(row.get("tokens_output"));
        let reasoning = val_u64(row.get("tokens_reasoning"));
        let cread = val_u64(row.get("tokens_cache_read"));
        let cwrite = val_u64(row.get("tokens_cache_write"));
        if inp == 0 && out == 0 && reasoning == 0 && cread == 0 && cwrite == 0 {
            continue;
        }
        let ts = normalize_ts(val_f64(row.get("time_created")));
        if ts <= 0 {
            continue;
        }
        let model = {
            let m = val_str(row.get("model_id"));
            if m.is_empty() {
                "unknown".to_string()
            } else {
                m
            }
        };
        let provider_raw = val_str(row.get("provider_id"));
        let reported_cost = val_f64(row.get("cost"));
        let cost_usd = if reported_cost > 0.0 {
            reported_cost
        } else {
            estimate_cost_usd(&model, inp, out, cread, cwrite)
        };
        events.push(UsageEvent {
            ts,
            date: date_for_ts(ts),
            agent: "kilocode".to_string(),
            provider: infer_provider(
                &model,
                if provider_raw.is_empty() {
                    Some("kilo")
                } else {
                    Some(provider_raw.as_str())
                },
            ),
            model,
            input_tokens: inp,
            output_tokens: out,
            cache_read_tokens: cread,
            cache_write_tokens: cwrite,
            reasoning_tokens: reasoning,
            requests: 1,
            cost_usd,
            source: "exact".to_string(),
            speed_tok_s: None,
            context_window: None,
        });
    }
    events
}

fn load_all_usage_events(home: &Path, _install_dir: &Path) -> Vec<UsageEvent> {
    let mut events = Vec::new();
    events.extend(read_opencode_usage(home));
    events.extend(read_kilo_usage(home));
    events.extend(read_hermes_usage(home));
    events.extend(read_codex_usage(home));
    events.extend(read_claude_usage(home));
    events.extend(read_openclaw_usage(home));
    events.extend(read_grok_usage(home));
    events
}

fn date_to_ts(d: NaiveDate) -> i64 {
    Local
        .from_local_datetime(&d.and_hms_opt(0, 0, 0).expect("valid midnight"))
        .earliest()
        .map(|dt| dt.timestamp())
        .unwrap_or(0)
}

fn build_leaders<F>(events: &[&UsageEvent], key_fn: F) -> Vec<UsageLeader>
where
    F: Fn(&UsageEvent) -> (String, String),
{
    let mut map: BTreeMap<String, UsageLeader> = BTreeMap::new();
    for e in events {
        let (name, provider) = key_fn(e);
        let entry = map.entry(name.clone()).or_insert_with(|| UsageLeader {
            name,
            provider,
            tokens: 0,
            requests: 0,
            cost_usd: 0.0,
            source: e.source.clone(),
        });
        entry.tokens = entry.tokens.saturating_add(e.total_tokens());
        entry.requests = entry.requests.saturating_add(e.requests.max(1));
        entry.cost_usd += e.cost_usd;
        if e.source == "exact" {
            entry.source = "exact".to_string();
        }
    }
    let mut out: Vec<UsageLeader> = map.into_values().collect();
    out.sort_by(|a, b| {
        b.tokens
            .cmp(&a.tokens)
            .then_with(|| b.requests.cmp(&a.requests))
    });
    out
}

/// Build unified cross-agent usage summary from pre-loaded events (pure, testable).
pub fn aggregate_usage(
    events: &[UsageEvent],
    last_days: i64,
    agent_filter: Option<&str>,
    model_filter: Option<&str>,
    now_ts: i64,
) -> UsageSummary {
    aggregate_usage_paged(
        events,
        last_days,
        agent_filter,
        model_filter,
        now_ts,
        DEFAULT_USAGE_REQUEST_LIMIT,
    )
}

pub fn aggregate_usage_paged(
    events: &[UsageEvent],
    last_days: i64,
    agent_filter: Option<&str>,
    model_filter: Option<&str>,
    now_ts: i64,
    request_limit: usize,
) -> UsageSummary {
    let days = last_days.clamp(1, 365);
    let today = Local
        .timestamp_opt(now_ts, 0)
        .single()
        .map(|dt| dt.date_naive())
        .unwrap_or_else(|| Local::now().date_naive());
    let start_date = today - Duration::days(days - 1);
    let prev_end_date = start_date - Duration::days(1);
    let prev_start_date = prev_end_date - Duration::days(days - 1);

    let since = start_date.format("%Y-%m-%d").to_string();
    let until = today.format("%Y-%m-%d").to_string();
    let start_ts = date_to_ts(start_date);
    let prev_start_ts = date_to_ts(prev_start_date);
    let end_ts = now_ts.max(date_to_ts(today + Duration::days(1)) - 1);

    let norm_agent = agent_filter
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");
    let norm_model = model_filter
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "all");

    let mut agents_set: BTreeSet<String> = BTreeSet::new();
    let mut models_set: BTreeSet<String> = BTreeSet::new();
    let mut exact_agents_set: BTreeSet<String> = BTreeSet::new();
    let mut estimated_agents_set: BTreeSet<String> = BTreeSet::new();

    for e in events {
        agents_set.insert(e.agent.clone());
        models_set.insert(e.model.clone());
        if e.source == "exact" {
            exact_agents_set.insert(e.agent.clone());
        } else {
            estimated_agents_set.insert(e.agent.clone());
        }
    }

    let mut curr_events: Vec<&UsageEvent> = Vec::new();
    let mut curr_totals = WindowTotals::default();
    let mut prev_totals = WindowTotals::default();

    for e in events {
        if let Some(af) = norm_agent {
            if !e.agent.eq_ignore_ascii_case(af) {
                continue;
            }
        }
        if let Some(mf) = norm_model {
            if !e.model.eq_ignore_ascii_case(mf) {
                continue;
            }
        }
        if e.ts >= start_ts && e.ts <= end_ts {
            curr_events.push(e);
            curr_totals.add(e);
        } else if e.ts >= prev_start_ts && e.ts < start_ts {
            prev_totals.add(e);
        }
    }

    let top_agents = build_leaders(&curr_events, |e| (e.agent.clone(), e.provider.clone()));
    let top_models = build_leaders(&curr_events, |e| (e.model.clone(), e.provider.clone()));
    let top_providers = build_leaders(&curr_events, |e| (e.provider.clone(), e.provider.clone()));

    let series_models: Vec<String> = top_models.iter().take(5).map(|m| m.name.clone()).collect();
    let series_set: BTreeSet<&str> = series_models.iter().map(String::as_str).collect();

    let mut daily_map: BTreeMap<String, DailyUsageBucket> = BTreeMap::new();
    for offset in 0..days {
        let d = (start_date + Duration::days(offset))
            .format("%Y-%m-%d")
            .to_string();
        daily_map.insert(
            d.clone(),
            DailyUsageBucket {
                date: d,
                ..Default::default()
            },
        );
    }

    for e in &curr_events {
        let bucket = daily_map
            .entry(e.date.clone())
            .or_insert_with(|| DailyUsageBucket {
                date: e.date.clone(),
                ..Default::default()
            });
        bucket.cost_usd += e.cost_usd;
        if e.source == "exact" {
            bucket.exact_cost_usd += e.cost_usd;
        } else {
            bucket.estimated_cost_usd += e.cost_usd;
        }
        bucket.requests = bucket.requests.saturating_add(e.requests.max(1));
        bucket.input_tokens = bucket.input_tokens.saturating_add(e.input_tokens);
        bucket.uncached_input_tokens = bucket.uncached_input_tokens.saturating_add(e.input_tokens);
        bucket.cache_read_tokens = bucket.cache_read_tokens.saturating_add(e.cache_read_tokens);
        bucket.cache_write_tokens = bucket
            .cache_write_tokens
            .saturating_add(e.cache_write_tokens);
        bucket.output_tokens = bucket.output_tokens.saturating_add(e.output_tokens);
        bucket.reasoning_tokens = bucket.reasoning_tokens.saturating_add(e.reasoning_tokens);
        bucket.total_tokens = bucket.total_tokens.saturating_add(e.total_tokens());

        let mkey = if series_set.contains(e.model.as_str()) {
            e.model.clone()
        } else {
            "Other".to_string()
        };
        *bucket.by_model_cost.entry(mkey.clone()).or_insert(0.0) += e.cost_usd;
        *bucket.by_model_requests.entry(mkey.clone()).or_insert(0) += e.requests.max(1);
        *bucket.by_model_tokens.entry(mkey).or_insert(0) += e.total_tokens();
    }

    let daily: Vec<DailyUsageBucket> = daily_map
        .into_values()
        .map(|mut b| {
            let denom = b
                .input_tokens
                .saturating_add(b.cache_read_tokens)
                .saturating_add(b.cache_write_tokens);
            b.cache_hit_rate = if denom == 0 {
                0.0
            } else {
                ((b.cache_read_tokens as f64 / denom as f64) * 1000.0).round() / 10.0
            };
            b.blended_per_1m = if b.total_tokens == 0 {
                0.0
            } else {
                ((b.cost_usd / (b.total_tokens as f64 / 1_000_000.0)) * 1000.0).round() / 1000.0
            };
            b
        })
        .collect();

    let total_request_rows = curr_events.len();
    let req_cap = request_limit.clamp(1, MAX_USAGE_REQUEST_LIMIT);
    let mut requests: Vec<UsageEvent> = curr_events.into_iter().cloned().collect();
    requests.sort_by(|a, b| {
        b.ts.cmp(&a.ts)
            .then_with(|| b.total_tokens().cmp(&a.total_tokens()))
    });
    let has_more = requests.len() > req_cap;
    requests.truncate(req_cap);

    let curr_total_tok = curr_totals.total_tokens();
    let prev_total_tok = prev_totals.total_tokens();
    let curr_cache = curr_totals.cache_hit_rate();
    let prev_cache = prev_totals.cache_hit_rate();
    let curr_blended = curr_totals.blended_per_1m();
    let prev_blended = prev_totals.blended_per_1m();

    let kpis = UsageKpis {
        total_spend_usd: curr_totals.spend_usd,
        prev_spend_usd: prev_totals.spend_usd,
        spend_delta_pct: pct_delta(curr_totals.spend_usd, prev_totals.spend_usd),
        requests: curr_totals.requests,
        prev_requests: prev_totals.requests,
        requests_delta_pct: pct_delta(curr_totals.requests as f64, prev_totals.requests as f64),
        total_tokens: curr_total_tok,
        prev_total_tokens: prev_total_tok,
        tokens_delta_pct: pct_delta(curr_total_tok as f64, prev_total_tok as f64),
        input_tokens: curr_totals.input_tokens,
        output_tokens: curr_totals.output_tokens,
        cache_read_tokens: curr_totals.cache_read_tokens,
        cache_write_tokens: curr_totals.cache_write_tokens,
        reasoning_tokens: curr_totals.reasoning_tokens,
        cache_hit_rate: curr_cache,
        prev_cache_hit_rate: prev_cache,
        cache_delta_pct: if prev_totals.total_tokens() > 0 {
            Some(((curr_cache - prev_cache) * 10.0).round() / 10.0)
        } else {
            None
        },
        blended_per_1m: curr_blended,
        prev_blended_per_1m: prev_blended,
        blended_delta_pct: pct_delta(curr_blended, prev_blended),
    };

    UsageSummary {
        generated_at: now_ts,
        last_days: days,
        since,
        until,
        agent_filter: norm_agent.map(str::to_string),
        model_filter: norm_model.map(str::to_string),
        kpis,
        top_agents,
        top_models,
        top_providers,
        series_models,
        daily,
        requests,
        total_request_rows,
        has_more,
        agents: agents_set.into_iter().collect(),
        models: models_set.into_iter().collect(),
        exact_agents: exact_agents_set.into_iter().collect(),
        estimated_agents: estimated_agents_set.into_iter().collect(),
    }
}

/// Scan local agent stores and compute unified usage summary.
pub fn usage_summary(
    last_days: Option<i64>,
    agent_filter: Option<&str>,
    model_filter: Option<&str>,
    home_override: Option<&Path>,
    install_dir_override: Option<&Path>,
) -> UsageSummary {
    usage_summary_paged(
        last_days,
        agent_filter,
        model_filter,
        home_override,
        install_dir_override,
        None,
    )
}

pub fn usage_summary_paged(
    last_days: Option<i64>,
    agent_filter: Option<&str>,
    model_filter: Option<&str>,
    home_override: Option<&Path>,
    install_dir_override: Option<&Path>,
    request_limit: Option<usize>,
) -> UsageSummary {
    let home = home_dir(home_override);
    let install_dir = install_dir_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| default_install_dir(Some(&home)));
    let events = load_all_usage_events(&home, &install_dir);
    aggregate_usage_paged(
        &events,
        last_days.unwrap_or(DEFAULT_USAGE_LAST_DAYS),
        agent_filter,
        model_filter,
        now_unix(),
        request_limit.unwrap_or(DEFAULT_USAGE_REQUEST_LIMIT),
    )
}

fn fmt_tok(n: u64) -> String {
    if n >= 1_000_000_000 {
        format!("{:.2}B", n as f64 / 1_000_000_000.0)
    } else if n >= 1_000_000 {
        format!("{:.2}M", n as f64 / 1_000_000.0)
    } else if n >= 1_000 {
        format!("{:.1}K", n as f64 / 1_000.0)
    } else {
        n.to_string()
    }
}

/// Format compact CLI summary for `sifony usage` / `sifony tokens`.
pub fn format_usage(s: &UsageSummary) -> String {
    let mut lines = Vec::new();
    lines.push(format!(
        "Usage ({} -> {}, {}d)",
        s.since, s.until, s.last_days
    ));
    lines.push(format!(
        "  Spend:      ${:.4}   Requests: {}   Tokens: {}",
        s.kpis.total_spend_usd,
        s.kpis.requests,
        fmt_tok(s.kpis.total_tokens)
    ));
    lines.push(format!(
        "  Cache hit:  {:.1}%    Blended:  ${:.3}/1M",
        s.kpis.cache_hit_rate, s.kpis.blended_per_1m
    ));
    lines.push(format!(
        "  Breakdown:  in {} | cache_read {} | out {} | reasoning {}",
        fmt_tok(s.kpis.input_tokens),
        fmt_tok(s.kpis.cache_read_tokens),
        fmt_tok(s.kpis.output_tokens),
        fmt_tok(s.kpis.reasoning_tokens)
    ));
    if !s.top_agents.is_empty() {
        lines.push("  Agents:".to_string());
        for a in s.top_agents.iter().take(8) {
            lines.push(format!(
                "    - {:<14} {:>9} tok  {:>6} req  ${:.4} [{}]",
                a.name,
                fmt_tok(a.tokens),
                a.requests,
                a.cost_usd,
                a.source
            ));
        }
    }
    if !s.top_models.is_empty() {
        lines.push("  Top models:".to_string());
        for m in s.top_models.iter().take(6) {
            lines.push(format!(
                "    - {:<28} {:>9} tok  ${:.4}",
                m.name,
                fmt_tok(m.tokens),
                m.cost_usd
            ));
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_dir(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let p = std::env::temp_dir().join(format!("sifony_usage_test_{name}_{nanos}"));
        fs::create_dir_all(&p).unwrap();
        p
    }

    #[test]
    fn aggregate_computes_kpis_deltas_and_filters() {
        let now = now_unix();
        let d_now = date_for_ts(now);
        let d_prev = date_for_ts(now - 8 * 86_400);
        let events = vec![
            UsageEvent {
                ts: now - 60,
                date: d_now.clone(),
                agent: "hermes".into(),
                model: "gpt-5".into(),
                provider: "openai".into(),
                input_tokens: 1_000,
                output_tokens: 200,
                cache_read_tokens: 9_000,
                cache_write_tokens: 0,
                reasoning_tokens: 100,
                requests: 5,
                cost_usd: 0.5,
                source: "exact".into(),
                speed_tok_s: None,
                context_window: None,
            },
            UsageEvent {
                ts: now - 120,
                date: d_now,
                agent: "opencode".into(),
                model: "claude-sonnet".into(),
                provider: "anthropic".into(),
                input_tokens: 500,
                output_tokens: 100,
                cache_read_tokens: 500,
                cache_write_tokens: 0,
                reasoning_tokens: 0,
                requests: 2,
                cost_usd: 0.2,
                source: "exact".into(),
                speed_tok_s: Some(50.0),
                context_window: None,
            },
            UsageEvent {
                ts: now - 8 * 86_400,
                date: d_prev,
                agent: "hermes".into(),
                model: "gpt-5".into(),
                provider: "openai".into(),
                input_tokens: 1_000,
                output_tokens: 100,
                cache_read_tokens: 1_000,
                cache_write_tokens: 0,
                reasoning_tokens: 0,
                requests: 2,
                cost_usd: 0.25,
                source: "exact".into(),
                speed_tok_s: None,
                context_window: None,
            },
        ];

        let s = aggregate_usage(&events, 7, None, None, now);
        assert_eq!(s.kpis.requests, 7);
        assert_eq!(s.kpis.prev_requests, 2);
        assert!((s.kpis.total_spend_usd - 0.7).abs() < 1e-6);
        assert_eq!(s.kpis.total_tokens, 11_400);
        // cache_read 9500 / (input 1500 + cache_read 9500) = 86.4%
        assert!((s.kpis.cache_hit_rate - 86.4).abs() < 0.2);
        assert_eq!(s.top_agents.len(), 2);
        assert_eq!(s.top_agents[0].name, "hermes");

        let filtered = aggregate_usage(&events, 7, Some("opencode"), None, now);
        assert_eq!(filtered.kpis.requests, 2);
        assert_eq!(filtered.top_agents.len(), 1);
    }

    #[test]
    fn codex_and_claude_jsonl_parsers_extract_exact_usage() {
        let dir = temp_dir("jsonl");
        let codex_dir = dir.join(".codex/sessions/2026/05/16");
        fs::create_dir_all(&codex_dir).unwrap();
        let mut cf = File::create(codex_dir.join("rollout.jsonl")).unwrap();
        writeln!(
            cf,
            r#"{{"timestamp":"2026-05-16T10:00:00Z","type":"session_meta","payload":{{"model_provider":"openai"}}}}"#
        )
        .unwrap();
        writeln!(
            cf,
            r#"{{"timestamp":"2026-05-16T10:00:01Z","type":"turn_context","payload":{{"model":"gpt-5-codex"}}}}"#
        )
        .unwrap();
        writeln!(
            cf,
            r#"{{"timestamp":"2026-05-16T10:00:05Z","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":200,"reasoning_output_tokens":50}},"last_token_usage":{{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":200,"reasoning_output_tokens":50,"total_tokens":1200}},"model_context_window":258400}}}}}}"#
        )
        .unwrap();
        // Repeated rate-limit snapshot with identical cumulative totals must be skipped.
        writeln!(
            cf,
            r#"{{"timestamp":"2026-05-16T10:00:06Z","type":"event_msg","payload":{{"type":"token_count","info":{{"total_token_usage":{{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":200,"reasoning_output_tokens":50}},"last_token_usage":{{"input_tokens":1000,"cached_input_tokens":400,"output_tokens":200,"reasoning_output_tokens":50,"total_tokens":1200}},"model_context_window":258400}}}}}}"#
        )
        .unwrap();

        let claude_dir = dir.join(".claude/projects/demo");
        fs::create_dir_all(&claude_dir).unwrap();
        let mut kf = File::create(claude_dir.join("sess.jsonl")).unwrap();
        writeln!(
            kf,
            r#"{{"timestamp":"2026-05-16T11:00:00Z","message":{{"id":"msg_1","model":"claude-sonnet-4","usage":{{"input_tokens":300,"output_tokens":50,"cache_read_input_tokens":700,"cache_creation_input_tokens":50}}}}}}"#
        )
        .unwrap();
        // Multi-block streaming update for the same response ID keeps latest usage only.
        writeln!(
            kf,
            r#"{{"timestamp":"2026-05-16T11:00:01Z","message":{{"id":"msg_1","model":"claude-sonnet-4","usage":{{"input_tokens":300,"output_tokens":100,"cache_read_input_tokens":700,"cache_creation_input_tokens":50}}}}}}"#
        )
        .unwrap();

        let codex = read_codex_usage(&dir);
        assert_eq!(codex.len(), 1);
        assert_eq!(codex[0].input_tokens, 600);
        assert_eq!(codex[0].cache_read_tokens, 400);
        assert_eq!(codex[0].output_tokens, 150);
        assert_eq!(codex[0].reasoning_tokens, 50);
        assert_eq!(codex[0].total_tokens(), 1200);
        assert_eq!(codex[0].context_window, Some(258_400));

        let claude = read_claude_usage(&dir);
        assert_eq!(claude.len(), 1);
        assert_eq!(claude[0].input_tokens, 300);
        assert_eq!(claude[0].cache_read_tokens, 700);
        assert_eq!(claude[0].cache_write_tokens, 50);
        assert_eq!(claude[0].output_tokens, 100);

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn load_all_usage_events_excludes_estimated_logs_and_caps_50() {
        let dir = temp_dir("real_only");
        let logs = dir.join("logs");
        fs::create_dir_all(&logs).unwrap();
        let now = now_unix();
        let mut f = File::create(logs.join("2026-05-16.jsonl")).unwrap();
        writeln!(
            f,
            r#"{{"t":{now},"h":"antigravity","x":"hello world test payload"}}"#
        )
        .unwrap();

        let loaded = load_all_usage_events(&dir, &dir);
        assert!(loaded.is_empty());
        assert_eq!(DEFAULT_USAGE_REQUEST_LIMIT, 50);

        let _ = fs::remove_dir_all(&dir);
    }
}
