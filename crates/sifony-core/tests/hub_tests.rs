use std::fs::{self, File};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use flate2::write::GzEncoder;
use flate2::Compression;
use serde_json::{json, Value};
use sifony_core::agents::{
    detect_agents, load_agents_store, set_agent_managed, validate_safe_name,
};
use sifony_core::backup::{create_backup, restore_backup};
use sifony_core::hub::{
    migrate_from_agents, rollback_last_sync, sanitize_mcp_entry, sync_to_agents, ConflictPolicy,
    SyncMode,
};
use tar::{Builder, Header};

fn temp_home(label: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir = std::env::temp_dir().join(format!(
        "sifony_hub_test_{label}_{}_{id}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp home");
    dir
}

#[test]
fn test_validate_safe_name() {
    assert!(validate_safe_name("my-skill_1.0").is_ok());
    assert!(validate_safe_name("").is_err());
    assert!(validate_safe_name("../evil").is_err());
    assert!(validate_safe_name(".hidden").is_err());
    assert!(validate_safe_name("a/b").is_err());
}

#[test]
fn test_sanitize_mcp_entry_strips_secrets() {
    let raw = json!({
        "command": "npx",
        "args": ["-y", "server", "--api-key", "supersecretvalue", "--token=tok12345", "sk-1234567890abcdefghijklmnop"],
        "env": {
            "API_KEY": "live-secret",
            "PLAIN_FLAG": "true",
            "EXISTING_REF": "${ALREADY_SET}"
        },
        "headers": {
            "Authorization": "Bearer secretbearervalue1234567890"
        }
    });
    let (manifest, redacted) = sanitize_mcp_entry("demo", &raw, "claude-code");
    assert!(
        redacted >= 4,
        "expected >=4 redacted secrets, got {redacted}"
    );
    assert_eq!(
        manifest.env.get("PLAIN_FLAG").map(String::as_str),
        Some("true")
    );
    assert_eq!(
        manifest.env.get("EXISTING_REF").map(String::as_str),
        Some("${ALREADY_SET}")
    );
    assert!(manifest.env.get("API_KEY").unwrap().starts_with("${"));
    assert!(manifest
        .headers
        .get("Authorization")
        .unwrap()
        .starts_with("${"));
    assert!(manifest.required_env.contains(&"API_KEY".to_string()));
    assert!(manifest.required_env.contains(&"ALREADY_SET".to_string()));
    assert!(!manifest.args.iter().any(|a| a.contains("supersecretvalue")));
}

#[test]
fn test_compat_empty_0_1_home() {
    let home = temp_home("compat");
    let store = load_agents_store(Some(&home));
    assert_eq!(store.schema_v, 2);
    assert!(store.agents.is_empty());
    let agents = detect_agents(Some(&home), false);
    assert_eq!(agents.len(), 6);
    assert!(agents.iter().all(|a| !a.detected));
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn test_migrate_sync_and_rollback_roundtrip() {
    let home = temp_home("roundtrip");
    // Seed Antigravity skill + MCP server + self entry
    let skill_dir = home.join(".gemini/antigravity/skills/hello");
    fs::create_dir_all(&skill_dir).unwrap();
    fs::write(skill_dir.join("SKILL.md"), "# Hello Skill\n").unwrap();

    let agy_mcp = home.join(".gemini/config/mcp_config.json");
    fs::create_dir_all(agy_mcp.parent().unwrap()).unwrap();
    fs::write(
        &agy_mcp,
        serde_json::to_string_pretty(&json!({
            "mcpServers": {
                "sifony": { "command": "sifony", "args": ["mcp"] },
                "github": {
                    "command": "npx",
                    "args": ["-y", "@modelcontextprotocol/server-github"],
                    "env": { "GITHUB_TOKEN": "ghp_1234567890123456789012345" }
                }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    // Seed Claude Code dir so we can sync to it
    let claude_dir = home.join(".claude");
    fs::create_dir_all(&claude_dir).unwrap();

    let mig = migrate_from_agents(Some(&home), None, false, ConflictPolicy::Skip, false).unwrap();
    assert_eq!(mig.imported_skills, vec!["hello"]);
    assert_eq!(mig.imported_plugins, vec!["github"]);
    assert_eq!(mig.redacted_secrets, 1);

    // Dedupe on second migrate
    let mig2 = migrate_from_agents(Some(&home), None, false, ConflictPolicy::Skip, false).unwrap();
    assert!(mig2.imported_skills.is_empty());
    assert!(mig2.imported_plugins.is_empty());
    assert_eq!(mig2.skipped_items.len(), 2);

    // Enable github & hello for claude-code and sync
    let mut store = load_agents_store(Some(&home));
    let claude_rec = store.agents.entry("claude-code".to_string()).or_default();
    claude_rec.enabled_skills = vec!["hello".to_string()];
    claude_rec.enabled_plugins = vec!["github".to_string()];
    sifony_core::agents::save_agents_store(&store, Some(&home)).unwrap();

    let sync = sync_to_agents(
        Some(&home),
        Some("claude-code"),
        SyncMode::Copy,
        ConflictPolicy::Overwrite,
        false,
        false,
    )
    .unwrap();
    assert_eq!(sync.synced_skills, vec!["claude-code:hello"]);
    assert_eq!(sync.synced_plugins, vec!["claude-code:github"]);
    assert!(sync.snapshot_id.is_some());
    assert!(home.join(".claude/skills/hello/SKILL.md").is_file());
    let claude_mcp: Value =
        serde_json::from_str(&fs::read_to_string(home.join(".claude.json")).unwrap()).unwrap();
    assert_eq!(
        claude_mcp["mcpServers"]["github"]["env"]["GITHUB_TOKEN"],
        "${GITHUB_TOKEN}"
    );

    // Rollback deletes newly created files
    let rb = rollback_last_sync(Some(&home), None).unwrap();
    assert_eq!(rb.snapshot_id, sync.snapshot_id);
    assert!(!home.join(".claude/skills/hello/SKILL.md").exists());
    assert!(!home.join(".claude.json").exists());

    // Link mode rollback must remove the symlink without deleting canonical skill
    let sync_link = sync_to_agents(
        Some(&home),
        Some("claude-code"),
        SyncMode::Link,
        ConflictPolicy::Overwrite,
        false,
        false,
    )
    .unwrap();
    assert_eq!(sync_link.synced_skills, vec!["claude-code:hello"]);
    let rb_link = rollback_last_sync(Some(&home), None).unwrap();
    assert_eq!(rb_link.snapshot_id, sync_link.snapshot_id);
    assert!(
        home.join(".sifony/skills/hello/SKILL.md").is_file(),
        "rollback deleted canonical skill through symlink!"
    );
    assert!(home
        .join(".claude/skills/hello")
        .symlink_metadata()
        .is_err());

    // Toggle management
    set_agent_managed("claude-code", false, Some(&home)).unwrap();
    assert!(!load_agents_store(Some(&home)).agents["claude-code"].managed);

    let _ = fs::remove_dir_all(&home);
}

#[test]
fn test_backup_restore_and_traversal_rejection() {
    let home = temp_home("backup_src");
    let dst_home = temp_home("backup_dst");
    let install_dir = home.join(".sifony");
    fs::create_dir_all(install_dir.join("plugins")).unwrap();
    fs::create_dir_all(install_dir.join("logs")).unwrap();
    fs::write(
        install_dir.join("config.json"),
        "{\"schema_v\":1,\"token\":\"sk-1234567890abcdefghijklmnop\"}\n",
    )
    .unwrap();
    fs::write(
        install_dir.join("plugins/demo.json"),
        serde_json::to_string_pretty(&json!({
            "schema_v": 2,
            "name": "demo",
            "kind": "mcp",
            "command": "npx",
            "required_env": ["SIFONY_TEST_MISSING_ENV_XYZ"]
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(install_dir.join("logs/2026-12-29.jsonl"), "{}\n").unwrap();
    fs::write(
        install_dir.join("agents.json"),
        serde_json::to_string_pretty(&json!({
            "schema_v": 2,
            "agents": {
                "antigravity": {
                    "detected": true,
                    "managed": true,
                    "config_paths": ["~/.gemini/config/mcp_config.json"],
                    "enabled_plugins": ["demo"],
                    "last_sync": 12345,
                    "synced_hashes": { "a": "sha256:abc" }
                }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    let archive = home.join("backup.tar.gz");
    let sum = create_backup(Some(&home), &archive, false).unwrap();
    assert_eq!(sum.required_env, vec!["SIFONY_TEST_MISSING_ENV_XYZ"]);
    assert!(archive.is_file());

    let rep = restore_backup(Some(&dst_home), &archive, ConflictPolicy::Skip, false).unwrap();
    assert!(rep
        .restored_files
        .contains(&"plugins/demo.json".to_string()));
    assert!(!rep.restored_files.iter().any(|f| f.starts_with("logs/")));
    assert_eq!(rep.missing_env, vec!["SIFONY_TEST_MISSING_ENV_XYZ"]);

    // Machine-specific fields reset on restore
    let restored_store = load_agents_store(Some(&dst_home));
    let agy = &restored_store.agents["antigravity"];
    assert!(!agy.detected);
    assert!(agy.config_paths.is_empty());
    assert!(agy.last_sync.is_none());
    assert!(agy.synced_hashes.is_empty());

    // Secret in config.json was redacted
    let restored_cfg = fs::read_to_string(dst_home.join(".sifony/config.json")).unwrap();
    assert!(!restored_cfg.contains("sk-1234567890abcdefghijklmnop"));

    // Craft malicious tar with raw `../escape.txt` path bypassing Builder's check
    let evil = home.join("evil.tar.gz");
    {
        let fh = File::create(&evil).unwrap();
        let enc = GzEncoder::new(fh, Compression::default());
        let mut builder = Builder::new(enc);
        let data = b"pwned";
        let mut header = Header::new_gnu();
        let raw_name = b"../escape.txt";
        header.as_gnu_mut().unwrap().name[..raw_name.len()].copy_from_slice(raw_name);
        header.set_size(data.len() as u64);
        header.set_mode(0o600);
        header.set_cksum();
        builder.append(&header, &data[..]).unwrap();
        builder.into_inner().unwrap().finish().unwrap();
    }
    let err = restore_backup(Some(&dst_home), &evil, ConflictPolicy::Overwrite, false)
        .expect_err("must reject path traversal");
    assert!(err.contains("unsafe"), "unexpected error: {err}");

    let _ = fs::remove_dir_all(&home);
    let _ = fs::remove_dir_all(&dst_home);
}

#[test]
fn test_corrupt_agents_json_not_wiped() {
    let home = temp_home("corrupt_agents");
    let path = home.join(".sifony/agents.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "{not valid json").unwrap();
    let err = set_agent_managed("claude-code", false, Some(&home)).expect_err("must fail");
    assert!(err.contains("corrupt"));
    assert_eq!(fs::read_to_string(&path).unwrap(), "{not valid json");
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn test_link_overwrite_existing_dir_and_rollback_restores() {
    let home = temp_home("link_overwrite");
    let canon = home.join(".sifony/skills/demo");
    fs::create_dir_all(&canon).unwrap();
    fs::write(canon.join("SKILL.md"), "# Canonical\n").unwrap();

    let agent_skill = home.join(".claude/skills/demo");
    fs::create_dir_all(&agent_skill).unwrap();
    fs::write(agent_skill.join("SKILL.md"), "# Original Agent Copy\n").unwrap();
    fs::write(agent_skill.join("helper.txt"), "keep me").unwrap();

    let mut store = load_agents_store(Some(&home));
    store
        .agents
        .entry("claude-code".to_string())
        .or_default()
        .enabled_skills = vec!["demo".to_string()];
    sifony_core::agents::save_agents_store(&store, Some(&home)).unwrap();

    sync_to_agents(
        Some(&home),
        Some("claude-code"),
        SyncMode::Link,
        ConflictPolicy::Overwrite,
        false,
        false,
    )
    .unwrap();
    assert!(agent_skill
        .symlink_metadata()
        .unwrap()
        .file_type()
        .is_symlink());

    rollback_last_sync(Some(&home), None).unwrap();
    assert!(!agent_skill
        .symlink_metadata()
        .unwrap()
        .file_type()
        .is_symlink());
    assert_eq!(
        fs::read_to_string(agent_skill.join("SKILL.md")).unwrap(),
        "# Original Agent Copy\n"
    );
    assert_eq!(
        fs::read_to_string(agent_skill.join("helper.txt")).unwrap(),
        "keep me"
    );
    assert!(canon.join("SKILL.md").is_file());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn test_first_time_mcp_sync_merges_under_skip() {
    let home = temp_home("first_mcp_merge");
    let claude_mcp = home.join(".claude.json");
    fs::create_dir_all(home.join(".claude")).unwrap();
    fs::create_dir_all(home.join(".sifony/plugins")).unwrap();
    fs::write(
        &claude_mcp,
        serde_json::to_string_pretty(&json!({
            "mcpServers": { "existing": { "command": "node", "args": ["a.js"] } }
        }))
        .unwrap(),
    )
    .unwrap();
    fs::write(
        home.join(".sifony/plugins/added.json"),
        serde_json::to_string_pretty(&json!({
            "schema_v": 2,
            "name": "added",
            "kind": "mcp",
            "command": "npx",
            "args": ["-y", "added-mcp"]
        }))
        .unwrap(),
    )
    .unwrap();
    let mut store = load_agents_store(Some(&home));
    store
        .agents
        .entry("claude-code".to_string())
        .or_default()
        .enabled_plugins = vec!["added".to_string()];
    sifony_core::agents::save_agents_store(&store, Some(&home)).unwrap();

    let rep = sync_to_agents(
        Some(&home),
        Some("claude-code"),
        SyncMode::Copy,
        ConflictPolicy::Skip,
        false,
        false,
    )
    .unwrap();
    assert_eq!(rep.synced_plugins, vec!["claude-code:added"]);
    let merged: Value = serde_json::from_str(&fs::read_to_string(&claude_mcp).unwrap()).unwrap();
    assert!(merged["mcpServers"]["existing"].is_object());
    assert!(merged["mcpServers"]["added"].is_object());
    let _ = fs::remove_dir_all(&home);
}

#[test]
fn test_url_and_script_secret_redaction_and_conflict_backup_dir() {
    let (manifest, redacted) = sanitize_mcp_entry(
        "remote",
        &json!({ "url": "https://api.example.com/mcp?api_key=supersecret123" }),
        "claude-code",
    );
    assert_eq!(redacted, 1);
    assert!(!manifest.url.unwrap().contains("supersecret123"));

    let (m2, r2) = sanitize_mcp_entry(
        "dollar",
        &json!({ "env": { "PASS": "$uperS3cr3t!123" } }),
        "claude-code",
    );
    assert_eq!(r2, 0);
    assert_eq!(
        m2.env.get("PASS").map(String::as_str),
        Some("$uperS3cr3t!123")
    );

    let home = temp_home("backup_scripts");
    let dst = temp_home("backup_scripts_dst");
    let skill_dir = home.join(".sifony/skills/s1");
    fs::create_dir_all(&skill_dir).unwrap();
    fs::write(skill_dir.join("SKILL.md"), "# S1\n").unwrap();
    fs::write(
        skill_dir.join("run.sh"),
        "API_KEY=live_secret_value_12345\n",
    )
    .unwrap();
    fs::write(
        home.join(".sifony/config.json"),
        "{\"schema_v\":1,\"api_key\":\"live_json_secret_999\"}\n",
    )
    .unwrap();
    let archive = home.join("b.tar.gz");
    create_backup(Some(&home), &archive, false).unwrap();
    restore_backup(Some(&dst), &archive, ConflictPolicy::Overwrite, false).unwrap();
    assert!(!fs::read_to_string(dst.join(".sifony/skills/s1/run.sh"))
        .unwrap()
        .contains("live_secret_value_12345"));
    assert!(!fs::read_to_string(dst.join(".sifony/config.json"))
        .unwrap()
        .contains("live_json_secret_999"));

    // Conflict backup goes under snapshots/conflicts/, not beside live SKILL.md
    let src2 = temp_home("conflict_src");
    fs::create_dir_all(src2.join(".gemini/antigravity/skills/s1")).unwrap();
    fs::write(
        src2.join(".gemini/antigravity/skills/s1/SKILL.md"),
        "# Updated\n",
    )
    .unwrap();
    fs::create_dir_all(src2.join(".sifony/skills/s1")).unwrap();
    fs::write(src2.join(".sifony/skills/s1/SKILL.md"), "# Old\n").unwrap();
    migrate_from_agents(Some(&src2), None, false, ConflictPolicy::Backup, false).unwrap();
    let live_entries: Vec<_> = fs::read_dir(src2.join(".sifony/skills"))
        .unwrap()
        .flatten()
        .map(|e| e.file_name().to_string_lossy().to_string())
        .collect();
    assert_eq!(live_entries, vec!["s1"]);
    assert!(src2.join(".sifony/snapshots/conflicts").is_dir());

    let _ = fs::remove_dir_all(&home);
    let _ = fs::remove_dir_all(&dst);
    let _ = fs::remove_dir_all(&src2);
}

#[test]
fn test_list_unified_items() {
    let home = temp_home("list_unified");
    // Managed skill in ~/.sifony/skills
    fs::create_dir_all(home.join(".sifony/skills/managed-one")).unwrap();
    fs::write(home.join(".sifony/skills/managed-one/SKILL.md"), "# M\n").unwrap();
    // Unmanaged skill only in ~/.claude/skills
    fs::create_dir_all(home.join(".claude/skills/local-only")).unwrap();
    fs::write(home.join(".claude/skills/local-only/SKILL.md"), "# L\n").unwrap();
    // Unmanaged MCP in ~/.claude.json + sifony self entry (must be skipped)
    fs::write(
        home.join(".claude.json"),
        serde_json::to_string(&json!({
            "mcpServers": {
                "sifony": { "command": "sifony", "args": ["mcp"] },
                "ext-mcp": { "command": "npx", "args": ["-y", "ext"] }
            }
        }))
        .unwrap(),
    )
    .unwrap();

    // Native plugin (unsupported) in ~/.hermes/plugins
    fs::create_dir_all(home.join(".hermes/plugins/my-native")).unwrap();
    // Standing instruction rule in ~/.claude/CLAUDE.md
    fs::write(home.join(".claude/CLAUDE.md"), "# Rules\n").unwrap();
    // Canonical prompt in ~/.sifony/prompts/review.md
    fs::create_dir_all(home.join(".sifony/prompts")).unwrap();
    fs::write(home.join(".sifony/prompts/review.md"), "# Review\n").unwrap();

    let items = sifony_core::hub::list_unified_items(Some(&home), false);
    assert_eq!(items.len(), 6);
    let m = items.iter().find(|i| i.name == "managed-one").unwrap();
    assert_eq!(m.status, "managed");
    assert!(m.managed);
    let l = items.iter().find(|i| i.name == "local-only").unwrap();
    assert_eq!(l.status, "local");
    assert!(!l.managed);
    assert_eq!(l.found_in, vec!["claude-code"]);
    let p = items.iter().find(|i| i.name == "ext-mcp").unwrap();
    assert_eq!(p.status, "local");
    assert_eq!(p.kind, "plugin");
    let n = items.iter().find(|i| i.name == "my-native").unwrap();
    assert_eq!(n.status, "unsupported");
    assert_eq!(n.kind, "native");
    let r = items.iter().find(|i| i.name == "CLAUDE").unwrap();
    assert_eq!(r.status, "local");
    assert_eq!(r.kind, "rule");
    let pr = items.iter().find(|i| i.name == "review").unwrap();
    assert_eq!(pr.status, "managed");
    assert_eq!(pr.kind, "prompt");

    let _ = fs::remove_dir_all(&home);
}
