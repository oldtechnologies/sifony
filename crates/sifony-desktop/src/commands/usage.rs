use sifony_core::usage::{usage_summary_paged, UsageSummary};

use super::opt_str;

#[tauri::command]
pub async fn get_usage_summary(
    last_days: Option<i64>,
    agent: Option<String>,
    model: Option<String>,
    limit: Option<usize>,
) -> Result<UsageSummary, String> {
    let agent_opt = opt_str(agent);
    let model_opt = opt_str(model);
    tauri::async_runtime::spawn_blocking(move || {
        usage_summary_paged(
            last_days,
            agent_opt.as_deref(),
            model_opt.as_deref(),
            None,
            None,
            limit,
        )
    })
    .await
    .map_err(|e| format!("usage scan task failed: {e}"))
}
