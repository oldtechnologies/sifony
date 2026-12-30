//! Canonical hub operations: `migrate` (agents -> ~/.sifony/), `sync` (~/.sifony/ -> agents),
//! secret stripping for MCP manifests, and rolling pre-sync snapshots with `--rollback`.

use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::sync::OnceLock;

use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::agents::{
    detect_agents, file_sha256_tag, find_agent_spec, plugins_dir, prompts_dir, rules_dir,
    save_agents_store, skills_dir, snapshots_dir, try_load_agents_store, validate_safe_name,
    AgentRecord, AgentSpec, HUB_SCHEMA_VERSION,
};
use crate::{
    atomic_write, atomic_write_bytes, home_dir, is_ignored_target, now_unix, redact_secrets,
    sha256_hex,
};

pub const MAX_SNAPSHOTS: usize = 5;
const MAX_COPY_DEPTH: usize = 16;
const MAX_COPY_FILE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConflictPolicy {
    Skip,
    Backup,
    Overwrite,
}

impl ConflictPolicy {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "skip" => Ok(Self::Skip),
            "backup" => Ok(Self::Backup),
            "overwrite" => Ok(Self::Overwrite),
            other => Err(format!(
                "invalid conflict policy '{other}' (use skip, backup, or overwrite)"
            )),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncMode {
    Copy,
    Link,
}

impl SyncMode {
    pub fn parse(s: &str) -> Result<Self, String> {
        match s.trim().to_ascii_lowercase().as_str() {
            "copy" => Ok(Self::Copy),
            "link" => Ok(Self::Link),
            other => Err(format!("invalid sync mode '{other}' (use copy or link)")),
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Copy => "copy",
            Self::Link => "link",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PluginManifest {
    #[serde(default = "default_hub_schema_v")]
    pub schema_v: u32,
    pub name: String,
    #[serde(default = "default_mcp_kind")]
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub args: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub env: BTreeMap<String, String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub required_env: Vec<String>,
    #[serde(default)]
    pub source: String,
}

fn default_hub_schema_v() -> u32 {
    HUB_SCHEMA_VERSION
}

fn default_mcp_kind() -> String {
    "mcp".to_string()
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct MigrateReport {
    pub imported_skills: Vec<String>,
    pub imported_plugins: Vec<String>,
    pub skipped_items: Vec<String>,
    pub conflicts: Vec<String>,
    pub redacted_secrets: usize,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct SyncReport {
    pub synced_skills: Vec<String>,
    pub synced_plugins: Vec<String>,
    pub skipped_conflicts: Vec<String>,
    pub missing_env: Vec<String>,
    pub snapshot_id: Option<String>,
    pub dry_run: bool,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RollbackReport {
    pub snapshot_id: Option<String>,
    pub restored_files: Vec<String>,
    pub removed_files: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UnifiedItem {
    pub kind: String,
    pub name: String,
    pub status: String,
    pub managed: bool,
    pub enabled_agents: Vec<String>,
    pub found_in: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotEntry {
    target_rel: String,
    existed: bool,
    backup_file: Option<String>,
    agent: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct SnapshotManifest {
    schema_v: u32,
    id: String,
    created_at: i64,
    entries: Vec<SnapshotEntry>,
}

fn secret_key_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(api[_-]?key|token|secret|password|passwd|auth|bearer|credential|private[_-]?key)")
            .expect("valid secret key regex")
    })
}

fn secret_val_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(r"(?i)(?:sk-[A-Za-z0-9_-]{12,}|gh[pousr]_[A-Za-z0-9]{20,}|github_pat_[A-Za-z0-9_]{20,}|AIza[0-9A-Za-z\-_]{20,}|AKIA[0-9A-Z]{16}|xox[baprs]-[A-Za-z0-9-]{10,}|bearer\s+[A-Za-z0-9._-]{12,})")
            .expect("valid secret value regex")
    })
}

fn env_var_re() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"^\$[A-Za-z_][A-Za-z0-9_]*$").expect("valid env var regex"))
}

fn is_env_placeholder(val: &str) -> bool {
    let v = val.trim();
    (v.starts_with("${") && v.ends_with('}') && v.len() > 3) || env_var_re().is_match(v)
}

fn extract_env_ref(val: &str) -> Option<String> {
    let v = val.trim();
    if let Some(inner) = v.strip_prefix("${").and_then(|r| r.strip_suffix('}')) {
        if !inner.is_empty() && inner.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Some(inner.to_string());
        }
    }
    if let Some(inner) = v.strip_prefix('$') {
        if env_var_re().is_match(v) {
            return Some(inner.to_string());
        }
    }
    None
}

fn to_env_ident(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_uppercase());
        } else if !out.ends_with('_') && !out.is_empty() {
            out.push('_');
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty() {
        "SECRET".to_string()
    } else {
        out
    }
}

/// Converts a raw MCP server JSON entry into a portable, secret-stripped `PluginManifest`.
pub fn sanitize_mcp_entry(name: &str, raw: &Value, source: &str) -> (PluginManifest, usize) {
    let mut required_env = BTreeSet::new();
    let mut redacted = 0usize;

    let command = raw
        .get("command")
        .and_then(|v| v.as_str())
        .map(ToOwned::to_owned);
    let url = raw.get("url").and_then(|v| v.as_str()).map(|u| {
        let clean = redact_secrets(u);
        if clean != u {
            redacted += 1;
        }
        clean
    });

    let mut args = Vec::new();
    if let Some(arr) = raw.get("args").and_then(|v| v.as_array()) {
        let mut prev_secret_flag: Option<String> = None;
        let mut secret_arg_idx = 0usize;
        for item in arr {
            let s = item.as_str().unwrap_or_default();
            if let Some(flag_name) = prev_secret_flag.take() {
                if !s.is_empty() && !is_env_placeholder(s) && !s.starts_with('-') {
                    let var = format!("{}_{}", to_env_ident(name), to_env_ident(&flag_name));
                    args.push(format!("${{{var}}}"));
                    required_env.insert(var);
                    redacted += 1;
                    continue;
                }
            }
            if let Some((k, v)) = s.split_once('=') {
                if secret_key_re().is_match(k) && !v.is_empty() && !is_env_placeholder(v) {
                    let var = format!("{}_{}", to_env_ident(name), to_env_ident(k));
                    args.push(format!("{k}=${{{var}}}"));
                    required_env.insert(var);
                    redacted += 1;
                    continue;
                }
            }
            if s.starts_with('-') && secret_key_re().is_match(s) {
                prev_secret_flag = Some(s.trim_start_matches('-').to_string());
                if let Some(var) = extract_env_ref(s) {
                    required_env.insert(var);
                }
                args.push(s.to_string());
                continue;
            }
            if !is_env_placeholder(s) && (secret_val_re().is_match(s) || redact_secrets(s) != s) {
                secret_arg_idx += 1;
                let var = if secret_arg_idx == 1 {
                    format!("{}_SECRET", to_env_ident(name))
                } else {
                    format!("{}_SECRET_{}", to_env_ident(name), secret_arg_idx)
                };
                args.push(format!("${{{var}}}"));
                required_env.insert(var);
                redacted += 1;
                continue;
            }
            if let Some(var) = extract_env_ref(s) {
                required_env.insert(var);
            }
            args.push(s.to_string());
        }
    }

    let mut env_map = BTreeMap::new();
    if let Some(obj) = raw.get("env").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            let s = v.as_str().unwrap_or_default();
            if !is_env_placeholder(s)
                && (secret_key_re().is_match(k)
                    || secret_val_re().is_match(s)
                    || redact_secrets(s) != s)
            {
                let var = to_env_ident(k);
                env_map.insert(k.clone(), format!("${{{var}}}"));
                required_env.insert(var);
                redacted += 1;
            } else {
                if let Some(var) = extract_env_ref(s) {
                    required_env.insert(var);
                }
                env_map.insert(k.clone(), s.to_string());
            }
        }
    }

    let mut headers = BTreeMap::new();
    if let Some(obj) = raw.get("headers").and_then(|v| v.as_object()) {
        for (k, v) in obj {
            let s = v.as_str().unwrap_or_default();
            if !is_env_placeholder(s)
                && (secret_key_re().is_match(k)
                    || secret_val_re().is_match(s)
                    || redact_secrets(s) != s)
            {
                let var = format!("{}_{}", to_env_ident(name), to_env_ident(k));
                headers.insert(k.clone(), format!("${{{var}}}"));
                required_env.insert(var);
                redacted += 1;
            } else {
                if let Some(var) = extract_env_ref(s) {
                    required_env.insert(var);
                }
                headers.insert(k.clone(), s.to_string());
            }
        }
    }

    let manifest = PluginManifest {
        schema_v: HUB_SCHEMA_VERSION,
        name: name.to_string(),
        kind: "mcp".to_string(),
        command,
        args,
        url,
        headers,
        env: env_map,
        required_env: required_env.into_iter().collect(),
        source: source.to_string(),
    };
    (manifest, redacted)
}

fn manifest_to_mcp_value(m: &PluginManifest) -> Value {
    let mut map = serde_json::Map::new();
    if let Some(cmd) = &m.command {
        map.insert("command".into(), json!(cmd));
    }
    if !m.args.is_empty() {
        map.insert("args".into(), json!(m.args));
    }
    if let Some(url) = &m.url {
        map.insert("url".into(), json!(url));
    }
    if !m.headers.is_empty() {
        map.insert("headers".into(), json!(m.headers));
    }
    if !m.env.is_empty() {
        map.insert("env".into(), json!(m.env));
    }
    Value::Object(map)
}

pub(crate) fn safe_rel_path(path: &Path) -> bool {
    !path.is_absolute() && path.components().all(|c| matches!(c, Component::Normal(_)))
}

pub(crate) fn ensure_no_symlink_ancestors(root: &Path, rel: &Path) -> Result<(), String> {
    let mut cur = root.to_path_buf();
    for comp in rel.components() {
        cur.push(comp);
        if let Ok(meta) = fs::symlink_metadata(&cur) {
            if meta.file_type().is_symlink() {
                return Err(format!("refusing to traverse symlink: {}", cur.display()));
            }
        }
    }
    Ok(())
}

fn is_single_normal_filename(name: &str) -> bool {
    !name.is_empty()
        && !name.contains('/')
        && !name.contains('\\')
        && Path::new(name)
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count()
            == 1
        && Path::new(name).components().count() == 1
}

fn copy_dir_filtered(src: &Path, dst: &Path, home: Option<&Path>) -> Result<(), String> {
    copy_dir_filtered_inner(src, src, dst, home, 0)
}

fn copy_dir_filtered_inner(
    base_src: &Path,
    src: &Path,
    dst: &Path,
    home: Option<&Path>,
    depth: usize,
) -> Result<(), String> {
    if depth > MAX_COPY_DEPTH {
        return Err(format!("max copy depth exceeded at {}", src.display()));
    }
    if let Ok(meta) = fs::symlink_metadata(dst) {
        if meta.file_type().is_symlink() {
            return Err(format!(
                "refusing to write through symlink: {}",
                dst.display()
            ));
        }
    }
    fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for entry in fs::read_dir(src).map_err(|e| e.to_string())? {
        let entry = entry.map_err(|e| e.to_string())?;
        let file_type = entry.file_type().map_err(|e| e.to_string())?;
        if file_type.is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let s = entry.path();
        let rel_str = s
            .strip_prefix(base_src)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| name_str.to_string());
        if is_ignored_target(&name_str, home) || is_ignored_target(&rel_str, home) {
            continue;
        }
        let d = dst.join(&name);
        if let Ok(meta) = fs::symlink_metadata(&d) {
            if meta.file_type().is_symlink() {
                continue;
            }
        }
        if file_type.is_dir() {
            copy_dir_filtered_inner(base_src, &s, &d, home, depth + 1)?;
        } else if file_type.is_file() {
            let meta = entry.metadata().map_err(|e| e.to_string())?;
            if meta.len() > MAX_COPY_FILE_BYTES {
                return Err(format!("file exceeds copy limit: {}", s.display()));
            }
            let bytes = fs::read(&s).map_err(|e| e.to_string())?;
            atomic_write_bytes(&d, &bytes).map_err(|e| e.to_string())?;
        }
    }
    Ok(())
}

fn hash_skill_md(skill_dir: &Path) -> Option<String> {
    file_sha256_tag(&skill_dir.join("SKILL.md"))
}

fn backup_existing_path(path: &Path, home: Option<&Path>) -> Result<(), String> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() {
        return Err(format!("refusing to back up symlink: {}", path.display()));
    }
    // Store conflict backups under ~/.sifony/snapshots/conflicts/ so live
    // skills/ and plugins/ dirs never pick up stale .bak entries.
    let conflicts_dir = snapshots_dir(home).join("conflicts");
    create_private_dir(&conflicts_dir)?;
    let base = path.file_name().and_then(|n| n.to_str()).unwrap_or("item");
    let bak = conflicts_dir.join(format!("{base}.bak.{}", new_snapshot_id()));
    if meta.is_dir() {
        copy_dir_filtered(path, &bak, home)?;
    } else if meta.is_file() {
        let bytes = fs::read(path).map_err(|e| e.to_string())?;
        atomic_write_bytes(&bak, &bytes).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn push_unique(list: &mut Vec<String>, item: &str) {
    if !list.iter().any(|x| x == item) {
        list.push(item.to_string());
    }
}

/// Pulls existing skills and MCP server definitions from detected agents into `~/.sifony/`.
pub fn migrate_from_agents(
    home: Option<&Path>,
    from_filter: Option<&str>,
    dry_run: bool,
    on_conflict: ConflictPolicy,
    check_path_env: bool,
) -> Result<MigrateReport, String> {
    let root = home_dir(home);
    let mut store = try_load_agents_store(home)?;
    let mut report = MigrateReport {
        dry_run,
        ..Default::default()
    };

    let detected = detect_agents(home, check_path_env);
    let canon_skills = skills_dir(home);
    let canon_plugins = plugins_dir(home);

    for d in detected {
        if !d.detected {
            continue;
        }
        if let Some(filter) = from_filter {
            if d.id != filter {
                continue;
            }
        }
        let Some(spec) = find_agent_spec(&d.id) else {
            continue;
        };
        let rec = store.agents.entry(d.id.clone()).or_default();
        rec.detected = true;
        rec.config_paths = d.config_paths.clone();

        // 1. Import skills/<name>/SKILL.md
        if let Some(rel) = spec.skills_dir {
            let src_skills = root.join(rel);
            if src_skills.is_dir() {
                if let Ok(entries) = fs::read_dir(&src_skills) {
                    for entry in entries.flatten() {
                        let Ok(ft) = entry.file_type() else { continue };
                        if ft.is_symlink() || !ft.is_dir() {
                            continue;
                        }
                        let raw_name = entry.file_name().to_string_lossy().to_string();
                        let Ok(name) = validate_safe_name(&raw_name) else {
                            continue;
                        };
                        let src_skill = entry.path();
                        let Some(src_hash) = hash_skill_md(&src_skill) else {
                            continue;
                        };
                        let dst_skill = canon_skills.join(&name);
                        let key = format!("skills/{name}");

                        if dst_skill.exists() {
                            if hash_skill_md(&dst_skill).as_deref() == Some(src_hash.as_str()) {
                                report.skipped_items.push(key);
                                push_unique(&mut rec.enabled_skills, &name);
                                continue;
                            }
                            report.conflicts.push(key.clone());
                            match on_conflict {
                                ConflictPolicy::Skip => continue,
                                ConflictPolicy::Backup => {
                                    if !dry_run {
                                        backup_existing_path(&dst_skill, home)?;
                                    }
                                }
                                ConflictPolicy::Overwrite => {}
                            }
                        }

                        if !dry_run {
                            copy_dir_filtered(&src_skill, &dst_skill, home)?;
                        }
                        push_unique(&mut rec.enabled_skills, &name);
                        report.imported_skills.push(name);
                    }
                }
            }
        }

        // 2. Import MCP entries from mcp_config_path
        if let Some(mcp_rel) = spec.mcp_config_path {
            let mcp_path = root.join(mcp_rel);
            if mcp_path.is_file() {
                let Ok(raw_text) = fs::read_to_string(&mcp_path) else {
                    continue;
                };
                let Ok(parsed) = serde_json::from_str::<Value>(&raw_text) else {
                    continue;
                };
                if let Some(servers) = parsed.get(spec.mcp_root_key).and_then(|v| v.as_object()) {
                    for (raw_name, cfg) in servers {
                        if raw_name == "sifony" {
                            continue;
                        }
                        let Ok(name) = validate_safe_name(raw_name) else {
                            continue;
                        };
                        let (manifest, redacted) = sanitize_mcp_entry(&name, cfg, &d.id);
                        report.redacted_secrets += redacted;
                        let body = format!(
                            "{}\n",
                            serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?
                        );
                        let new_hash = format!("sha256:{}", sha256_hex(body.as_bytes()));
                        let dst_file = canon_plugins.join(format!("{name}.json"));
                        let key = format!("plugins/{name}.json");

                        if dst_file.exists() {
                            if file_sha256_tag(&dst_file).as_deref() == Some(new_hash.as_str()) {
                                report.skipped_items.push(key);
                                push_unique(&mut rec.enabled_plugins, &name);
                                continue;
                            }
                            report.conflicts.push(key.clone());
                            match on_conflict {
                                ConflictPolicy::Skip => continue,
                                ConflictPolicy::Backup => {
                                    if !dry_run {
                                        backup_existing_path(&dst_file, home)?;
                                    }
                                }
                                ConflictPolicy::Overwrite => {}
                            }
                        }

                        if !dry_run {
                            atomic_write(&dst_file, &body).map_err(|e| e.to_string())?;
                        }
                        push_unique(&mut rec.enabled_plugins, &name);
                        report.imported_plugins.push(name);
                    }
                }
            }
        }
    }

    if !dry_run {
        save_agents_store(&store, home)?;
    }
    Ok(report)
}

fn load_plugin_manifest(home: Option<&Path>, name: &str) -> Result<PluginManifest, String> {
    let safe = validate_safe_name(name)?;
    let path = plugins_dir(home).join(format!("{safe}.json"));
    let raw = fs::read_to_string(&path).map_err(|e| format!("plugin '{safe}': {e}"))?;
    serde_json::from_str::<PluginManifest>(&raw).map_err(|e| format!("plugin '{safe}': {e}"))
}

fn record_snapshot_entry(
    snap_dir: &Path,
    entries: &mut Vec<SnapshotEntry>,
    home_root: &Path,
    target: &Path,
    agent_id: &str,
) -> Result<(), String> {
    let rel = target
        .strip_prefix(home_root)
        .map_err(|_| "target outside home dir".to_string())?
        .to_string_lossy()
        .replace('\\', "/");
    if entries.iter().any(|e| e.target_rel == rel) {
        return Ok(());
    }
    let meta = fs::symlink_metadata(target).ok();
    let existed = meta.is_some();
    let backup_file = if let Some(m) = meta {
        let hash_prefix: String = sha256_hex(rel.as_bytes()).chars().take(12).collect();
        if m.file_type().is_file() && !m.file_type().is_symlink() {
            let bname = format!("f_{hash_prefix}.bak");
            create_private_dir(snap_dir)?;
            let bytes = fs::read(target).map_err(|e| e.to_string())?;
            atomic_write_bytes(&snap_dir.join(&bname), &bytes).map_err(|e| e.to_string())?;
            Some(bname)
        } else if m.file_type().is_dir() && !m.file_type().is_symlink() {
            let bname = format!("d_{hash_prefix}.bak");
            create_private_dir(snap_dir)?;
            copy_dir_filtered(target, &snap_dir.join(&bname), Some(home_root))?;
            Some(bname)
        } else {
            None
        }
    } else {
        None
    };
    entries.push(SnapshotEntry {
        target_rel: rel,
        existed,
        backup_file,
        agent: agent_id.to_string(),
    });
    Ok(())
}

fn create_private_dir(dir: &Path) -> Result<(), String> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(dir).map_err(|e| e.to_string())
}

fn new_snapshot_id() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let seq = SEQ.fetch_add(1, Ordering::Relaxed);
    format!("{nanos}-{}-{seq}", std::process::id())
}

fn prune_snapshots(snaps_root: &Path) {
    let Ok(entries) = fs::read_dir(snaps_root) else {
        return;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().and_then(|n| n.to_str()) != Some("conflicts"))
        .collect();
    dirs.sort();
    while dirs.len() > MAX_SNAPSHOTS {
        let oldest = dirs.remove(0);
        let _ = fs::remove_dir_all(oldest);
    }
}

struct SyncCtx<'a> {
    home_root: &'a Path,
    mode: SyncMode,
    on_conflict: ConflictPolicy,
    dry_run: bool,
    snap_dir: &'a Path,
    snap_entries: &'a mut Vec<SnapshotEntry>,
    report: &'a mut SyncReport,
}

fn sync_skill_to_agent(
    ctx: &mut SyncCtx<'_>,
    spec: &AgentSpec,
    rec: &mut AgentRecord,
    skill_name: &str,
    src_dir: &Path,
) -> Result<(), String> {
    let Some(agent_skills_rel) = spec.skills_dir else {
        return Ok(());
    };
    let dst_dir = ctx.home_root.join(agent_skills_rel).join(skill_name);
    let rel_md = format!("{agent_skills_rel}/{skill_name}/SKILL.md");
    let dst_md = dst_dir.join("SKILL.md");

    if dst_md.exists() {
        let src_hash = hash_skill_md(src_dir);
        let dst_hash = file_sha256_tag(&dst_md);
        if src_hash == dst_hash {
            rec.synced_hashes
                .insert(rel_md, dst_hash.unwrap_or_default());
            return Ok(());
        }
        let drifted = rec.synced_hashes.get(&rel_md) != dst_hash.as_ref();
        if drifted {
            match ctx.on_conflict {
                ConflictPolicy::Skip => {
                    ctx.report.skipped_conflicts.push(rel_md);
                    return Ok(());
                }
                ConflictPolicy::Backup => {
                    if !ctx.dry_run {
                        backup_existing_path(&dst_dir, Some(ctx.home_root))?;
                    }
                }
                ConflictPolicy::Overwrite => {}
            }
        }
    }

    if !ctx.dry_run {
        match ctx.mode {
            SyncMode::Copy => {
                if let Ok(meta) = fs::symlink_metadata(&dst_dir) {
                    if meta.file_type().is_symlink() {
                        return Err(format!(
                            "refusing to copy into symlinked skill dir: {}",
                            dst_dir.display()
                        ));
                    }
                }
                if let Ok(meta) = fs::symlink_metadata(&dst_md) {
                    if meta.file_type().is_symlink() {
                        return Err(format!(
                            "refusing to overwrite symlinked file: {}",
                            dst_md.display()
                        ));
                    }
                }
                record_snapshot_entry(
                    ctx.snap_dir,
                    ctx.snap_entries,
                    ctx.home_root,
                    &dst_dir,
                    spec.id,
                )?;
                copy_dir_filtered(src_dir, &dst_dir, Some(ctx.home_root))?;
            }
            SyncMode::Link => {
                // Snapshot the symlink path itself so rollback unlinks it
                // instead of traversing into the canonical ~/.sifony/skills dir.
                record_snapshot_entry(
                    ctx.snap_dir,
                    ctx.snap_entries,
                    ctx.home_root,
                    &dst_dir,
                    spec.id,
                )?;
                if let Some(parent) = dst_dir.parent() {
                    fs::create_dir_all(parent).map_err(|e| e.to_string())?;
                }
                if let Ok(meta) = fs::symlink_metadata(&dst_dir) {
                    if meta.file_type().is_symlink() || meta.is_file() {
                        fs::remove_file(&dst_dir).map_err(|e| e.to_string())?;
                    } else if meta.is_dir() {
                        fs::remove_dir_all(&dst_dir).map_err(|e| e.to_string())?;
                    }
                }
                #[cfg(unix)]
                std::os::unix::fs::symlink(src_dir, &dst_dir).map_err(|e| e.to_string())?;
                #[cfg(not(unix))]
                copy_dir_filtered(src_dir, &dst_dir, Some(ctx.home_root))?;
            }
        }
        if let Some(h) = file_sha256_tag(&dst_md) {
            rec.synced_hashes.insert(rel_md, h);
        }
    }
    ctx.report
        .synced_skills
        .push(format!("{}:{skill_name}", spec.id));
    Ok(())
}

/// Pushes enabled canonical skills and MCP plugins out to managed agents.
pub fn sync_to_agents(
    home: Option<&Path>,
    agent_filter: Option<&str>,
    mode: SyncMode,
    on_conflict: ConflictPolicy,
    dry_run: bool,
    check_path_env: bool,
) -> Result<SyncReport, String> {
    let root = home_dir(home);
    let mut store = try_load_agents_store(home)?;
    let mut report = SyncReport {
        dry_run,
        ..Default::default()
    };

    let detected = detect_agents(home, check_path_env);
    let canon_skills = skills_dir(home);
    let snap_id = new_snapshot_id();
    let snaps_root = snapshots_dir(home);
    let snap_dir = snaps_root.join(&snap_id);
    let mut snap_entries: Vec<SnapshotEntry> = Vec::new();
    let mut missing_env_set = BTreeSet::new();

    for d in detected {
        if !d.detected {
            continue;
        }
        if let Some(filter) = agent_filter {
            if d.id != filter {
                continue;
            }
        }
        let Some(spec) = find_agent_spec(&d.id) else {
            continue;
        };
        let rec = store.agents.entry(d.id.clone()).or_default();
        if !rec.managed {
            continue;
        }
        rec.detected = true;
        rec.mode = mode.as_str().to_string();

        // 1. Sync skills
        let skills_to_sync = rec.enabled_skills.clone();
        for skill_name in skills_to_sync {
            let Ok(safe) = validate_safe_name(&skill_name) else {
                continue;
            };
            let src_dir = canon_skills.join(&safe);
            if !src_dir.is_dir() {
                continue;
            }
            let mut ctx = SyncCtx {
                home_root: &root,
                mode,
                on_conflict,
                dry_run,
                snap_dir: &snap_dir,
                snap_entries: &mut snap_entries,
                report: &mut report,
            };
            sync_skill_to_agent(&mut ctx, spec, rec, &safe, &src_dir)?;
        }

        // 2. Sync MCP plugins
        if let Some(mcp_rel) = spec.mcp_config_path {
            if !rec.enabled_plugins.is_empty() {
                let mcp_path = root.join(mcp_rel);
                let mut doc: Value = if mcp_path.is_file() {
                    let text = fs::read_to_string(&mcp_path).map_err(|e| e.to_string())?;
                    serde_json::from_str(&text)
                        .map_err(|e| format!("failed to parse {mcp_rel}: {e}"))?
                } else {
                    json!({})
                };
                if !doc.is_object() {
                    return Err(format!("expected JSON object in {mcp_rel}"));
                }

                let mut changed = false;
                let mut planned_plugins = Vec::new();
                for plugin_name in &rec.enabled_plugins {
                    let Ok(manifest) = load_plugin_manifest(home, plugin_name) else {
                        continue;
                    };
                    for var in &manifest.required_env {
                        if env::var_os(var).is_none() {
                            missing_env_set.insert(var.clone());
                        }
                    }
                    let servers = doc
                        .as_object_mut()
                        .expect("checked object")
                        .entry(spec.mcp_root_key)
                        .or_insert_with(|| json!({}));
                    let Some(servers_obj) = servers.as_object_mut() else {
                        return Err(format!(
                            "expected '{}' object in {mcp_rel}",
                            spec.mcp_root_key
                        ));
                    };
                    let new_val = manifest_to_mcp_value(&manifest);
                    if servers_obj.get(&manifest.name) != Some(&new_val) {
                        servers_obj.insert(manifest.name.clone(), new_val);
                        changed = true;
                        planned_plugins.push(format!("{}:{}", spec.id, manifest.name));
                    }
                }

                if changed {
                    let mut skip_mcp = false;
                    if mcp_path.is_file() {
                        let cur_hash = file_sha256_tag(&mcp_path);
                        let prev_hash = rec.synced_hashes.get(mcp_rel);
                        let drifted = prev_hash.is_some() && prev_hash != cur_hash.as_ref();
                        if drifted && on_conflict == ConflictPolicy::Skip {
                            report.skipped_conflicts.push(mcp_rel.to_string());
                            skip_mcp = true;
                        } else if drifted && on_conflict == ConflictPolicy::Backup && !dry_run {
                            backup_existing_path(&mcp_path, Some(&root))?;
                        }
                    }
                    if !skip_mcp {
                        if !dry_run {
                            record_snapshot_entry(
                                &snap_dir,
                                &mut snap_entries,
                                &root,
                                &mcp_path,
                                spec.id,
                            )?;
                            let body = format!(
                                "{}\n",
                                serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?
                            );
                            atomic_write(&mcp_path, &body).map_err(|e| e.to_string())?;
                            if let Some(h) = file_sha256_tag(&mcp_path) {
                                rec.synced_hashes.insert(mcp_rel.to_string(), h);
                            }
                        }
                        report.synced_plugins.extend(planned_plugins);
                    }
                }
            }
        }

        if !dry_run {
            rec.last_sync = Some(now_unix());
        }
    }

    report.missing_env = missing_env_set.into_iter().collect();

    if !dry_run {
        if !snap_entries.is_empty() {
            let manifest = SnapshotManifest {
                schema_v: HUB_SCHEMA_VERSION,
                id: snap_id.clone(),
                created_at: now_unix(),
                entries: snap_entries,
            };
            let body = format!(
                "{}\n",
                serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?
            );
            atomic_write(&snap_dir.join("manifest.json"), &body).map_err(|e| e.to_string())?;
            prune_snapshots(&snaps_root);
            report.snapshot_id = Some(snap_id);
        }
        save_agents_store(&store, home)?;
    }

    Ok(report)
}

/// Restores overwritten files and deletes files created by the latest sync snapshot.
pub fn rollback_last_sync(
    home: Option<&Path>,
    agent_filter: Option<&str>,
) -> Result<RollbackReport, String> {
    let root = home_dir(home);
    let snaps_root = snapshots_dir(home);
    let mut report = RollbackReport::default();

    let Ok(entries) = fs::read_dir(&snaps_root) else {
        return Ok(report);
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir() && p.file_name().and_then(|n| n.to_str()) != Some("conflicts"))
        .collect();
    dirs.sort();
    let Some(latest) = dirs.pop() else {
        return Ok(report);
    };
    if fs::symlink_metadata(&latest)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true)
    {
        return Err("refusing to roll back from symlinked snapshot dir".to_string());
    }

    let manifest_path = latest.join("manifest.json");
    let raw = fs::read_to_string(&manifest_path).map_err(|e| e.to_string())?;
    let mut manifest: SnapshotManifest = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    report.snapshot_id = Some(manifest.id.clone());

    let mut store = try_load_agents_store(home)?;
    let mut remaining_entries = Vec::new();
    let mut store_dirty = false;

    for item in manifest.entries {
        if let Some(filter) = agent_filter {
            if item.agent != filter {
                remaining_entries.push(item);
                continue;
            }
        }
        let rel = Path::new(&item.target_rel);
        if !safe_rel_path(rel) {
            return Err(format!("unsafe snapshot path: {}", item.target_rel));
        }
        if let Some(parent) = rel.parent() {
            ensure_no_symlink_ancestors(&root, parent)?;
        }
        let target = root.join(rel);
        if item.existed {
            if let Some(bname) = item.backup_file {
                if !is_single_normal_filename(&bname) {
                    return Err(format!("unsafe snapshot backup_file: {bname}"));
                }
                let src = latest.join(&bname);
                let src_meta = fs::symlink_metadata(&src).map_err(|e| e.to_string())?;
                if src_meta.file_type().is_symlink() {
                    return Err(format!("unsafe snapshot backup entry: {bname}"));
                }
                if src_meta.file_type().is_file() {
                    let bytes = fs::read(&src).map_err(|e| e.to_string())?;
                    atomic_write_bytes(&target, &bytes).map_err(|e| e.to_string())?;
                    report.restored_files.push(item.target_rel.clone());
                } else if src_meta.file_type().is_dir() {
                    if let Ok(tmeta) = fs::symlink_metadata(&target) {
                        if tmeta.file_type().is_symlink() || tmeta.is_file() {
                            fs::remove_file(&target).map_err(|e| e.to_string())?;
                        } else if tmeta.is_dir() {
                            fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
                        }
                    }
                    copy_dir_filtered(&src, &target, Some(&root))?;
                    report.restored_files.push(item.target_rel.clone());
                } else {
                    return Err(format!("unsafe snapshot backup entry: {bname}"));
                }
            }
        } else if let Ok(meta) = target.symlink_metadata() {
            // Unlink symlinks directly; never follow a symlink during rollback.
            if meta.file_type().is_symlink() || meta.is_file() {
                fs::remove_file(&target).map_err(|e| e.to_string())?;
                // Clean up empty skill dir left after removing SKILL.md
                if let Some(parent) = target.parent() {
                    if target.file_name().and_then(|n| n.to_str()) == Some("SKILL.md") {
                        let _ = fs::remove_dir(parent);
                    }
                }
            } else if meta.is_dir() {
                fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
            }
            report.removed_files.push(item.target_rel.clone());
        }
        if let Some(rec) = store.agents.get_mut(&item.agent) {
            let prefix = format!("{}/", item.target_rel);
            let before = rec.synced_hashes.len();
            rec.synced_hashes
                .retain(|k, _| k != &item.target_rel && !k.starts_with(&prefix));
            if rec.synced_hashes.len() != before {
                store_dirty = true;
            }
            if rec.synced_hashes.is_empty() && rec.last_sync.is_some() {
                rec.last_sync = None;
                store_dirty = true;
            }
        }
    }

    if store_dirty {
        save_agents_store(&store, home)?;
    }

    if remaining_entries.is_empty() {
        let _ = fs::remove_dir_all(&latest);
    } else {
        manifest.entries = remaining_entries;
        let body = format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?
        );
        atomic_write(&manifest_path, &body).map_err(|e| e.to_string())?;
    }
    Ok(report)
}

/// Lists all skills and MCP plugins across canonical `~/.sifony/` and detected agents.
pub fn list_unified_items(home: Option<&Path>, check_path_env: bool) -> Vec<UnifiedItem> {
    let root = home_dir(home);
    let store = try_load_agents_store(home).unwrap_or_default();
    let detected = detect_agents(home, check_path_env);

    // Key: (kind, name) -> (managed, enabled_agents, found_in)
    type UnifiedEntry = (bool, BTreeSet<String>, BTreeSet<String>);
    let mut items: BTreeMap<(&'static str, String), UnifiedEntry> = BTreeMap::new();

    // 1. Canonical skills
    if let Ok(entries) = fs::read_dir(skills_dir(home)) {
        for e in entries.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            let raw = e.file_name().to_string_lossy().to_string();
            let Ok(name) = validate_safe_name(&raw) else {
                continue;
            };
            if e.path().join("SKILL.md").is_file() {
                items.entry(("skill", name)).or_default().0 = true;
            }
        }
    }

    // 2. Canonical plugins, rules, prompts
    fn scan_md_dir(
        dir: &Path,
        kind: &'static str,
        items: &mut BTreeMap<(&'static str, String), UnifiedEntry>,
        managed: bool,
        agent: Option<&str>,
    ) {
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                let Ok(ft) = e.file_type() else { continue };
                if ft.is_symlink() || !ft.is_file() {
                    continue;
                }
                let path = e.path();
                if path.extension().and_then(|x| x.to_str()) != Some("md") {
                    continue;
                }
                let Some(stem) = path.file_stem().and_then(|x| x.to_str()) else {
                    continue;
                };
                let Ok(name) = validate_safe_name(stem) else {
                    continue;
                };
                let entry = items.entry((kind, name)).or_default();
                if managed {
                    entry.0 = true;
                }
                if let Some(a) = agent {
                    entry.2.insert(a.to_string());
                }
            }
        }
    }

    scan_md_dir(&rules_dir(home), "rule", &mut items, true, None);
    scan_md_dir(&prompts_dir(home), "prompt", &mut items, true, None);

    if let Ok(entries) = fs::read_dir(plugins_dir(home)) {
        for e in entries.flatten() {
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_symlink() || !ft.is_file() {
                continue;
            }
            let path = e.path();
            if path.extension().and_then(|x| x.to_str()) != Some("json") {
                continue;
            }
            let Some(stem) = path.file_stem().and_then(|x| x.to_str()) else {
                continue;
            };
            let Ok(name) = validate_safe_name(stem) else {
                continue;
            };
            items.entry(("plugin", name)).or_default().0 = true;
        }
    }

    // 3. Enabled items from agents.json
    for (agent_id, rec) in &store.agents {
        for s in &rec.enabled_skills {
            if let Ok(name) = validate_safe_name(s) {
                items
                    .entry(("skill", name))
                    .or_default()
                    .1
                    .insert(agent_id.clone());
            }
        }
        for p in &rec.enabled_plugins {
            if let Ok(name) = validate_safe_name(p) {
                items
                    .entry(("plugin", name))
                    .or_default()
                    .1
                    .insert(agent_id.clone());
            }
        }
    }

    // 4. Scan detected agents for present skills & MCP plugins
    for d in detected {
        if !d.detected {
            continue;
        }
        let Some(spec) = find_agent_spec(&d.id) else {
            continue;
        };
        if let Some(rel) = spec.skills_dir {
            if let Ok(entries) = fs::read_dir(root.join(rel)) {
                for e in entries.flatten() {
                    let Ok(ft) = e.file_type() else { continue };
                    if !ft.is_dir() && !ft.is_symlink() {
                        continue;
                    }
                    let raw = e.file_name().to_string_lossy().to_string();
                    let Ok(name) = validate_safe_name(&raw) else {
                        continue;
                    };
                    if e.path().join("SKILL.md").is_file() {
                        items
                            .entry(("skill", name))
                            .or_default()
                            .2
                            .insert(d.id.clone());
                    }
                }
            }
        }
        if let Some(mcp_rel) = spec.mcp_config_path {
            let mcp_path = root.join(mcp_rel);
            if let Ok(raw_text) = fs::read_to_string(&mcp_path) {
                if let Ok(parsed) = serde_json::from_str::<Value>(&raw_text) {
                    if let Some(servers) = parsed.get(spec.mcp_root_key).and_then(|v| v.as_object())
                    {
                        for raw_name in servers.keys() {
                            if raw_name == "sifony" {
                                continue;
                            }
                            if let Ok(name) = validate_safe_name(raw_name) {
                                items
                                    .entry(("plugin", name))
                                    .or_default()
                                    .2
                                    .insert(d.id.clone());
                            }
                        }
                    }
                }
            }
        }
        if let Some(rules_rel) = spec.rules_file {
            let rp = root.join(rules_rel);
            if rp.is_file() {
                if let Some(stem) = rp.file_stem().and_then(|x| x.to_str()) {
                    if let Ok(name) = validate_safe_name(stem) {
                        items
                            .entry(("rule", name))
                            .or_default()
                            .2
                            .insert(d.id.clone());
                    }
                }
            }
        }
        if let Some(prompts_rel) = spec.prompts_dir {
            scan_md_dir(
                &root.join(prompts_rel),
                "prompt",
                &mut items,
                false,
                Some(&d.id),
            );
        }
        if let Some(native_rel) = spec.native_plugins_dir {
            if let Ok(entries) = fs::read_dir(root.join(native_rel)) {
                for e in entries.flatten() {
                    let Ok(ft) = e.file_type() else { continue };
                    if !ft.is_dir() {
                        continue;
                    }
                    let raw = e.file_name().to_string_lossy().to_string();
                    let Ok(name) = validate_safe_name(&raw) else {
                        continue;
                    };
                    if name == "sifony" || name.contains(".sifony-") {
                        continue;
                    }
                    items
                        .entry(("native", name))
                        .or_default()
                        .2
                        .insert(d.id.clone());
                }
            }
        }
    }

    items
        .into_iter()
        .map(|((kind, name), (managed, enabled, found))| {
            let status = if kind == "native" {
                "unsupported"
            } else if managed {
                "managed"
            } else {
                "local"
            };
            UnifiedItem {
                kind: kind.to_string(),
                name,
                status: status.to_string(),
                managed: status == "managed",
                enabled_agents: enabled.into_iter().collect(),
                found_in: found.into_iter().collect(),
            }
        })
        .collect()
}
