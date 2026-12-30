use crate::config::{
    configured_workspace_path, expand_user_path, is_shared_workspace, local_overrides_path,
    playbooks_dir, targets_dir, workspace_dir, SafetyConfig,
};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Optional team-shared metadata & safety policy stored at `<workspace>/workspace.yaml`.
/// Safe to commit to Git (contains no secrets or personal paths).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct SharedWorkspaceManifest {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra_readonly_whitelist: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WorkspaceStatus {
    pub configured_path: Option<String>,
    pub resolved_path: String,
    pub is_shared_workspace: bool,
    pub workspace_name: Option<String>,
    pub exists: bool,
    pub is_git_repo: bool,
    pub git_branch: Option<String>,
    pub git_dirty_count: usize,
    pub git_dirty_files: Vec<String>,
    pub targets_dir: String,
    pub playbooks_dir: String,
    pub overrides_path: String,
    pub manifest_path: String,
    pub extra_readonly_count: usize,
}

pub fn workspace_manifest_path(ws_dir: &Path) -> PathBuf {
    ws_dir.join("workspace.yaml")
}

pub fn load_workspace_manifest(ws_dir: &Path) -> SharedWorkspaceManifest {
    let path = workspace_manifest_path(ws_dir);
    let Ok(raw) = fs::read_to_string(&path) else {
        return SharedWorkspaceManifest::default();
    };
    serde_yaml::from_str(&raw).unwrap_or_default()
}

/// Merge local user `SafetyConfig` with any team-shared `extra_readonly_whitelist`
/// declared in `<workspace>/workspace.yaml`.
pub fn effective_safety_config(local: &SafetyConfig) -> SafetyConfig {
    let mut merged = local.clone();
    if let Ok(ws) = workspace_dir() {
        let manifest = load_workspace_manifest(&ws);
        for prefix in manifest.extra_readonly_whitelist {
            let trimmed = prefix.trim();
            if !trimmed.is_empty() && !merged.readonly_whitelist.iter().any(|p| p == trimmed) {
                merged.readonly_whitelist.push(trimmed.to_string());
            }
        }
    }
    merged
}

fn inspect_git(ws_dir: &Path) -> (bool, Option<String>, usize, Vec<String>) {
    if !ws_dir.exists() {
        return (false, None, 0, Vec::new());
    }

    let is_repo = Command::new("git")
        .arg("-C")
        .arg(ws_dir)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .ok()
        .is_some_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true");

    if !is_repo {
        return (false, None, 0, Vec::new());
    }

    let branch = Command::new("git")
        .arg("-C")
        .arg(ws_dir)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    let mut dirty_files = Vec::new();
    let mut dirty_count = 0usize;
    if let Ok(out) = Command::new("git")
        .arg("-C")
        .arg(ws_dir)
        .args(["status", "--porcelain", "--untracked-files=all"])
        .output()
    {
        if out.status.success() {
            let text = String::from_utf8_lossy(&out.stdout);
            for line in text.lines() {
                if line.trim().is_empty() {
                    continue;
                }
                dirty_count += 1;
                if dirty_files.len() < 30 {
                    dirty_files.push(line.to_string());
                }
            }
        }
    }

    (true, branch, dirty_count, dirty_files)
}

pub fn get_workspace_status() -> Result<WorkspaceStatus, String> {
    let configured = configured_workspace_path();
    let resolved = workspace_dir()?;
    let shared = is_shared_workspace()?;
    let exists = resolved.exists();
    let manifest = load_workspace_manifest(&resolved);
    let manifest_path = workspace_manifest_path(&resolved);

    let fallback_name = resolved
        .file_name()
        .and_then(|n| n.to_str())
        .map(String::from);
    let workspace_name = manifest
        .name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(String::from)
        .or(fallback_name);

    let (is_git_repo, git_branch, git_dirty_count, git_dirty_files) = inspect_git(&resolved);
    let extra_readonly_count = manifest
        .extra_readonly_whitelist
        .iter()
        .filter(|s| !s.trim().is_empty())
        .count();

    Ok(WorkspaceStatus {
        configured_path: configured,
        resolved_path: resolved.to_string_lossy().to_string(),
        is_shared_workspace: shared,
        workspace_name,
        exists,
        is_git_repo,
        git_branch,
        git_dirty_count,
        git_dirty_files,
        targets_dir: targets_dir()?.to_string_lossy().to_string(),
        playbooks_dir: playbooks_dir()?.to_string_lossy().to_string(),
        overrides_path: local_overrides_path()?.to_string_lossy().to_string(),
        manifest_path: manifest_path.to_string_lossy().to_string(),
        extra_readonly_count,
    })
}

/// Initialize a directory with `targets/`, `playbooks/`, and an optional `workspace.yaml`
/// ready for Git tracking.
pub fn init_workspace_directory(raw_path: &str, name: Option<&str>) -> Result<WorkspaceStatus, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("ワークスペースのパスを入力してください。".to_string());
    }
    let dir = expand_user_path(trimmed);
    fs::create_dir_all(dir.join("targets"))
        .map_err(|e| format!("targets ディレクトリの作成に失敗しました: {e}"))?;
    fs::create_dir_all(dir.join("playbooks"))
        .map_err(|e| format!("playbooks ディレクトリの作成に失敗しました: {e}"))?;

    let manifest_path = workspace_manifest_path(&dir);
    if !manifest_path.exists() {
        let ws_name = name
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(String::from)
            .or_else(|| {
                dir.file_name()
                    .and_then(|n| n.to_str())
                    .map(String::from)
            })
            .unwrap_or_else(|| "Team Ops".to_string());

        let starter = format!(
            "# Kurosh shared workspace manifest (safe to commit to Git)\n\
name: {ws_name}\n\
# Team-shared additional read-only SSH/local command prefixes (merged with personal config):\n\
# extra_readonly_whitelist:\n\
#   - \"myctl status\"\n"
        );
        fs::write(&manifest_path, starter)
            .map_err(|e| format!("workspace.yaml の作成に失敗しました: {e}"))?;
    }

    // Build status for the requested directory directly (even before config.yaml is saved)
    let manifest = load_workspace_manifest(&dir);
    let (is_git_repo, git_branch, git_dirty_count, git_dirty_files) = inspect_git(&dir);
    let extra_readonly_count = manifest
        .extra_readonly_whitelist
        .iter()
        .filter(|s| !s.trim().is_empty())
        .count();

    Ok(WorkspaceStatus {
        configured_path: Some(trimmed.to_string()),
        resolved_path: dir.to_string_lossy().to_string(),
        is_shared_workspace: true,
        workspace_name: manifest.name.or_else(|| {
            dir.file_name()
                .and_then(|n| n.to_str())
                .map(String::from)
        }),
        exists: dir.exists(),
        is_git_repo,
        git_branch,
        git_dirty_count,
        git_dirty_files,
        targets_dir: dir.join("targets").to_string_lossy().to_string(),
        playbooks_dir: dir.join("playbooks").to_string_lossy().to_string(),
        overrides_path: local_overrides_path()?.to_string_lossy().to_string(),
        manifest_path: manifest_path.to_string_lossy().to_string(),
        extra_readonly_count,
    })
}

/// Inspect an arbitrary path (e.g. while typing in Settings before saving).
pub fn inspect_workspace_path(raw_path: Option<&str>) -> Result<WorkspaceStatus, String> {
    let trimmed = raw_path.map(str::trim).filter(|s| !s.is_empty());
    let Some(path_str) = trimmed else {
        return get_workspace_status();
    };
    let dir = expand_user_path(path_str);
    let manifest = load_workspace_manifest(&dir);
    let manifest_path = workspace_manifest_path(&dir);
    let (is_git_repo, git_branch, git_dirty_count, git_dirty_files) = inspect_git(&dir);
    let extra_readonly_count = manifest
        .extra_readonly_whitelist
        .iter()
        .filter(|s| !s.trim().is_empty())
        .count();

    Ok(WorkspaceStatus {
        configured_path: Some(path_str.to_string()),
        resolved_path: dir.to_string_lossy().to_string(),
        is_shared_workspace: true,
        workspace_name: manifest.name.or_else(|| {
            dir.file_name()
                .and_then(|n| n.to_str())
                .map(String::from)
        }),
        exists: dir.exists(),
        is_git_repo,
        git_branch,
        git_dirty_count,
        git_dirty_files,
        targets_dir: dir.join("targets").to_string_lossy().to_string(),
        playbooks_dir: dir.join("playbooks").to_string_lossy().to_string(),
        overrides_path: local_overrides_path()?.to_string_lossy().to_string(),
        manifest_path: manifest_path.to_string_lossy().to_string(),
        extra_readonly_count,
    })
}

/// Open a native folder picker dialog on macOS so users can select a cloned Git repo directory.
pub fn pick_workspace_directory() -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        let output = Command::new("osascript")
            .args([
                "-e",
                "POSIX path of (choose folder with prompt \"共有ワークスペース（Git リポジトリ等）のフォルダを選択\")",
            ])
            .output()
            .map_err(|e| format!("フォルダ選択ダイアログを起動できませんでした: {e}"))?;

        if !output.status.success() {
            // User cancelled dialog (-128) -> return None cleanly
            return Ok(None);
        }

        let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
        let trimmed = raw.trim_end_matches('/').to_string();
        if trimmed.is_empty() {
            return Ok(None);
        }
        // Shorten home prefix to `~/` for cleaner display & portability
        if let Some(home) = dirs::home_dir() {
            let home_str = home.to_string_lossy();
            if let Some(rest) = trimmed.strip_prefix(home_str.as_ref()) {
                if rest.is_empty() {
                    return Ok(Some("~".to_string()));
                }
                if rest.starts_with('/') {
                    return Ok(Some(format!("~{rest}")));
                }
            }
        }
        Ok(Some(trimmed))
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err("フォルダ選択ダイアログは macOS ビルドでのみ利用できます。パスを直接入力してください。".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_workspace_manifest_and_merges_readonly_whitelist() {
        let dir = std::env::temp_dir().join(format!("kurosh_ws_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        fs::write(
            dir.join("workspace.yaml"),
            "name: Team Platform\nextra_readonly_whitelist:\n  - \"myctl status\"\n  - \"ls\"\n",
        )
        .unwrap();

        let manifest = load_workspace_manifest(&dir);
        assert_eq!(manifest.name.as_deref(), Some("Team Platform"));
        assert_eq!(manifest.extra_readonly_whitelist, vec!["myctl status", "ls"]);

        let _ = fs::remove_dir_all(&dir);
    }
}
