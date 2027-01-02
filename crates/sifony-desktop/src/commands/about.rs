use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const ABOUT_CACHE_TTL: Duration = Duration::from_secs(30);

fn about_cache() -> &'static Mutex<Option<(Instant, AboutEnv)>> {
    static CACHE: OnceLock<Mutex<Option<(Instant, AboutEnv)>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(None))
}

fn invalidate_about_cache() {
    if let Ok(mut guard) = about_cache().lock() {
        *guard = None;
    }
}

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone, Serialize)]
pub struct ExtensionHost {
    pub host: String,
    pub host_present: bool,
    pub installed: bool,
    pub version: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct AboutEnv {
    pub cli_installed: bool,
    pub cli_path: Option<String>,
    pub cli_manager: String,
    pub cli_version: Option<String>,
    pub cli_upgrade_cmd: Option<String>,
    pub extensions: Vec<ExtensionHost>,
}

#[derive(Debug, Clone, Serialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: String,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct CliUpdateResult {
    pub ok: bool,
    pub command: String,
    pub output: String,
}

fn user_home() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from)
}

fn find_cli_binary() -> Option<PathBuf> {
    let out = Command::new("which").arg("sifony").output().ok()?;
    if out.status.success() {
        let s = String::from_utf8_lossy(&out.stdout).trim().to_string();
        if !s.is_empty() {
            return Some(PathBuf::from(s));
        }
    }
    // Check common install paths that GUI apps miss when PATH is minimal.
    let home = user_home();
    let mut candidates = vec![
        PathBuf::from("/opt/homebrew/bin/sifony"),
        PathBuf::from("/opt/homebrew/opt/sifony/bin/sifony"),
        PathBuf::from("/usr/local/bin/sifony"),
        PathBuf::from("/usr/local/opt/sifony/bin/sifony"),
    ];
    if let Some(h) = &home {
        candidates.push(h.join(".local/bin/sifony"));
        candidates.push(h.join(".cargo/bin/sifony"));
    }
    candidates.into_iter().find(|p| p.exists())
}

fn detect_manager(path: &Path) -> (&'static str, Option<&'static str>) {
    let resolved = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let s = resolved.to_string_lossy().to_lowercase();
    let raw = path.to_string_lossy().to_lowercase();

    if s.contains("cellar") || s.contains("homebrew") || raw.contains("homebrew") {
        return ("Homebrew", Some("brew upgrade oldtechnologies/tap/sifony"));
    }
    if s.contains("/uv/tools/") || s.contains("\\uv\\tools\\") {
        return ("uv", Some("uv tool upgrade sifony"));
    }
    if s.contains(".cargo/bin") || s.contains("\\.cargo\\bin") {
        return ("Cargo", Some("cargo install sifony-cli"));
    }
    if s.contains("site-packages")
        || s.contains("pipx")
        || s.contains("pyenv")
        || s.contains("venv")
        || raw.contains(".local/bin/sifony")
    {
        return ("pip", Some("pip install -U sifony"));
    }
    ("Manual", None)
}

fn upgrade_args(manager: &str) -> Option<(&'static str, &'static [&'static str], &'static str)> {
    match manager {
        "Homebrew" => Some((
            "brew",
            &["upgrade", "oldtechnologies/tap/sifony"],
            "brew upgrade oldtechnologies/tap/sifony",
        )),
        "uv" => Some((
            "uv",
            &["tool", "upgrade", "sifony"],
            "uv tool upgrade sifony",
        )),
        "pip" => Some(("pip", &["install", "-U", "sifony"], "pip install -U sifony")),
        "Cargo" => Some((
            "cargo",
            &["install", "sifony-cli"],
            "cargo install sifony-cli",
        )),
        _ => None,
    }
}

fn parse_version_tuple(v: &str) -> Option<(u64, u64, u64)> {
    let clean = v.trim().trim_start_matches('v');
    let mut parts = clean.split(['.', '-']);
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().unwrap_or("0").parse().ok()?;
    let patch = parts.next().unwrap_or("0").parse().ok()?;
    Some((major, minor, patch))
}

fn parse_ext_version(fname: &str) -> Option<String> {
    let lower = fname.to_lowercase();
    let rest = lower
        .strip_prefix("oldtechnologies.sifony-")
        .or_else(|| lower.strip_prefix("sifony-"))?;
    let ver = rest.split('-').next()?;
    parse_version_tuple(ver).map(|(a, b, c)| format!("{a}.{b}.{c}"))
}

fn find_ext_version_in_dir(dir: &Path) -> (bool, Option<String>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return (false, None);
    };
    let mut installed = false;
    let mut best: Option<((u64, u64, u64), String)> = None;
    for e in entries.flatten() {
        let fname = e.file_name().to_string_lossy().to_string();
        let lower = fname.to_lowercase();
        if lower.starts_with("oldtechnologies.sifony")
            || lower.starts_with("sifony-")
            || lower == "sifony"
        {
            installed = true;
            if let Some(v) = parse_ext_version(&fname) {
                if let Some(t) = parse_version_tuple(&v) {
                    if best.as_ref().is_none_or(|(bt, _)| t > *bt) {
                        best = Some((t, v));
                    }
                }
            }
        }
    }
    (installed, best.map(|(_, v)| v))
}

fn detect_extensions() -> Vec<ExtensionHost> {
    let home = user_home();
    // Each entry lists candidate extension directories for one editor host (Open VSX & VS Code Marketplace).
    let hosts: &[(&str, &[&str])] = &[
        (
            "Antigravity",
            &[".antigravity-ide/extensions", ".antigravity/extensions"],
        ),
        ("VS Code", &[".vscode/extensions"]),
        ("Open VSX", &[".vscode-oss/extensions"]),
        ("Cursor", &[".cursor/extensions"]),
        ("Windsurf", &[".windsurf/extensions"]),
    ];
    hosts
        .iter()
        .map(|(name, rels)| {
            let mut host_present = false;
            let mut installed = false;
            let mut best: Option<((u64, u64, u64), String)> = None;
            if let Some(h) = &home {
                for rel in *rels {
                    let d = h.join(rel);
                    if d.is_dir() {
                        host_present = true;
                        let (found, ver) = find_ext_version_in_dir(&d);
                        if found {
                            installed = true;
                        }
                        if let Some(v) = ver {
                            if let Some(t) = parse_version_tuple(&v) {
                                if best.as_ref().is_none_or(|(bt, _)| t > *bt) {
                                    best = Some((t, v));
                                }
                            }
                        }
                    }
                }
            }
            ExtensionHost {
                host: (*name).to_string(),
                host_present,
                installed,
                version: best.map(|(_, v)| v),
            }
        })
        .collect()
}

fn is_allowed_url(url: &str) -> bool {
    if url.contains("..") || url.contains('\\') || url.chars().any(char::is_whitespace) {
        return false;
    }
    url == "https://www.sifony.com"
        || url == "https://www.sifony.com/"
        || url == "https://www.oldtechnologies.com"
        || url == "https://www.oldtechnologies.com/"
        || url == "https://github.com/oldtechnologies/sifony"
        || url.starts_with("https://github.com/oldtechnologies/sifony/")
}

#[tauri::command]
pub fn open_external_url(url: String) -> Result<(), String> {
    let trimmed = url.trim();
    if !is_allowed_url(trimmed) {
        return Err("URL is not in the allowlist.".to_string());
    }
    #[cfg(target_os = "macos")]
    let status = Command::new("open").arg(trimmed).status();
    #[cfg(target_os = "linux")]
    let status = Command::new("xdg-open").arg(trimmed).status();
    #[cfg(target_os = "windows")]
    let status = Command::new("cmd")
        .args(["/C", "start", "", trimmed])
        .status();
    match status {
        Ok(s) if s.success() => Ok(()),
        Ok(s) => Err(format!("Failed to open URL (exit {s}).")),
        Err(e) => Err(format!("Failed to open URL: {e}")),
    }
}

#[tauri::command]
pub fn get_about_env() -> AboutEnv {
    if let Ok(guard) = about_cache().lock() {
        if let Some((at, ref cached)) = *guard {
            if at.elapsed() < ABOUT_CACHE_TTL {
                return cached.clone();
            }
        }
    }
    let binary = find_cli_binary();
    let (cli_installed, cli_path, cli_manager, cli_version, cli_upgrade_cmd) = match binary {
        Some(p) => {
            let (mgr, cmd) = detect_manager(&p);
            let ver = Command::new(&p)
                .arg("--version")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                .filter(|s| !s.is_empty());
            (
                true,
                Some(super::display_path(&p, None)),
                mgr.to_string(),
                ver,
                cmd.map(str::to_string),
            )
        }
        None => (false, None, "Not installed".to_string(), None, None),
    };
    let env = AboutEnv {
        cli_installed,
        cli_path,
        cli_manager,
        cli_version,
        cli_upgrade_cmd,
        extensions: detect_extensions(),
    };
    if let Ok(mut guard) = about_cache().lock() {
        *guard = Some((Instant::now(), env.clone()));
    }
    env
}

#[tauri::command]
pub fn check_for_updates() -> UpdateCheckResult {
    let current = env!("CARGO_PKG_VERSION").to_string();
    let default_url = "https://github.com/oldtechnologies/sifony/releases".to_string();
    // Use system curl to avoid pulling an HTTP/TLS crate into the 4.6 MB binary.
    let out = Command::new("curl")
        .args([
            "-fsSL",
            "--max-time",
            "6",
            "-H",
            "Accept: application/vnd.github+json",
            "https://api.github.com/repos/oldtechnologies/sifony/releases/latest",
        ])
        .output();

    let out = match out {
        Ok(o) if o.status.success() => o,
        Ok(o) => {
            let err = String::from_utf8_lossy(&o.stderr).trim().to_string();
            return UpdateCheckResult {
                current_version: current,
                latest_version: None,
                update_available: false,
                release_url: default_url,
                error: Some(if err.is_empty() {
                    "Could not reach GitHub releases.".to_string()
                } else {
                    err
                }),
            };
        }
        Err(e) => {
            return UpdateCheckResult {
                current_version: current,
                latest_version: None,
                update_available: false,
                release_url: default_url,
                error: Some(e.to_string()),
            };
        }
    };

    let json: Value = match serde_json::from_slice(&out.stdout) {
        Ok(v) => v,
        Err(e) => {
            return UpdateCheckResult {
                current_version: current,
                latest_version: None,
                update_available: false,
                release_url: default_url,
                error: Some(format!("Invalid response: {e}")),
            };
        }
    };

    let tag = json
        .get("tag_name")
        .and_then(Value::as_str)
        .map(|s| s.trim_start_matches('v').to_string());
    let release_url = json
        .get("html_url")
        .and_then(Value::as_str)
        .map(str::to_string)
        .unwrap_or(default_url);
    let update_available = match (
        parse_version_tuple(&current),
        tag.as_deref().and_then(parse_version_tuple),
    ) {
        (Some(cur), Some(lat)) => lat > cur,
        _ => false,
    };

    UpdateCheckResult {
        current_version: current,
        latest_version: tag,
        update_available,
        release_url,
        error: None,
    }
}

fn is_executable_file(path: &Path) -> bool {
    if !path.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::metadata(path)
            .map(|m| m.permissions().mode() & 0o111 != 0)
            .unwrap_or(false)
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// Resolve a CLI executable from `PATH` plus common macOS/Linux user bin dirs
/// so GUI launches from Finder/Spotlight still find Homebrew, pip3, and IDEs.
fn resolve_tool(name: &str) -> Option<PathBuf> {
    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(name);
            if is_executable_file(&candidate) {
                return Some(candidate);
            }
        }
    }
    let mut extras = vec![
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
        PathBuf::from("/usr/bin"),
    ];
    if let Some(h) = user_home() {
        extras.push(h.join(".local/bin"));
        extras.push(h.join(".cargo/bin"));
    }
    for dir in extras {
        let candidate = dir.join(name);
        if is_executable_file(&candidate) {
            return Some(candidate);
        }
    }
    #[cfg(target_os = "macos")]
    {
        let app_bins: &[(&str, &str)] = &[
            (
                "antigravity",
                "/Applications/Antigravity IDE.app/Contents/Resources/app/bin/antigravity-ide",
            ),
            (
                "antigravity",
                "/Applications/Antigravity.app/Contents/Resources/app/bin/antigravity",
            ),
            (
                "code",
                "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
            ),
            (
                "cursor",
                "/Applications/Cursor.app/Contents/Resources/app/bin/cursor",
            ),
            (
                "windsurf",
                "/Applications/Windsurf.app/Contents/Resources/app/bin/windsurf",
            ),
            (
                "codium",
                "/Applications/VSCodium.app/Contents/Resources/app/bin/codium",
            ),
        ];
        for (bin, full) in app_bins {
            if *bin == name {
                let p = PathBuf::from(full);
                if is_executable_file(&p) {
                    return Some(p);
                }
            }
        }
    }
    None
}

fn resolve_upgrade_command(binary: &Path, prog: &str, args: &[&str]) -> (PathBuf, Vec<String>) {
    let base_args: Vec<String> = args.iter().map(|s| (*s).to_string()).collect();
    if prog == "pip" {
        let bin_str = binary.to_string_lossy().to_lowercase();
        let resolved_str = fs::canonicalize(binary)
            .unwrap_or_else(|_| binary.to_path_buf())
            .to_string_lossy()
            .to_lowercase();
        if bin_str.contains("pipx") || resolved_str.contains("pipx") {
            if let Some(pipx) = resolve_tool("pipx") {
                return (pipx, vec!["upgrade".to_string(), "sifony".to_string()]);
            }
        }
        // Prefer pip/python inside the canonicalized or symlink binary's own environment directory.
        let mut candidate_dirs: Vec<PathBuf> = Vec::new();
        let canonical = fs::canonicalize(binary).unwrap_or_else(|_| binary.to_path_buf());
        if let Some(d) = canonical.parent() {
            candidate_dirs.push(d.to_path_buf());
        }
        if let Some(d) = binary.parent() {
            if !candidate_dirs.iter().any(|p| p == d) {
                candidate_dirs.push(d.to_path_buf());
            }
        }
        for bin_dir in candidate_dirs {
            for candidate_name in ["pip", "pip3"] {
                let sibling = bin_dir.join(candidate_name);
                if is_executable_file(&sibling) {
                    return (sibling, base_args);
                }
            }
            for py_name in ["python3", "python"] {
                let sibling = bin_dir.join(py_name);
                if is_executable_file(&sibling) {
                    let mut next = vec!["-m".to_string(), "pip".to_string()];
                    next.extend(base_args);
                    return (sibling, next);
                }
            }
        }
    }
    if let Some(found) = resolve_tool(prog) {
        return (found, base_args);
    }
    if prog == "pip" {
        if let Some(pip3) = resolve_tool("pip3") {
            return (pip3, base_args);
        }
        if let Some(py3) = resolve_tool("python3") {
            let mut next = vec!["-m".to_string(), "pip".to_string()];
            next.extend(base_args);
            return (py3, next);
        }
    }
    (PathBuf::from(prog), base_args)
}

#[tauri::command]
pub async fn run_cli_update() -> Result<CliUpdateResult, String> {
    tauri::async_runtime::spawn_blocking(run_cli_update_sync)
        .await
        .map_err(|e| format!("CLI update task failed: {e}"))
}

fn run_cli_update_sync() -> CliUpdateResult {
    let Some(binary) = find_cli_binary() else {
        return CliUpdateResult {
            ok: false,
            command: String::new(),
            output: "Sifony CLI is not installed.".to_string(),
        };
    };
    let (manager, _) = detect_manager(&binary);
    let Some((prog, args, display_cmd)) = upgrade_args(manager) else {
        return CliUpdateResult {
            ok: false,
            command: String::new(),
            output: format!("Cannot auto-update CLI managed via {manager}."),
        };
    };
    let (resolved_prog, resolved_args) = resolve_upgrade_command(&binary, prog, args);
    if manager == "Homebrew" {
        // Refresh tap metadata first so newly published releases are visible immediately.
        let _ = Command::new(&resolved_prog)
            .args(["update", "--quiet"])
            .output();
    }
    let mut cmd_out = Command::new(&resolved_prog).args(&resolved_args).output();
    // Homebrew/Debian Python rejects bare pip installs under PEP 668; retry safely with --user --break-system-packages.
    if let Ok(ref out) = cmd_out {
        let stderr = String::from_utf8_lossy(&out.stderr);
        if !out.status.success()
            && manager == "pip"
            && stderr.contains("externally-managed-environment")
        {
            let mut retry_args = resolved_args.clone();
            retry_args.push("--user".to_string());
            retry_args.push("--break-system-packages".to_string());
            cmd_out = Command::new(&resolved_prog).args(&retry_args).output();
        }
    }
    let res = match cmd_out {
        Ok(out) => {
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
            let combined = [stdout, stderr]
                .into_iter()
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n");
            CliUpdateResult {
                ok: out.status.success(),
                command: display_cmd.to_string(),
                output: if combined.is_empty() {
                    if out.status.success() {
                        "CLI updated."
                    } else {
                        "Update command failed."
                    }
                    .to_string()
                } else {
                    combined
                },
            }
        }
        Err(e) => CliUpdateResult {
            ok: false,
            command: display_cmd.to_string(),
            output: format!("Failed to run {display_cmd}: {e}"),
        },
    };
    invalidate_about_cache();
    res
}

#[tauri::command]
pub async fn run_extension_update() -> Result<CliUpdateResult, String> {
    tauri::async_runtime::spawn_blocking(run_extension_update_sync)
        .await
        .map_err(|e| format!("Extension update task failed: {e}"))
}

fn run_extension_update_sync() -> CliUpdateResult {
    let exts = detect_extensions();
    let targets: Vec<(&str, &str)> = exts
        .iter()
        .filter(|e| e.installed)
        .filter_map(|e| match e.host.as_str() {
            "Antigravity" => Some(("Antigravity", "antigravity")),
            "VS Code" => Some(("VS Code", "code")),
            "Open VSX" => Some(("Open VSX", "codium")),
            "Cursor" => Some(("Cursor", "cursor")),
            "Windsurf" => Some(("Windsurf", "windsurf")),
            _ => None,
        })
        .collect();

    if targets.is_empty() {
        return CliUpdateResult {
            ok: false,
            command: String::new(),
            output: "No supported IDE with Sifony extension detected.".to_string(),
        };
    }

    let mut logs = Vec::new();
    let mut any_ok = false;
    for (host, cmd) in targets {
        let Some(resolved) = resolve_tool(cmd) else {
            logs.push(format!("{host}: CLI '{cmd}' not found in PATH"));
            continue;
        };
        match Command::new(resolved)
            .args(["--install-extension", "oldtechnologies.sifony", "--force"])
            .output()
        {
            Ok(out) if out.status.success() => {
                let stdout = String::from_utf8_lossy(&out.stdout).to_lowercase();
                if stdout.contains("already installed") {
                    logs.push(format!(
                        "{host}: already installed (no newer version in marketplace)"
                    ));
                } else {
                    any_ok = true;
                    logs.push(format!("{host}: updated"));
                }
            }
            Ok(out) => {
                let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
                logs.push(format!(
                    "{host}: failed ({})",
                    if err.is_empty() { "exit error" } else { &err }
                ));
            }
            Err(_) => {
                logs.push(format!("{host}: CLI '{cmd}' not found in PATH"));
            }
        }
    }
    invalidate_about_cache();
    CliUpdateResult {
        ok: any_ok,
        command: "extension update".to_string(),
        output: logs.join("\n"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_tuple_comparison() {
        assert!(parse_version_tuple("v0.2.2") > parse_version_tuple("0.2.1"));
        assert!(parse_version_tuple("0.2.1") == parse_version_tuple("v0.2.1"));
        assert!(parse_version_tuple("0.10.0") > parse_version_tuple("0.9.9"));
        assert_eq!(parse_version_tuple("bad"), None);
    }

    #[test]
    fn detect_manager_known_paths() {
        assert_eq!(
            detect_manager(Path::new("/opt/homebrew/Cellar/sifony/0.2.1/bin/sifony")).0,
            "Homebrew"
        );
        assert_eq!(
            detect_manager(Path::new(
                "/Users/a/.local/share/uv/tools/sifony/bin/sifony"
            ))
            .0,
            "uv"
        );
        assert_eq!(
            detect_manager(Path::new("/Users/a/.cargo/bin/sifony")).0,
            "Cargo"
        );
    }

    #[test]
    fn ext_version_parsing() {
        assert_eq!(
            parse_ext_version("oldtechnologies.sifony-0.2.2-universal"),
            Some("0.2.2".to_string())
        );
        assert_eq!(parse_ext_version("sifony-0.1.5"), Some("0.1.5".to_string()));
        assert_eq!(parse_ext_version("other.ext-1.0.0"), None);
    }

    #[test]
    fn url_allowlist_strict() {
        assert!(is_allowed_url("https://www.sifony.com"));
        assert!(is_allowed_url("https://www.oldtechnologies.com"));
        assert!(is_allowed_url(
            "https://github.com/oldtechnologies/sifony/releases"
        ));
        assert!(!is_allowed_url(
            "https://github.com/oldtechnologies/sifony-evil"
        ));
        assert!(!is_allowed_url("https://evil.example.com"));
        assert!(!is_allowed_url("file:///etc/passwd"));
    }
}
