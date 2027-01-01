//! Agent registry, detection, and `agents.json` (`schema_v: 2`) persistence.

use std::collections::BTreeMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::{atomic_write, default_install_dir, home_dir, sha256_hex};

pub const HUB_SCHEMA_VERSION: u32 = 2;
pub const MAX_NAME_LEN: usize = 64;

#[derive(Debug, Clone, Copy)]
pub struct AgentSpec {
    pub id: &'static str,
    pub display_name: &'static str,
    pub detect_cmds: &'static [&'static str],
    pub detect_dirs: &'static [&'static str],
    pub mcp_config_path: Option<&'static str>,
    pub mcp_root_key: &'static str,
    pub skills_dir: Option<&'static str>,
    pub rules_file: Option<&'static str>,
    pub prompts_dir: Option<&'static str>,
    pub native_plugins_dir: Option<&'static str>,
}

/// Declarative Wave-1 agent table. Adding Cursor/Windsurf/Copilot is a single entry.
pub const AGENT_SPECS: &[AgentSpec] = &[
    AgentSpec {
        id: "antigravity",
        display_name: "Antigravity",
        detect_cmds: &["antigravity"],
        detect_dirs: &[".gemini/antigravity", ".antigravity-ide"],
        mcp_config_path: Some(".gemini/config/mcp_config.json"),
        mcp_root_key: "mcpServers",
        skills_dir: Some(".gemini/config/skills"),
        rules_file: Some(".gemini/GEMINI.md"),
        prompts_dir: None,
        native_plugins_dir: Some(".antigravity-ide/extensions"),
    },
    AgentSpec {
        id: "vscode",
        display_name: "VS Code",
        detect_cmds: &["code"],
        detect_dirs: &[".vscode"],
        mcp_config_path: Some(".vscode/mcp.json"),
        mcp_root_key: "servers",
        skills_dir: None,
        rules_file: None,
        prompts_dir: None,
        native_plugins_dir: Some(".vscode/extensions"),
    },
    AgentSpec {
        id: "claude-code",
        display_name: "Claude",
        detect_cmds: &["claude", "claude-code"],
        detect_dirs: &[".claude"],
        mcp_config_path: Some(".claude.json"),
        mcp_root_key: "mcpServers",
        skills_dir: Some(".claude/skills"),
        rules_file: Some(".claude/CLAUDE.md"),
        prompts_dir: Some(".claude/commands"),
        native_plugins_dir: None,
    },
    AgentSpec {
        id: "codex",
        display_name: "Codex",
        detect_cmds: &["codex"],
        detect_dirs: &[".codex"],
        mcp_config_path: Some(".codex/mcp.json"),
        mcp_root_key: "mcpServers",
        skills_dir: Some(".codex/skills"),
        rules_file: Some(".codex/AGENTS.md"),
        prompts_dir: Some(".codex/prompts"),
        native_plugins_dir: None,
    },
    AgentSpec {
        id: "hermes",
        display_name: "Hermes",
        detect_cmds: &["hermes"],
        detect_dirs: &[".hermes"],
        mcp_config_path: None,
        mcp_root_key: "mcpServers",
        skills_dir: Some(".hermes/skills"),
        rules_file: Some(".hermes/AGENTS.md"),
        prompts_dir: None,
        native_plugins_dir: Some(".hermes/plugins"),
    },
    AgentSpec {
        id: "openclaw",
        display_name: "OpenClaw",
        detect_cmds: &["openclaw"],
        detect_dirs: &[".openclaw"],
        mcp_config_path: Some(".openclaw/mcp.json"),
        mcp_root_key: "mcpServers",
        skills_dir: Some(".openclaw/skills"),
        rules_file: Some(".openclaw/AGENTS.md"),
        prompts_dir: None,
        native_plugins_dir: None,
    },
    AgentSpec {
        id: "opencode",
        display_name: "OpenCode",
        detect_cmds: &["opencode"],
        detect_dirs: &[".local/share/opencode", ".opencode", ".config/opencode"],
        mcp_config_path: Some(".config/opencode/opencode.json"),
        mcp_root_key: "mcp",
        skills_dir: Some(".config/opencode/skills"),
        rules_file: Some(".config/opencode/AGENTS.md"),
        prompts_dir: Some(".config/opencode/commands"),
        native_plugins_dir: None,
    },
    AgentSpec {
        id: "grok",
        display_name: "Grok",
        detect_cmds: &["grok", "grok-cli"],
        detect_dirs: &[".grok", ".config/grok"],
        mcp_config_path: Some(".grok/mcp.json"),
        mcp_root_key: "mcpServers",
        skills_dir: Some(".grok/skills"),
        rules_file: Some(".grok/AGENTS.md"),
        prompts_dir: Some(".grok/commands"),
        native_plugins_dir: None,
    },
];

pub fn find_agent_spec(id: &str) -> Option<&'static AgentSpec> {
    AGENT_SPECS.iter().find(|s| s.id == id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentRecord {
    #[serde(default)]
    pub detected: bool,
    #[serde(default = "default_true")]
    pub managed: bool,
    #[serde(default)]
    pub config_paths: Vec<String>,
    #[serde(default)]
    pub enabled_skills: Vec<String>,
    #[serde(default)]
    pub enabled_plugins: Vec<String>,
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub last_sync: Option<i64>,
    #[serde(default)]
    pub synced_hashes: BTreeMap<String, String>,
}

fn default_true() -> bool {
    true
}

fn default_mode() -> String {
    "copy".to_string()
}

impl Default for AgentRecord {
    fn default() -> Self {
        Self {
            detected: false,
            managed: true,
            config_paths: Vec::new(),
            enabled_skills: Vec::new(),
            enabled_plugins: Vec::new(),
            mode: default_mode(),
            last_sync: None,
            synced_hashes: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AgentsStore {
    #[serde(default = "default_hub_schema_v")]
    pub schema_v: u32,
    #[serde(default)]
    pub agents: BTreeMap<String, AgentRecord>,
}

fn default_hub_schema_v() -> u32 {
    HUB_SCHEMA_VERSION
}

impl Default for AgentsStore {
    fn default() -> Self {
        Self {
            schema_v: HUB_SCHEMA_VERSION,
            agents: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DetectedAgent {
    pub id: String,
    pub display_name: String,
    pub detected: bool,
    pub managed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plugin_enabled: Option<bool>,
    pub config_paths: Vec<String>,
    pub enabled_skills: usize,
    pub enabled_plugins: usize,
    pub mode: String,
    pub sync_status: String,
    pub last_sync: Option<i64>,
}

pub fn agents_path(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("agents.json")
}

pub fn skills_dir(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("skills")
}

pub fn plugins_dir(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("plugins")
}

pub fn rules_dir(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("rules")
}

pub fn prompts_dir(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("prompts")
}

pub fn snapshots_dir(home: Option<&Path>) -> PathBuf {
    default_install_dir(home).join("snapshots")
}

/// Validates a skill, plugin, or agent identifier against traversal and invalid characters.
pub fn validate_safe_name(name: &str) -> Result<String, String> {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_NAME_LEN {
        return Err(format!("invalid name length: '{trimmed}'"));
    }
    if trimmed.starts_with('.') || trimmed.contains("..") {
        return Err(format!("invalid name: '{trimmed}'"));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(format!("invalid character in name: '{trimmed}'"));
    }
    Ok(trimmed.to_string())
}

pub fn try_load_agents_store(home: Option<&Path>) -> Result<AgentsStore, String> {
    let path = agents_path(home);
    let raw = match fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(AgentsStore::default()),
        Err(e) => return Err(format!("failed to read {}: {e}", path.display())),
    };
    serde_json::from_str::<AgentsStore>(&raw)
        .map_err(|e| format!("corrupt {}: {e}", path.display()))
}

pub fn load_agents_store(home: Option<&Path>) -> AgentsStore {
    try_load_agents_store(home).unwrap_or_default()
}

pub fn save_agents_store(store: &AgentsStore, home: Option<&Path>) -> Result<PathBuf, String> {
    let path = agents_path(home);
    let mut normalized = store.clone();
    normalized.schema_v = HUB_SCHEMA_VERSION;
    let body = serde_json::to_string_pretty(&normalized).map_err(|e| e.to_string())?;
    atomic_write(&path, &format!("{body}\n")).map_err(|e| e.to_string())?;
    Ok(path)
}

pub(crate) fn command_in_path(cmd: &str) -> bool {
    let Some(path_var) = env::var_os("PATH") else {
        return false;
    };
    for dir in env::split_paths(&path_var) {
        let candidate = dir.join(cmd);
        if candidate.is_file() {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if let Ok(meta) = fs::metadata(&candidate) {
                    if meta.permissions().mode() & 0o111 != 0 {
                        return true;
                    }
                }
            }
            #[cfg(not(unix))]
            return true;
        }
        #[cfg(windows)]
        {
            let pathext = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_string());
            for ext in pathext.split(';') {
                let ext = ext.trim();
                if !ext.is_empty() && dir.join(format!("{cmd}{ext}")).is_file() {
                    return true;
                }
            }
        }
    }
    false
}

pub fn file_sha256_tag(path: &Path) -> Option<String> {
    let bytes = fs::read(path).ok()?;
    Some(format!("sha256:{}", sha256_hex(&bytes)))
}

fn compute_sync_status(rec: &AgentRecord, home_root: &Path) -> &'static str {
    if rec.last_sync.is_none() || rec.synced_hashes.is_empty() {
        return "never";
    }
    for (rel_path, expected_hash) in &rec.synced_hashes {
        let full = home_root.join(rel_path);
        match file_sha256_tag(&full) {
            Some(actual) if &actual == expected_hash => {}
            _ => return "drift",
        }
    }
    "synced"
}

fn hermes_plugin_enabled(home: &Path) -> Option<bool> {
    let plugin_dir = home.join(".hermes/plugins/sifony");
    if !plugin_dir.is_dir() {
        return None;
    }
    let cfg = fs::read_to_string(home.join(".hermes/config.yaml")).ok()?;
    let mut in_plugins = false;
    let mut in_disabled = false;
    let mut plugins_indent = 0usize;
    let mut disabled_indent = 0usize;
    for raw in cfg.lines() {
        let trimmed = raw.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = raw.len() - raw.trim_start().len();
        if in_plugins && indent <= plugins_indent && !trimmed.starts_with('-') {
            in_plugins = false;
            in_disabled = false;
        }
        if in_disabled && indent <= disabled_indent && !trimmed.starts_with('-') {
            in_disabled = false;
        }
        if !in_plugins {
            if trimmed == "plugins:" {
                in_plugins = true;
                plugins_indent = indent;
            }
            continue;
        }
        if !in_disabled {
            if let Some(rest) = trimmed.strip_prefix("disabled:") {
                let inline = rest.trim();
                if inline.starts_with('[') && inline.ends_with(']') {
                    let inner = &inline[1..inline.len() - 1];
                    for part in inner.split(',') {
                        let name = part.trim().trim_matches('"').trim_matches('\'');
                        if name == "sifony" {
                            return Some(false);
                        }
                    }
                    continue;
                }
                if inline.is_empty() {
                    in_disabled = true;
                    disabled_indent = indent;
                }
            }
            continue;
        }
        if let Some(item) = trimmed.strip_prefix('-') {
            let name = item.trim().trim_matches('"').trim_matches('\'');
            if name == "sifony" {
                return Some(false);
            }
        }
    }
    Some(true)
}

pub fn detect_agents(home: Option<&Path>, check_path_env: bool) -> Vec<DetectedAgent> {
    let root = home_dir(home);
    let store = load_agents_store(home);
    let mut out = Vec::with_capacity(AGENT_SPECS.len());

    for spec in AGENT_SPECS {
        let mut config_paths = Vec::new();
        let mut dir_found = false;

        for rel in spec.detect_dirs {
            let p = root.join(rel);
            if p.exists() {
                dir_found = true;
            }
        }
        if let Some(mcp_rel) = spec.mcp_config_path {
            let p = root.join(mcp_rel);
            if p.exists() {
                dir_found = true;
                config_paths.push(format!("~/{mcp_rel}"));
            }
        }
        if let Some(skill_rel) = spec.skills_dir {
            let p = root.join(skill_rel);
            if p.exists() {
                dir_found = true;
                config_paths.push(format!("~/{skill_rel}"));
            }
        }
        let cmd_found = check_path_env && spec.detect_cmds.iter().any(|c| command_in_path(c));
        let detected = dir_found || cmd_found;

        let rec = store.agents.get(spec.id);
        let (managed, enabled_skills, enabled_plugins, mode, sync_status, last_sync) = match rec {
            Some(r) => (
                r.managed,
                r.enabled_skills.len(),
                r.enabled_plugins.len(),
                r.mode.clone(),
                compute_sync_status(r, &root).to_string(),
                r.last_sync,
            ),
            None => (true, 0, 0, "copy".to_string(), "never".to_string(), None),
        };

        let plugin_enabled = if spec.id == "hermes" {
            hermes_plugin_enabled(&root)
        } else {
            None
        };

        out.push(DetectedAgent {
            id: spec.id.to_string(),
            display_name: spec.display_name.to_string(),
            detected,
            managed,
            plugin_enabled,
            config_paths,
            enabled_skills,
            enabled_plugins,
            mode,
            sync_status,
            last_sync,
        });
    }
    out
}

/// Persists refreshed detection state while preserving user-managed fields.
pub fn refresh_agents_store(
    home: Option<&Path>,
    check_path_env: bool,
) -> Result<AgentsStore, String> {
    let mut store = try_load_agents_store(home)?;
    let detected = detect_agents(home, check_path_env);
    for d in detected {
        let entry = store.agents.entry(d.id).or_default();
        entry.detected = d.detected;
        entry.config_paths = d.config_paths;
    }
    save_agents_store(&store, home)?;
    Ok(store)
}

pub fn set_agent_managed(agent_id: &str, managed: bool, home: Option<&Path>) -> Result<(), String> {
    if find_agent_spec(agent_id).is_none() {
        return Err(format!("unknown agent: '{agent_id}'"));
    }
    let mut store = try_load_agents_store(home)?;
    let entry = store.agents.entry(agent_id.to_string()).or_default();
    entry.managed = managed;
    save_agents_store(&store, home)?;
    Ok(())
}
