use crate::config::SshConfig;
use crate::executor::execute_for_target;
use crate::targets::{TargetKind, TargetRecord};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotChange {
    pub key: String,
    pub before: String,
    pub after: String,
    pub severity: String, // "info" | "warn" | "danger"
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnapshotDiff {
    pub captured: bool,
    pub summary: String,
    pub has_regression: bool,
    pub changes: Vec<SnapshotChange>,
    pub pre_raw: String,
    pub post_raw: String,
}

#[derive(Debug, Clone)]
pub struct TargetSnapshot {
    pub metrics: BTreeMap<String, String>,
    pub raw: String,
}

fn snapshot_command_for(target: &TargetRecord) -> String {
    match target.kind {
        TargetKind::Ssh => {
            // Fast, read-only health probe producing KEY=VALUE lines
            let mut parts = vec![
                "echo \"DISK_ROOT=$(df -h / 2>/dev/null | awk 'NR==2{print $5\"(\"$4\" free)\"}')\"".to_string(),
                "echo \"MEM=$(free -m 2>/dev/null | awk 'NR==2{print $3\"/\"$2\"MB\"}')\"".to_string(),
                "echo \"LOAD=$(awk '{print $1\",\"$2\",\"$3}' /proc/loadavg 2>/dev/null || uptime | awk -F'load average:' '{print $2}')\"".to_string(),
                "echo \"LISTEN_PORTS=$(ss -tlnH 2>/dev/null | wc -l | tr -d ' ')\"".to_string(),
                "echo \"FAILED_UNITS=$(systemctl --failed --no-legend --no-pager 2>/dev/null | wc -l | tr -d ' ')\"".to_string(),
            ];
            for svc in target.services.iter().take(5) {
                let clean: String = svc
                    .chars()
                    .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@'))
                    .collect();
                if !clean.is_empty() {
                    parts.push(format!(
                        "echo \"SVC_{clean}=$(systemctl is-active {clean} 2>/dev/null || echo unknown)\""
                    ));
                }
            }
            parts.join("; ")
        }
        TargetKind::Local => {
            "echo \"DISK_ROOT=$(df -h / 2>/dev/null | awk 'NR==2{print $5\"(\"$4\" free)\"}')\"; echo \"LISTEN_PORTS=$(lsof -iTCP -sTCP:LISTEN -P -n 2>/dev/null | tail -n +2 | wc -l | tr -d ' ')\"".to_string()
        }
        TargetKind::K8s => {
            "kubectl get pods --request-timeout=6s -o custom-columns=NAME:.metadata.name,PHASE:.status.phase,RESTARTS:.status.containerStatuses[0].restartCount --no-headers".to_string()
        }
        TargetKind::Gcloud => {
            if let Some(svc) = target.access.service_name.as_deref().filter(|s| !s.trim().is_empty()) {
                if target.playbooks.iter().any(|p| p == "gcp-cloudrun") {
                    format!("gcloud run services describe '{svc}' --format='value(status.latestReadyRevisionName,status.traffic)'")
                } else {
                    "gcloud auth list --filter=status:ACTIVE --format='value(account)'".to_string()
                }
            } else {
                "gcloud auth list --filter=status:ACTIVE --format='value(account)'".to_string()
            }
        }
        TargetKind::Aws => {
            "aws sts get-caller-identity --query 'Account' --output text".to_string()
        }
        TargetKind::Cloudflare => {
            "wrangler deployments list 2>/dev/null | head -n 5 || wrangler whoami | head -n 3".to_string()
        }
        TargetKind::Cli => "pwd".to_string(),
    }
}

pub fn parse_snapshot_output(kind: TargetKind, stdout: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    match kind {
        TargetKind::Ssh | TargetKind::Local => {
            for line in stdout.lines() {
                if let Some((k, v)) = line.split_once('=') {
                    let key = k.trim();
                    let val = v.trim();
                    if !key.is_empty() && !val.is_empty() {
                        map.insert(key.to_string(), val.to_string());
                    }
                }
            }
        }
        TargetKind::K8s => {
            let mut total = 0usize;
            let mut non_running = 0usize;
            for line in stdout.lines() {
                let cols: Vec<&str> = line.split_whitespace().collect();
                if cols.len() >= 2 {
                    total += 1;
                    let phase = cols[1];
                    let restarts = cols.get(2).copied().unwrap_or("0");
                    if phase != "Running" && phase != "Succeeded" {
                        non_running += 1;
                    }
                    map.insert(
                        format!("POD:{}", cols[0]),
                        format!("{phase} (restarts={restarts})"),
                    );
                }
            }
            map.insert("POD_COUNT".to_string(), total.to_string());
            map.insert("POD_UNHEALTHY".to_string(), non_running.to_string());
        }
        TargetKind::Gcloud | TargetKind::Aws | TargetKind::Cloudflare | TargetKind::Cli => {
            let trimmed = stdout.trim();
            if !trimmed.is_empty() {
                for (i, line) in trimmed.lines().enumerate() {
                    let key = if i == 0 {
                        "STATE_0".to_string()
                    } else {
                        format!("STATE_{i}")
                    };
                    map.insert(key, line.trim().to_string());
                }
            }
        }
    }
    map
}

pub async fn capture_snapshot(target: &TargetRecord, ssh_cfg: &SshConfig) -> Option<TargetSnapshot> {
    let probe_cfg = SshConfig {
        timeout_secs: 10,
        connect_timeout_secs: ssh_cfg.connect_timeout_secs.min(6).max(3),
        max_output_chars: 4000,
    };
    let cmd = snapshot_command_for(target);
    let res = execute_for_target(target, &cmd, &probe_cfg).await.ok()?;
    if res.timed_out || res.exit_code != Some(0) {
        return None;
    }
    let metrics = parse_snapshot_output(target.kind, &res.stdout);
    Some(TargetSnapshot {
        metrics,
        raw: res.stdout.trim().to_string(),
    })
}

pub fn diff_snapshots(pre: &TargetSnapshot, post: &TargetSnapshot) -> SnapshotDiff {
    let mut all_keys: Vec<String> = pre
        .metrics
        .keys()
        .chain(post.metrics.keys())
        .cloned()
        .collect();
    all_keys.sort();
    all_keys.dedup();

    let mut changes = Vec::new();
    let mut has_regression = false;

    for key in all_keys {
        // Skip noisy load average & normal minor memory jitter
        if key == "LOAD" || key == "MEM" {
            continue;
        }
        let b = pre.metrics.get(&key).cloned().unwrap_or_else(|| "(none)".to_string());
        let a = post.metrics.get(&key).cloned().unwrap_or_else(|| "(none)".to_string());
        if b == a {
            continue;
        }

        let severity = if key == "FAILED_UNITS" || key == "POD_UNHEALTHY" {
            let bn: i64 = b.parse().unwrap_or(0);
            let an: i64 = a.parse().unwrap_or(0);
            if an > bn {
                has_regression = true;
                "danger"
            } else {
                "info"
            }
        } else if key.starts_with("SVC_") && a != "active" && b == "active" {
            has_regression = true;
            "danger"
        } else if key.starts_with("POD:") && (a.contains("CrashLoop") || a.contains("Error") || a.contains("Failed")) {
            has_regression = true;
            "danger"
        } else {
            "warn"
        };

        changes.push(SnapshotChange {
            key,
            before: b,
            after: a,
            severity: severity.to_string(),
        });
    }

    let summary = if changes.is_empty() {
        "変更前後でヘルス指標に異常な変化はありませんでした".to_string()
    } else if has_regression {
        format!(
            "注意: 実行後に {} 件の変化（悪化・停止の兆候あり）を検知しました",
            changes.len()
        )
    } else {
        format!("実行後に {} 件の状態変化を観測しました", changes.len())
    };

    SnapshotDiff {
        captured: true,
        summary,
        has_regression,
        changes,
        pre_raw: pre.raw.clone(),
        post_raw: post.raw.clone(),
    }
}

pub fn format_diff_for_llm(diff: &SnapshotDiff) -> String {
    let mut out = format!("PREFLIGHT/POSTFLIGHT DIFF: {}\n", diff.summary);
    for c in &diff.changes {
        out.push_str(&format!("- [{}] {}: {} -> {}\n", c.severity, c.key, c.before, c.after));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_service_regression_in_ssh_snapshot_diff() {
        let pre = TargetSnapshot {
            metrics: parse_snapshot_output(
                TargetKind::Ssh,
                "FAILED_UNITS=0\nSVC_nginx=active\nLISTEN_PORTS=5\n",
            ),
            raw: String::new(),
        };
        let post = TargetSnapshot {
            metrics: parse_snapshot_output(
                TargetKind::Ssh,
                "FAILED_UNITS=1\nSVC_nginx=failed\nLISTEN_PORTS=4\n",
            ),
            raw: String::new(),
        };

        let diff = diff_snapshots(&pre, &post);
        assert!(diff.has_regression);
        assert_eq!(diff.changes.len(), 3);
        assert!(diff.changes.iter().any(|c| c.key == "SVC_nginx" && c.severity == "danger"));
    }
}
