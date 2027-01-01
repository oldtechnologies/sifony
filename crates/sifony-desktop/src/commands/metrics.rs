use serde::Serialize;

use sifony_core::metrics::{get_recent_metrics, metrics_summary, MetricEntry, MetricsSummary};

use super::clamp_limit;

#[derive(Debug, Clone, Serialize)]
pub struct MetricsPayload {
    pub summary: MetricsSummary,
    pub recent: Vec<MetricEntry>,
}

#[tauri::command]
pub fn get_metrics(
    last_days: Option<i64>,
    recent_limit: Option<usize>,
) -> Result<MetricsPayload, String> {
    let summary = metrics_summary(last_days, None, None, None)?;
    let recent = get_recent_metrics(clamp_limit(recent_limit), None);
    Ok(MetricsPayload { summary, recent })
}
