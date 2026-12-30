use crate::config::{ensure_initialized, local_overrides_path};
use crate::hosts::validate_alias;
use crate::local_refs::{normalize_reference_dirs, ReferenceDir};
use crate::targets::TargetAccess;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

/// Per-target personal / machine-specific access overrides stored strictly in
/// `~/.kurosh/local-overrides.yaml` (never committed to a shared Git workspace).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalTargetOverride {
    // SSH personal overrides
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

    // Kubernetes personal override (e.g. local kubectx alias)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kube_context: Option<String>,

    // AWS personal override (e.g. local AWS SSO profile name)
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub aws_profile: Option<String>,

    // Local / Cloudflare / Generic CLI personal overrides
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub working_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cli_binary: Option<String>,

    // Target-level local read-only reference directories (machine-specific; never committed to shared Git workspace)
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reference_dirs: Vec<ReferenceDir>,
}

fn clean_opt(s: Option<String>) -> Option<String> {
    s.map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}

impl LocalTargetOverride {
    pub fn normalized(self) -> Self {
        Self {
            ssh_alias: clean_opt(self.ssh_alias),
            hostname: clean_opt(self.hostname),
            user: clean_opt(self.user),
            port: self.port.filter(|&p| p > 0),
            proxy_jump: clean_opt(self.proxy_jump),
            kube_context: clean_opt(self.kube_context),
            aws_profile: clean_opt(self.aws_profile),
            working_dir: clean_opt(self.working_dir),
            cli_binary: clean_opt(self.cli_binary),
            reference_dirs: normalize_reference_dirs(self.reference_dirs),
        }
    }

    pub fn has_access_override(&self) -> bool {
        self.ssh_alias.is_some()
            || self.hostname.is_some()
            || self.user.is_some()
            || self.port.is_some()
            || self.proxy_jump.is_some()
            || self.kube_context.is_some()
            || self.aws_profile.is_some()
            || self.working_dir.is_some()
            || self.cli_binary.is_some()
    }

    pub fn is_empty(&self) -> bool {
        !self.has_access_override() && self.reference_dirs.is_empty()
    }

    /// Overlay non-empty personal override fields onto a shared TargetAccess.
    pub fn apply_to(&self, shared: &TargetAccess) -> TargetAccess {
        let mut effective = shared.clone();
        if let Some(ref v) = self.ssh_alias {
            effective.ssh_alias = Some(v.clone());
        }
        if let Some(ref v) = self.hostname {
            effective.hostname = Some(v.clone());
        }
        if let Some(ref v) = self.user {
            effective.user = Some(v.clone());
        }
        if let Some(v) = self.port {
            effective.port = Some(v);
        }
        if let Some(ref v) = self.proxy_jump {
            effective.proxy_jump = Some(v.clone());
        }
        if let Some(ref v) = self.kube_context {
            effective.kube_context = Some(v.clone());
        }
        if let Some(ref v) = self.aws_profile {
            effective.aws_profile = Some(v.clone());
        }
        if let Some(ref v) = self.working_dir {
            effective.working_dir = Some(v.clone());
        }
        if let Some(ref v) = self.cli_binary {
            effective.cli_binary = Some(v.clone());
        }
        effective
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LocalOverridesFile {
    #[serde(default)]
    pub targets: BTreeMap<String, LocalTargetOverride>,
}

pub fn load_overrides_from(path: &Path) -> LocalOverridesFile {
    let Ok(raw) = fs::read_to_string(path) else {
        return LocalOverridesFile::default();
    };
    let parsed: LocalOverridesFile = serde_yaml::from_str(&raw).unwrap_or_default();
    let targets = parsed
        .targets
        .into_iter()
        .filter_map(|(k, v)| {
            let norm = v.normalized();
            if norm.is_empty() {
                None
            } else {
                Some((k, norm))
            }
        })
        .collect();
    LocalOverridesFile { targets }
}

pub fn save_overrides_to(path: &Path, data: &LocalOverridesFile) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Failed to create {}: {e}", parent.display()))?;
    }
    if data.targets.is_empty() {
        if path.exists() {
            let _ = fs::remove_file(path);
        }
        return Ok(());
    }
    let yaml = serde_yaml::to_string(data)
        .map_err(|e| format!("Failed to serialize local overrides: {e}"))?;
    let header = "# Kurosh personal per-target overrides (local only; never commit to shared Git repo)\n";
    fs::write(path, format!("{header}{yaml}"))
        .map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    Ok(())
}

pub fn load_all_overrides() -> BTreeMap<String, LocalTargetOverride> {
    let Ok(path) = local_overrides_path() else {
        return BTreeMap::new();
    };
    load_overrides_from(&path).targets
}

pub fn save_target_override(
    target_id: &str,
    mut override_input: LocalTargetOverride,
) -> Result<Option<LocalTargetOverride>, String> {
    ensure_initialized()?;
    let id = target_id.trim();
    validate_alias(id)?;

    let path = local_overrides_path()?;
    let mut file = load_overrides_from(&path);
    // Preserve existing reference_dirs when caller only updates access overrides
    if override_input.reference_dirs.is_empty() {
        if let Some(existing) = file.targets.get(id) {
            if !existing.reference_dirs.is_empty() {
                override_input.reference_dirs = existing.reference_dirs.clone();
            }
        }
    }
    let normalized = override_input.normalized();
    if normalized.is_empty() {
        file.targets.remove(id);
        save_overrides_to(&path, &file)?;
        Ok(None)
    } else {
        file.targets.insert(id.to_string(), normalized.clone());
        save_overrides_to(&path, &file)?;
        Ok(Some(normalized))
    }
}

/// Update ONLY the target-level `reference_dirs` in `~/.kurosh/local-overrides.yaml`,
/// leaving personal access overrides (SSH/K8s/AWS/working_dir) untouched.
pub fn save_target_reference_dirs(
    target_id: &str,
    reference_dirs: Vec<ReferenceDir>,
) -> Result<Vec<ReferenceDir>, String> {
    ensure_initialized()?;
    let id = target_id.trim();
    validate_alias(id)?;

    let path = local_overrides_path()?;
    let mut file = load_overrides_from(&path);
    let mut entry = file.targets.remove(id).unwrap_or_default();
    let cleaned = normalize_reference_dirs(reference_dirs);
    entry.reference_dirs = cleaned.clone();

    if !entry.is_empty() {
        file.targets.insert(id.to_string(), entry);
    }
    save_overrides_to(&path, &file)?;
    Ok(cleaned)
}

/// Clear ONLY the personal access overrides while preserving any attached `reference_dirs`.
pub fn delete_target_override(target_id: &str) -> Result<(), String> {
    let id = target_id.trim();
    validate_alias(id)?;
    let path = local_overrides_path()?;
    if !path.exists() {
        return Ok(());
    }
    let mut file = load_overrides_from(&path);
    if let Some(existing) = file.targets.remove(id) {
        if !existing.reference_dirs.is_empty() {
            file.targets.insert(
                id.to_string(),
                LocalTargetOverride {
                    reference_dirs: existing.reference_dirs,
                    ..Default::default()
                },
            );
        }
        save_overrides_to(&path, &file)?;
    }
    Ok(())
}

/// Completely remove all local overrides (including reference_dirs) when deleting a target.
pub fn remove_all_target_overrides(target_id: &str) -> Result<(), String> {
    let id = target_id.trim();
    validate_alias(id)?;
    let path = local_overrides_path()?;
    if !path.exists() {
        return Ok(());
    }
    let mut file = load_overrides_from(&path);
    if file.targets.remove(id).is_some() {
        save_overrides_to(&path, &file)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn applies_personal_override_without_mutating_shared_access() {
        let shared = TargetAccess {
            aws_profile: Some("team-prod".to_string()),
            aws_region: Some("ap-northeast-1".to_string()),
            service_name: Some("billing-ecs".to_string()),
            ..Default::default()
        };
        let ov = LocalTargetOverride {
            aws_profile: Some("  my-sso-prod  ".to_string()),
            working_dir: Some("".to_string()),
            ..Default::default()
        }
        .normalized();

        assert!(!ov.is_empty());
        assert_eq!(ov.aws_profile.as_deref(), Some("my-sso-prod"));
        assert!(ov.working_dir.is_none());

        let effective = ov.apply_to(&shared);
        assert_eq!(effective.aws_profile.as_deref(), Some("my-sso-prod"));
        assert_eq!(effective.aws_region.as_deref(), Some("ap-northeast-1"));
        assert_eq!(effective.service_name.as_deref(), Some("billing-ecs"));
        // Shared remains untouched
        assert_eq!(shared.aws_profile.as_deref(), Some("team-prod"));
    }

    #[test]
    fn roundtrips_overrides_file_and_removes_when_empty() {
        let tmp = std::env::temp_dir().join(format!(
            "kurosh_overrides_test_{}.yaml",
            std::process::id()
        ));
        let mut file = LocalOverridesFile::default();
        file.targets.insert(
            "prod--billing".to_string(),
            LocalTargetOverride {
                aws_profile: Some("my-prod".to_string()),
                kube_context: Some("my-gke".to_string()),
                ..Default::default()
            },
        );

        save_overrides_to(&tmp, &file).unwrap();
        let loaded = load_overrides_from(&tmp);
        assert_eq!(
            loaded.targets.get("prod--billing").unwrap().aws_profile.as_deref(),
            Some("my-prod")
        );

        save_overrides_to(&tmp, &LocalOverridesFile::default()).unwrap();
        assert!(!tmp.exists());
    }
}
