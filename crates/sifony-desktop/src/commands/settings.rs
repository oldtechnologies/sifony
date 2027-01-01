use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

use sifony_core::{ignore_path, load_config, save_config, SifonyConfig};

#[derive(Debug, Clone, Serialize)]
pub struct SettingsPayload {
    pub config: SifonyConfig,
    pub ignore_content: String,
    pub ignore_path: String,
    pub obsidian_installed: bool,
}

fn obsidian_installed() -> bool {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    #[cfg(target_os = "macos")]
    {
        if Path::new("/Applications/Obsidian.app").exists() {
            return true;
        }
        if let Some(h) = &home {
            if h.join("Applications/Obsidian.app").exists()
                || h.join("Library/Application Support/obsidian/obsidian.json")
                    .exists()
            {
                return true;
            }
        }
    }
    #[cfg(target_os = "linux")]
    {
        if let Some(h) = &home {
            if h.join(".config/obsidian/obsidian.json").exists() {
                return true;
            }
        }
        if std::process::Command::new("which")
            .arg("obsidian")
            .output()
            .is_ok_and(|o| o.status.success())
        {
            return true;
        }
    }
    #[cfg(target_os = "windows")]
    {
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            if PathBuf::from(local).join("Obsidian/Obsidian.exe").exists() {
                return true;
            }
        }
        if let Some(app) = std::env::var_os("APPDATA") {
            if PathBuf::from(app).join("obsidian/obsidian.json").exists() {
                return true;
            }
        }
    }
    false
}

fn write_file_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_file_name(format!(
        ".{}.tmp",
        path.file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("sifony")
    ));
    fs::write(&tmp, content).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

#[tauri::command]
pub fn get_settings() -> SettingsPayload {
    let config = load_config(None);
    let p = ignore_path(None);
    let ignore_content = fs::read_to_string(&p).unwrap_or_default();
    SettingsPayload {
        config,
        ignore_content,
        ignore_path: super::display_path(&p, None),
        obsidian_installed: obsidian_installed(),
    }
}

fn sanitize_dialog_prompt(prompt: Option<String>) -> String {
    let raw = prompt.unwrap_or_else(|| "Select folder".to_string());
    let cleaned: String = raw
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')'))
        .take(80)
        .collect();
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        "Select folder".to_string()
    } else {
        trimmed.to_string()
    }
}

#[tauri::command]
pub fn pick_folder(prompt: Option<String>) -> Result<Option<String>, String> {
    let title = sanitize_dialog_prompt(prompt);
    #[cfg(target_os = "macos")]
    {
        let script = format!("POSIX path of (choose folder with prompt \"{title}\")");
        let out = std::process::Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Ok(None); // User cancelled dialog.
        }
        let path = String::from_utf8_lossy(&out.stdout)
            .trim()
            .trim_end_matches('/')
            .to_string();
        Ok(if path.is_empty() { None } else { Some(path) })
    }
    #[cfg(target_os = "linux")]
    {
        let out = std::process::Command::new("zenity")
            .args(["--file-selection", "--directory", "--title", &title])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Ok(None);
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if path.is_empty() { None } else { Some(path) })
    }
    #[cfg(target_os = "windows")]
    {
        let script = format!(
            "Add-Type -AssemblyName System.Windows.Forms; $f = New-Object System.Windows.Forms.FolderBrowserDialog; $f.Description = '{title}'; if ($f.ShowDialog() -eq 'OK') {{ $f.SelectedPath }}"
        );
        let out = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &script])
            .output()
            .map_err(|e| e.to_string())?;
        if !out.status.success() {
            return Ok(None);
        }
        let path = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if path.is_empty() { None } else { Some(path) })
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux", target_os = "windows")))]
    {
        let _ = title;
        Err("Folder picker not supported on this OS.".to_string())
    }
}

#[tauri::command]
pub fn save_settings(
    config: SifonyConfig,
    ignore_content: String,
) -> Result<SettingsPayload, String> {
    save_config(&config, None)?;
    let p = ignore_path(None);
    write_file_atomic(&p, &ignore_content)?;
    Ok(SettingsPayload {
        config: load_config(None),
        ignore_content,
        ignore_path: super::display_path(&p, None),
        obsidian_installed: obsidian_installed(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sanitize_prompt_strips_injection_chars() {
        assert_eq!(sanitize_dialog_prompt(None), "Select folder");
        assert_eq!(
            sanitize_dialog_prompt(Some("Pick \"dir\" \\; $(rm -rf /)`'".to_string())),
            "Pick dir  (rm -rf )"
        );
        assert_eq!(
            sanitize_dialog_prompt(Some("'''\"\"\\".to_string())),
            "Select folder"
        );
    }
}
