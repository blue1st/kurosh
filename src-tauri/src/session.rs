use crate::config::{ensure_initialized, sessions_dir};
use crate::hosts::validate_alias;
use crate::local_refs::{normalize_reference_dirs, ReferenceDir};
use chrono::Local;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionLogEntry {
    pub timestamp: String,
    pub target_id: String,
    pub session_id: String,
    pub kind: String, // "session_meta" | "session_renamed" | "user_prompt" | "llm_plan" | "command_executed" | "command_skipped" | "error"
    pub payload: serde_json::Value,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionSummary {
    pub session_id: String,
    pub target_id: String,
    pub title: String,
    pub created_at: String,
    pub updated_at: String,
    pub entry_count: usize,
    pub command_count: usize,
    pub bytes: u64,
    pub path: String,
    pub archived: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archived_at: Option<String>,
}

fn validate_session_id(session_id: &str) -> Result<(), String> {
    let trimmed = session_id.trim();
    if trimmed.is_empty()
        || trimmed.contains("..")
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        return Err(format!("Invalid session id: {session_id}"));
    }
    Ok(())
}

fn session_file_path(target_id: &str, session_id: &str) -> Result<PathBuf, String> {
    validate_alias(target_id)?;
    validate_session_id(session_id)?;
    let dir = sessions_dir()?.join(target_id);
    fs::create_dir_all(&dir).map_err(|e| format!("Failed to create session dir: {e}"))?;
    Ok(dir.join(format!("{session_id}.jsonl")))
}

fn generate_session_id() -> String {
    let now = Local::now();
    let nanos = now.timestamp_subsec_micros();
    format!("{}-{:04x}", now.format("%Y%m%d-%H%M%S"), nanos & 0xffff)
}

fn truncate_title(s: &str, max_chars: usize) -> String {
    let single_line = s.lines().next().unwrap_or("").trim();
    let count = single_line.chars().count();
    if count <= max_chars {
        single_line.to_string()
    } else {
        let head: String = single_line.chars().take(max_chars).collect();
        format!("{head}…")
    }
}

pub fn create_session(target_id: &str, title: Option<&str>) -> Result<SessionSummary, String> {
    ensure_initialized()?;
    validate_alias(target_id)?;

    let session_id = generate_session_id();
    let clean_title = title
        .map(|t| t.trim())
        .filter(|t| !t.is_empty())
        .unwrap_or("新しいセッション")
        .to_string();

    append_log(
        target_id,
        &session_id,
        "session_meta",
        json!({ "title": clean_title }),
    )?;

    let path = session_file_path(target_id, &session_id)?;
    summarize_session_file(target_id, &session_id, &path)
        .ok_or_else(|| "Failed to read newly created session".to_string())
}

pub fn append_log(
    target_id: &str,
    session_id: &str,
    kind: &str,
    payload: serde_json::Value,
) -> Result<(), String> {
    ensure_initialized()?;
    let path = session_file_path(target_id, session_id)?;

    let entry = SessionLogEntry {
        timestamp: Local::now().to_rfc3339(),
        target_id: target_id.to_string(),
        session_id: session_id.to_string(),
        kind: kind.to_string(),
        payload,
    };

    let line = serde_json::to_string(&entry)
        .map_err(|e| format!("Failed to serialize session entry: {e}"))?;

    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("Failed to open session log {}: {e}", path.display()))?;

    writeln!(file, "{line}")
        .map_err(|e| format!("Failed to write session log {}: {e}", path.display()))?;

    Ok(())
}

pub fn rename_session(target_id: &str, session_id: &str, title: &str) -> Result<SessionSummary, String> {
    let trimmed = title.trim();
    if trimmed.is_empty() {
        return Err("Session title cannot be empty".to_string());
    }
    append_log(
        target_id,
        session_id,
        "session_renamed",
        json!({ "title": trimmed }),
    )?;
    let path = session_file_path(target_id, session_id)?;
    summarize_session_file(target_id, session_id, &path)
        .ok_or_else(|| "Failed to summarize renamed session".to_string())
}

pub fn archive_session(target_id: &str, session_id: &str) -> Result<SessionSummary, String> {
    append_log(target_id, session_id, "session_archived", json!({}))?;
    let path = session_file_path(target_id, session_id)?;
    summarize_session_file(target_id, session_id, &path)
        .ok_or_else(|| "Failed to summarize archived session".to_string())
}

pub fn unarchive_session(target_id: &str, session_id: &str) -> Result<SessionSummary, String> {
    append_log(target_id, session_id, "session_unarchived", json!({}))?;
    let path = session_file_path(target_id, session_id)?;
    summarize_session_file(target_id, session_id, &path)
        .ok_or_else(|| "Failed to summarize unarchived session".to_string())
}

pub fn is_session_archived(target_id: &str, session_id: &str) -> Result<bool, String> {
    let entries = read_session_entries(target_id, session_id)?;
    let mut archived = false;
    for e in entries {
        match e.kind.as_str() {
            "session_archived" => archived = true,
            "session_unarchived" => archived = false,
            _ => {}
        }
    }
    Ok(archived)
}

pub fn get_session_reference_dirs(
    target_id: &str,
    session_id: &str,
) -> Result<Vec<ReferenceDir>, String> {
    let entries = read_session_entries(target_id, session_id)?;
    let mut latest: Vec<ReferenceDir> = Vec::new();
    for e in entries {
        if e.kind == "session_refs_updated" {
            if let Some(val) = e.payload.get("reference_dirs") {
                if let Ok(parsed) = serde_json::from_value::<Vec<ReferenceDir>>(val.clone()) {
                    latest = normalize_reference_dirs(parsed);
                }
            }
        }
    }
    Ok(latest)
}

pub fn set_session_reference_dirs(
    target_id: &str,
    session_id: &str,
    reference_dirs: Vec<ReferenceDir>,
) -> Result<Vec<ReferenceDir>, String> {
    let normalized = normalize_reference_dirs(reference_dirs);
    append_log(
        target_id,
        session_id,
        "session_refs_updated",
        json!({ "reference_dirs": normalized }),
    )?;
    Ok(normalized)
}

pub fn delete_session(target_id: &str, session_id: &str) -> Result<(), String> {
    ensure_initialized()?;
    let path = session_file_path(target_id, session_id)?;
    if path.exists() {
        fs::remove_file(&path)
            .map_err(|e| format!("Failed to delete session {}: {e}", path.display()))?;
    }
    Ok(())
}

fn parse_entries_from_file(path: &Path, fallback_target: &str, fallback_session: &str) -> Vec<SessionLogEntry> {
    let Ok(content) = fs::read_to_string(path) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if let Ok(entry) = serde_json::from_str::<SessionLogEntry>(trimmed) {
            out.push(entry);
        } else if let Ok(v) = serde_json::from_str::<serde_json::Value>(trimmed) {
            // Backward compatibility with legacy v0 entries that used `host` instead of `target_id`
            let timestamp = v
                .get("timestamp")
                .and_then(|x| x.as_str())
                .unwrap_or_default()
                .to_string();
            let target_id = v
                .get("target_id")
                .or_else(|| v.get("host"))
                .and_then(|x| x.as_str())
                .unwrap_or(fallback_target)
                .to_string();
            let kind = v
                .get("kind")
                .and_then(|x| x.as_str())
                .unwrap_or("unknown")
                .to_string();
            let payload = v.get("payload").cloned().unwrap_or(serde_json::Value::Null);
            out.push(SessionLogEntry {
                timestamp,
                target_id,
                session_id: fallback_session.to_string(),
                kind,
                payload,
            });
        }
    }
    out
}

fn summarize_session_file(
    target_id: &str,
    session_id: &str,
    path: &Path,
) -> Option<SessionSummary> {
    let meta = fs::metadata(path).ok()?;
    let entries = parse_entries_from_file(path, target_id, session_id);

    let mut title = String::new();
    let mut custom_renamed = false;
    let mut first_prompt: Option<String> = None;
    let mut created_at = String::new();
    let mut updated_at = String::new();
    let mut command_count = 0usize;
    let mut archived = false;
    let mut archived_at: Option<String> = None;

    for e in &entries {
        if created_at.is_empty() {
            created_at = e.timestamp.clone();
        }
        updated_at = e.timestamp.clone();

        match e.kind.as_str() {
            "session_meta" => {
                if let Some(t) = e.payload.get("title").and_then(|x| x.as_str()) {
                    if !custom_renamed {
                        title = t.to_string();
                    }
                }
            }
            "session_renamed" => {
                if let Some(t) = e.payload.get("title").and_then(|x| x.as_str()) {
                    title = t.to_string();
                    custom_renamed = true;
                }
            }
            "session_archived" => {
                archived = true;
                archived_at = Some(e.timestamp.clone());
            }
            "session_unarchived" => {
                archived = false;
                archived_at = None;
            }
            "user_prompt" => {
                if first_prompt.is_none() {
                    if let Some(p) = e.payload.get("prompt").and_then(|x| x.as_str()) {
                        first_prompt = Some(truncate_title(p, 38));
                    }
                }
            }
            "command_executed" | "human_command_executed" => {
                command_count += 1;
            }
            _ => {}
        }
    }

    let final_title = if custom_renamed && !title.is_empty() {
        title
    } else if let Some(fp) = first_prompt {
        fp
    } else if !title.is_empty() {
        title
    } else {
        session_id.to_string()
    };

    Some(SessionSummary {
        session_id: session_id.to_string(),
        target_id: target_id.to_string(),
        title: final_title,
        created_at,
        updated_at,
        entry_count: entries.len(),
        command_count,
        bytes: meta.len(),
        path: path.to_string_lossy().to_string(),
        archived,
        archived_at,
    })
}

pub fn list_sessions(filter_target: Option<&str>) -> Result<Vec<SessionSummary>, String> {
    ensure_initialized()?;
    let root = sessions_dir()?;
    let mut items = Vec::new();

    if let Ok(entries) = fs::read_dir(&root) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                let Some(target_id) = path.file_name().and_then(|n| n.to_str()).map(String::from) else {
                    continue;
                };
                if let Some(filter) = filter_target {
                    if target_id != filter {
                        continue;
                    }
                }
                if let Ok(files) = fs::read_dir(&path) {
                    for f in files.flatten() {
                        let fpath = f.path();
                        if fpath.extension().and_then(|e| e.to_str()) != Some("jsonl") {
                            continue;
                        }
                        if let Some(session_id) = fpath.file_stem().and_then(|s| s.to_str()) {
                            if let Some(summary) =
                                summarize_session_file(&target_id, session_id, &fpath)
                            {
                                items.push(summary);
                            }
                        }
                    }
                }
            }
        }
    }

    items.sort_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| b.session_id.cmp(&a.session_id))
    });
    Ok(items)
}

pub fn read_session_entries(
    target_id: &str,
    session_id: &str,
) -> Result<Vec<SessionLogEntry>, String> {
    ensure_initialized()?;
    let path = session_file_path(target_id, session_id)?;
    if !path.exists() {
        return Ok(Vec::new());
    }
    Ok(parse_entries_from_file(&path, target_id, session_id))
}
