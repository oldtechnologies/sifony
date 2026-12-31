use std::fs;

use sifony_core::{
    list_pinned, list_profile, pin_memory, profile_path, render_profile_md, set_profile,
    unpin_memory, PinnedEntry, ProfileEntry,
};

use super::{clamp_limit, opt_str};

#[tauri::command]
pub fn get_pins(project: Option<String>, limit: Option<usize>) -> Vec<PinnedEntry> {
    let p = opt_str(project);
    list_pinned(p.as_deref(), None, clamp_limit(limit), None)
}

#[tauri::command]
pub fn add_pin(
    text: String,
    project: Option<String>,
    tags: Option<Vec<String>>,
) -> Result<PinnedEntry, String> {
    let p = opt_str(project);
    let t = tags.unwrap_or_default();
    pin_memory(&text, p.as_deref(), None, &t, None)
}

#[tauri::command]
pub fn remove_pin(pin_id: String) -> bool {
    unpin_memory(&pin_id, None)
}

#[tauri::command]
pub fn get_profile(project: Option<String>) -> Vec<ProfileEntry> {
    let p = opt_str(project);
    list_profile(p.as_deref(), None)
}

#[tauri::command]
pub fn get_profile_card(project: Option<String>) -> String {
    let p = opt_str(project);
    let path = sifony_core::default_install_dir(None).join("profile.md");
    if p.is_none() && path.is_file() {
        if let Ok(raw) = fs::read_to_string(&path) {
            if !raw.trim().is_empty() {
                return raw;
            }
        }
    }
    render_profile_md(p.as_deref(), None)
}

#[tauri::command]
pub fn save_profile_card(content: String) -> Result<(), String> {
    let path = sifony_core::default_install_dir(None).join("profile.md");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_file_name(".profile.md.tmp");
    fs::write(&tmp, content).map_err(|e| e.to_string())?;
    fs::rename(&tmp, &path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

#[tauri::command]
pub fn save_profile_entry(
    key: String,
    value: String,
    project: Option<String>,
) -> Result<ProfileEntry, String> {
    let p = opt_str(project);
    set_profile(&key, &value, p.as_deref(), None)
}

#[tauri::command]
pub fn delete_profile_entry(key: String, project: Option<String>) -> Result<bool, String> {
    let target_k = key.trim().to_ascii_lowercase();
    let target_p = opt_str(project).unwrap_or_default().to_ascii_lowercase();
    let path = profile_path(None);
    if target_k.is_empty() || !path.is_file() {
        return Ok(false);
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut kept = Vec::new();
    let mut removed = false;
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<ProfileEntry>(trimmed) {
            let ep = entry.p.unwrap_or_default().to_ascii_lowercase();
            if entry.k.to_ascii_lowercase() == target_k && ep == target_p {
                removed = true;
                continue;
            }
        }
        kept.push(trimmed.to_string());
    }
    if removed {
        let content = if kept.is_empty() {
            String::new()
        } else {
            format!("{}\n", kept.join("\n"))
        };
        let tmp = path.with_file_name(".profile.jsonl.tmp");
        fs::write(&tmp, content).map_err(|e| e.to_string())?;
        fs::rename(&tmp, &path).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            e.to_string()
        })?;
    }
    Ok(removed)
}
