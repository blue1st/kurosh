use crate::config::hosts_dir;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HostSummary {
    pub alias: String,
    pub hostname: Option<String>,
    pub user: Option<String>,
    pub port: Option<u16>,
    pub proxy_jump: Option<String>,
    pub in_ssh_config: bool,
    pub has_context: bool,
    pub context_path: String,
    pub role_preview: Option<String>,
}

#[derive(Debug, Default, Clone)]
struct RawSshHost {
    hostname: Option<String>,
    user: Option<String>,
    port: Option<u16>,
    proxy_jump: Option<String>,
}

fn expand_tilde(path_str: &str) -> PathBuf {
    if let Some(stripped) = path_str.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(stripped);
        }
    }
    PathBuf::from(path_str)
}

fn is_wildcard_pattern(pattern: &str) -> bool {
    pattern.contains('*') || pattern.contains('?') || pattern.starts_with('!')
}

fn split_directive(line: &str) -> Option<(String, String)> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }

    // Strip inline comments that are preceded by whitespace (conservative)
    let without_comment = match trimmed.find(" #") {
        Some(idx) => trimmed[..idx].trim(),
        None => trimmed,
    };

    let mut split_idx = None;
    for (i, ch) in without_comment.char_indices() {
        if ch.is_whitespace() || ch == '=' {
            split_idx = Some(i);
            break;
        }
    }

    let idx = split_idx?;
    let key = without_comment[..idx].trim().to_ascii_lowercase();
    let val = without_comment[idx..]
        .trim_start_matches(|c: char| c.is_whitespace() || c == '=')
        .trim()
        .trim_matches('"')
        .to_string();

    if key.is_empty() || val.is_empty() {
        return None;
    }
    Some((key, val))
}

fn parse_ssh_config_file(
    path: &Path,
    hosts: &mut BTreeMap<String, RawSshHost>,
    visited: &mut HashSet<PathBuf>,
) {
    let canonical = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if !visited.insert(canonical) {
        return;
    }

    let Ok(content) = fs::read_to_string(path) else {
        return;
    };

    let mut current_aliases: Vec<String> = Vec::new();
    let mut in_match_block = false;

    for raw_line in content.lines() {
        let Some((key, val)) = split_directive(raw_line) else {
            continue;
        };

        match key.as_str() {
            "include" => {
                for pattern in val.split_whitespace() {
                    let expanded = if pattern.starts_with('/') || pattern.starts_with("~/") {
                        expand_tilde(pattern)
                    } else if let Some(parent) = path.parent() {
                        parent.join(pattern)
                    } else {
                        PathBuf::from(pattern)
                    };

                    if let Ok(paths) = glob::glob(&expanded.to_string_lossy()) {
                        for entry in paths.flatten() {
                            if entry.is_file() {
                                parse_ssh_config_file(&entry, hosts, visited);
                            }
                        }
                    }
                }
            }
            "match" => {
                in_match_block = true;
                current_aliases.clear();
            }
            "host" => {
                in_match_block = false;
                current_aliases = val
                    .split_whitespace()
                    .filter(|alias| !is_wildcard_pattern(alias))
                    .map(|s| s.to_string())
                    .collect();

                for alias in &current_aliases {
                    hosts.entry(alias.clone()).or_default();
                }
            }
            _ => {
                if in_match_block || current_aliases.is_empty() {
                    continue;
                }
                for alias in &current_aliases {
                    if let Some(entry) = hosts.get_mut(alias) {
                        match key.as_str() {
                            "hostname" => {
                                if entry.hostname.is_none() {
                                    entry.hostname = Some(val.clone());
                                }
                            }
                            "user" => {
                                if entry.user.is_none() {
                                    entry.user = Some(val.clone());
                                }
                            }
                            "port" => {
                                if entry.port.is_none() {
                                    entry.port = val.parse::<u16>().ok();
                                }
                            }
                            "proxyjump" => {
                                if entry.proxy_jump.is_none() {
                                    entry.proxy_jump = Some(val.clone());
                                }
                            }
                            _ => {}
                        }
                    }
                }
            }
        }
    }
}

fn extract_role_preview(markdown: &str) -> Option<String> {
    for line in markdown.lines().take(20) {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower
            .strip_prefix("- role:")
            .or_else(|| lower.strip_prefix("* role:"))
            .or_else(|| lower.strip_prefix("role:"))
        {
            let offset = trimmed.len() - rest.len();
            let value = trimmed[offset..].trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

pub fn list_hosts() -> Result<Vec<HostSummary>, String> {
    let mut ssh_hosts: BTreeMap<String, RawSshHost> = BTreeMap::new();
    let mut visited = HashSet::new();

    if let Some(home) = dirs::home_dir() {
        let ssh_cfg = home.join(".ssh").join("config");
        if ssh_cfg.exists() {
            parse_ssh_config_file(&ssh_cfg, &mut ssh_hosts, &mut visited);
        }
    }

    let h_dir = hosts_dir()?;
    let mut context_map: BTreeMap<String, (PathBuf, Option<String>)> = BTreeMap::new();
    if let Ok(entries) = fs::read_dir(&h_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("md") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    let role = fs::read_to_string(&path)
                        .ok()
                        .and_then(|c| extract_role_preview(&c));
                    context_map.insert(stem.to_string(), (path, role));
                }
            }
        }
    }

    let mut all_aliases: BTreeMap<String, ()> = BTreeMap::new();
    for k in ssh_hosts.keys() {
        all_aliases.insert(k.clone(), ());
    }
    for k in context_map.keys() {
        all_aliases.insert(k.clone(), ());
    }

    let mut result = Vec::new();
    for alias in all_aliases.keys() {
        let ssh_info = ssh_hosts.get(alias);
        let ctx_info = context_map.get(alias);
        let ctx_path = ctx_info
            .map(|(p, _)| p.clone())
            .unwrap_or_else(|| h_dir.join(format!("{alias}.md")));

        result.push(HostSummary {
            alias: alias.clone(),
            hostname: ssh_info.and_then(|s| s.hostname.clone()),
            user: ssh_info.and_then(|s| s.user.clone()),
            port: ssh_info.and_then(|s| s.port),
            proxy_jump: ssh_info.and_then(|s| s.proxy_jump.clone()),
            in_ssh_config: ssh_info.is_some(),
            has_context: ctx_info.is_some(),
            context_path: ctx_path.to_string_lossy().to_string(),
            role_preview: ctx_info.and_then(|(_, r)| r.clone()),
        });
    }

    // Sort hosts with context first, then alphabetically
    result.sort_by(|a, b| b.has_context.cmp(&a.has_context).then(a.alias.cmp(&b.alias)));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ssh_config_entries_and_skips_wildcards() {
        let sample = r#"
# Global defaults
Host *
    ServerAliveInterval 60

Host web-prod-01 web-prod-02
    HostName 10.0.1.10
    User deploy
    Port 2222

Host batch-01
    HostName batch.internal
    User ops
    ProxyJump bastion
"#;
        let tmp = std::env::temp_dir().join("kurosh_test_ssh_config");
        fs::write(&tmp, sample).unwrap();

        let mut hosts = BTreeMap::new();
        let mut visited = HashSet::new();
        parse_ssh_config_file(&tmp, &mut hosts, &mut visited);
        let _ = fs::remove_file(&tmp);

        assert!(!hosts.contains_key("*"));
        assert_eq!(hosts.len(), 3);
        let web1 = hosts.get("web-prod-01").unwrap();
        assert_eq!(web1.hostname.as_deref(), Some("10.0.1.10"));
        assert_eq!(web1.user.as_deref(), Some("deploy"));
        assert_eq!(web1.port, Some(2222));

        let batch = hosts.get("batch-01").unwrap();
        assert_eq!(batch.proxy_jump.as_deref(), Some("bastion"));
    }

    #[test]
    fn extracts_role_preview_from_markdown() {
        let md = "# web-prod-01\n- SSH Alias: `web-prod-01`\n- Role: Webフロント / リバースプロキシ\n";
        assert_eq!(
            extract_role_preview(md).as_deref(),
            Some("Webフロント / リバースプロキシ")
        );
    }
}
