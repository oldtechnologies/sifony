use std::path::{Path, PathBuf};

use serde::Serialize;

use sifony_core::agents::detect_agents;
use sifony_core::hub::list_unified_items;
use sifony_core::{
    build_digest, config_path, default_install_dir, default_log_dir, ignore_path, list_pinned,
    list_profile, load_config, Digest, SifonyConfig,
};

#[derive(Debug, Clone, Serialize)]
pub struct DoctorCheck {
    pub label: String,
    pub ok: bool,
    pub detail: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct OverviewPayload {
    pub install_dir: String,
    pub log_dir: String,
    pub version: &'static str,
    pub event_count_today: usize,
    pub pin_count: usize,
    pub profile_count: usize,
    pub agent_count: usize,
    pub managed_item_count: usize,
    pub digest: Option<Digest>,
    pub checks: Vec<DoctorCheck>,
    pub config: SifonyConfig,
}

fn build_doctor_checks(home: Option<&Path>, cfg: &SifonyConfig) -> Vec<DoctorCheck> {
    let install_dir = default_install_dir(home);
    let log_dir = if cfg.log_dir.trim().is_empty() {
        default_log_dir(home)
    } else {
        PathBuf::from(&cfg.log_dir)
    };
    let ignore = ignore_path(home);
    let cfg_file = config_path(home);

    vec![
        DoctorCheck {
            label: "Install directory".to_string(),
            ok: install_dir.is_dir(),
            detail: super::display_path(&install_dir, home),
        },
        DoctorCheck {
            label: "config.json".to_string(),
            ok: cfg_file.is_file(),
            detail: super::display_path(&cfg_file, home),
        },
        DoctorCheck {
            label: "Logs directory".to_string(),
            ok: log_dir.is_dir(),
            detail: super::display_path(&log_dir, home),
        },
        DoctorCheck {
            label: ".sifonyignore".to_string(),
            ok: ignore.is_file(),
            detail: if ignore.is_file() {
                super::display_path(&ignore, home)
            } else {
                "Not created yet (defaults active)".to_string()
            },
        },
        DoctorCheck {
            label: "Telemetry".to_string(),
            ok: !cfg.telemetry,
            detail: if cfg.telemetry {
                "Opt-in enabled".to_string()
            } else {
                "Disabled (local only)".to_string()
            },
        },
    ]
}

pub fn get_overview_inner(home: Option<&Path>) -> OverviewPayload {
    let config = load_config(home);
    let install_dir = super::display_path(&default_install_dir(home), home);
    let log_dir = if config.log_dir.trim().is_empty() {
        super::display_path(&default_log_dir(home), home)
    } else {
        super::display_path(Path::new(&config.log_dir), home)
    };
    let digest = build_digest(None, home, None).ok();
    let event_count_today = digest.as_ref().map(|d| d.total_events).unwrap_or(0);
    let pin_count = list_pinned(None, None, 500, home).len();
    let profile_count = list_profile(None, home).len();
    let agents = detect_agents(home, true);
    let agent_count = agents.iter().filter(|a| a.detected).count();
    let items = list_unified_items(home, true);
    let managed_item_count = items.iter().filter(|i| i.status == "managed").count();
    let checks = build_doctor_checks(home, &config);

    OverviewPayload {
        install_dir,
        log_dir,
        version: env!("CARGO_PKG_VERSION"),
        event_count_today,
        pin_count,
        profile_count,
        agent_count,
        managed_item_count,
        digest,
        checks,
        config,
    }
}

#[tauri::command]
pub fn get_overview() -> OverviewPayload {
    get_overview_inner(None)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn overview_serializes_cleanly_on_temp_home() {
        let dir = std::env::temp_dir().join(format!("sifony-desktop-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join(".sifony")).unwrap();
        let payload = get_overview_inner(Some(&dir));
        let json = serde_json::to_value(&payload).unwrap();
        assert_eq!(json["pin_count"], 0);
        assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
        let _ = fs::remove_dir_all(&dir);
    }
}
