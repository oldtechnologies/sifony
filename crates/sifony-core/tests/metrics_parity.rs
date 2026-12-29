//! Integration tests for Sifony metrics storage, aggregation, instrumentation, and MCP.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use chrono::{Duration, Local};
use serde_json::{json, Value};
use sifony_core::*;

struct TempHome {
    path: PathBuf,
}

impl TempHome {
    fn new(tag: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let id = COUNTER.fetch_add(1, Ordering::SeqCst);
        let path = env::temp_dir().join(format!(
            "sifony-metrics-{tag}-{}-{nanos}-{id}",
            process::id()
        ));
        fs::create_dir_all(&path).unwrap();
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn assert_close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 0.01,
        "expected {expected}, got {actual}"
    );
}

fn summary_value(summary: &MetricsSummary) -> Value {
    serde_json::to_value(summary).unwrap()
}

#[test]
fn record_metric_writes_daily_jsonl_and_count_aggregates() {
    let home = TempHome::new("storage");
    let h = home.path();
    assert_eq!(
        default_metrics_dir(Some(h)),
        h.join(".sifony").join("metrics")
    );

    let ts = now_unix();
    let expected_path = default_metrics_dir(Some(h)).join(format!("{}.jsonl", date_for_ts(ts)));
    assert_eq!(metrics_path(Some(ts), Some(h)), expected_path);

    assert!(record_metric(
        "probe_ok",
        2,
        Some("probe-host"),
        Some("probe_err"),
        Some(ts),
        Some(h)
    ));
    let raw = fs::read_to_string(&expected_path).unwrap();
    let lines: Vec<&str> = raw.lines().filter(|l| !l.trim().is_empty()).collect();
    assert_eq!(lines.len(), 1);
    let rec: Value = serde_json::from_str(lines[0]).unwrap();
    assert_eq!(rec["t"], ts);
    assert_eq!(rec["m"], "probe_ok");
    assert_eq!(rec["c"], 2);
    assert_eq!(rec["h"], "probe-host");
    assert_eq!(rec["e"], "probe_err");

    assert!(record_metric(
        "probe_ok",
        3,
        Some("probe-host"),
        None,
        Some(ts),
        Some(h)
    ));
    let raw_after = fs::read_to_string(&expected_path).unwrap();
    assert_eq!(
        raw_after.lines().filter(|l| !l.trim().is_empty()).count(),
        2
    );
    let summary = metrics_summary(Some(1), None, None, Some(h)).unwrap();
    let v = summary_value(&summary);
    assert_eq!(v["total_metrics"], 5);
    assert_eq!(v["counters"]["probe_ok"], 5);
    assert_eq!(v["files"], 1);
    assert_eq!(v["last_days"], 1);
    assert!(!v["generated_at"].is_null());
    assert!(v["range"]["since"].is_string());
    assert!(v["range"]["until"].is_string());
    assert_eq!(v["host_usage"]["probe-host"], 5);
    assert_eq!(v["by_host"]["probe-host"]["total_metrics"], 5);
    assert_eq!(v["by_host"]["probe-host"]["ok"], 5);
    assert_eq!(v["by_host"]["probe-host"]["err"], 0);
    assert_close(
        v["by_host"]["probe-host"]["success_rate"].as_f64().unwrap(),
        100.0,
    );
    assert!(v["by_host"]["probe-host"]["calls"].is_number());
}

#[test]
fn record_metric_rejects_invalid_and_unwritable_path() {
    let home = TempHome::new("invalid");
    let h = home.path();
    assert!(!record_metric("", 1, None, None, None, Some(h)));
    assert!(!record_metric("   ", 1, None, None, None, Some(h)));
    assert!(!record_metric("ok_name", 0, None, None, None, Some(h)));

    let blocked = TempHome::new("blocked");
    fs::create_dir_all(blocked.path().join(".sifony")).unwrap();
    fs::write(blocked.path().join(".sifony").join("metrics"), "blocking").unwrap();
    assert!(!record_metric(
        "blocked_ok",
        1,
        None,
        None,
        None,
        Some(blocked.path())
    ));
    assert!(metrics_summary(Some(1), None, None, Some(blocked.path())).is_ok());
}

#[test]
fn recent_metrics_contains_newly_recorded_metric_newest_first() {
    let home = TempHome::new("recent");
    let previous_home = env::var_os("HOME");
    env::set_var("HOME", home.path());

    let unique = format!("{}-{}", process::id(), now_unix());
    let host = format!("recent-host-{unique}");
    let first = format!("recent_probe_1_{unique}");
    let second = format!("recent_probe_2_{unique}");
    assert!(record_metric(&first, 1, Some(&host), None, None, None));
    assert!(record_metric(&second, 1, Some(&host), None, None, None));

    let recent = recent_metrics(1000);
    let pos_first = recent.iter().position(|r| r.m == first);
    let pos_second = recent.iter().position(|r| r.m == second);
    assert!(
        pos_first.is_some(),
        "newly recorded metric missing from window"
    );
    assert!(pos_second.is_some(), "second metric missing from window");
    assert!(pos_second.unwrap() < pos_first.unwrap());

    let found = recent.iter().find(|r| r.m == first).unwrap();
    assert_eq!(found.c, 1);
    assert_eq!(found.h.as_deref(), Some(host.as_str()));
    assert!(found.e.is_none());
    assert!(found.t > 0);

    let limited = recent_metrics(1);
    assert_eq!(limited.len(), 1);
    assert_ne!(
        limited[0].m, first,
        "limit=1 should not return the older metric"
    );

    if let Some(prev) = previous_home {
        env::set_var("HOME", prev);
    } else {
        env::remove_var("HOME");
    }
}

#[test]
fn summary_aggregates_rates_hosts_errors_and_digest() {
    let home = TempHome::new("summary");
    let h = home.path();
    let ts = now_unix();
    let rec = |name: &str, count: usize, host: Option<&str>, error: Option<&str>| {
        assert!(record_metric(name, count, host, error, Some(ts), Some(h)));
    };
    rec("record_ok", 1, Some("claude-code"), None);
    rec(
        "record_err",
        1,
        Some("claude-code"),
        Some("permission_denied"),
    );
    rec("record_skip", 1, Some("claude-code"), None);
    rec("hook_call", 1, Some("claude-code"), None);
    rec("hook_call", 1, Some("hook-host"), None);
    rec("recall_hit", 1, Some("codex"), None);
    rec("recall_miss", 1, Some("codex"), None);
    rec("search_hit", 1, Some("codex"), None);
    rec("search_miss", 1, Some("codex"), None);
    rec("pin_ok", 1, Some("hermes"), None);
    rec("pin_err", 1, Some("hermes"), Some("invalid_input"));
    rec("export_err", 1, Some("hermes"), Some("permission_denied"));
    rec("digest_ok", 1, None, None);
    rec("digest_completed", 2, None, None);
    rec("digest_pending", 1, None, None);
    rec("digest_error_items", 1, None, None);

    let summary = metrics_summary(Some(1), None, None, Some(h)).unwrap();
    let v = summary_value(&summary);
    assert_eq!(v["total_metrics"], 17);
    assert_eq!(v["files"], 1);

    let counters = &v["counters"];
    assert_eq!(counters["record_ok"], 1);
    assert_eq!(counters["record_err"], 1);
    assert_eq!(counters["record_skip"], 1);
    assert_eq!(counters["hook_call"], 2);
    assert_eq!(counters["recall_hit"], 1);
    assert_eq!(counters["recall_miss"], 1);
    assert_eq!(counters["search_hit"], 1);
    assert_eq!(counters["search_miss"], 1);
    assert_eq!(counters["pin_ok"], 1);
    assert_eq!(counters["pin_err"], 1);
    assert_eq!(counters["export_err"], 1);
    assert_eq!(counters["digest_completed"], 2);

    let ops = &v["operations"];
    assert_eq!(ops["record"]["ok"], 1);
    assert_eq!(ops["record"]["err"], 1);
    assert_eq!(ops["record"]["skip"], 1);
    assert_eq!(ops["record"]["total"], 3);
    assert_close(ops["record"]["success_rate"].as_f64().unwrap(), 50.0);
    assert_close(ops["record"]["failure_rate"].as_f64().unwrap(), 50.0);

    assert_eq!(ops["recall"]["hit"], 1);
    assert_eq!(ops["recall"]["miss"], 1);
    assert_eq!(ops["recall"]["total"], 2);
    assert_close(ops["recall"]["hit_rate"].as_f64().unwrap(), 50.0);
    assert_close(ops["recall"]["miss_rate"].as_f64().unwrap(), 50.0);
    assert_close(ops["recall"]["success_rate"].as_f64().unwrap(), 50.0);
    assert_close(ops["recall"]["failure_rate"].as_f64().unwrap(), 50.0);

    assert_eq!(ops["search"]["hit"], 1);
    assert_eq!(ops["search"]["miss"], 1);
    assert_eq!(ops["search"]["total"], 2);
    assert_close(ops["search"]["hit_rate"].as_f64().unwrap(), 50.0);

    assert_eq!(ops["pin"]["ok"], 1);
    assert_eq!(ops["pin"]["err"], 1);
    assert_eq!(ops["pin"]["total"], 2);
    assert_close(ops["pin"]["success_rate"].as_f64().unwrap(), 50.0);

    assert_eq!(ops["export"]["ok"], 0);
    assert_eq!(ops["export"]["err"], 1);
    assert_eq!(ops["export"]["total"], 1);
    assert_close(ops["export"]["success_rate"].as_f64().unwrap(), 0.0);
    assert_close(ops["export"]["failure_rate"].as_f64().unwrap(), 100.0);

    assert_eq!(ops["digest"]["ok"], 1);
    assert_eq!(ops["digest"]["err"], 0);
    assert_eq!(ops["digest"]["total"], 1);
    assert_close(ops["digest"]["success_rate"].as_f64().unwrap(), 100.0);
    assert_close(ops["digest"]["failure_rate"].as_f64().unwrap(), 0.0);

    for empty_op in [
        "unpin",
        "profile",
        "import",
        "install",
        "uninstall",
        "clean",
    ] {
        assert_eq!(ops[empty_op]["total"], 0, "{empty_op} should be empty");
        assert_close(ops[empty_op]["success_rate"].as_f64().unwrap(), 0.0);
        assert_close(ops[empty_op]["failure_rate"].as_f64().unwrap(), 0.0);
    }
    assert_eq!(ops["hook"]["calls"], 2);
    assert_eq!(ops["hook"]["total"], 2);

    assert_close(v["overall_success_rate"].as_f64().unwrap(), 50.0);
    assert_close(v["success_rate"].as_f64().unwrap(), 50.0);
    assert_close(v["failure_rate"].as_f64().unwrap(), 50.0);

    assert_eq!(v["host_usage"]["claude-code"], 4);
    assert_eq!(v["host_usage"]["codex"], 4);
    assert_eq!(v["host_usage"]["hermes"], 3);
    assert_eq!(v["host_usage"]["hook-host"], 1);

    let claude = &v["by_host"]["claude-code"];
    assert_eq!(claude["total_metrics"], 4);
    assert_eq!(claude["ok"], 1);
    assert_eq!(claude["err"], 1);
    assert_close(claude["success_rate"].as_f64().unwrap(), 50.0);
    assert_close(claude["failure_rate"].as_f64().unwrap(), 50.0);

    let hook_host = &v["by_host"]["hook-host"];
    assert_eq!(hook_host["calls"], 1);
    assert_eq!(hook_host["total_metrics"], 1);
    assert_eq!(hook_host["ok"], 0);
    assert_eq!(hook_host["err"], 0);
    assert_close(hook_host["success_rate"].as_f64().unwrap(), 0.0);

    let codex = &v["by_host"]["codex"];
    assert_eq!(codex["total_metrics"], 4);
    assert_eq!(codex["ok"], 2);
    assert_eq!(codex["err"], 2);
    assert_close(codex["success_rate"].as_f64().unwrap(), 50.0);

    let hermes = &v["by_host"]["hermes"];
    assert_eq!(hermes["total_metrics"], 3);
    assert_eq!(hermes["ok"], 1);
    assert_eq!(hermes["err"], 2);
    assert_close(hermes["success_rate"].as_f64().unwrap(), 33.33);
    assert_close(hermes["failure_rate"].as_f64().unwrap(), 66.67);

    assert_eq!(v["errors_by_type"]["permission_denied"], 2);
    assert_eq!(v["errors_by_type"]["invalid_input"], 1);
    let top_errors = v["top_errors"].as_array().unwrap();
    assert_eq!(top_errors.len(), 2);
    assert_eq!(top_errors[0]["error"], "permission_denied");
    assert_eq!(top_errors[0]["count"], 2);
    assert_eq!(top_errors[1]["error"], "invalid_input");
    assert_eq!(top_errors[1]["count"], 1);

    assert_eq!(v["digest"]["completed"], 2);
    assert_eq!(v["digest"]["pending"], 1);
    assert_eq!(v["digest"]["errors"], 1);
    assert_eq!(v["digest"]["total"], 4);
}

#[test]
fn record_event_recall_search_pin_profile_export_import_digest_metrics() {
    let home = TempHome::new("instrument");
    let h = home.path();

    let mut policy = VaultPolicy::new();
    policy.insert(
        "personal".to_string(),
        VaultRule {
            read: vec!["claude".to_string()],
            write: vec!["claude".to_string()],
        },
    );
    save_vault_policy(&policy, Some(h)).unwrap();

    assert!(record_event(
        "claude-code",
        "edit_file",
        Some(&json!("a.py")),
        "ok",
        Some("demo"),
        None,
        Some(h),
        None
    )
    .is_some());
    // Duplicate within the dedup window is skipped, not recorded again.
    assert!(record_event(
        "claude-code",
        "edit_file",
        Some(&json!("a.py")),
        "ok",
        Some("demo"),
        None,
        Some(h),
        None
    )
    .is_none());
    assert!(record_event(
        "hermes",
        "read_file",
        Some(&json!("b.py")),
        "ok",
        Some("demo"),
        None,
        Some(h),
        None
    )
    .is_none());
    assert!(record_event(
        "vscode",
        "save_file",
        Some(&json!(".env")),
        "ok",
        Some("demo"),
        None,
        Some(h),
        None
    )
    .is_none());
    assert!(record_event(
        "codex",
        "note",
        Some(&json!("secret")),
        "ok",
        Some("life"),
        Some("personal"),
        Some(h),
        None
    )
    .is_none());
    assert!(record_event(
        "codex",
        "bash",
        Some(&json!("pytest")),
        "err",
        Some("demo"),
        None,
        Some(h),
        None
    )
    .is_some());

    let recalled = recall_events(10, None, None, None, None, None, 7, Some(h), None);
    assert!(!recalled.is_empty());
    let recall_miss = recall_events(
        10,
        None,
        None,
        Some("zzz_missing_query"),
        None,
        None,
        7,
        Some(h),
        None,
    );
    assert!(recall_miss.is_empty());

    let searched = search_events("a.py", 10, None, None, None, None, 7, Some(h), None);
    assert!(!searched.is_empty());
    let search_miss = search_events(
        "zzz_missing_query",
        10,
        None,
        None,
        None,
        None,
        7,
        Some(h),
        None,
    );
    assert!(search_miss.is_empty());

    let mid_summary = metrics_summary(Some(1), None, None, Some(h)).unwrap();
    let mid = summary_value(&mid_summary);
    assert_eq!(mid["counters"]["recall_hit"], 1);
    assert_eq!(mid["counters"]["recall_miss"], 1);
    assert_eq!(mid["counters"]["search_hit"], 1);
    assert_eq!(mid["counters"]["search_miss"], 1);

    let pin = pin_memory("rust decision", Some("demo"), None, &[], Some(h)).unwrap();
    assert!(pin_memory("   ", Some("demo"), None, &[], Some(h)).is_err());
    assert!(unpin_memory(&pin.id, Some(h)));
    assert!(!unpin_memory("missing-id", Some(h)));

    set_profile("lang", "Rust", Some("demo"), Some(h)).unwrap();
    assert!(set_profile("", "value", None, Some(h)).is_err());

    export_events("json", None, None, None, None, 30, 1000, Some(h), None).unwrap();
    assert!(export_events("bogus", None, None, None, None, 30, 1000, Some(h), None).is_err());

    let src = h.join("seed_import.jsonl");
    fs::write(
        &src,
        format!(
            "{{\"t\":{},\"h\":\"claude-code\",\"p\":\"demo\",\"a\":\"note\",\"x\":\"imported.py\",\"s\":\"ok\"}}\n",
            now_unix()
        ),
    )
    .unwrap();
    let imported = import_events(&src, None, true, Some(h), None).unwrap();
    assert_eq!(imported.imported, 1);
    assert!(import_events(&h.join("missing.jsonl"), None, true, Some(h), None).is_err());

    let log_dir = default_log_dir(Some(h));
    fs::create_dir_all(&log_dir).unwrap();
    fs::write(
        log_dir.join("2026-12-13.jsonl"),
        concat!(
            "{\"t\":1,\"h\":\"claude-code\",\"p\":\"demo\",\"a\":\"edit_file\",\"x\":\"app.py\",\"s\":\"ok\"}\n",
            "{\"t\":2,\"h\":\"claude-code\",\"p\":\"demo\",\"a\":\"edit_file\",\"x\":\"app.py\",\"s\":\"ok\"}\n",
            "{\"t\":3,\"h\":\"claude-code\",\"p\":\"demo\",\"a\":\"todo\",\"x\":\"add release tag\",\"s\":\"ok\"}\n",
            "{\"t\":4,\"h\":\"hermes\",\"p\":\"demo\",\"a\":\"terminal\",\"x\":\"pytest\",\"s\":\"err\"}\n"
        ),
    )
    .unwrap();
    let digest = build_digest(Some("2026-12-13"), Some(h), None).unwrap();
    assert_eq!(digest.total_events, 4);
    assert_eq!(digest.errors, 1);

    let summary = metrics_summary(Some(1), None, None, Some(h)).unwrap();
    let v = summary_value(&summary);
    let counters = &v["counters"];
    assert_eq!(counters["hook_call"], 6);
    assert_eq!(counters["record_ok"], 2);
    assert_eq!(counters["record_skip"], 3);
    assert_eq!(counters["record_err"], 1);
    assert_eq!(v["errors_by_type"]["permission_denied"], 1);

    assert!(counters["recall_hit"].as_u64().unwrap() >= 1);
    assert!(counters["recall_miss"].as_u64().unwrap() >= 1);
    assert!(counters["search_hit"].as_u64().unwrap() >= 1);
    assert!(counters["search_miss"].as_u64().unwrap() >= 1);

    assert_eq!(counters["pin_ok"], 1);
    assert_eq!(counters["pin_err"], 1);
    assert_eq!(counters["unpin_ok"], 1);
    assert_eq!(counters["unpin_err"], 1);
    assert_eq!(counters["profile_ok"], 1);
    assert_eq!(counters["profile_err"], 1);
    assert_eq!(counters["export_ok"], 1);
    assert_eq!(counters["export_err"], 1);
    assert_eq!(counters["import_ok"], 1);
    assert_eq!(counters["import_err"], 1);

    assert_eq!(counters["digest_ok"], 1);
    assert_eq!(counters["digest_completed"], 2);
    assert_eq!(counters["digest_pending"], 1);
    assert_eq!(counters["digest_error_items"], 1);
    assert_eq!(v["digest"]["completed"], 2);
    assert_eq!(v["digest"]["pending"], 1);
    assert_eq!(v["digest"]["errors"], 1);
    assert_eq!(v["digest"]["total"], 4);
}

#[test]
fn record_event_fails_open_on_unwritable_log_dir() {
    let home = TempHome::new("unwritable");
    let sifony_dir = home.path().join(".sifony");
    fs::create_dir_all(&sifony_dir).unwrap();
    fs::write(sifony_dir.join("logs"), "blocking file").unwrap();
    let ev = record_event(
        "claude-code",
        "edit_file",
        Some(&json!("fail.py")),
        "ok",
        Some("demo"),
        None,
        Some(home.path()),
        None,
    );
    assert!(ev.is_some());
    let summary = metrics_summary(Some(1), None, None, Some(home.path())).unwrap();
    let v = summary_value(&summary);
    assert_eq!(v["counters"]["record_err"], 1);
}

#[test]
fn metrics_time_filters_and_invalid_inputs() {
    let home = TempHome::new("time");
    let h = home.path();
    let now = now_unix();
    let today = today_date_str();
    let old_ts = now - 10 * 86_400;
    let old_date = date_for_ts(old_ts);
    assert_ne!(today, old_date);
    assert!(record_metric(
        "probe_ok",
        1,
        Some("today-host"),
        None,
        Some(now),
        Some(h)
    ));
    assert!(record_metric(
        "probe_ok",
        5,
        Some("old-host"),
        None,
        Some(old_ts),
        Some(h)
    ));

    let last7 = metrics_summary(Some(7), None, None, Some(h)).unwrap();
    let v7 = summary_value(&last7);
    assert_eq!(v7["last_days"], 7);
    let today_naive = Local::now().date_naive();
    let expected_since = (today_naive - Duration::days(6))
        .format("%Y-%m-%d")
        .to_string();
    assert_eq!(v7["since"], expected_since);
    assert_eq!(v7["until"], today);
    assert_eq!(v7["counters"]["probe_ok"], 1);
    assert_eq!(v7["host_usage"]["today-host"], 1);
    assert!(v7["host_usage"].get("old-host").is_none());

    let old_only = metrics_summary(None, Some(&old_date), Some(&old_date), Some(h)).unwrap();
    let vo = summary_value(&old_only);
    assert_eq!(vo["counters"]["probe_ok"], 5);
    assert_eq!(vo["host_usage"]["old-host"], 5);
    assert!(vo["host_usage"].get("today-host").is_none());
    assert_eq!(vo["since"], old_date);
    assert_eq!(vo["until"], old_date);
    assert!(vo["last_days"].is_null());
    assert_eq!(vo["files"], 1);

    let full = metrics_summary(None, Some(&old_date), Some(&today), Some(h)).unwrap();
    let vf = summary_value(&full);
    assert_eq!(vf["counters"]["probe_ok"], 6);
    assert_eq!(vf["host_usage"]["old-host"], 5);
    assert_eq!(vf["host_usage"]["today-host"], 1);
    assert_eq!(vf["files"], 2);

    let today_only = metrics_summary(None, Some(&today), Some(&today), Some(h)).unwrap();
    let vt = summary_value(&today_only);
    assert_eq!(vt["counters"]["probe_ok"], 1);
    assert!(vt["host_usage"].get("old-host").is_none());
    assert_eq!(vt["files"], 1);

    assert!(metrics_summary(Some(0), None, None, Some(h)).is_err());
    assert!(metrics_summary(None, Some("not-a-date"), None, Some(h)).is_err());
    assert!(metrics_summary(None, None, Some("2026-13-40"), Some(h)).is_err());
}

#[test]
fn mcp_tools_include_metrics_and_call_returns_summary() {
    let home = TempHome::new("mcp");
    let h = home.path();
    assert!(record_metric(
        "record_ok",
        1,
        Some("claude-code"),
        None,
        None,
        Some(h)
    ));

    let schema = mcp_tools_schema();
    let schema_tools = schema.as_array().unwrap();
    assert!(schema_tools
        .iter()
        .any(|t| t.get("name").and_then(|v| v.as_str()) == Some("metrics")));

    let list = handle_mcp_request(
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        "mcp",
        Some(h),
    )
    .unwrap();
    let listed = list["result"]["tools"].as_array().unwrap();
    assert!(listed.iter().any(|t| t["name"] == "metrics"));

    let resp = handle_mcp_request(
        &json!({
            "jsonrpc":"2.0","id":2,"method":"tools/call",
            "params":{"name":"metrics","arguments":{"last_days":7}}
        }),
        "mcp",
        Some(h),
    )
    .unwrap();
    assert!(resp["result"].get("isError").is_none() || resp["result"]["isError"] == json!(false));
    let text = resp["result"]["content"][0]["text"].as_str().unwrap();
    let parsed: Value = serde_json::from_str(text).unwrap();
    assert_eq!(parsed["last_days"], 7);
    assert_eq!(parsed["counters"]["record_ok"], 1);
    assert!(parsed["total_metrics"].as_u64().unwrap() >= 1);

    let alias = handle_mcp_request(
        &json!({
            "jsonrpc":"2.0","id":3,"method":"tools/call",
            "params":{"name":"sifony_metrics","arguments":{"last":7}}
        }),
        "mcp",
        Some(h),
    )
    .unwrap();
    assert!(alias["result"].get("isError").is_none() || alias["result"]["isError"] == json!(false));
    let alias_text = alias["result"]["content"][0]["text"].as_str().unwrap();
    let alias_parsed: Value = serde_json::from_str(alias_text).unwrap();
    assert_eq!(alias_parsed["last_days"], 7);

    let bad = handle_mcp_request(
        &json!({
            "jsonrpc":"2.0","id":4,"method":"tools/call",
            "params":{"name":"metrics","arguments":{"since":"nope"}}
        }),
        "mcp",
        Some(h),
    )
    .unwrap();
    assert_eq!(bad["result"]["isError"], json!(true));
}

#[test]
fn format_metrics_contains_expected_sections() {
    let home = TempHome::new("format");
    let h = home.path();
    assert!(record_metric(
        "record_ok",
        1,
        Some("claude-code"),
        None,
        None,
        Some(h)
    ));
    assert!(record_metric(
        "record_err",
        1,
        Some("claude-code"),
        Some("boom"),
        None,
        Some(h)
    ));
    assert!(record_metric(
        "digest_completed",
        2,
        None,
        None,
        None,
        Some(h)
    ));
    assert!(record_metric(
        "digest_pending",
        1,
        None,
        None,
        None,
        Some(h)
    ));
    assert!(record_metric(
        "digest_error_items",
        1,
        None,
        None,
        None,
        Some(h)
    ));
    let summary = metrics_summary(Some(1), None, None, Some(h)).unwrap();
    let out = format_metrics(&summary);
    assert!(out.to_lowercase().contains("sifony"));
    for section in ["Operations", "Per-host usage", "Top errors", "Digest items"] {
        assert!(out.contains(section), "missing {section} in:\n{out}");
    }
    assert!(out.contains("claude-code"));
    assert!(out.contains("boom"));
    assert!(out.contains("record"));
}
