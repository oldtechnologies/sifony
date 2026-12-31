use sifony_core::agents::{detect_agents, set_agent_managed, DetectedAgent};
use sifony_core::hub::{
    list_unified_items, migrate_from_agents, rollback_last_sync, sync_to_agents, ConflictPolicy,
    MigrateReport, RollbackReport, SyncMode, SyncReport, UnifiedItem,
};

use super::opt_str;

#[tauri::command]
pub fn get_agents() -> Vec<DetectedAgent> {
    detect_agents(None, true)
}

#[tauri::command]
pub fn toggle_agent_managed(agent_id: String, managed: bool) -> Result<(), String> {
    set_agent_managed(&agent_id, managed, None)
}

#[tauri::command]
pub fn get_hub_items() -> Vec<UnifiedItem> {
    list_unified_items(None, true)
}

#[tauri::command]
pub fn run_migrate(
    from_agent: Option<String>,
    dry_run: bool,
    on_conflict: Option<String>,
) -> Result<MigrateReport, String> {
    let policy = ConflictPolicy::parse(on_conflict.as_deref().unwrap_or("skip"))?;
    let from = opt_str(from_agent);
    migrate_from_agents(None, from.as_deref(), dry_run, policy, true)
}

#[tauri::command]
pub fn run_sync(
    agent: Option<String>,
    mode: Option<String>,
    on_conflict: Option<String>,
    dry_run: bool,
) -> Result<SyncReport, String> {
    let sync_mode = SyncMode::parse(mode.as_deref().unwrap_or("copy"))?;
    let policy = ConflictPolicy::parse(on_conflict.as_deref().unwrap_or("backup"))?;
    let target = opt_str(agent);
    sync_to_agents(None, target.as_deref(), sync_mode, policy, dry_run, true)
}

#[tauri::command]
pub fn run_rollback(agent: Option<String>) -> Result<RollbackReport, String> {
    let target = opt_str(agent);
    rollback_last_sync(None, target.as_deref())
}
