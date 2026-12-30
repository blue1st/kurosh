use crate::config::{ensure_initialized, hosts_dir, targets_dir};
use crate::hosts::validate_alias;
use crate::ssh_config;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

pub const DEFAULT_LOCAL_TARGET_ID: &str = "local";

fn default_local_target(t_dir: &std::path::Path) -> TargetRecord {
    let path = t_dir.join(format!("{DEFAULT_LOCAL_TARGET_ID}.md"));
    TargetRecord {
        id: DEFAULT_LOCAL_TARGET_ID.to_string(),
        kind: TargetKind::Local,
        display_name: "Local Machine".to_string(),
        env: Some("local".to_string()),
        role: Some("このローカルマシン".to_string()),
        services: Vec::new(),
        tags: Vec::new(),
        related: Vec::new(),
        playbooks: Vec::new(),
        access: TargetAccess {
            working_dir: Some("~".to_string()),
            ..Default::default()
        },
        lore_markdown: default_lore_template(DEFAULT_LOCAL_TARGET_ID, TargetKind::Local),
        path: path.to_string_lossy().to_string(),
        exists: false,
        in_ssh_config: false,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    Ssh,
    Local,
    K8s,
    Gcloud,
    Aws,
    Cloudflare,
    Cli,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TargetAccess {
    // SSH
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ssh_alias: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proxy_jump: Option<String>,

    // Kubernetes
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kube_context: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workload: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,

    // Local / Cloudflare / Generic CLI
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_binary: Option<String>,

    // GCP (`gcloud`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gcp_project: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gcp_region: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service_name: Option<String>,

    // AWS (`aws`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aws_profile: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aws_region: Option<String>,

    // Cloudflare (`wrangler`)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cf_account_id: Option<String>,

    // Legacy optional GCP fields kept for backward compatibility
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub composer_env: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pubsub_topic: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pubsub_subscription: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dataflow_job_prefix: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetFrontmatter {
    pub kind: TargetKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub services: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tags: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub related: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub playbooks: Vec<String>,
    #[serde(default)]
    pub access: TargetAccess,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetRecord {
    pub id: String,
    pub kind: TargetKind,
    pub display_name: String,
    pub env: Option<String>,
    pub role: Option<String>,
    pub services: Vec<String>,
    pub tags: Vec<String>,
    pub related: Vec<String>,
    #[serde(default)]
    pub playbooks: Vec<String>,
    pub access: TargetAccess,
    pub lore_markdown: String,
    pub path: String,
    pub exists: bool,
    pub in_ssh_config: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SaveTargetInput {
    pub id: String,
    pub kind: TargetKind,
    pub display_name: Option<String>,
    pub env: Option<String>,
    pub role: Option<String>,
    #[serde(default)]
    pub services: Vec<String>,
    #[serde(default)]
    pub tags: Vec<String>,
    #[serde(default)]
    pub related: Vec<String>,
    #[serde(default)]
    pub playbooks: Vec<String>,
    pub access: TargetAccess,
    pub lore_markdown: String,
}

pub fn split_frontmatter(raw: &str) -> (Option<String>, String) {
    let normalized = raw.replace("\r\n", "\n");
    if let Some(after_open) = normalized.strip_prefix("---\n") {
        if let Some(end_idx) = after_open.find("\n---\n") {
            let yaml = after_open[..end_idx].to_string();
            let body = after_open[end_idx + "\n---\n".len()..]
                .trim_start_matches('\n')
                .to_string();
            return (Some(yaml), body);
        }
        if let Some(stripped) = after_open.strip_suffix("\n---") {
            return (Some(stripped.to_string()), String::new());
        }
    }
    (None, normalized)
}

pub fn serialize_target_markdown(fm: &TargetFrontmatter, body: &str) -> Result<String, String> {
    let yaml =
        serde_yaml::to_string(fm).map_err(|e| format!("Failed to serialize frontmatter: {e}"))?;
    let trimmed_body = body.trim_start_matches('\n');
    if trimmed_body.is_empty() {
        Ok(format!("---\n{yaml}---\n"))
    } else {
        Ok(format!("---\n{yaml}---\n\n{trimmed_body}\n"))
    }
}

pub fn default_lore_template(id: &str, kind: TargetKind) -> String {
    match kind {
        TargetKind::Ssh => format!(
            "# {id}\n\
- Log Paths:\n\
  - \n\
- Notes / Warnings:\n\
  - 再起動前に設定構文チェックを実施すること\n"
        ),
        TargetKind::Local => format!(
            "# {id}\n\
- 主な管理対象:\n\
  - Homebrew パッケージ・launchd サービス・ローカル Docker\n\
- Notes / Warnings:\n\
  - 設定ファイル変更前はバックアップを取ること\n"
        ),
        TargetKind::K8s => format!(
            "# {id}\n\
- 主要ワークロード / 確認コマンド:\n\
  - `kubectl get pods` / `kubectl logs ... --tail=200`\n\
- Notes / Warnings:\n\
  - Pod 再起動（rollout restart）やスケール変更前はトラフィック影響を確認すること\n"
        ),
        TargetKind::Gcloud => format!(
            "# {id}\n\
- 対象リソース / サービス:\n\
  - \n\
- Notes / Warnings:\n\
  - 必要な GCP サービスの Playbook を紐づけて利用してください\n"
        ),
        TargetKind::Aws => format!(
            "# {id}\n\
- 対象クラスタ / 関数 / DB:\n\
  - \n\
- Notes / Warnings:\n\
  - 本番プロファイル変更前に現行設定（Task Definition / 設定値）を控えること\n"
        ),
        TargetKind::Cloudflare => format!(
            "# {id}\n\
- 対象 Workers / D1 / R2 / KV:\n\
  - \n\
- Notes / Warnings:\n\
  - 本番デプロイ後の異常時は `wrangler rollback` で即時切り戻し可能\n"
        ),
        TargetKind::Cli => format!(
            "# {id}\n\
- 利用する CLI と主な操作:\n\
  - \n\
- Notes / Warnings:\n\
  - 未知の CLI は既定で承認必須です。安全な確認コマンドは Playbook の `readonly_prefixes` に登録できます\n"
        ),
    }
}

fn target_file_path(id: &str) -> Result<PathBuf, String> {
    validate_alias(id)?;
    Ok(targets_dir()?.join(format!("{id}.md")))
}

fn clean_opt(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

fn clean_vec(v: Vec<String>) -> Vec<String> {
    v.into_iter()
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn extract_markdown_role(md: &str) -> Option<String> {
    for line in md.lines().take(20) {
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

fn parse_target_file(id: &str, path: &PathBuf, is_legacy_host: bool) -> Option<TargetRecord> {
    let raw = fs::read_to_string(path).ok()?;
    let (fm_yaml, body) = split_frontmatter(&raw);

    if let Some(yaml) = fm_yaml {
        if let Ok(fm) = serde_yaml::from_str::<TargetFrontmatter>(&yaml) {
            let mut access = fm.access;
            if fm.kind == TargetKind::Ssh && access.ssh_alias.is_none() {
                access.ssh_alias = Some(id.to_string());
            }
            return Some(TargetRecord {
                id: id.to_string(),
                kind: fm.kind,
                display_name: fm.display_name.unwrap_or_else(|| id.to_string()),
                env: fm.env,
                role: fm.role.or_else(|| extract_markdown_role(&body)),
                services: fm.services,
                tags: fm.tags,
                related: fm.related,
                playbooks: fm.playbooks,
                access,
                lore_markdown: body,
                path: path.to_string_lossy().to_string(),
                exists: true,
                in_ssh_config: false,
            });
        }
    }

    // Legacy plain Markdown without frontmatter -> treat as SSH target
    let role = extract_markdown_role(&body);
    let mut access = TargetAccess::default();
    access.ssh_alias = Some(id.to_string());

    Some(TargetRecord {
        id: id.to_string(),
        kind: TargetKind::Ssh,
        display_name: id.to_string(),
        env: None,
        role,
        services: Vec::new(),
        tags: if is_legacy_host {
            vec!["legacy-host".to_string()]
        } else {
            Vec::new()
        },
        related: Vec::new(),
        playbooks: Vec::new(),
        access,
        lore_markdown: body,
        path: path.to_string_lossy().to_string(),
        exists: true,
        in_ssh_config: false,
    })
}

pub fn list_targets() -> Result<Vec<TargetRecord>, String> {
    ensure_initialized()?;

    let ssh_entries = ssh_config::list_hosts().unwrap_or_default();
    let ssh_map: BTreeMap<String, ssh_config::HostSummary> = ssh_entries
        .into_iter()
        .filter(|h| h.in_ssh_config)
        .map(|h| (h.alias.clone(), h))
        .collect();

    let mut map: BTreeMap<String, TargetRecord> = BTreeMap::new();

    // 1. Load ~/.kurosh/targets/*.md
    let t_dir = targets_dir()?;
    if let Ok(entries) = fs::read_dir(&t_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("md") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if let Some(mut rec) = parse_target_file(stem, &path, false) {
                        if rec.kind == TargetKind::Ssh {
                            let ssh_key = rec
                                .access
                                .ssh_alias
                                .clone()
                                .unwrap_or_else(|| rec.id.clone());
                            if let Some(ssh_info) = ssh_map.get(&ssh_key) {
                                rec.in_ssh_config = true;
                                if rec.access.hostname.is_none() {
                                    rec.access.hostname = ssh_info.hostname.clone();
                                }
                                if rec.access.user.is_none() {
                                    rec.access.user = ssh_info.user.clone();
                                }
                                if rec.access.port.is_none() {
                                    rec.access.port = ssh_info.port;
                                }
                                if rec.access.proxy_jump.is_none() {
                                    rec.access.proxy_jump = ssh_info.proxy_jump.clone();
                                }
                            }
                        }
                        map.insert(rec.id.clone(), rec);
                    }
                }
            }
        }
    }

    // 2. Load legacy ~/.kurosh/hosts/*.md for any ID not yet in targets/
    let h_dir = hosts_dir()?;
    if let Ok(entries) = fs::read_dir(&h_dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) == Some("md") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    if map.contains_key(stem) {
                        continue;
                    }
                    if let Some(mut rec) = parse_target_file(stem, &path, true) {
                        if let Some(ssh_info) = ssh_map.get(stem) {
                            rec.in_ssh_config = true;
                            rec.access.hostname = ssh_info.hostname.clone();
                            rec.access.user = ssh_info.user.clone();
                            rec.access.port = ssh_info.port;
                            rec.access.proxy_jump = ssh_info.proxy_jump.clone();
                        }
                        map.insert(rec.id.clone(), rec);
                    }
                }
            }
        }
    }

    // 3. Auto-discover remaining ~/.ssh/config entries
    for (alias, ssh_info) in &ssh_map {
        if map.contains_key(alias) {
            continue;
        }
        let path = t_dir.join(format!("{alias}.md"));
        map.insert(
            alias.clone(),
            TargetRecord {
                id: alias.clone(),
                kind: TargetKind::Ssh,
                display_name: alias.clone(),
                env: None,
                role: None,
                services: Vec::new(),
                tags: Vec::new(),
                related: Vec::new(),
                playbooks: Vec::new(),
                access: TargetAccess {
                    ssh_alias: Some(alias.clone()),
                    hostname: ssh_info.hostname.clone(),
                    user: ssh_info.user.clone(),
                    port: ssh_info.port,
                    proxy_jump: ssh_info.proxy_jump.clone(),
                    ..Default::default()
                },
                lore_markdown: default_lore_template(alias, TargetKind::Ssh),
                path: path.to_string_lossy().to_string(),
                exists: false,
                in_ssh_config: true,
            },
        );
    }

    // 4. Built-in default Local Machine target (always available unless already defined)
    if !map.values().any(|t| t.kind == TargetKind::Local)
        && !map.contains_key(DEFAULT_LOCAL_TARGET_ID)
    {
        map.insert(
            DEFAULT_LOCAL_TARGET_ID.to_string(),
            default_local_target(&t_dir),
        );
    }

    let mut list: Vec<TargetRecord> = map.into_values().collect();
    list.sort_by(|a, b| {
        (a.kind != TargetKind::Local)
            .cmp(&(b.kind != TargetKind::Local))
            .then_with(|| b.exists.cmp(&a.exists))
            .then_with(|| a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase()))
    });
    Ok(list)
}

pub fn get_target(id: &str) -> Result<TargetRecord, String> {
    validate_alias(id)?;
    let list = list_targets()?;
    if let Some(found) = list.into_iter().find(|t| t.id == id) {
        return Ok(found);
    }

    let path = target_file_path(id)?;
    Ok(TargetRecord {
        id: id.to_string(),
        kind: TargetKind::Ssh,
        display_name: id.to_string(),
        env: None,
        role: None,
        services: Vec::new(),
        tags: Vec::new(),
        related: Vec::new(),
        playbooks: Vec::new(),
        access: TargetAccess {
            ssh_alias: Some(id.to_string()),
            ..Default::default()
        },
        lore_markdown: default_lore_template(id, TargetKind::Ssh),
        path: path.to_string_lossy().to_string(),
        exists: false,
        in_ssh_config: false,
    })
}

pub fn save_target(input: SaveTargetInput) -> Result<TargetRecord, String> {
    ensure_initialized()?;
    let id = input.id.trim().to_string();
    validate_alias(&id)?;

    let mut access = input.access;
    access.ssh_alias = clean_opt(access.ssh_alias);
    access.hostname = clean_opt(access.hostname);
    access.user = clean_opt(access.user);
    access.proxy_jump = clean_opt(access.proxy_jump);
    access.kube_context = clean_opt(access.kube_context);
    access.namespace = clean_opt(access.namespace);
    access.workload = clean_opt(access.workload);
    access.container = clean_opt(access.container);
    access.gcp_project = clean_opt(access.gcp_project);
    access.gcp_region = clean_opt(access.gcp_region);
    access.service_name = clean_opt(access.service_name);
    access.aws_profile = clean_opt(access.aws_profile);
    access.aws_region = clean_opt(access.aws_region);
    access.cf_account_id = clean_opt(access.cf_account_id);
    access.working_dir = clean_opt(access.working_dir);
    access.cli_binary = clean_opt(access.cli_binary);
    access.composer_env = clean_opt(access.composer_env);
    access.pubsub_topic = clean_opt(access.pubsub_topic);
    access.pubsub_subscription = clean_opt(access.pubsub_subscription);
    access.dataflow_job_prefix = clean_opt(access.dataflow_job_prefix);

    if input.kind == TargetKind::Ssh && access.ssh_alias.is_none() {
        access.ssh_alias = Some(id.clone());
    }

    let fm = TargetFrontmatter {
        kind: input.kind,
        display_name: clean_opt(input.display_name),
        env: clean_opt(input.env),
        role: clean_opt(input.role),
        services: clean_vec(input.services),
        tags: clean_vec(input.tags),
        related: clean_vec(input.related),
        playbooks: clean_vec(input.playbooks),
        access,
    };

    let body = if input.lore_markdown.trim().is_empty() {
        default_lore_template(&id, input.kind)
    } else {
        input.lore_markdown
    };

    let serialized = serialize_target_markdown(&fm, &body)?;
    let path = target_file_path(&id)?;
    fs::write(&path, serialized)
        .map_err(|e| format!("Failed to write target {}: {e}", path.display()))?;

    get_target(&id)
}

pub fn delete_target(id: &str) -> Result<(), String> {
    validate_alias(id)?;
    let path = target_file_path(id)?;
    if path.exists() {
        fs::remove_file(&path)
            .map_err(|e| format!("Failed to remove {}: {e}", path.display()))?;
    }
    let legacy = hosts_dir()?.join(format!("{id}.md"));
    if legacy.exists() {
        fs::remove_file(&legacy)
            .map_err(|e| format!("Failed to remove {}: {e}", legacy.display()))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_target_frontmatter_and_markdown_body() {
        let fm = TargetFrontmatter {
            kind: TargetKind::Gcloud,
            display_name: Some("Checkout API".to_string()),
            env: Some("prod".to_string()),
            role: Some("決済 API".to_string()),
            services: vec!["checkout-api".to_string()],
            tags: vec!["payments".to_string()],
            related: vec!["web-prod-01".to_string()],
            playbooks: vec!["gcp-cloudrun".to_string()],
            access: TargetAccess {
                gcp_project: Some("my-prod".to_string()),
                gcp_region: Some("asia-northeast1".to_string()),
                service_name: Some("checkout-api".to_string()),
                ..Default::default()
            },
        };
        let body = "# Checkout API\n- Warning: min-instances >= 1";
        let doc = serialize_target_markdown(&fm, body).unwrap();
        let (yaml, parsed_body) = split_frontmatter(&doc);
        assert!(yaml.is_some());
        let parsed_fm: TargetFrontmatter = serde_yaml::from_str(&yaml.unwrap()).unwrap();
        assert_eq!(parsed_fm.kind, TargetKind::Gcloud);
        assert_eq!(parsed_fm.playbooks, vec!["gcp-cloudrun"]);
        assert_eq!(parsed_fm.access.gcp_project.as_deref(), Some("my-prod"));
        assert!(parsed_body.contains("min-instances >= 1"));
    }
}
