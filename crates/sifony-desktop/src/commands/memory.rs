use std::path::Path;

use serde::Deserialize;
use serde_json::json;

use sifony_core::{
    compact_logs, export_events, import_events, recall_events, record_event, search_events,
    CompactSummary, Event, ImportSummary,
};

use super::{clamp_limit, opt_str};

#[derive(Debug, Clone, Deserialize)]
pub struct RecordNoteInput {
    pub note: String,
    pub project: Option<String>,
    pub status: Option<String>,
    pub host: Option<String>,
}

#[tauri::command]
pub fn get_events(
    limit: Option<usize>,
    query: Option<String>,
    host: Option<String>,
    project: Option<String>,
    days: Option<usize>,
) -> Vec<Event> {
    let lim = clamp_limit(limit);
    let d = days.unwrap_or(30).clamp(1, 365);
    let q = opt_str(query);
    let h = opt_str(host);
    let p = opt_str(project);
    match q {
        Some(term) => search_events(
            &term,
            lim,
            p.as_deref(),
            h.as_deref(),
            None,
            None,
            d,
            None,
            None,
        ),
        None => recall_events(
            lim,
            p.as_deref(),
            h.as_deref(),
            None,
            None,
            None,
            d,
            None,
            None,
        ),
    }
}

#[tauri::command]
pub fn add_note(input: RecordNoteInput) -> Result<Event, String> {
    let note = input.note.trim();
    if note.is_empty() {
        return Err("Note cannot be empty".to_string());
    }
    let host = opt_str(input.host).unwrap_or_else(|| "desktop".to_string());
    let status = opt_str(input.status).unwrap_or_else(|| "ok".to_string());
    let project = opt_str(input.project);
    let args = json!({ "note": note });
    record_event(
        &host,
        "desktop_note",
        Some(&args),
        &status,
        project.as_deref(),
        None,
        None,
        None,
    )
    .ok_or_else(|| "Event was skipped (ignored or failed to write)".to_string())
}

#[tauri::command]
pub fn run_compact(keep_days: u32, dry_run: bool) -> Result<CompactSummary, String> {
    compact_logs(keep_days, dry_run, None, None)
}

#[tauri::command]
pub fn export_memory(
    fmt: String,
    days: Option<usize>,
    limit: Option<usize>,
) -> Result<String, String> {
    let norm = fmt.trim().to_ascii_lowercase();
    if norm == "gz" {
        return Err(
            "Use backup for binary gzip archives; preview supports json, jsonl, or md".to_string(),
        );
    }
    let bytes = export_events(
        &norm,
        None,
        None,
        None,
        None,
        days.unwrap_or(30).clamp(1, 3650),
        limit.unwrap_or(500).clamp(1, 2000),
        None,
        None,
    )?;
    String::from_utf8(bytes).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn import_memory(src_path: String, dedup: bool) -> Result<ImportSummary, String> {
    let trimmed = src_path.trim();
    if trimmed.is_empty() {
        return Err("Import file path cannot be empty".to_string());
    }
    import_events(Path::new(trimmed), None, dedup, None, None)
}
