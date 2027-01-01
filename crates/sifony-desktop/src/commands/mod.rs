//! Stateless IPC command modules wrapping `sifony-core`.
//! Shared pagination/input helpers live here; each domain owns one file.

use std::path::Path;

pub mod about;
pub mod backups;
pub mod hooks;
pub mod hub;
pub mod memory;
pub mod metrics;
pub mod overview;
pub mod pins;
pub mod settings;
pub mod updater;
pub mod usage;

pub(crate) fn display_path(path: &Path, home: Option<&Path>) -> String {
    let root = sifony_core::home_dir(home);
    if let Ok(rel) = path.strip_prefix(&root) {
        let rel_str = rel.to_string_lossy();
        if rel_str.is_empty() {
            return "~".to_string();
        }
        return format!("~/{rel_str}");
    }
    path.to_string_lossy().into_owned()
}

pub(crate) const MAX_PAGE_LIMIT: usize = 200;
pub(crate) const DEFAULT_PAGE_LIMIT: usize = 50;

pub(crate) fn clamp_limit(limit: Option<usize>) -> usize {
    limit.unwrap_or(DEFAULT_PAGE_LIMIT).clamp(1, MAX_PAGE_LIMIT)
}

pub(crate) fn opt_str(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_limit_bounds() {
        assert_eq!(clamp_limit(None), DEFAULT_PAGE_LIMIT);
        assert_eq!(clamp_limit(Some(0)), 1);
        assert_eq!(clamp_limit(Some(9999)), MAX_PAGE_LIMIT);
        assert_eq!(clamp_limit(Some(25)), 25);
    }

    #[test]
    fn opt_str_trims_and_filters_empty() {
        assert_eq!(opt_str(None), None);
        assert_eq!(opt_str(Some("   ".to_string())), None);
        assert_eq!(
            opt_str(Some("  hello  ".to_string())),
            Some("hello".to_string())
        );
    }

    #[test]
    fn display_path_masks_home() {
        let home = Path::new("/tmp/sifony-test-home");
        assert_eq!(display_path(home, Some(home)), "~");
        assert_eq!(
            display_path(&home.join(".sifony/logs"), Some(home)),
            "~/.sifony/logs"
        );
        assert_eq!(
            display_path(Path::new("/var/log/x"), Some(home)),
            "/var/log/x"
        );
    }
}
