use crate::config::{
    ensure_initialized, hosts_dir, is_shared_workspace, local_targets_dir, targets_dir,
};
use crate::hosts::validate_alias;
use crate::local_refs::ReferenceDir;
use crate::overrides::{load_all_overrides, LocalTargetOverride};
use crate::ssh_config;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub const DEFAULT_LOCAL_TARGET_ID: &str = "local";

fn default_local_target(t_dir: &Path, is_local_only: bool) -> TargetRecord {
    let path = t_dir.join(format!("{DEFAULT_LOCAL_TARGET_ID}.md"));
    let shared_access = TargetAccess {
        working_dir: Some("~".to_string()),
        ..Default::default()
    };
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
        access: shared_access.clone(),
        shared_access,
        local_override: None,
        has_local_override: false,
        reference_dirs: Vec::new(),
        group: None,
        relative_path: Some(format!("{DEFAULT_LOCAL_TARGET_ID}.md")),
        is_local_only,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<String>,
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
    /// Effective resolved access (shared_access + local_override + ~/.ssh/config fallback).
    pub access: TargetAccess,
    /// Raw team-shared access stored in the `.md` frontmatter (never polluted by local overrides).
    #[serde(default)]
    pub shared_access: TargetAccess,
    /// Personal per-machine override loaded from `~/.kurosh/local-overrides.yaml`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub local_override: Option<LocalTargetOverride>,
    #[serde(default)]
    pub has_local_override: bool,
    /// Target-level local read-only reference directories (stored per-machine in local-overrides.yaml).
    #[serde(default)]
    pub reference_dirs: Vec<ReferenceDir>,
    /// Optional relative subdirectory under `targets/` (e.g. `prod` or `billing/prod`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub relative_path: Option<String>,
    /// True for machine-local targets (such as built-in `local`) stored in `~/.kurosh/targets`
    /// even when a shared team workspace is configured.
    #[serde(default)]
    pub is_local_only: bool,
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
    #[serde(default)]
    pub group: Option<String>,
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
    let trimmed_body = body.trim_matches('\n');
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

pub fn normalize_group_path(raw: Option<String>) -> Result<Option<String>, String> {
    let Some(s) = raw else {
        return Ok(None);
    };
    let trimmed = s.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok(None);
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        let seg = seg.trim();
        if seg.is_empty() {
            continue;
        }
        validate_alias(seg).map_err(|_| format!("Invalid folder/group segment: {seg}"))?;
        parts.push(seg.to_string());
    }
    if parts.is_empty() {
        Ok(None)
    } else {
        Ok(Some(parts.join("/")))
    }
}

fn derive_id_from_rel_parts(group: Option<&str>, stem: &str) -> String {
    match group {
        Some(g) if !g.is_empty() => format!("{}--{stem}", g.replace('/', "--")),
        _ => stem.to_string(),
    }
}

struct DiscoveredMarkdown {
    path: PathBuf,
    group: Option<String>,
    relative_path: String,
    stem: String,
}

fn collect_markdown_files_inner(
    root: &Path,
    current: &Path,
    out: &mut Vec<DiscoveredMarkdown>,
) {
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|e| e.path()).collect();
    paths.sort();

    for path in paths {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            collect_markdown_files_inner(root, &path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            let Some(stem) = path.file_stem().and_then(|s| s.to_str()).map(String::from) else {
                continue;
            };
            let rel = path.strip_prefix(root).unwrap_or(&path);
            let rel_str = rel.to_string_lossy().replace('\\', "/");
            let group = rel
                .parent()
                .map(|p| p.to_string_lossy().replace('\\', "/"))
                .filter(|s| !s.is_empty());
            out.push(DiscoveredMarkdown {
                path,
                group,
                relative_path: rel_str,
                stem,
            });
        }
    }
}

fn collect_markdown_files(root: &Path) -> Vec<DiscoveredMarkdown> {
    let mut out = Vec::new();
    if root.exists() {
        collect_markdown_files_inner(root, root, &mut out);
    }
    out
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

fn parse_target_file(
    default_id: &str,
    path: &Path,
    group: Option<String>,
    relative_path: Option<String>,
    is_legacy_host: bool,
    is_local_only: bool,
) -> Option<TargetRecord> {
    let raw = fs::read_to_string(path).ok()?;
    let (fm_yaml, body) = split_frontmatter(&raw);

    if let Some(yaml) = fm_yaml {
        if let Ok(fm) = serde_yaml::from_str::<TargetFrontmatter>(&yaml) {
            let resolved_id = fm
                .id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty() && validate_alias(s).is_ok())
                .map(String::from)
                .unwrap_or_else(|| default_id.to_string());

            let mut shared_access = fm.access;
            if fm.kind == TargetKind::Ssh && shared_access.ssh_alias.is_none() {
                shared_access.ssh_alias = Some(resolved_id.clone());
            }
            return Some(TargetRecord {
                id: resolved_id.clone(),
                kind: fm.kind,
                display_name: fm.display_name.unwrap_or(resolved_id),
                env: fm.env,
                role: fm.role.or_else(|| extract_markdown_role(&body)),
                services: fm.services,
                tags: fm.tags,
                related: fm.related,
                playbooks: fm.playbooks,
                access: shared_access.clone(),
                shared_access,
                local_override: None,
                has_local_override: false,
                reference_dirs: Vec::new(),
                group,
                relative_path,
                is_local_only,
                lore_markdown: body,
                path: path.to_string_lossy().to_string(),
                exists: true,
                in_ssh_config: false,
            });
        }
    }

    // Legacy plain Markdown without frontmatter -> treat as SSH target
    let role = extract_markdown_role(&body);
    let mut shared_access = TargetAccess::default();
    shared_access.ssh_alias = Some(default_id.to_string());

    Some(TargetRecord {
        id: default_id.to_string(),
        kind: TargetKind::Ssh,
        display_name: default_id.to_string(),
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
        access: shared_access.clone(),
        shared_access,
        local_override: None,
        has_local_override: false,
        reference_dirs: Vec::new(),
        group,
        relative_path,
        is_local_only,
        lore_markdown: body,
        path: path.to_string_lossy().to_string(),
        exists: true,
        in_ssh_config: false,
    })
}

fn apply_override_and_ssh_info(
    rec: &mut TargetRecord,
    overrides: &BTreeMap<String, LocalTargetOverride>,
    ssh_map: &BTreeMap<String, ssh_config::HostSummary>,
) {
    let ov = overrides.get(&rec.id).cloned();
    let mut effective = match &ov {
        Some(o) => o.apply_to(&rec.shared_access),
        None => rec.shared_access.clone(),
    };

    if rec.kind == TargetKind::Ssh {
        let ssh_key = effective
            .ssh_alias
            .clone()
            .unwrap_or_else(|| rec.id.clone());
        if let Some(ssh_info) = ssh_map.get(&ssh_key) {
            rec.in_ssh_config = true;
            if effective.hostname.is_none() {
                effective.hostname = ssh_info.hostname.clone();
            }
            if effective.user.is_none() {
                effective.user = ssh_info.user.clone();
            }
            if effective.port.is_none() {
                effective.port = ssh_info.port;
            }
            if effective.proxy_jump.is_none() {
                effective.proxy_jump = ssh_info.proxy_jump.clone();
            }
        }
    }

    rec.access = effective;
    rec.has_local_override = ov.as_ref().is_some_and(|o| o.has_access_override());
    rec.reference_dirs = ov
        .as_ref()
        .map(|o| o.reference_dirs.clone())
        .unwrap_or_default();
    rec.local_override = ov;
}

fn find_existing_target_file(id: &str) -> Result<Option<(PathBuf, Option<String>)>, String> {
    if id == DEFAULT_LOCAL_TARGET_ID && is_shared_workspace()? {
        let p = local_targets_dir()?.join(format!("{DEFAULT_LOCAL_TARGET_ID}.md"));
        return Ok(p.exists().then_some((p, None)));
    }

    let t_dir = targets_dir()?;
    for item in collect_markdown_files(&t_dir) {
        let derived = derive_id_from_rel_parts(item.group.as_deref(), &item.stem);
        if let Some(rec) = parse_target_file(
            &derived,
            &item.path,
            item.group.clone(),
            Some(item.relative_path),
            false,
            false,
        ) {
            if rec.id == id {
                return Ok(Some((item.path, item.group)));
            }
        }
    }
    Ok(None)
}

pub fn list_targets() -> Result<Vec<TargetRecord>, String> {
    ensure_initialized()?;

    let shared_ws = is_shared_workspace()?;
    let overrides = load_all_overrides();

    let ssh_entries = ssh_config::list_hosts().unwrap_or_default();
    let ssh_map: BTreeMap<String, ssh_config::HostSummary> = ssh_entries
        .into_iter()
        .filter(|h| h.in_ssh_config)
        .map(|h| (h.alias.clone(), h))
        .collect();

    let mut map: BTreeMap<String, TargetRecord> = BTreeMap::new();

    // 1. Load <workspace>/targets/**/*.md
    let t_dir = targets_dir()?;
    for item in collect_markdown_files(&t_dir) {
        let derived_id = derive_id_from_rel_parts(item.group.as_deref(), &item.stem);
        if let Some(mut rec) = parse_target_file(
            &derived_id,
            &item.path,
            item.group,
            Some(item.relative_path),
            false,
            false,
        ) {
            apply_override_and_ssh_info(&mut rec, &overrides, &ssh_map);
            map.insert(rec.id.clone(), rec);
        }
    }

    // 2. When a shared team workspace is active, load local-only `local.md` from `~/.kurosh/targets/`
    //    so personal Mac notes stay outside the shared Git repository.
    if shared_ws && !map.contains_key(DEFAULT_LOCAL_TARGET_ID) {
        let local_path = local_targets_dir()?.join(format!("{DEFAULT_LOCAL_TARGET_ID}.md"));
        if local_path.exists() {
            if let Some(mut rec) = parse_target_file(
                DEFAULT_LOCAL_TARGET_ID,
                &local_path,
                None,
                Some(format!("{DEFAULT_LOCAL_TARGET_ID}.md")),
                false,
                true,
            ) {
                apply_override_and_ssh_info(&mut rec, &overrides, &ssh_map);
                map.insert(rec.id.clone(), rec);
            }
        }
    }

    // 3. Load legacy ~/.kurosh/hosts/*.md only in default single-dir mode
    if !shared_ws {
        let h_dir = hosts_dir()?;
        if let Ok(entries) = fs::read_dir(&h_dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("md") {
                    if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                        if map.contains_key(stem) {
                            continue;
                        }
                        if let Some(mut rec) = parse_target_file(
                            stem,
                            &path,
                            None,
                            Some(format!("{stem}.md")),
                            true,
                            false,
                        ) {
                            apply_override_and_ssh_info(&mut rec, &overrides, &ssh_map);
                            map.insert(rec.id.clone(), rec);
                        }
                    }
                }
            }
        }
    }

    // 4. Auto-discover remaining ~/.ssh/config entries as unsaved local templates
    for alias in ssh_map.keys() {
        if map.contains_key(alias) {
            continue;
        }
        let path = t_dir.join(format!("{alias}.md"));
        let shared_access = TargetAccess {
            ssh_alias: Some(alias.clone()),
            ..Default::default()
        };
        let mut rec = TargetRecord {
            id: alias.clone(),
            kind: TargetKind::Ssh,
            display_name: alias.clone(),
            env: None,
            role: None,
            services: Vec::new(),
            tags: Vec::new(),
            related: Vec::new(),
            playbooks: Vec::new(),
            access: shared_access.clone(),
            shared_access,
            local_override: None,
            has_local_override: false,
            reference_dirs: Vec::new(),
            group: None,
            relative_path: Some(format!("{alias}.md")),
            is_local_only: false,
            lore_markdown: default_lore_template(alias, TargetKind::Ssh),
            path: path.to_string_lossy().to_string(),
            exists: false,
            in_ssh_config: true,
        };
        apply_override_and_ssh_info(&mut rec, &overrides, &ssh_map);
        map.insert(alias.clone(), rec);
    }

    // 5. Built-in default Local Machine target (always available unless already defined)
    if !map.values().any(|t| t.kind == TargetKind::Local)
        && !map.contains_key(DEFAULT_LOCAL_TARGET_ID)
    {
        let local_dir = if shared_ws {
            local_targets_dir()?
        } else {
            t_dir
        };
        let mut rec = default_local_target(&local_dir, shared_ws);
        apply_override_and_ssh_info(&mut rec, &overrides, &ssh_map);
        map.insert(DEFAULT_LOCAL_TARGET_ID.to_string(), rec);
    }

    let mut list: Vec<TargetRecord> = map.into_values().collect();
    list.sort_by(|a, b| {
        (a.kind != TargetKind::Local)
            .cmp(&(b.kind != TargetKind::Local))
            .then_with(|| b.exists.cmp(&a.exists))
            .then_with(|| a.group.cmp(&b.group))
            .then_with(|| {
                a.display_name
                    .to_lowercase()
                    .cmp(&b.display_name.to_lowercase())
            })
    });
    Ok(list)
}

pub fn get_target(id: &str) -> Result<TargetRecord, String> {
    validate_alias(id)?;
    let list = list_targets()?;
    if let Some(found) = list.into_iter().find(|t| t.id == id) {
        return Ok(found);
    }

    let path = targets_dir()?.join(format!("{id}.md"));
    let shared_access = TargetAccess {
        ssh_alias: Some(id.to_string()),
        ..Default::default()
    };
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
        access: shared_access.clone(),
        shared_access,
        local_override: None,
        has_local_override: false,
        reference_dirs: Vec::new(),
        group: None,
        relative_path: Some(format!("{id}.md")),
        is_local_only: false,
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

    let shared_ws = is_shared_workspace()?;
    let is_builtin_local = id == DEFAULT_LOCAL_TARGET_ID && shared_ws;

    let (target_path, resolved_group, file_stem) = if is_builtin_local {
        let dir = local_targets_dir()?;
        fs::create_dir_all(&dir)
            .map_err(|e| format!("Failed to create {}: {e}", dir.display()))?;
        (
            dir.join(format!("{DEFAULT_LOCAL_TARGET_ID}.md")),
            None,
            DEFAULT_LOCAL_TARGET_ID.to_string(),
        )
    } else {
        let requested_group = normalize_group_path(input.group)?;
        let existing = find_existing_target_file(&id)?;
        match (existing, requested_group) {
            // Existing target without group change: preserve exact file path!
            (Some((old_path, old_group)), None) => {
                let stem = old_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&id)
                    .to_string();
                (old_path, old_group, stem)
            }
            (Some((old_path, old_group)), Some(new_group)) if old_group.as_deref() == Some(new_group.as_str()) => {
                let stem = old_path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(&id)
                    .to_string();
                (old_path, old_group, stem)
            }
            // Existing target moved to a new group
            (Some((old_path, _)), Some(new_group)) => {
                let t_dir = targets_dir()?;
                let group_prefix = format!("{}--", new_group.replace('/', "--"));
                let stem = id
                    .strip_prefix(&group_prefix)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&id)
                    .to_string();
                let new_dir = t_dir.join(&new_group);
                fs::create_dir_all(&new_dir)
                    .map_err(|e| format!("Failed to create {}: {e}", new_dir.display()))?;
                let new_path = new_dir.join(format!("{stem}.md"));
                if old_path != new_path && old_path.exists() {
                    let _ = fs::remove_file(&old_path);
                }
                (new_path, Some(new_group), stem)
            }
            // Brand new target in a group
            (None, Some(new_group)) => {
                let t_dir = targets_dir()?;
                let group_prefix = format!("{}--", new_group.replace('/', "--"));
                let stem = id
                    .strip_prefix(&group_prefix)
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&id)
                    .to_string();
                let new_dir = t_dir.join(&new_group);
                fs::create_dir_all(&new_dir)
                    .map_err(|e| format!("Failed to create {}: {e}", new_dir.display()))?;
                (new_dir.join(format!("{stem}.md")), Some(new_group), stem)
            }
            // Brand new flat target
            (None, None) => {
                let t_dir = targets_dir()?;
                fs::create_dir_all(&t_dir)
                    .map_err(|e| format!("Failed to create {}: {e}", t_dir.display()))?;
                (t_dir.join(format!("{id}.md")), None, id.clone())
            }
        }
    };

    let derived = derive_id_from_rel_parts(resolved_group.as_deref(), &file_stem);
    let frontmatter_id = if derived != id {
        Some(id.clone())
    } else {
        None
    };

    let fm = TargetFrontmatter {
        id: frontmatter_id,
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
    fs::write(&target_path, serialized)
        .map_err(|e| format!("Failed to write target {}: {e}", target_path.display()))?;

    get_target(&id)
}

pub fn delete_target(id: &str) -> Result<(), String> {
    validate_alias(id)?;
    if let Some((path, _)) = find_existing_target_file(id)? {
        if path.exists() {
            fs::remove_file(&path)
                .map_err(|e| format!("Failed to remove {}: {e}", path.display()))?;
        }
    }
    let flat = targets_dir()?.join(format!("{id}.md"));
    if flat.exists() {
        fs::remove_file(&flat)
            .map_err(|e| format!("Failed to remove {}: {e}", flat.display()))?;
    }
    if !is_shared_workspace()? {
        let legacy = hosts_dir()?.join(format!("{id}.md"));
        if legacy.exists() {
            fs::remove_file(&legacy)
                .map_err(|e| format!("Failed to remove {}: {e}", legacy.display()))?;
        }
    }
    if id != DEFAULT_LOCAL_TARGET_ID {
        let _ = crate::overrides::remove_all_target_overrides(id);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_target_frontmatter_and_markdown_body() {
        let fm = TargetFrontmatter {
            id: None,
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
        assert!(!doc.contains("\nid:"));
        let (yaml, parsed_body) = split_frontmatter(&doc);
        assert!(yaml.is_some());
        let parsed_fm: TargetFrontmatter = serde_yaml::from_str(&yaml.unwrap()).unwrap();
        assert_eq!(parsed_fm.kind, TargetKind::Gcloud);
        assert_eq!(parsed_fm.playbooks, vec!["gcp-cloudrun"]);
        assert_eq!(parsed_fm.access.gcp_project.as_deref(), Some("my-prod"));
        assert!(parsed_body.contains("min-instances >= 1"));
    }

    #[test]
    fn derives_nested_ids_and_validates_group_paths() {
        assert_eq!(derive_id_from_rel_parts(None, "web-01"), "web-01");
        assert_eq!(
            derive_id_from_rel_parts(Some("prod"), "checkout-api"),
            "prod--checkout-api"
        );
        assert_eq!(
            derive_id_from_rel_parts(Some("billing/prod"), "api"),
            "billing--prod--api"
        );
        assert_eq!(
            normalize_group_path(Some(" /prod/billing/ ".to_string())).unwrap(),
            Some("prod/billing".to_string())
        );
        assert!(normalize_group_path(Some("../escape".to_string())).is_err());
    }

    #[test]
    fn personal_override_does_not_pollute_shared_access() {
        let mut rec = TargetRecord {
            id: "prod--billing-ecs".to_string(),
            kind: TargetKind::Aws,
            display_name: "Billing ECS".to_string(),
            env: Some("prod".to_string()),
            role: None,
            services: Vec::new(),
            tags: Vec::new(),
            related: Vec::new(),
            playbooks: Vec::new(),
            access: TargetAccess {
                aws_profile: Some("team-prod".to_string()),
                aws_region: Some("ap-northeast-1".to_string()),
                ..Default::default()
            },
            shared_access: TargetAccess {
                aws_profile: Some("team-prod".to_string()),
                aws_region: Some("ap-northeast-1".to_string()),
                ..Default::default()
            },
            local_override: None,
            has_local_override: false,
            reference_dirs: Vec::new(),
            group: Some("prod".to_string()),
            relative_path: Some("prod/billing-ecs.md".to_string()),
            is_local_only: false,
            lore_markdown: String::new(),
            path: "/tmp/prod/billing-ecs.md".to_string(),
            exists: true,
            in_ssh_config: false,
        };

        let mut overrides = BTreeMap::new();
        overrides.insert(
            "prod--billing-ecs".to_string(),
            LocalTargetOverride {
                aws_profile: Some("my-personal-sso".to_string()),
                ..Default::default()
            },
        );
        let ssh_map = BTreeMap::new();
        apply_override_and_ssh_info(&mut rec, &overrides, &ssh_map);

        assert!(rec.has_local_override);
        assert_eq!(rec.access.aws_profile.as_deref(), Some("my-personal-sso"));
        assert_eq!(rec.shared_access.aws_profile.as_deref(), Some("team-prod"));
    }
}
