use std::fs;
use std::path::Path;

use serde::Serialize;
use serde_json::{json, Value};

use sifony_core::agents::{detect_agents, find_agent_spec, AGENT_SPECS};
use sifony_core::{home_dir, mcp_tools_schema};

#[derive(Debug, Clone, Serialize)]
pub struct SteeringTarget {
    pub agent_id: String,
    pub display_name: String,
    pub detected: bool,
    pub rules_file: Option<String>,
    pub rules_exists: bool,
    pub rules_has_sifony: bool,
    pub mcp_file: Option<String>,
    pub mcp_exists: bool,
    pub mcp_has_sifony: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct HooksPayload {
    pub targets: Vec<SteeringTarget>,
    pub mcp_snippet: String,
    pub steering_snippet: String,
    pub tool_count: usize,
}

const STEERING_MARKER: &str = "# Sifony Shared Context";
const STEERING_SNIPPET: &str = r#"# Sifony Shared Context
- Use Sifony MCP tools (`recall`, `search`, `record`, `digest`, `pin`, `profile`, `metrics`) to share decisions and context across agents.
- Call `profile` once per session to load user preferences.
- Call `pin` for durable decisions, and never save secrets or tokens.
"#;

fn write_atomic(path: &Path, content: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| e.to_string())?;
    }
    let tmp = path.with_file_name(format!(
        ".{}.tmp",
        path.file_name().and_then(|n| n.to_str()).unwrap_or("sifony")
    ));
    fs::write(&tmp, content).map_err(|e| e.to_string())?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

#[tauri::command]
pub fn get_hooks_info() -> HooksPayload {
    let root = home_dir(None);
    let detected = detect_agents(None, true);

    let targets = AGENT_SPECS
        .iter()
        .map(|spec| {
            let is_det = detected.iter().any(|d| d.id == spec.id && d.detected);
            let (rules_exists, rules_has_sifony) = spec
                .rules_file
                .map(|rel| {
                    let p = root.join(rel);
                    if p.is_file() {
                        let has = fs::read_to_string(&p)
                            .map(|s| s.contains(STEERING_MARKER))
                            .unwrap_or(false);
                        (true, has)
                    } else {
                        (false, false)
                    }
                })
                .unwrap_or((false, false));

            let (mcp_exists, mcp_has_sifony) = spec
                .mcp_config_path
                .map(|rel| {
                    let p = root.join(rel);
                    if p.is_file() {
                        let has = fs::read_to_string(&p)
                            .ok()
                            .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                            .and_then(|v| {
                                v.get(spec.mcp_root_key)
                                    .and_then(|m| m.get("sifony"))
                                    .map(|_| true)
                            })
                            .unwrap_or(false);
                        (true, has)
                    } else {
                        (false, false)
                    }
                })
                .unwrap_or((false, false));

            SteeringTarget {
                agent_id: spec.id.to_string(),
                display_name: spec.display_name.to_string(),
                detected: is_det,
                rules_file: spec.rules_file.map(|s| format!("~/{s}")),
                rules_exists,
                rules_has_sifony,
                mcp_file: spec.mcp_config_path.map(|s| format!("~/{s}")),
                mcp_exists,
                mcp_has_sifony,
            }
        })
        .collect();

    let mcp_snippet = serde_json::to_string_pretty(&json!({
        "mcpServers": {
            "sifony": {
                "command": "sifony",
                "args": ["mcp"]
            }
        }
    }))
    .unwrap_or_default();

    let tool_count = mcp_tools_schema()
        .as_array()
        .map(|a| a.len())
        .unwrap_or(7);

    let custom_steering = home_dir(None).join(".sifony/steering.md");
    let steering_snippet = fs::read_to_string(&custom_steering)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| STEERING_SNIPPET.to_string());

    HooksPayload {
        targets,
        mcp_snippet,
        steering_snippet,
        tool_count,
    }
}

#[tauri::command]
pub fn save_steering_snippet(content: String) -> Result<(), String> {
    let path = home_dir(None).join(".sifony/steering.md");
    write_atomic(&path, &content)
}

#[tauri::command]
pub fn write_steering_rules(agent_id: String) -> Result<String, String> {
    let spec = find_agent_spec(&agent_id)
        .ok_or_else(|| format!("Unknown agent '{agent_id}'"))?;
    let rel = spec
        .rules_file
        .ok_or_else(|| format!("{} does not define a rules file", spec.display_name))?;
    let path = home_dir(None).join(rel);
    let existing = fs::read_to_string(&path).unwrap_or_default();
    if existing.contains(STEERING_MARKER) {
        return Ok(format!("~/{rel} already includes Sifony steering"));
    }
    let next = if existing.trim().is_empty() {
        STEERING_SNIPPET.to_string()
    } else {
        format!("{}\n\n{STEERING_SNIPPET}", existing.trim_end())
    };
    write_atomic(&path, &next)?;
    Ok(format!("Updated ~/{rel}"))
}

#[tauri::command]
pub fn remove_steering_rules(agent_id: String) -> Result<String, String> {
    let spec = find_agent_spec(&agent_id)
        .ok_or_else(|| format!("Unknown agent '{agent_id}'"))?;
    let rel = spec
        .rules_file
        .ok_or_else(|| format!("{} does not define a rules file", spec.display_name))?;
    let path = home_dir(None).join(rel);
    if !path.is_file() {
        return Ok(format!("~/{rel} does not exist"));
    }
    let existing = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let cleaned = existing
        .replace(STEERING_SNIPPET.trim_end(), "")
        .replace(STEERING_SNIPPET, "")
        .trim()
        .to_string();
    let body = if cleaned.is_empty() {
        String::new()
    } else {
        format!("{cleaned}\n")
    };
    write_atomic(&path, &body)?;
    Ok(format!("Disabled Sifony steering in ~/{rel}"))
}

#[tauri::command]
pub fn connect_agent_mcp(agent_id: String) -> Result<String, String> {
    let spec = find_agent_spec(&agent_id)
        .ok_or_else(|| format!("Unknown agent '{agent_id}'"))?;
    let rel = spec
        .mcp_config_path
        .ok_or_else(|| format!("{} does not define an MCP config path", spec.display_name))?;
    let path = home_dir(None).join(rel);
    let mut doc = if path.is_file() {
        let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
        serde_json::from_str::<Value>(&raw)
            .map_err(|e| format!("Invalid JSON in ~/{rel}: {e}"))?
    } else {
        json!({})
    };
    if !doc.is_object() {
        return Err(format!("Expected JSON object in ~/{rel}"));
    }
    let root = doc.as_object_mut().ok_or("Invalid JSON object")?;
    let servers = root
        .entry(spec.mcp_root_key.to_string())
        .or_insert_with(|| json!({}));
    let servers_obj = servers
        .as_object_mut()
        .ok_or_else(|| format!("Expected object for '{}' in ~/{rel}", spec.mcp_root_key))?;
    servers_obj.insert(
        "sifony".to_string(),
        json!({ "command": "sifony", "args": ["mcp"] }),
    );
    let body = format!(
        "{}\n",
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?
    );
    write_atomic(&path, &body)?;
    Ok(format!("Connected Sifony MCP in ~/{rel}"))
}

#[tauri::command]
pub fn disconnect_agent_mcp(agent_id: String) -> Result<String, String> {
    let spec = find_agent_spec(&agent_id)
        .ok_or_else(|| format!("Unknown agent '{agent_id}'"))?;
    let rel = spec
        .mcp_config_path
        .ok_or_else(|| format!("{} does not define an MCP config path", spec.display_name))?;
    let path = home_dir(None).join(rel);
    if !path.is_file() {
        return Ok(format!("Sifony MCP is not configured in ~/{rel}"));
    }
    let raw = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    let mut doc = serde_json::from_str::<Value>(&raw)
        .map_err(|e| format!("Invalid JSON in ~/{rel}: {e}"))?;
    if let Some(servers) = doc
        .get_mut(spec.mcp_root_key)
        .and_then(|v| v.as_object_mut())
    {
        servers.remove("sifony");
    }
    let body = format!(
        "{}\n",
        serde_json::to_string_pretty(&doc).map_err(|e| e.to_string())?
    );
    write_atomic(&path, &body)?;
    Ok(format!("Disconnected Sifony MCP from ~/{rel}"))
}
