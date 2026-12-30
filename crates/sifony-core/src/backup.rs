//! Portable cross-device backup and restore (`.tar.gz`) with secret redaction
//! and strict archive path-traversal validation.

use std::collections::BTreeSet;
use std::env;
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use flate2::Compression;
use serde::{Deserialize, Serialize};
use tar::{Archive, Builder, EntryType, Header};

use crate::agents::{AgentsStore, HUB_SCHEMA_VERSION};
use crate::hub::{ensure_no_symlink_ancestors, ConflictPolicy, PluginManifest};
use crate::{
    atomic_write_bytes, default_install_dir, is_ignored_target, now_unix, redact_secrets, VERSION,
};

const CORE_FILES: &[&str] = &[
    "config.json",
    "vaults.json",
    "pinned.jsonl",
    "profile.jsonl",
    ".sifonyignore",
    "agents.json",
];

const CORE_DIRS: &[&str] = &["skills", "plugins", "rules", "prompts"];
const LOG_DIRS: &[&str] = &["logs", "archive"];
const MAX_BACKUP_ENTRY_BYTES: u64 = 16 * 1024 * 1024; // 16 MiB per file
const MAX_BACKUP_TOTAL_BYTES: u64 = 128 * 1024 * 1024; // 128 MiB total archive
const MAX_BACKUP_ENTRIES: usize = 10_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BackupManifest {
    pub schema_v: u32,
    pub created_at: i64,
    pub sifony_version: String,
    pub include_logs: bool,
    pub files: Vec<String>,
    pub required_env: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct BackupSummary {
    pub archive_path: String,
    pub files_count: usize,
    pub required_env: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct RestoreReport {
    pub restored_files: Vec<String>,
    pub skipped_files: Vec<String>,
    pub missing_env: Vec<String>,
    pub dry_run: bool,
}

fn is_text_entry(path: &Path) -> bool {
    matches!(
        path.extension().and_then(|e| e.to_str()),
        Some(
            "json"
                | "jsonl"
                | "md"
                | "txt"
                | "yaml"
                | "yml"
                | "toml"
                | "sh"
                | "py"
                | "js"
                | "ts"
                | "ini"
                | "cfg"
                | "env",
        ) | None
    )
}

fn is_allowed_archive_path(rel: &Path) -> bool {
    if rel.is_absolute() || rel.components().any(|c| !matches!(c, Component::Normal(_))) {
        return false;
    }
    let Some(first) = rel.components().next().and_then(|c| c.as_os_str().to_str()) else {
        return false;
    };
    if first == "manifest.json" && rel.components().count() == 1 {
        return true;
    }
    if CORE_FILES.contains(&first) && rel.components().count() == 1 {
        return true;
    }
    CORE_DIRS.contains(&first) || LOG_DIRS.contains(&first)
}

fn append_bytes_to_tar<W: std::io::Write>(
    builder: &mut Builder<W>,
    rel_path: &str,
    bytes: &[u8],
) -> Result<(), String> {
    let mut header = Header::new_gnu();
    header.set_size(bytes.len() as u64);
    header.set_mode(0o600);
    header.set_mtime(now_unix() as u64);
    header.set_cksum();
    builder
        .append_data(&mut header, rel_path, bytes)
        .map_err(|e| e.to_string())
}

fn add_dir_to_tar<W: std::io::Write>(
    builder: &mut Builder<W>,
    base_dir: &Path,
    cur_dir: &Path,
    home: Option<&Path>,
    files: &mut Vec<String>,
    required_env: &mut BTreeSet<String>,
) -> Result<(), String> {
    add_dir_to_tar_inner(
        builder,
        base_dir,
        cur_dir,
        home,
        files,
        required_env,
        0,
        &mut 0,
    )
}

#[allow(clippy::too_many_arguments)]
fn add_dir_to_tar_inner<W: std::io::Write>(
    builder: &mut Builder<W>,
    base_dir: &Path,
    cur_dir: &Path,
    home: Option<&Path>,
    files: &mut Vec<String>,
    required_env: &mut BTreeSet<String>,
    depth: usize,
    total_bytes: &mut u64,
) -> Result<(), String> {
    if depth > 16 {
        return Err(format!(
            "max backup depth exceeded at {}",
            cur_dir.display()
        ));
    }
    let Ok(entries) = fs::read_dir(cur_dir) else {
        return Ok(());
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        if files.len() >= MAX_BACKUP_ENTRIES {
            return Err("backup exceeds entry count limit".to_string());
        }
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or_default();
        let rel_for_ignore = path
            .strip_prefix(base_dir)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|_| name.to_string());
        if is_ignored_target(name, home) || is_ignored_target(&rel_for_ignore, home) {
            continue;
        }
        if meta.is_dir() {
            add_dir_to_tar_inner(
                builder,
                base_dir,
                &path,
                home,
                files,
                required_env,
                depth + 1,
                total_bytes,
            )?;
        } else if meta.is_file() {
            if meta.len() > MAX_BACKUP_ENTRY_BYTES {
                return Err(format!(
                    "backup file exceeds size limit: {}",
                    path.display()
                ));
            }
            *total_bytes = total_bytes.saturating_add(meta.len());
            if *total_bytes > MAX_BACKUP_TOTAL_BYTES {
                return Err("backup exceeds total size limit".to_string());
            }
            let rel = path
                .strip_prefix(base_dir)
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .replace('\\', "/");
            let raw = fs::read(&path).map_err(|e| e.to_string())?;
            if rel.starts_with("plugins/") && rel.ends_with(".json") {
                if let Ok(manifest) = serde_json::from_slice::<PluginManifest>(&raw) {
                    for var in manifest.required_env {
                        required_env.insert(var);
                    }
                }
            }
            let out_bytes = if is_text_entry(&path) {
                match String::from_utf8(raw) {
                    Ok(s) => redact_secrets(&s).into_bytes(),
                    Err(e) => e.into_bytes(),
                }
            } else {
                raw
            };
            append_bytes_to_tar(builder, &rel, &out_bytes)?;
            files.push(rel);
        }
    }
    Ok(())
}

/// Writes a portable, secret-redacted `.tar.gz` backup of `~/.sifony/`.
pub fn create_backup(
    home: Option<&Path>,
    out_path: &Path,
    include_logs: bool,
) -> Result<BackupSummary, String> {
    let install_dir = default_install_dir(home);
    let mut files = Vec::new();
    let mut required_env = BTreeSet::new();

    if let Some(parent) = out_path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
    }
    let tmp_path = out_path.with_file_name(format!(
        ".{}.{}.tmp",
        out_path
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("sifony-backup"),
        std::process::id()
    ));

    let write_res = (|| -> Result<(), String> {
        let mut opts = fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let fh = opts.open(&tmp_path).map_err(|e| e.to_string())?;
        let enc = GzEncoder::new(fh, Compression::default());
        let mut builder = Builder::new(enc);

        for fname in CORE_FILES {
            let p = install_dir.join(fname);
            let Ok(meta) = fs::symlink_metadata(&p) else {
                continue;
            };
            if !meta.file_type().is_file() {
                continue;
            }
            if meta.len() > MAX_BACKUP_ENTRY_BYTES {
                return Err(format!(
                    "core file {fname} exceeds backup limit ({MAX_BACKUP_ENTRY_BYTES} bytes)"
                ));
            }
            let raw = fs::read_to_string(&p).map_err(|e| e.to_string())?;
            let safe = if *fname == ".sifonyignore" {
                raw
            } else {
                redact_secrets(&raw)
            };
            append_bytes_to_tar(&mut builder, fname, safe.as_bytes())?;
            files.push((*fname).to_string());
        }

        for dir_name in CORE_DIRS {
            let p = install_dir.join(dir_name);
            if p.is_dir() {
                add_dir_to_tar(
                    &mut builder,
                    &install_dir,
                    &p,
                    home,
                    &mut files,
                    &mut required_env,
                )?;
            }
        }

        if include_logs {
            for dir_name in LOG_DIRS {
                let p = install_dir.join(dir_name);
                if p.is_dir() {
                    add_dir_to_tar(
                        &mut builder,
                        &install_dir,
                        &p,
                        home,
                        &mut files,
                        &mut required_env,
                    )?;
                }
            }
        }

        let manifest = BackupManifest {
            schema_v: HUB_SCHEMA_VERSION,
            created_at: now_unix(),
            sifony_version: VERSION.to_string(),
            include_logs,
            files: files.clone(),
            required_env: required_env.iter().cloned().collect(),
        };
        let manifest_bytes = format!(
            "{}\n",
            serde_json::to_string_pretty(&manifest).map_err(|e| e.to_string())?
        )
        .into_bytes();
        append_bytes_to_tar(&mut builder, "manifest.json", &manifest_bytes)?;

        let enc = builder.into_inner().map_err(|e| e.to_string())?;
        enc.finish().map_err(|e| e.to_string())?;
        Ok(())
    })();

    if let Err(err) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    fs::rename(&tmp_path, out_path).map_err(|e| {
        let _ = fs::remove_file(&tmp_path);
        e.to_string()
    })?;

    Ok(BackupSummary {
        archive_path: out_path.to_string_lossy().to_string(),
        files_count: files.len(),
        required_env: required_env.into_iter().collect(),
    })
}

fn sanitize_restored_agents_json(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut store: AgentsStore = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    for rec in store.agents.values_mut() {
        rec.detected = false;
        rec.config_paths.clear();
        rec.last_sync = None;
        rec.synced_hashes.clear();
    }
    let body = format!(
        "{}\n",
        serde_json::to_string_pretty(&store).map_err(|e| e.to_string())?
    );
    Ok(body.into_bytes())
}

/// Validates and restores a `.tar.gz` backup into `~/.sifony/`.
/// Rejects path traversal, absolute paths, symlinks, hardlinks, and unknown roots.
pub fn restore_backup(
    home: Option<&Path>,
    archive_path: &Path,
    on_conflict: ConflictPolicy,
    dry_run: bool,
) -> Result<RestoreReport, String> {
    let install_dir = default_install_dir(home);
    let fh = File::open(archive_path).map_err(|e| e.to_string())?;
    let dec = GzDecoder::new(fh);
    let mut archive = Archive::new(dec);

    let mut pending: Vec<(PathBuf, Vec<u8>)> = Vec::new();
    let mut seen_paths: BTreeSet<PathBuf> = BTreeSet::new();
    let mut manifest: Option<BackupManifest> = None;
    let mut total_bytes: u64 = 0;

    for entry_res in archive.entries().map_err(|e| e.to_string())? {
        if seen_paths.len() >= MAX_BACKUP_ENTRIES {
            return Err("backup archive exceeds entry count limit".to_string());
        }
        let entry = entry_res.map_err(|e| e.to_string())?;
        let etype = entry.header().entry_type();
        if etype != EntryType::Regular {
            return Err(format!("unsafe archive entry type: {etype:?}"));
        }
        let rel = entry.path().map_err(|e| e.to_string())?.into_owned();
        if !is_allowed_archive_path(&rel) {
            return Err(format!("rejected unsafe archive path: {}", rel.display()));
        }
        if !seen_paths.insert(rel.clone()) {
            return Err(format!("duplicate archive path: {}", rel.display()));
        }
        let declared_size = entry.header().size().map_err(|e| e.to_string())?;
        if declared_size > MAX_BACKUP_ENTRY_BYTES {
            return Err(format!(
                "archive entry exceeds size limit: {}",
                rel.display()
            ));
        }
        let mut buf = Vec::new();
        entry
            .take(MAX_BACKUP_ENTRY_BYTES + 1)
            .read_to_end(&mut buf)
            .map_err(|e| e.to_string())?;
        if buf.len() as u64 > MAX_BACKUP_ENTRY_BYTES {
            return Err(format!(
                "archive entry exceeds size limit: {}",
                rel.display()
            ));
        }
        total_bytes = total_bytes.saturating_add(buf.len() as u64);
        if total_bytes > MAX_BACKUP_TOTAL_BYTES {
            return Err("backup archive exceeds total size limit".to_string());
        }
        if rel == Path::new("manifest.json") {
            let m: BackupManifest = serde_json::from_slice(&buf).map_err(|e| e.to_string())?;
            if m.schema_v > HUB_SCHEMA_VERSION {
                return Err(format!(
                    "unsupported backup schema_v {} (max {HUB_SCHEMA_VERSION})",
                    m.schema_v
                ));
            }
            manifest = Some(m);
        } else {
            pending.push((rel, buf));
        }
    }

    let manifest = manifest.ok_or_else(|| "backup archive missing manifest.json".to_string())?;
    let mut report = RestoreReport {
        dry_run,
        ..Default::default()
    };

    // Pre-validate every path and agents.json before writing any restored file.
    let mut prepared: Vec<(String, PathBuf, Vec<u8>)> = Vec::with_capacity(pending.len());
    for (rel, raw_bytes) in pending {
        let rel_str = rel.to_string_lossy().replace('\\', "/");
        ensure_no_symlink_ancestors(&install_dir, &rel)?;
        let bytes = if rel == Path::new("agents.json") {
            sanitize_restored_agents_json(&raw_bytes)?
        } else {
            raw_bytes
        };
        prepared.push((rel_str, rel, bytes));
    }

    for (rel_str, rel, bytes) in prepared {
        let target = install_dir.join(&rel);
        if target.exists() {
            match on_conflict {
                ConflictPolicy::Skip => {
                    report.skipped_files.push(rel_str);
                    continue;
                }
                ConflictPolicy::Backup => {
                    if !dry_run && target.is_file() {
                        let conflicts_dir = crate::agents::snapshots_dir(home).join("conflicts");
                        let mut dir_builder = fs::DirBuilder::new();
                        dir_builder.recursive(true);
                        #[cfg(unix)]
                        {
                            use std::os::unix::fs::DirBuilderExt;
                            dir_builder.mode(0o700);
                        }
                        dir_builder
                            .create(&conflicts_dir)
                            .map_err(|e| e.to_string())?;
                        let hash_prefix: String = crate::sha256_hex(rel_str.as_bytes())
                            .chars()
                            .take(8)
                            .collect();
                        let nanos = std::time::SystemTime::now()
                            .duration_since(std::time::UNIX_EPOCH)
                            .map(|d| d.as_nanos())
                            .unwrap_or(0);
                        let base = target
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("item");
                        let bak = conflicts_dir.join(format!("{base}.{hash_prefix}.bak.{nanos}"));
                        let existing = fs::read(&target).map_err(|e| e.to_string())?;
                        atomic_write_bytes(&bak, &existing).map_err(|e| e.to_string())?;
                    }
                }
                ConflictPolicy::Overwrite => {}
            }
        }
        if !dry_run {
            atomic_write_bytes(&target, &bytes).map_err(|e| e.to_string())?;
        }
        report.restored_files.push(rel_str);
    }

    for var in manifest.required_env {
        if env::var_os(&var).is_none() {
            report.missing_env.push(var);
        }
    }
    Ok(report)
}
