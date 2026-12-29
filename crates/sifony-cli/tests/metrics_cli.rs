//! CLI integration tests for `sifony metrics` / `sifony stats`.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{self, Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::Value;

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
            "sifony-cli-metrics-{tag}-{}-{nanos}-{id}",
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

fn run_sifony(home: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_sifony"))
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .output()
        .expect("failed to execute sifony binary")
}

#[test]
fn metrics_cli_record_json_table_stats_and_invalid() {
    let home = TempHome::new("e2e");
    let h = home.path();

    let rec = run_sifony(
        h,
        &[
            "record",
            "--host",
            "claude-code",
            "--tool",
            "edit_file",
            "--args",
            "a.py",
            "--project",
            "demo",
            "--json",
        ],
    );
    assert!(
        rec.status.success(),
        "record failed: {}",
        String::from_utf8_lossy(&rec.stderr)
    );
    let rec_json: Value = serde_json::from_slice(&rec.stdout).unwrap();
    assert_eq!(rec_json["recorded"], true);

    let out = run_sifony(h, &["metrics", "--json"]);
    assert!(
        out.status.success(),
        "metrics --json failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let summary: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(
        summary["counters"]["record_ok"].as_u64().unwrap() >= 1,
        "record_ok missing: {summary}"
    );
    assert!(
        summary["counters"]["hook_call"].as_u64().unwrap() >= 1,
        "hook_call missing: {summary}"
    );
    assert!(
        summary["by_host"].get("claude-code").is_some(),
        "by_host missing claude-code: {summary}"
    );
    assert!(
        summary["by_host"]["claude-code"]["total_metrics"]
            .as_u64()
            .unwrap()
            >= 1
    );

    let last = run_sifony(h, &["metrics", "--json", "--last", "7"]);
    assert!(last.status.success());
    let last_json: Value = serde_json::from_slice(&last.stdout).unwrap();
    assert_eq!(last_json["last_days"], 7);

    let stats_table = run_sifony(h, &["stats", "--table"]);
    assert!(
        stats_table.status.success(),
        "stats --table failed: {}",
        String::from_utf8_lossy(&stats_table.stderr)
    );
    let table_text = String::from_utf8_lossy(&stats_table.stdout);
    assert!(
        table_text.contains("Operations"),
        "table missing Operations:\n{table_text}"
    );
    assert!(
        table_text.contains("Per-host usage"),
        "table missing Per-host usage:\n{table_text}"
    );
    assert!(table_text.contains("claude-code"));

    let stats_json = run_sifony(h, &["stats", "--json"]);
    assert!(stats_json.status.success());
    let stats_payload: Value = serde_json::from_slice(&stats_json.stdout).unwrap();
    assert_eq!(stats_payload["total_metrics"], summary["total_metrics"]);

    let bad = run_sifony(h, &["metrics", "--since", "not-a-date"]);
    assert!(!bad.status.success(), "invalid date should fail");
    assert!(
        String::from_utf8_lossy(&bad.stderr).contains("[sifony] ERROR"),
        "stderr missing error marker: {}",
        String::from_utf8_lossy(&bad.stderr)
    );

    let bad_last = run_sifony(h, &["metrics", "--last", "0"]);
    assert!(!bad_last.status.success(), "--last 0 should fail");
}
