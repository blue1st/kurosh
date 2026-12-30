use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;
use tokio::process::Command;
use tokio::time::timeout;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KubeContextInfo {
    pub name: String,
    pub cluster: Option<String>,
    pub namespace: Option<String>,
    pub user: Option<String>,
    pub is_current: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CloudRunServiceInfo {
    pub name: String,
    pub region: String,
    pub project: String,
    pub url: Option<String>,
    pub latest_revision: Option<String>,
}

#[derive(Debug, Deserialize)]
struct RawKubeConfig {
    #[serde(rename = "current-context")]
    current_context: Option<String>,
    #[serde(default)]
    contexts: Vec<RawKubeContextEntry>,
}

#[derive(Debug, Deserialize)]
struct RawKubeContextEntry {
    name: String,
    #[serde(default)]
    context: Option<RawKubeContextBody>,
}

#[derive(Debug, Deserialize)]
struct RawKubeContextBody {
    cluster: Option<String>,
    namespace: Option<String>,
    user: Option<String>,
}

fn resolve_kubeconfig_paths() -> Vec<PathBuf> {
    if let Ok(env_val) = std::env::var("KUBECONFIG") {
        let paths: Vec<PathBuf> = env_val
            .split(':')
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from)
            .collect();
        if !paths.is_empty() {
            return paths;
        }
    }
    if let Some(home) = dirs::home_dir() {
        return vec![home.join(".kube").join("config")];
    }
    Vec::new()
}

pub fn discover_kube_contexts() -> Vec<KubeContextInfo> {
    let mut results = Vec::new();
    for path in resolve_kubeconfig_paths() {
        let Ok(content) = fs::read_to_string(&path) else {
            continue;
        };
        let Ok(parsed) = serde_yaml::from_str::<RawKubeConfig>(&content) else {
            continue;
        };
        let current = parsed.current_context.unwrap_or_default();
        for entry in parsed.contexts {
            if results.iter().any(|r: &KubeContextInfo| r.name == entry.name) {
                continue;
            }
            let body = entry.context;
            results.push(KubeContextInfo {
                is_current: entry.name == current,
                name: entry.name,
                cluster: body.as_ref().and_then(|b| b.cluster.clone()),
                namespace: body.as_ref().and_then(|b| b.namespace.clone()),
                user: body.as_ref().and_then(|b| b.user.clone()),
            });
        }
    }
    results.sort_by(|a, b| b.is_current.cmp(&a.is_current).then(a.name.cmp(&b.name)));
    results
}

pub async fn discover_cloudrun_services(
    project: Option<String>,
    region: Option<String>,
) -> Result<Vec<CloudRunServiceInfo>, String> {
    let mut cmd = Command::new("gcloud");
    cmd.args(["run", "services", "list", "--format=json", "--quiet"]);

    let clean_proj = project.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
    let clean_reg = region.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());

    if let Some(ref p) = clean_proj {
        cmd.arg("--project").arg(p);
    }
    if let Some(ref r) = clean_reg {
        cmd.arg("--region").arg(r);
    }

    cmd.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let child = cmd
        .spawn()
        .map_err(|e| format!("Failed to invoke gcloud CLI (is Google Cloud SDK installed?): {e}"))?;

    let output = timeout(Duration::from_secs(20), child.wait_with_output())
        .await
        .map_err(|_| "gcloud run services list timed out after 20s".to_string())?
        .map_err(|e| format!("gcloud process error: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
        return Err(if stderr.is_empty() {
            format!("gcloud exited with {:?}", output.status.code())
        } else {
            stderr
        });
    }

    let raw = String::from_utf8_lossy(&output.stdout);
    let items: Vec<serde_json::Value> = serde_json::from_str(&raw)
        .map_err(|e| format!("Failed to parse gcloud JSON output: {e}"))?;

    let mut out = Vec::new();
    for item in items {
        let name = item
            .pointer("/metadata/name")
            .and_then(|v| v.as_str())
            .unwrap_or_default()
            .to_string();
        if name.is_empty() {
            continue;
        }
        let region_val = item
            .pointer("/metadata/labels/cloud.googleapis.com~1location")
            .and_then(|v| v.as_str())
            .map(String::from)
            .or_else(|| clean_reg.clone())
            .unwrap_or_default();
        let proj_val = clean_proj
            .clone()
            .or_else(|| {
                item.pointer("/metadata/namespace")
                    .and_then(|v| v.as_str())
                    .map(String::from)
            })
            .unwrap_or_default();
        let url = item
            .pointer("/status/url")
            .and_then(|v| v.as_str())
            .map(String::from);
        let latest_revision = item
            .pointer("/status/latestReadyRevisionName")
            .and_then(|v| v.as_str())
            .map(String::from);

        out.push(CloudRunServiceInfo {
            name,
            region: region_val,
            project: proj_val,
            url,
            latest_revision,
        });
    }

    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}
