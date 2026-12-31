use std::path::Path;

use sifony_core::backup::{create_backup, restore_backup, BackupSummary, RestoreReport};
use sifony_core::hub::ConflictPolicy;

#[tauri::command]
pub fn run_backup(out_path: String, include_logs: bool) -> Result<BackupSummary, String> {
    let trimmed = out_path.trim();
    if trimmed.is_empty() {
        return Err("Backup output path cannot be empty".to_string());
    }
    create_backup(None, Path::new(trimmed), include_logs)
}

#[tauri::command]
pub fn run_restore(
    archive_path: String,
    on_conflict: Option<String>,
    dry_run: bool,
) -> Result<RestoreReport, String> {
    let trimmed = archive_path.trim();
    if trimmed.is_empty() {
        return Err("Archive path cannot be empty".to_string());
    }
    let policy = ConflictPolicy::parse(on_conflict.as_deref().unwrap_or("skip"))?;
    restore_backup(None, Path::new(trimmed), policy, dry_run)
}
