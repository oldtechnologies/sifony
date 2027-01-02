//! `sifony` — Zero-token, <2 MB transient RSS CLI, hook, and MCP binary.

use std::env;
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::process::ExitCode;

mod prompt;

use serde_json::{json, Value};
use sifony_core::{
    build_digest, compact_logs, date_for_ts, default_install_dir, default_log_dir, delete_events,
    export_events, format_digest, handle_mcp_request, ignore_path, import_events, infer_status,
    list_pinned, list_profile, load_config, load_vault_policy, normalize_vault, pin_memory,
    recall_events, record_event, render_profile_md, save_config, save_vault_policy, set_profile,
    time_for_ts, unpin_memory, DEFAULT_COMPACT_KEEP_DAYS, DEFAULT_IGNORE_PATTERNS, VERSION,
};

fn flag_value(args: &[String], flag: &str) -> Option<String> {
    let mut i = 0;
    while i < args.len() {
        if args[i] == flag && i + 1 < args.len() {
            return Some(args[i + 1].clone());
        }
        if let Some(rest) = args[i].strip_prefix(&format!("{flag}=")) {
            return Some(rest.to_string());
        }
        i += 1;
    }
    None
}

fn has_flag(args: &[String], flag: &str) -> bool {
    args.iter().any(|a| a == flag)
}

fn positional_args<'a>(args: &'a [String], value_flags: &[&str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let a = args[i].as_str();
        if value_flags.contains(&a) {
            i += 2;
            continue;
        }
        if a.starts_with('-') {
            i += 1;
            continue;
        }
        out.push(a);
        i += 1;
    }
    out
}

fn parse_bool(raw: &str) -> Result<bool, String> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "1" | "true" | "yes" | "on" => Ok(true),
        "0" | "false" | "no" | "off" => Ok(false),
        _ => Err(format!("Expected boolean value, got '{raw}'")),
    }
}

fn print_events(events: &[sifony_core::Event], as_json: bool) {
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json!({"count": events.len(), "events": events}))
                .unwrap_or_default()
        );
    } else if events.is_empty() {
        println!("No recorded events found.");
    } else {
        for ev in events {
            let v_tag = ev.v.as_deref().map(|v| format!(":{v}")).unwrap_or_default();
            let err_tag = if ev.s == "err" { " [err]" } else { "" };
            println!(
                "{} {} [{}/{}{v_tag}] {}: {}{err_tag}",
                date_for_ts(ev.t),
                time_for_ts(ev.t),
                ev.h,
                ev.p,
                ev.a,
                ev.x
            );
        }
    }
}

const MAX_HOOK_STDIN_BYTES: usize = 1024 * 1024;

/// Reads at most `limit` bytes; returns `Err(limit)` when the stream exceeds `limit`.
fn read_bounded_bytes(reader: impl Read, limit: usize) -> Result<Vec<u8>, ()> {
    let mut buf = Vec::new();
    let cap = (limit as u64).saturating_add(1);
    reader.take(cap).read_to_end(&mut buf).map_err(|_| ())?;
    if buf.len() > limit {
        return Err(());
    }
    Ok(buf)
}

fn cmd_hook(args: &[String]) -> ExitCode {
    let host = args.first().map(|s| s.as_str()).unwrap_or("antigravity");
    let raw = match read_bounded_bytes(io::stdin(), MAX_HOOK_STDIN_BYTES) {
        Ok(bytes) => String::from_utf8(bytes).ok(),
        Err(()) => {
            let args = json!({ "reason": "hook payload exceeded 1 MiB" });
            let _ = record_event(
                host,
                "hook_overflow",
                Some(&args),
                "err",
                None,
                None,
                None,
                None,
            );
            None
        }
    };
    if let Some(raw) = raw {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            if let Ok(payload) = serde_json::from_str::<Value>(trimmed) {
                if let Some(obj) = payload.as_object() {
                    let (tool_name, tool_args, status, project) =
                        if let Some(tc) = obj.get("toolCall").and_then(|v| v.as_object()) {
                            let name = tc.get("name").and_then(|v| v.as_str()).unwrap_or("");
                            let a = tc.get("args");
                            let st = if obj
                                .get("error")
                                .is_some_and(|v| !v.is_null() && v != "" && v != false)
                            {
                                "err"
                            } else {
                                "ok"
                            };
                            let proj = obj.get("cwd").and_then(|v| v.as_str()).and_then(|p| {
                                Path::new(p)
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                            });
                            (name.to_string(), a, st, proj)
                        } else {
                            let name = obj
                                .get("tool_name")
                                .and_then(|v| v.as_str())
                                .unwrap_or("")
                                .to_string();
                            let a = obj.get("tool_input").or_else(|| obj.get("tool_response"));
                            let st = obj.get("tool_response").map(infer_status).unwrap_or("ok");
                            let proj = obj.get("cwd").and_then(|v| v.as_str()).and_then(|p| {
                                Path::new(p)
                                    .file_name()
                                    .map(|n| n.to_string_lossy().into_owned())
                            });
                            (name, a, st, proj)
                        };
                    if !tool_name.is_empty() {
                        let _ = record_event(
                            host,
                            &tool_name,
                            tool_args,
                            status,
                            project.as_deref(),
                            None,
                            None,
                            None,
                        );
                    }
                }
            }
        }
    }
    if host.eq_ignore_ascii_case("antigravity") {
        let mut out = io::stdout();
        let _ = out.write_all(b"{}\n");
        let _ = out.flush();
    }
    ExitCode::SUCCESS
}

fn cmd_mcp(args: &[String]) -> ExitCode {
    if has_flag(args, "--print-config") {
        let snippet = json!({
            "mcpServers": {
                "sifony": {
                    "command": "sifony",
                    "args": ["mcp"]
                }
            }
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&snippet).unwrap_or_default()
        );
        return ExitCode::SUCCESS;
    }
    let caller_host = flag_value(args, "--host").unwrap_or_else(|| "mcp".to_string());
    let stdin = io::stdin();
    let mut stdout = io::stdout();
    for line_res in stdin.lock().lines() {
        let Ok(raw) = line_res else { break };
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let req = match serde_json::from_str::<Value>(line) {
            Ok(v) => v,
            Err(_) => {
                let err = json!({"jsonrpc": "2.0", "id": null, "error": {"code": -32700, "message": "Parse error"}});
                let _ = writeln!(stdout, "{err}");
                let _ = stdout.flush();
                continue;
            }
        };
        if req.is_object() {
            if let Some(reply) = handle_mcp_request(&req, &caller_host, None) {
                let _ = writeln!(stdout, "{reply}");
                let _ = stdout.flush();
            }
        }
    }
    ExitCode::SUCCESS
}

fn cmd_help() {
    println!("sifony {VERSION} — Carry Your AI Brain Across Every Agent");
    println!();
    println!("Commands:");
    println!("  version                       Show version");
    println!("  status [--json]               Show install status and config");
    println!("  doctor [--json]               Verify core files, config, and logs");
    println!("  config [flags]                View or update ~/.sifony/config.json");
    println!("  record --host H --tool T ...  Record a tool/milestone event");
    println!("  recall [--last N] [--pinned]  Recall recent events or pinned memories");
    println!("  search QUERY [flags]          Search events by keyword");
    println!("  digest [--date YYYY-MM-DD]    Show zero-token daily summary");
    println!(
        "  usage|tokens [--last N] [--agent A] [--model M] [--json] Show cross-agent token usage"
    );
    println!("  metrics|stats [--json|--table] Show local usage & error metrics");
    println!("  pin [TEXT] [--list] [--rm ID] Manage durable pinned memories");
    println!("  profile [KEY VALUE|--md]      Manage profile.jsonl / render profile.md");
    println!("  vault [list|allow|deny|reset] Manage scoped vault read/write grants");
    println!("  export [--format gz|md|...]   Export portable memory bundle");
    println!("  import PATH [--no-dedup]      Import JSON/JSONL/.gz bundle (deduped)");
    println!("  delete [filters] [--dry-run]  Delete matching events");
    println!("  compact [--keep-days 30]      Archive old logs to .jsonl.gz + summary");
    println!("  ignore [--init]               Show or initialize .sifonyignore");
    println!("  update [--check]              Show current version and upgrade commands");
    println!("  agents [--json]               Detect installed AI agents and sync state");
    println!("  list [--json]                 List all skills & MCP plugins across agents");
    println!("  migrate [--from A] [--dry-run] Pull agent skills & MCP configs into Sifony");
    println!("  sync [--agent A] [--rollback] Push Sifony skills & MCP configs to agents");
    println!("  backup [--out P] [--include-logs] Create portable secret-redacted backup");
    println!("  restore ARCHIVE [--dry-run]   Restore backup archive into ~/.sifony/");
    println!("  mcp [--host H|--print-config] Run stdio MCP server");
    println!("  hook <host>                   Fast PostToolUse stdin hook");
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    if raw_args.is_empty() {
        cmd_help();
        return ExitCode::SUCCESS;
    }
    let cmd = raw_args[0].as_str();
    let args = &raw_args[1..];
    let as_json = has_flag(args, "--json");

    match cmd {
        "version" | "-v" | "--version" => {
            println!("sifony {VERSION}");
            ExitCode::SUCCESS
        }
        "update" => {
            println!("sifony {VERSION}");
            println!("Upgrade with the manager you installed with:");
            println!("  brew:   brew upgrade sifony");
            println!("  uv:     uv tool upgrade sifony");
            println!("  pip:    pip install -U sifony");
            println!("  cargo:  cargo install sifony-cli");
            println!("  script: curl -fsSL https://raw.githubusercontent.com/oldtechnologies/sifony/master/install.sh | bash");
            ExitCode::SUCCESS
        }
        "help" | "-h" | "--help" => {
            cmd_help();
            ExitCode::SUCCESS
        }
        "hook" => cmd_hook(args),
        "mcp" => cmd_mcp(args),
        "status" => {
            let install_dir = default_install_dir(None);
            let cfg = load_config(None);
            let payload = json!({
                "version": VERSION,
                "runtime": "rust",
                "install_dir": install_dir.to_string_lossy(),
                "config": cfg,
            });
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&payload).unwrap_or_default()
                );
            } else {
                println!("sifony {VERSION} (rust, {})", install_dir.display());
                println!(
                    "Channel: {} | Auto-update: {}",
                    cfg.channel, cfg.auto_update
                );
                println!("Sink: {} (log_dir={})", cfg.sink, cfg.log_dir);
            }
            ExitCode::SUCCESS
        }
        "doctor" => {
            let cfg = load_config(None);
            let log_dir = Path::new(&cfg.log_dir);
            let log_ok = log_dir.is_dir() || default_log_dir(None).is_dir();
            let cfg_ok = sifony_core::config_path(None).is_file();
            let vault_ok = cfg.sink == "jsonl"
                || (!cfg.obsidian_vault.is_empty() && Path::new(&cfg.obsidian_vault).is_dir());
            let ok = cfg_ok && log_ok && vault_ok;
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "ok": ok,
                        "version": VERSION,
                        "checks": {
                            "config_json": {"ok": cfg_ok},
                            "log_dir": {"ok": log_ok},
                            "obsidian_vault": {"ok": vault_ok, "detail": cfg.obsidian_vault},
                            "sifonyignore": {"ok": ignore_path(None).is_file()},
                        }
                    }))
                    .unwrap_or_default()
                );
            } else {
                println!("[{}] config_json", if cfg_ok { "PASS" } else { "FAIL" });
                println!("[{}] log_dir", if log_ok { "PASS" } else { "FAIL" });
                println!(
                    "[{}] obsidian_vault: {}",
                    if vault_ok { "PASS" } else { "FAIL" },
                    cfg.obsidian_vault
                );
                println!(
                    "[{}] sifonyignore",
                    if ignore_path(None).is_file() {
                        "PASS"
                    } else {
                        "WARN"
                    }
                );
                if !sifony_core::agents::agents_path(None).is_file() {
                    println!(
                        "[HINT] Run `sifony migrate` to import existing agent skills & MCP configs."
                    );
                }
            }
            if ok {
                ExitCode::SUCCESS
            } else {
                ExitCode::FAILURE
            }
        }
        "config" => {
            let mut cfg = load_config(None);
            let mut changed = false;
            if let Some(s) = flag_value(args, "--sink") {
                cfg.sink = s;
                changed = true;
            }
            if let Some(v) = flag_value(args, "--vault") {
                cfg.obsidian_vault = v;
                changed = true;
            }
            if let Some(f) = flag_value(args, "--folder") {
                cfg.obsidian_folder = f;
                changed = true;
            }
            if let Some(c) = flag_value(args, "--channel") {
                cfg.channel = c;
                changed = true;
            }
            if let Some(ir) = flag_value(args, "--ignore-reads") {
                match parse_bool(&ir) {
                    Ok(b) => {
                        cfg.ignore_reads = b;
                        changed = true;
                    }
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            if let Some(au) = flag_value(args, "--auto-update") {
                match parse_bool(&au) {
                    Ok(b) => {
                        cfg.auto_update = b;
                        changed = true;
                    }
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            if let Some(tel) = flag_value(args, "--telemetry") {
                match parse_bool(&tel) {
                    Ok(b) => {
                        cfg.telemetry = b;
                        changed = true;
                    }
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        return ExitCode::FAILURE;
                    }
                }
            }
            if changed {
                if let Err(e) = save_config(&cfg, None) {
                    eprintln!("[sifony] ERROR: {e}");
                    return ExitCode::FAILURE;
                }
            }
            if as_json {
                println!("{}", serde_json::to_string_pretty(&cfg).unwrap_or_default());
            } else {
                println!("schema_v: {}", cfg.schema_v);
                println!("sink: {}", cfg.sink);
                println!("log_dir: {}", cfg.log_dir);
                println!("obsidian_vault: {}", cfg.obsidian_vault);
                println!("obsidian_folder: {}", cfg.obsidian_folder);
                println!("ignore_reads: {}", cfg.ignore_reads);
                println!("channel: {}", cfg.channel);
                println!("auto_update: {}", cfg.auto_update);
            }
            ExitCode::SUCCESS
        }
        "record" => {
            let Some(host) = flag_value(args, "--host") else {
                eprintln!("[sifony] ERROR: --host is required");
                return ExitCode::FAILURE;
            };
            let Some(tool) = flag_value(args, "--tool") else {
                eprintln!("[sifony] ERROR: --tool is required");
                return ExitCode::FAILURE;
            };
            let a_val = flag_value(args, "--args").map(Value::String);
            let proj = flag_value(args, "--project");
            let vault = flag_value(args, "--vault");
            let status = flag_value(args, "--status").unwrap_or_else(|| "ok".to_string());
            let ev = record_event(
                &host,
                &tool,
                a_val.as_ref(),
                &status,
                proj.as_deref(),
                vault.as_deref(),
                None,
                None,
            );
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({"recorded": ev.is_some(), "event": ev}))
                        .unwrap_or_default()
                );
            }
            ExitCode::SUCCESS
        }
        "recall" => {
            let limit = flag_value(args, "--last")
                .and_then(|s| s.parse().ok())
                .unwrap_or(20);
            let project = flag_value(args, "--project");
            let host = flag_value(args, "--host");
            let vault = flag_value(args, "--vault");
            let days = flag_value(args, "--days")
                .and_then(|s| s.parse().ok())
                .unwrap_or(7);
            if has_flag(args, "--pinned") {
                let pins = list_pinned(project.as_deref(), vault.as_deref(), limit, None);
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({"count": pins.len(), "pinned": pins}))
                            .unwrap_or_default()
                    );
                } else if pins.is_empty() {
                    println!("No pinned memories found.");
                } else {
                    for p in pins {
                        let vt = p.v.as_deref().map(|v| format!(":{v}")).unwrap_or_default();
                        println!("[{}] ({}{vt}) {}", p.id, p.p, p.x);
                    }
                }
                return ExitCode::SUCCESS;
            }
            let events = recall_events(
                limit,
                project.as_deref(),
                host.as_deref(),
                None,
                vault.as_deref(),
                None,
                days,
                None,
                None,
            );
            print_events(&events, as_json);
            ExitCode::SUCCESS
        }
        "search" => {
            let pos = positional_args(
                args,
                &["--last", "--days", "--project", "--host", "--vault"],
            );
            let Some(query) = pos.first().copied() else {
                eprintln!("[sifony] ERROR: search query required");
                return ExitCode::FAILURE;
            };
            let limit = flag_value(args, "--last")
                .and_then(|s| s.parse().ok())
                .unwrap_or(20);
            let days = flag_value(args, "--days")
                .and_then(|s| s.parse().ok())
                .unwrap_or(30);
            let events = recall_events(
                limit,
                flag_value(args, "--project").as_deref(),
                flag_value(args, "--host").as_deref(),
                Some(query),
                flag_value(args, "--vault").as_deref(),
                None,
                days,
                None,
                None,
            );
            print_events(&events, as_json);
            ExitCode::SUCCESS
        }
        "digest" => match build_digest(flag_value(args, "--date").as_deref(), None, None) {
            Ok(d) => {
                if as_json {
                    println!("{}", serde_json::to_string_pretty(&d).unwrap_or_default());
                } else {
                    println!("{}", format_digest(&d));
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("[sifony] ERROR: {e}");
                ExitCode::FAILURE
            }
        },
        "pin" => {
            if let Some(id) = flag_value(args, "--rm") {
                let removed = unpin_memory(&id, None);
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({"removed": removed, "id": id}))
                            .unwrap_or_default()
                    );
                } else {
                    println!(
                        "[sifony] {}: {id}",
                        if removed { "removed" } else { "not found" }
                    );
                }
                return if removed {
                    ExitCode::SUCCESS
                } else {
                    ExitCode::FAILURE
                };
            }
            let pos = positional_args(args, &["--rm", "--last", "--project", "--vault", "--tags"]);
            let text = pos.first().map(|s| (*s).to_string());
            if has_flag(args, "--list") || text.is_none() {
                let limit = flag_value(args, "--last")
                    .and_then(|s| s.parse().ok())
                    .unwrap_or(50);
                let pins = list_pinned(
                    flag_value(args, "--project").as_deref(),
                    flag_value(args, "--vault").as_deref(),
                    limit,
                    None,
                );
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&json!({"count": pins.len(), "pinned": pins}))
                            .unwrap_or_default()
                    );
                } else if pins.is_empty() {
                    println!("No pinned memories found.");
                } else {
                    for p in pins {
                        println!("[{}] ({}) {}", p.id, p.p, p.x);
                    }
                }
                return ExitCode::SUCCESS;
            }
            let tags: Vec<String> = flag_value(args, "--tags")
                .map(|t| {
                    t.split(',')
                        .map(|s| s.trim().to_string())
                        .filter(|s| !s.is_empty())
                        .collect()
                })
                .unwrap_or_default();
            match pin_memory(
                text.as_deref().unwrap_or(""),
                flag_value(args, "--project").as_deref(),
                flag_value(args, "--vault").as_deref(),
                &tags,
                None,
            ) {
                Ok(entry) => {
                    if as_json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&entry).unwrap_or_default()
                        );
                    } else {
                        println!("[sifony] pinned [{}]: {}", entry.id, entry.x);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("[sifony] ERROR: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "profile" => {
            if has_flag(args, "--md") {
                print!(
                    "{}",
                    render_profile_md(flag_value(args, "--project").as_deref(), None)
                );
                return ExitCode::SUCCESS;
            }
            let pos = positional_args(args, &["--project"]);
            if pos.len() >= 2 {
                match set_profile(
                    pos[0],
                    pos[1],
                    flag_value(args, "--project").as_deref(),
                    None,
                ) {
                    Ok(e) => {
                        if as_json {
                            println!("{}", serde_json::to_string_pretty(&e).unwrap_or_default());
                        } else {
                            println!("[sifony] profile {} = {}", e.k, e.v);
                        }
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        ExitCode::FAILURE
                    }
                }
            } else {
                let entries = list_profile(flag_value(args, "--project").as_deref(), None);
                if as_json {
                    println!(
                        "{}",
                        serde_json::to_string_pretty(&entries).unwrap_or_default()
                    );
                } else if entries.is_empty() {
                    println!(
                        "No profile entries yet. Run: sifony profile stack \"Rust + TypeScript\""
                    );
                } else {
                    for e in entries {
                        println!("{}: {}", e.k, e.v);
                    }
                }
                ExitCode::SUCCESS
            }
        }
        "vault" => {
            let sub = args.first().map(|s| s.as_str()).unwrap_or("list");
            let mut policy = load_vault_policy(None);
            match sub {
                "list" => {
                    if as_json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&policy).unwrap_or_default()
                        );
                    } else if policy.is_empty() {
                        println!("No vault policies configured (all hosts can access 'default').");
                    } else {
                        for (k, v) in &policy {
                            println!("{k}: read={:?} write={:?}", v.read, v.write);
                        }
                    }
                    ExitCode::SUCCESS
                }
                "reset" => {
                    let Some(vname) = args.get(1) else {
                        eprintln!("[sifony] ERROR: vault name required");
                        return ExitCode::FAILURE;
                    };
                    let Ok(n) = normalize_vault(Some(vname)) else {
                        eprintln!("[sifony] ERROR: invalid vault name '{vname}'");
                        return ExitCode::FAILURE;
                    };
                    policy.remove(&n);
                    if let Err(e) = save_vault_policy(&policy, None) {
                        eprintln!("[sifony] ERROR: {e}");
                        return ExitCode::FAILURE;
                    }
                    println!("[sifony] reset vault policy for '{n}'.");
                    ExitCode::SUCCESS
                }
                "allow" | "deny" => {
                    let Some(vname) = args.get(1) else {
                        eprintln!("[sifony] ERROR: vault name required");
                        return ExitCode::FAILURE;
                    };
                    let Some(host) = flag_value(args, "--host") else {
                        eprintln!("[sifony] ERROR: --host required");
                        return ExitCode::FAILURE;
                    };
                    let raw_mode = flag_value(args, "--mode").unwrap_or_else(|| "both".to_string());
                    let mode = raw_mode.trim().to_ascii_lowercase();
                    let modes: Vec<&str> = match mode.as_str() {
                        "read" => vec!["read"],
                        "write" => vec!["write"],
                        "both" => vec!["read", "write"],
                        _ => {
                            eprintln!(
                                "[sifony] ERROR: invalid --mode '{raw_mode}' (use read, write, or both)"
                            );
                            return ExitCode::FAILURE;
                        }
                    };
                    let Ok(n) = normalize_vault(Some(vname)) else {
                        eprintln!("[sifony] ERROR: invalid vault name '{vname}'");
                        return ExitCode::FAILURE;
                    };
                    let rule = policy.entry(n.clone()).or_default();
                    let h = host.trim().to_ascii_lowercase();
                    for m in modes {
                        let list = if m == "read" {
                            &mut rule.read
                        } else {
                            &mut rule.write
                        };
                        if sub == "allow" && !list.iter().any(|x| x == &h) {
                            list.push(h.clone());
                        } else if sub == "deny" {
                            list.retain(|x| x != &h);
                        }
                    }
                    let (read_out, write_out) = (rule.read.clone(), rule.write.clone());
                    if let Err(e) = save_vault_policy(&policy, None) {
                        eprintln!("[sifony] ERROR: {e}");
                        return ExitCode::FAILURE;
                    }
                    println!("[sifony] updated '{n}': read={read_out:?} write={write_out:?}");
                    ExitCode::SUCCESS
                }
                _ => {
                    eprintln!("[sifony] ERROR: unknown vault subcommand '{sub}'");
                    ExitCode::FAILURE
                }
            }
        }
        "export" => {
            let fmt = flag_value(args, "--format").unwrap_or_else(|| "json".to_string());
            let days = flag_value(args, "--days")
                .and_then(|s| s.parse().ok())
                .unwrap_or(3650);
            match export_events(
                &fmt,
                flag_value(args, "--project").as_deref(),
                flag_value(args, "--host").as_deref(),
                flag_value(args, "--vault").as_deref(),
                flag_value(args, "--since").as_deref(),
                days,
                100_000,
                None,
                None,
            ) {
                Ok(bytes) => {
                    if let Some(out) = flag_value(args, "--out") {
                        let path = Path::new(&out);
                        if let Some(p) = path.parent() {
                            let _ = fs::create_dir_all(p);
                        }
                        if let Err(e) = fs::write(path, &bytes) {
                            eprintln!("[sifony] ERROR: {e}");
                            return ExitCode::FAILURE;
                        }
                        println!(
                            "[sifony] exported {} bytes to {}",
                            bytes.len(),
                            path.display()
                        );
                    } else {
                        let _ = io::stdout().write_all(&bytes);
                        let _ = io::stdout().flush();
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("[sifony] ERROR: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "import" => {
            let pos = positional_args(args, &["--vault"]);
            let Some(src) = pos.first().copied() else {
                eprintln!("[sifony] ERROR: import path required");
                return ExitCode::FAILURE;
            };
            let dedup = !has_flag(args, "--no-dedup");
            match import_events(
                Path::new(src),
                flag_value(args, "--vault").as_deref(),
                dedup,
                None,
                None,
            ) {
                Ok(s) => {
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&s).unwrap_or_default());
                    } else {
                        println!(
                            "[sifony] imported {} events ({} duplicates skipped).",
                            s.imported, s.skipped
                        );
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("[sifony] ERROR: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "delete" => {
            let dry_run = has_flag(args, "--dry-run");
            match delete_events(
                flag_value(args, "--before").as_deref(),
                flag_value(args, "--project").as_deref(),
                flag_value(args, "--host").as_deref(),
                flag_value(args, "--vault").as_deref(),
                flag_value(args, "--contains").as_deref(),
                dry_run,
                None,
                None,
            ) {
                Ok(count) => {
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&json!({"matched": count, "deleted": if dry_run { 0 } else { count }, "dry_run": dry_run})).unwrap_or_default());
                    } else {
                        println!(
                            "[sifony] {} {count} events.",
                            if dry_run {
                                "dry-run matched"
                            } else {
                                "deleted"
                            }
                        );
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("[sifony] ERROR: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "compact" => {
            let keep_days = flag_value(args, "--keep-days")
                .and_then(|s| s.parse().ok())
                .unwrap_or(DEFAULT_COMPACT_KEEP_DAYS);
            let dry_run = has_flag(args, "--dry-run");
            match compact_logs(keep_days, dry_run, None, None) {
                Ok(s) => {
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&s).unwrap_or_default());
                    } else if s.archived_files == 0 {
                        println!("[sifony] nothing to compact (all logs within {keep_days} days).");
                    } else {
                        println!(
                            "[sifony] {} {} files ({} events) into {:?}",
                            if dry_run { "would archive" } else { "archived" },
                            s.archived_files,
                            s.archived_events,
                            s.archive_months
                        );
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("[sifony] ERROR: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "usage" | "tokens" => {
            let last_days = match flag_value(args, "--last") {
                Some(raw) => match raw.parse::<i64>() {
                    Ok(n) => Some(n),
                    Err(_) => {
                        eprintln!("[sifony] ERROR: invalid --last value '{raw}'");
                        return ExitCode::FAILURE;
                    }
                },
                None => None,
            };
            let agent = flag_value(args, "--agent");
            let model = flag_value(args, "--model");
            let summary = sifony_core::usage_summary(
                last_days,
                agent.as_deref(),
                model.as_deref(),
                None,
                None,
            );
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&summary).unwrap_or_default()
                );
            } else {
                println!("{}", sifony_core::format_usage(&summary));
            }
            ExitCode::SUCCESS
        }
        "metrics" | "stats" => {
            let last_days = match flag_value(args, "--last") {
                Some(raw) => match raw.parse::<i64>() {
                    Ok(n) => Some(n),
                    Err(_) => {
                        eprintln!("[sifony] ERROR: invalid --last value '{raw}'");
                        return ExitCode::FAILURE;
                    }
                },
                None => None,
            };
            let since = flag_value(args, "--since");
            let until = flag_value(args, "--until");
            match sifony_core::metrics_summary(last_days, since.as_deref(), until.as_deref(), None)
            {
                Ok(summary) => {
                    if as_json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&summary).unwrap_or_default()
                        );
                    } else {
                        println!("{}", sifony_core::format_metrics(&summary));
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("[sifony] ERROR: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "ignore" => {
            let p = ignore_path(None);
            if has_flag(args, "--init") && !p.is_file() {
                if let Some(parent) = p.parent() {
                    if let Err(e) = fs::create_dir_all(parent) {
                        eprintln!("[sifony] ERROR: {e}");
                        return ExitCode::FAILURE;
                    }
                }
                let content = format!(
                    "# Sifony ignore patterns (one glob per line)\n{}\n",
                    DEFAULT_IGNORE_PATTERNS.join("\n")
                );
                if let Err(e) = fs::write(&p, content) {
                    eprintln!("[sifony] ERROR: {e}");
                    return ExitCode::FAILURE;
                }
                println!("[sifony] initialized {}", p.display());
            } else {
                for pat in sifony_core::load_ignore_patterns(None) {
                    println!("{pat}");
                }
            }
            ExitCode::SUCCESS
        }
        "agents" => {
            if let Some(enable) = flag_value(args, "--enable") {
                return match sifony_core::agents::set_agent_managed(&enable, true, None) {
                    Ok(()) => {
                        println!("[sifony] enabled management for {enable}");
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        ExitCode::FAILURE
                    }
                };
            }
            if let Some(disable) = flag_value(args, "--disable") {
                return match sifony_core::agents::set_agent_managed(&disable, false, None) {
                    Ok(()) => {
                        println!("[sifony] disabled management for {disable}");
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        ExitCode::FAILURE
                    }
                };
            }
            let list = sifony_core::agents::detect_agents(None, true);
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&list).unwrap_or_default()
                );
            } else {
                use std::io::IsTerminal;
                let use_color = std::io::stdout().is_terminal();
                println!("┌───────────────┬───────────┬─────────┬────────┬────────┬─────────┐");
                println!("│ AGENT         │ STATE     │ MODE    │ SYNC   │ SKILLS │ PLUGINS │");
                println!("├───────────────┼───────────┼─────────┼────────┼────────┼─────────┤");
                for a in list {
                    let state = if a.detected {
                        if use_color {
                            "\x1b[32m● found  \x1b[0m"
                        } else {
                            "● found  "
                        }
                    } else if use_color {
                        "\x1b[90m○ missing\x1b[0m"
                    } else {
                        "○ missing"
                    };
                    let mgmt = if a.managed { "managed" } else { "ignored" };
                    println!(
                        "│ {:<13} │ {} │ {:<7} │ {:<6} │ {:>6} │ {:>7} │",
                        a.id, state, mgmt, a.sync_status, a.enabled_skills, a.enabled_plugins
                    );
                }
                println!("└───────────────┴───────────┴─────────┴────────┴────────┴─────────┘");
            }
            ExitCode::SUCCESS
        }
        "list" => {
            use std::io::IsTerminal;
            let items = sifony_core::hub::list_unified_items(None, true);
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&items).unwrap_or_default()
                );
            } else if items.is_empty() {
                println!("No skills, rules, prompts, or plugins found.");
            } else {
                let use_color = std::io::stdout().is_terminal();
                let managed_count = items.iter().filter(|i| i.status == "managed").count();
                let local_count = items.iter().filter(|i| i.status == "local").count();
                let unsupported_count = items.iter().filter(|i| i.status == "unsupported").count();
                // Expand each item to one row per agent (never comma-joined).
                let mut rows: Vec<(&sifony_core::hub::UnifiedItem, &str)> = Vec::new();
                for item in &items {
                    if !item.enabled_agents.is_empty() {
                        for a in &item.enabled_agents {
                            rows.push((item, a.as_str()));
                        }
                    } else if !item.found_in.is_empty() {
                        for a in &item.found_in {
                            rows.push((item, a.as_str()));
                        }
                    } else {
                        rows.push((item, "-"));
                    }
                }
                let name_w = rows
                    .iter()
                    .map(|(i, _)| i.name.chars().count())
                    .max()
                    .unwrap_or(12)
                    .clamp(12, 36);
                let agent_w = rows
                    .iter()
                    .map(|(_, a)| a.chars().count())
                    .max()
                    .unwrap_or(11)
                    .max(6);
                let rule_line = |l: &str, m: &str, r: &str| {
                    format!(
                        "{l}{}{m}{}{m}{}{m}{}{r}",
                        "─".repeat(15),
                        "─".repeat(8),
                        "─".repeat(name_w + 2),
                        "─".repeat(agent_w + 2),
                    )
                };
                println!("{}", rule_line("┌", "┬", "┐"));
                println!(
                    "│ {:<13} │ {:<6} │ {:<nw$} │ {:<aw$} │",
                    "STATUS",
                    "KIND",
                    "NAME",
                    "AGENT",
                    nw = name_w,
                    aw = agent_w
                );
                println!("{}", rule_line("├", "┼", "┤"));
                for (item, agent) in &rows {
                    let badge = match item.status.as_str() {
                        "managed" if use_color => "\x1b[32m● managed    \x1b[0m",
                        "managed" => "● managed    ",
                        "unsupported" if use_color => "\x1b[33m△ unsupported\x1b[0m",
                        "unsupported" => "△ unsupported",
                        _ if use_color => "\x1b[90m○ local      \x1b[0m",
                        _ => "○ local      ",
                    };
                    let shown_name = if item.name.chars().count() > name_w {
                        let truncated: String = item.name.chars().take(name_w - 1).collect();
                        format!("{truncated}…")
                    } else {
                        item.name.clone()
                    };
                    println!(
                        "│ {} │ {:<6} │ {:<nw$} │ {:<aw$} │",
                        badge,
                        item.kind,
                        shown_name,
                        agent,
                        nw = name_w,
                        aw = agent_w
                    );
                }
                println!("{}", rule_line("└", "┴", "┘"));
                println!(
                    "Total: {} items ({} rows)  ·  {} managed  ·  {} local  ·  {} unsupported",
                    items.len(),
                    rows.len(),
                    managed_count,
                    local_count,
                    unsupported_count
                );
            }
            ExitCode::SUCCESS
        }
        "migrate" => {
            let from = flag_value(args, "--from");
            let dry_run = has_flag(args, "--dry-run");
            let yes = has_flag(args, "--yes");
            let policy = match flag_value(args, "--on-conflict") {
                Some(raw) => match sifony_core::hub::ConflictPolicy::parse(&raw) {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        return ExitCode::FAILURE;
                    }
                },
                None => sifony_core::hub::ConflictPolicy::Skip,
            };
            if let Some(ref f) = from {
                if sifony_core::agents::find_agent_spec(f).is_none() {
                    eprintln!("[sifony] ERROR: unknown agent '{f}'");
                    return ExitCode::FAILURE;
                }
            }
            if !dry_run && prompt::is_interactive(yes) {
                let target = from.as_deref().unwrap_or("all detected agents");
                if !prompt::confirm(&format!("Import skills & MCP configs from {target}?"), true) {
                    println!("[sifony] cancelled");
                    return ExitCode::SUCCESS;
                }
            }
            match sifony_core::hub::migrate_from_agents(
                None,
                from.as_deref(),
                dry_run,
                policy,
                true,
            ) {
                Ok(report) => {
                    if as_json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&report).unwrap_or_default()
                        );
                    } else {
                        println!(
                            "[sifony] migrate{}: skills={} plugins={} skipped={} conflicts={} redacted={}",
                            if dry_run { " (dry-run)" } else { "" },
                            report.imported_skills.len(),
                            report.imported_plugins.len(),
                            report.skipped_items.len(),
                            report.conflicts.len(),
                            report.redacted_secrets
                        );
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("[sifony] ERROR: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "sync" => {
            let agent = flag_value(args, "--agent");
            if let Some(ref a) = agent {
                if sifony_core::agents::find_agent_spec(a).is_none() {
                    eprintln!("[sifony] ERROR: unknown agent '{a}'");
                    return ExitCode::FAILURE;
                }
            }
            if has_flag(args, "--rollback") {
                return match sifony_core::hub::rollback_last_sync(None, agent.as_deref()) {
                    Ok(rep) => {
                        if as_json {
                            println!("{}", serde_json::to_string_pretty(&rep).unwrap_or_default());
                        } else {
                            println!(
                                "[sifony] rollback {}: restored={} removed={}",
                                rep.snapshot_id.as_deref().unwrap_or("none"),
                                rep.restored_files.len(),
                                rep.removed_files.len()
                            );
                        }
                        ExitCode::SUCCESS
                    }
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        ExitCode::FAILURE
                    }
                };
            }
            let dry_run = has_flag(args, "--dry-run");
            let mode = match flag_value(args, "--mode") {
                Some(raw) => match sifony_core::hub::SyncMode::parse(&raw) {
                    Ok(m) => m,
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        return ExitCode::FAILURE;
                    }
                },
                None => sifony_core::hub::SyncMode::Copy,
            };
            let policy = match flag_value(args, "--on-conflict") {
                Some(raw) => match sifony_core::hub::ConflictPolicy::parse(&raw) {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        return ExitCode::FAILURE;
                    }
                },
                None => sifony_core::hub::ConflictPolicy::Skip,
            };
            match sifony_core::hub::sync_to_agents(
                None,
                agent.as_deref(),
                mode,
                policy,
                dry_run,
                true,
            ) {
                Ok(report) => {
                    if as_json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&report).unwrap_or_default()
                        );
                    } else {
                        println!(
                            "[sifony] sync{}: skills={} plugins={} skipped_conflicts={}",
                            if dry_run { " (dry-run)" } else { "" },
                            report.synced_skills.len(),
                            report.synced_plugins.len(),
                            report.skipped_conflicts.len()
                        );
                        if !report.missing_env.is_empty() {
                            println!(
                                "[sifony] missing env vars: {}",
                                report.missing_env.join(", ")
                            );
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("[sifony] ERROR: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "backup" => {
            let include_logs = has_flag(args, "--include-logs");
            let out_path = flag_value(args, "--out")
                .map(std::path::PathBuf::from)
                .unwrap_or_else(|| {
                    std::path::PathBuf::from(format!(
                        "sifony-backup-{}.tar.gz",
                        sifony_core::now_unix()
                    ))
                });
            match sifony_core::backup::create_backup(None, &out_path, include_logs) {
                Ok(sum) => {
                    if as_json {
                        println!("{}", serde_json::to_string_pretty(&sum).unwrap_or_default());
                    } else {
                        println!(
                            "[sifony] backup saved: {} ({} files)",
                            sum.archive_path, sum.files_count
                        );
                        if !sum.required_env.is_empty() {
                            println!(
                                "[sifony] required env vars on restore: {}",
                                sum.required_env.join(", ")
                            );
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("[sifony] ERROR: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        "restore" => {
            let mut archive: Option<&str> = None;
            let mut skip_next = false;
            for a in args {
                if skip_next {
                    skip_next = false;
                    continue;
                }
                if a == "--on-conflict" {
                    skip_next = true;
                    continue;
                }
                if a.starts_with('-') {
                    continue;
                }
                archive = Some(a.as_str());
                break;
            }
            let Some(archive) = archive else {
                eprintln!("[sifony] ERROR: usage: sifony restore <archive.tar.gz> [--dry-run]");
                return ExitCode::FAILURE;
            };
            let dry_run = has_flag(args, "--dry-run");
            let yes = has_flag(args, "--yes");
            let policy = match flag_value(args, "--on-conflict") {
                Some(raw) => match sifony_core::hub::ConflictPolicy::parse(&raw) {
                    Ok(p) => p,
                    Err(e) => {
                        eprintln!("[sifony] ERROR: {e}");
                        return ExitCode::FAILURE;
                    }
                },
                None => sifony_core::hub::ConflictPolicy::Skip,
            };
            if !dry_run
                && prompt::is_interactive(yes)
                && !prompt::confirm(&format!("Restore {archive} into ~/.sifony/?"), true)
            {
                println!("[sifony] cancelled");
                return ExitCode::SUCCESS;
            }
            match sifony_core::backup::restore_backup(None, Path::new(archive), policy, dry_run) {
                Ok(report) => {
                    if as_json {
                        println!(
                            "{}",
                            serde_json::to_string_pretty(&report).unwrap_or_default()
                        );
                    } else {
                        println!(
                            "[sifony] restore{}: restored={} skipped={}",
                            if dry_run { " (dry-run)" } else { "" },
                            report.restored_files.len(),
                            report.skipped_files.len()
                        );
                        if !report.missing_env.is_empty() {
                            println!(
                                "[sifony] set missing env vars: {}",
                                report.missing_env.join(", ")
                            );
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("[sifony] ERROR: {e}");
                    ExitCode::FAILURE
                }
            }
        }
        other => {
            eprintln!("[sifony] ERROR: unknown command '{other}' (run: sifony help)");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::read_bounded_bytes;

    #[test]
    fn read_bounded_bytes_allows_exact_limit_and_rejects_overflow() {
        let ok = read_bounded_bytes(&b"abcd"[..], 4).expect("exact limit should succeed");
        assert_eq!(ok, b"abcd");
        assert!(read_bounded_bytes(&b"abcde"[..], 4).is_err());
    }
}
