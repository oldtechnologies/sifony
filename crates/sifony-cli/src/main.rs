//! `sifony` — Zero-token, <2 MB transient RSS CLI, hook, and MCP binary.

use std::env;
use std::fs;
use std::io::{self, BufRead, Read, Write};
use std::path::Path;
use std::process::ExitCode;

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

fn cmd_hook(args: &[String]) -> ExitCode {
    let host = args.first().map(|s| s.as_str()).unwrap_or("antigravity");
    let mut raw = String::new();
    if io::stdin().read_to_string(&mut raw).is_ok() {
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
    println!("  pin [TEXT] [--list] [--rm ID] Manage durable pinned memories");
    println!("  profile [KEY VALUE|--md]      Manage profile.jsonl / render profile.md");
    println!("  vault [list|allow|deny|reset] Manage scoped vault read/write grants");
    println!("  export [--format gz|md|...]   Export portable memory bundle");
    println!("  import PATH [--no-dedup]      Import JSON/JSONL/.gz bundle (deduped)");
    println!("  delete [filters] [--dry-run]  Delete matching events");
    println!("  compact [--keep-days 30]      Archive old logs to .jsonl.gz + summary");
    println!("  ignore [--init]               Show or initialize .sifonyignore");
    println!("  update [--check]              Show current version and upgrade commands");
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
            let Some(query) = args.iter().find(|a| !a.starts_with('-')).cloned() else {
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
                Some(&query),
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
            let text = args.iter().find(|a| !a.starts_with('-')).cloned();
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
            let pos: Vec<&String> = args.iter().filter(|a| !a.starts_with('-')).collect();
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
                    if let Ok(n) = normalize_vault(Some(vname)) {
                        policy.remove(&n);
                        let _ = save_vault_policy(&policy, None);
                        println!("[sifony] reset vault policy for '{n}'.");
                    }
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
                    let mode = flag_value(args, "--mode").unwrap_or_else(|| "both".to_string());
                    let Ok(n) = normalize_vault(Some(vname)) else {
                        eprintln!("[sifony] ERROR: invalid vault name '{vname}'");
                        return ExitCode::FAILURE;
                    };
                    let rule = policy.entry(n.clone()).or_default();
                    let h = host.trim().to_ascii_lowercase();
                    for m in if mode == "both" {
                        vec!["read", "write"]
                    } else {
                        vec![mode.as_str()]
                    } {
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
            let Some(src) = args.iter().find(|a| !a.starts_with('-')).cloned() else {
                eprintln!("[sifony] ERROR: import path required");
                return ExitCode::FAILURE;
            };
            let dedup = !has_flag(args, "--no-dedup");
            match import_events(
                Path::new(&src),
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
        "ignore" => {
            let p = ignore_path(None);
            if has_flag(args, "--init") && !p.is_file() {
                if let Some(parent) = p.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                let content = format!(
                    "# Sifony ignore patterns (one glob per line)\n{}\n",
                    DEFAULT_IGNORE_PATTERNS.join("\n")
                );
                let _ = fs::write(&p, content);
                println!("[sifony] initialized {}", p.display());
            } else {
                for pat in sifony_core::load_ignore_patterns(None) {
                    println!("{pat}");
                }
            }
            ExitCode::SUCCESS
        }
        other => {
            eprintln!("[sifony] ERROR: unknown command '{other}' (run: sifony help)");
            ExitCode::FAILURE
        }
    }
}
