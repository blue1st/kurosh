use crate::ssh_config;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CliToolStatus {
    pub name: String,
    pub available: bool,
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct EnvironmentReadiness {
    pub platform: String,
    pub os_version: Option<String>,
    pub ssh_config_exists: bool,
    pub ssh_host_count: usize,
    pub ssh_agent_running: bool,
    pub cli_tools: Vec<CliToolStatus>,
    pub app_bundle_path: Option<String>,
    pub has_quarantine_xattr: bool,
}

fn candidate_bin_dirs() -> Vec<PathBuf> {
    let mut dirs_list: Vec<PathBuf> = Vec::new();
    if let Ok(path_env) = std::env::var("PATH") {
        for part in std::env::split_paths(&path_env) {
            if !part.as_os_str().is_empty() {
                dirs_list.push(part);
            }
        }
    }
    let extra_static = [
        "/opt/homebrew/bin",
        "/opt/homebrew/sbin",
        "/usr/local/bin",
        "/usr/bin",
        "/bin",
    ];
    for p in extra_static {
        let pb = PathBuf::from(p);
        if !dirs_list.contains(&pb) {
            dirs_list.push(pb);
        }
    }
    if let Some(home) = dirs::home_dir() {
        let home_extras = [
            home.join(".local/bin"),
            home.join("google-cloud-sdk/bin"),
            home.join(".cargo/bin"),
            home.join(".volta/bin"),
        ];
        for pb in home_extras {
            if !dirs_list.contains(&pb) {
                dirs_list.push(pb);
            }
        }
    }
    dirs_list
}

fn find_cli_binary(name: &str, search_dirs: &[PathBuf]) -> Option<String> {
    for dir in search_dirs {
        let candidate = dir.join(name);
        if candidate.is_file() {
            return Some(candidate.to_string_lossy().to_string());
        }
    }
    None
}

fn detect_macos_version() -> Option<String> {
    #[cfg(target_os = "macos")]
    {
        let out = Command::new("sw_vers")
            .arg("-productVersion")
            .output()
            .ok()?;
        if out.status.success() {
            let v = String::from_utf8_lossy(&out.stdout).trim().to_string();
            if !v.is_empty() {
                return Some(v);
            }
        }
        None
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

fn detect_app_bundle_path() -> Option<PathBuf> {
    #[cfg(target_os = "macos")]
    {
        let exe = std::env::current_exe().ok()?;
        for ancestor in exe.ancestors() {
            if ancestor
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("app"))
            {
                return Some(ancestor.to_path_buf());
            }
        }
        None
    }
    #[cfg(not(target_os = "macos"))]
    {
        None
    }
}

fn check_quarantine_xattr(app_bundle: Option<&Path>) -> bool {
    #[cfg(target_os = "macos")]
    {
        let Some(bundle) = app_bundle else {
            return false;
        };
        Command::new("xattr")
            .arg("-p")
            .arg("com.apple.quarantine")
            .arg(bundle)
            .output()
            .map(|o| o.status.success())
            .unwrap_or(false)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = app_bundle;
        false
    }
}

pub fn check_environment_readiness() -> EnvironmentReadiness {
    let search_dirs = candidate_bin_dirs();
    let tools = ["ssh", "kubectl", "gcloud", "aws", "wrangler", "brew"];
    let cli_tools = tools
        .iter()
        .map(|name| {
            let found = find_cli_binary(name, &search_dirs);
            CliToolStatus {
                name: (*name).to_string(),
                available: found.is_some(),
                path: found,
            }
        })
        .collect();

    let ssh_config_exists = dirs::home_dir()
        .map(|h| h.join(".ssh").join("config").is_file())
        .unwrap_or(false);
    let ssh_host_count = ssh_config::list_hosts().map(|h| h.len()).unwrap_or(0);
    let ssh_agent_running = std::env::var("SSH_AUTH_SOCK")
        .map(|v| !v.trim().is_empty())
        .unwrap_or(false);

    let app_bundle = detect_app_bundle_path();
    let has_quarantine_xattr = check_quarantine_xattr(app_bundle.as_deref());

    EnvironmentReadiness {
        platform: std::env::consts::OS.to_string(),
        os_version: detect_macos_version(),
        ssh_config_exists,
        ssh_host_count,
        ssh_agent_running,
        cli_tools,
        app_bundle_path: app_bundle.map(|p| p.to_string_lossy().to_string()),
        has_quarantine_xattr,
    }
}

pub fn resolve_macos_privacy_url(pane: &str) -> Result<&'static str, String> {
    match pane.trim() {
        "local_network" => {
            Ok("x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork")
        }
        "automation" => {
            Ok("x-apple.systempreferences:com.apple.preference.security?Privacy_Automation")
        }
        "full_disk_access" => {
            Ok("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles")
        }
        "security" => Ok("x-apple.systempreferences:com.apple.preference.security"),
        other => Err(format!("未対応の設定ペインです: {other}")),
    }
}

pub fn open_macos_privacy_pane(pane: &str) -> Result<(), String> {
    let url = resolve_macos_privacy_url(pane)?;
    #[cfg(target_os = "macos")]
    {
        let status = Command::new("open")
            .arg(url)
            .status()
            .map_err(|e| format!("システム設定を開けませんでした: {e}"))?;
        if !status.success() {
            return Err("システム設定の起動に失敗しました。".to_string());
        }
        Ok(())
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = url;
        Err("macOS 環境でのみ利用可能です。".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_allowed_macos_privacy_panes_only() {
        assert_eq!(
            resolve_macos_privacy_url("local_network").unwrap(),
            "x-apple.systempreferences:com.apple.preference.security?Privacy_LocalNetwork"
        );
        assert_eq!(
            resolve_macos_privacy_url("automation").unwrap(),
            "x-apple.systempreferences:com.apple.preference.security?Privacy_Automation"
        );
        assert!(resolve_macos_privacy_url("unknown_pane").is_err());
    }
}
