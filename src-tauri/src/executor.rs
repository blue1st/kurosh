use crate::config::SshConfig;
use crate::ssh_exec::{
    execute_ssh_with_sudo, inject_sudo_stdin_flag, test_connection as test_ssh_raw,
    truncate_for_llm, ConnectionTestResult, SshExecutionResult,
};
use crate::targets::{TargetKind, TargetRecord};
use std::path::PathBuf;
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::time::timeout;

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Inject locked `--context` and `-n` flags right after the leading `kubectl` token when missing.
pub fn apply_k8s_scope(target: &TargetRecord, command: &str) -> String {
    let trimmed = command.trim();
    let Some(rest) = trimmed
        .strip_prefix("kubectl ")
        .or_else(|| (trimmed == "kubectl").then_some(""))
    else {
        return trimmed.to_string();
    };

    // Inspect only the kubectl segment (before any pipe like `| head -n 10`)
    let kubectl_part = match split_first_unquoted_pipe(rest) {
        Some((left, _)) => left,
        None => rest,
    };

    let mut injected = Vec::new();
    let has_ctx = kubectl_part.contains("--context ") || kubectl_part.contains("--context=");
    let has_ns = kubectl_part.contains(" -n ")
        || kubectl_part.starts_with("-n ")
        || kubectl_part.contains("--namespace ")
        || kubectl_part.contains("--namespace=")
        || kubectl_part.contains(" -A")
        || kubectl_part.contains("--all-namespaces");

    if !has_ctx {
        if let Some(ctx) = target.access.kube_context.as_deref() {
            if !ctx.trim().is_empty() {
                injected.push(format!("--context {}", shell_quote(ctx)));
            }
        }
    }
    if !has_ns {
        if let Some(ns) = target.access.namespace.as_deref() {
            if !ns.trim().is_empty() {
                injected.push(format!("-n {}", shell_quote(ns)));
            }
        }
    }

    if injected.is_empty() {
        trimmed.to_string()
    } else if rest.is_empty() {
        format!("kubectl {}", injected.join(" "))
    } else {
        format!("kubectl {} {}", injected.join(" "), rest)
    }
}

/// Inject locked `--project`, `--region`/`--location`, and `--quiet` right after `gcloud` when missing.
/// For `gcloud composer environments run ... -- <args>`, injects BEFORE `--` so Airflow args remain intact!
pub fn apply_gcloud_scope(target: &TargetRecord, command: &str) -> String {
    let trimmed = command.trim();
    let Some(rest) = trimmed
        .strip_prefix("gcloud ")
        .or_else(|| (trimmed == "gcloud").then_some(""))
    else {
        return trimmed.to_string();
    };

    let (gcloud_part, pipe_tail) = match split_first_unquoted_pipe(rest) {
        Some((left, right)) => (left.trim_end(), Some(right)),
        None => (rest, None),
    };

    // Preserve any `-- <passthrough args>` (e.g. `gcloud composer environments run ... -- list`)
    let (gcloud_head, passthrough_tail) = match gcloud_part.split_once(" -- ") {
        Some((h, t)) => (h.trim_end(), Some(t)),
        None => (gcloud_part, None),
    };

    let mut extra = Vec::new();
    let has_quiet = gcloud_head.contains("--quiet") || gcloud_head.contains(" -q");
    let has_project =
        gcloud_head.contains("--project ") || gcloud_head.contains("--project=");
    let has_region =
        gcloud_head.contains("--region ") || gcloud_head.contains("--region=");
    let has_location =
        gcloud_head.contains("--location ") || gcloud_head.contains("--location=");

    let is_region_cmd = [
        "run ",
        "beta run ",
        "alpha run ",
        "dataflow ",
        "beta dataflow ",
        "alpha dataflow ",
        "functions ",
        "workflows ",
        "batch ",
    ]
    .iter()
    .any(|p| gcloud_head.starts_with(p));
    let is_location_cmd = [
        "composer ",
        "beta composer ",
        "alpha composer ",
        "tasks ",
        "scheduler ",
        "artifacts ",
        "eventarc ",
        "deploy ",
    ]
    .iter()
    .any(|p| gcloud_head.starts_with(p));

    if !has_quiet {
        extra.push("--quiet".to_string());
    }
    if !has_project {
        if let Some(proj) = target.access.gcp_project.as_deref() {
            if !proj.trim().is_empty() {
                extra.push(format!("--project {}", shell_quote(proj)));
            }
        }
    }
    if is_region_cmd && !has_region {
        if let Some(reg) = target.access.gcp_region.as_deref() {
            if !reg.trim().is_empty() {
                extra.push(format!("--region {}", shell_quote(reg)));
            }
        }
    }
    if is_location_cmd && !has_location {
        if let Some(loc) = target.access.gcp_region.as_deref() {
            if !loc.trim().is_empty() {
                extra.push(format!("--location {}", shell_quote(loc)));
            }
        }
    }

    let head_rebuilt = if extra.is_empty() {
        format!("gcloud {gcloud_head}")
    } else if gcloud_head.is_empty() {
        format!("gcloud {}", extra.join(" "))
    } else {
        format!("gcloud {gcloud_head} {}", extra.join(" "))
    };

    let with_pass = match passthrough_tail {
        Some(t) => format!("{head_rebuilt} -- {t}"),
        None => head_rebuilt,
    };

    match pipe_tail {
        Some(tail) => format!("{with_pass} |{tail}"),
        None => with_pass,
    }
}

/// Inject locked `--profile`, `--region`, and `--no-cli-pager` into `aws` commands before any pipe.
pub fn apply_aws_scope(target: &TargetRecord, command: &str) -> String {
    let trimmed = command.trim();
    let Some(rest) = trimmed
        .strip_prefix("aws ")
        .or_else(|| (trimmed == "aws").then_some(""))
    else {
        return trimmed.to_string();
    };

    let (aws_part, pipe_tail) = match split_first_unquoted_pipe(rest) {
        Some((left, right)) => (left.trim_end(), Some(right)),
        None => (rest, None),
    };

    let mut extra = Vec::new();
    if !aws_part.contains("--no-cli-pager") {
        extra.push("--no-cli-pager".to_string());
    }
    if !aws_part.contains("--profile ") && !aws_part.contains("--profile=") {
        if let Some(prof) = target.access.aws_profile.as_deref() {
            if !prof.trim().is_empty() {
                extra.push(format!("--profile {}", shell_quote(prof)));
            }
        }
    }
    if !aws_part.contains("--region ") && !aws_part.contains("--region=") {
        if let Some(reg) = target.access.aws_region.as_deref() {
            if !reg.trim().is_empty() {
                extra.push(format!("--region {}", shell_quote(reg)));
            }
        }
    }

    let rebuilt = if extra.is_empty() {
        format!("aws {aws_part}")
    } else if aws_part.is_empty() {
        format!("aws {}", extra.join(" "))
    } else {
        format!("aws {aws_part} {}", extra.join(" "))
    };

    match pipe_tail {
        Some(tail) => format!("{rebuilt} |{tail}"),
        None => rebuilt,
    }
}

fn split_first_unquoted_pipe(s: &str) -> Option<(&str, &str)> {
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    for (idx, c) in s.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        if c == '\\' && !in_single {
            escaped = true;
            continue;
        }
        if c == '\'' && !in_double {
            in_single = !in_single;
            continue;
        }
        if c == '"' && !in_single {
            in_double = !in_double;
            continue;
        }
        if c == '|' && !in_single && !in_double {
            return Some((&s[..idx], &s[idx + 1..]));
        }
    }
    None
}

fn resolve_working_dir(raw: Option<&str>) -> Option<PathBuf> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return dirs::home_dir().map(|h| h.join(rest));
    }
    if trimmed == "~" {
        return dirs::home_dir();
    }
    Some(PathBuf::from(trimmed))
}

async fn run_local_shell(
    command: &str,
    ssh_cfg: &SshConfig,
) -> Result<SshExecutionResult, String> {
    run_local_shell_with_options(command, ssh_cfg, None, None, &[]).await
}

async fn run_local_shell_with_options(
    command: &str,
    ssh_cfg: &SshConfig,
    working_dir: Option<&str>,
    sudo_password: Option<&str>,
    extra_envs: &[(&str, &str)],
) -> Result<SshExecutionResult, String> {
    let start = Instant::now();
    let use_sudo_stdin = sudo_password.is_some_and(|p| !p.is_empty());
    let actual_cmd = if use_sudo_stdin {
        inject_sudo_stdin_flag(command)
    } else {
        command.to_string()
    };

    let mut cmd = Command::new("sh");
    cmd.arg("-c")
        .arg(&actual_cmd)
        .stdin(if use_sudo_stdin {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    for (k, v) in extra_envs {
        cmd.env(k, v);
    }

    if let Some(dir) = resolve_working_dir(working_dir).or_else(dirs::home_dir) {
        if dir.is_dir() {
            cmd.current_dir(dir);
        }
    }

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn local command runner: {e}"))?;

    if let Some(pw) = sudo_password.filter(|p| !p.is_empty()) {
        if let Some(mut stdin) = child.stdin.take() {
            let payload = format!("{pw}\n");
            let _ = stdin.write_all(payload.as_bytes()).await;
            let _ = stdin.shutdown().await;
        }
    }

    let wait_dur = Duration::from_secs(ssh_cfg.timeout_secs.max(1));
    match timeout(wait_dur, child.wait_with_output()).await {
        Ok(Ok(output)) => {
            let duration_ms = start.elapsed().as_millis() as u64;
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            let exit_code = output.status.code();

            let mut combined = String::new();
            if let Some(code) = exit_code {
                combined.push_str(&format!("EXIT_CODE: {code}\n"));
            } else {
                combined.push_str("EXIT_CODE: terminated_by_signal\n");
            }
            if !stdout.trim().is_empty() {
                combined.push_str("STDOUT:\n");
                combined.push_str(&stdout);
                if !stdout.ends_with('\n') {
                    combined.push('\n');
                }
            } else {
                combined.push_str("STDOUT: (empty)\n");
            }
            if !stderr.trim().is_empty() {
                combined.push_str("STDERR:\n");
                combined.push_str(&stderr);
                if !stderr.ends_with('\n') {
                    combined.push('\n');
                }
            }

            let (llm_output, truncated) = truncate_for_llm(&combined, ssh_cfg.max_output_chars);
            Ok(SshExecutionResult {
                command: command.to_string(),
                stdout,
                stderr,
                exit_code,
                timed_out: false,
                duration_ms,
                llm_output,
                truncated,
                filter_stats: None,
                snapshot_diff: None,
            })
        }
        Ok(Err(e)) => Err(format!("Local command execution error: {e}")),
        Err(_) => {
            let duration_ms = start.elapsed().as_millis() as u64;
            let msg = format!(
                "Command timed out after {} seconds and was terminated.",
                ssh_cfg.timeout_secs
            );
            Ok(SshExecutionResult {
                command: command.to_string(),
                stdout: String::new(),
                stderr: msg.clone(),
                exit_code: None,
                timed_out: true,
                duration_ms,
                llm_output: format!("EXIT_CODE: timeout\nSTDERR:\n{msg}"),
                truncated: false,
                filter_stats: None,
                snapshot_diff: None,
            })
        }
    }
}

pub async fn execute_for_target(
    target: &TargetRecord,
    command: &str,
    ssh_cfg: &SshConfig,
) -> Result<SshExecutionResult, String> {
    execute_for_target_with_sudo(target, command, ssh_cfg, None).await
}

pub async fn execute_for_target_with_sudo(
    target: &TargetRecord,
    command: &str,
    ssh_cfg: &SshConfig,
    sudo_password: Option<&str>,
) -> Result<SshExecutionResult, String> {
    match target.kind {
        TargetKind::Ssh => {
            let alias = target
                .access
                .ssh_alias
                .as_deref()
                .unwrap_or(&target.id);
            execute_ssh_with_sudo(alias, command, ssh_cfg, sudo_password).await
        }
        TargetKind::Local => {
            run_local_shell_with_options(
                command,
                ssh_cfg,
                target.access.working_dir.as_deref(),
                sudo_password,
                &[],
            )
            .await
        }
        TargetKind::K8s => {
            let scoped = apply_k8s_scope(target, command);
            run_local_shell(&scoped, ssh_cfg).await
        }
        TargetKind::Gcloud => {
            let scoped = apply_gcloud_scope(target, command);
            run_local_shell(&scoped, ssh_cfg).await
        }
        TargetKind::Aws => {
            let scoped = apply_aws_scope(target, command);
            run_local_shell(&scoped, ssh_cfg).await
        }
        TargetKind::Cloudflare => {
            let mut envs: Vec<(&str, &str)> =
                vec![("CI", "true"), ("WRANGLER_SEND_METRICS", "false")];
            if let Some(acc) = target.access.cf_account_id.as_deref() {
                if !acc.trim().is_empty() {
                    envs.push(("CLOUDFLARE_ACCOUNT_ID", acc));
                }
            }
            run_local_shell_with_options(
                command,
                ssh_cfg,
                target.access.working_dir.as_deref(),
                None,
                &envs,
            )
            .await
        }
        TargetKind::Cli => {
            run_local_shell_with_options(
                command,
                ssh_cfg,
                target.access.working_dir.as_deref(),
                sudo_password,
                &[],
            )
            .await
        }
    }
}

pub fn build_interactive_terminal_command(target: &TargetRecord, command: &str) -> String {
    let trimmed = command.trim();
    match target.kind {
        TargetKind::Ssh => {
            let alias = target.access.ssh_alias.as_deref().unwrap_or(&target.id);
            if trimmed.is_empty() {
                format!("ssh -- {}", shell_quote(alias))
            } else {
                format!("ssh -t -- {} {}", shell_quote(alias), shell_quote(trimmed))
            }
        }
        TargetKind::Local | TargetKind::Cli => {
            let cd_prefix = target
                .access
                .working_dir
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|d| format!("cd {} && ", shell_quote(d)))
                .unwrap_or_default();
            if trimmed.is_empty() {
                if cd_prefix.is_empty() {
                    "pwd".to_string()
                } else {
                    format!("{cd_prefix}pwd")
                }
            } else {
                format!("{cd_prefix}{trimmed}")
            }
        }
        TargetKind::K8s => {
            if trimmed.is_empty() {
                apply_k8s_scope(target, "kubectl get pods")
            } else {
                apply_k8s_scope(target, trimmed)
            }
        }
        TargetKind::Gcloud => {
            if trimmed.is_empty() {
                apply_gcloud_scope(target, "gcloud config list")
            } else {
                apply_gcloud_scope(target, trimmed)
            }
        }
        TargetKind::Aws => {
            if trimmed.is_empty() {
                apply_aws_scope(target, "aws sts get-caller-identity")
            } else {
                apply_aws_scope(target, trimmed)
            }
        }
        TargetKind::Cloudflare => {
            let cd_prefix = target
                .access
                .working_dir
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .map(|d| format!("cd {} && ", shell_quote(d)))
                .unwrap_or_default();
            let cmd = if trimmed.is_empty() {
                "wrangler whoami"
            } else {
                trimmed
            };
            format!("{cd_prefix}{cmd}")
        }
    }
}

pub fn open_in_local_terminal(target: &TargetRecord, command: &str) -> Result<String, String> {
    let script = build_interactive_terminal_command(target, command);
    #[cfg(target_os = "macos")]
    {
        let status = std::process::Command::new("osascript")
            .args([
                "-e",
                "on run argv",
                "-e",
                "tell application \"Terminal\"",
                "-e",
                "activate",
                "-e",
                "do script (item 1 of argv)",
                "-e",
                "end tell",
                "-e",
                "end run",
                "--",
                &script,
            ])
            .status()
            .map_err(|e| format!("Terminal.app の起動に失敗しました: {e}"))?;
        if !status.success() {
            return Err("Terminal.app の起動がキャンセルまたは失敗しました。".to_string());
        }
        return Ok(script);
    }
    #[cfg(not(target_os = "macos"))]
    {
        Err(format!("ローカルターミナル自動起動は現在 macOS のみ対応です: {script}"))
    }
}

pub async fn test_target_connection(
    target: &TargetRecord,
    ssh_cfg: &SshConfig,
) -> Result<ConnectionTestResult, String> {
    match target.kind {
        TargetKind::Ssh => {
            let alias = target
                .access
                .ssh_alias
                .as_deref()
                .unwrap_or(&target.id);
            test_ssh_raw(alias, ssh_cfg).await
        }
        TargetKind::Local => {
            let probe_cfg = SshConfig {
                timeout_secs: 6,
                connect_timeout_secs: 5,
                max_output_chars: 1000,
            };
            let res = run_local_shell_with_options(
                "echo \"$(hostname) ($(sw_vers -productName 2>/dev/null || uname -s) $(sw_vers -productVersion 2>/dev/null || uname -r)) · $(pwd)\"",
                &probe_cfg,
                target.access.working_dir.as_deref(),
                None,
                &[],
            )
            .await?;
            Ok(ConnectionTestResult {
                ok: res.exit_code == Some(0),
                message: if res.exit_code == Some(0) {
                    format!("Local OK: {}", res.stdout.trim())
                } else {
                    res.stderr.trim().to_string()
                },
                duration_ms: res.duration_ms,
            })
        }
        TargetKind::K8s => {
            let probe_cfg = SshConfig {
                timeout_secs: 12,
                connect_timeout_secs: 8,
                max_output_chars: 2000,
            };
            let resource = target
                .access
                .workload
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("pods");
            let raw_cmd = format!(
                "kubectl get {} --request-timeout=8s -o name",
                shell_quote(resource)
            );
            let scoped = apply_k8s_scope(target, &raw_cmd);
            let res = run_local_shell(&scoped, &probe_cfg).await?;
            if !res.timed_out && res.exit_code == Some(0) {
                let count = res.stdout.lines().filter(|l| !l.trim().is_empty()).count();
                let preview = res.stdout.lines().next().unwrap_or("ok");
                Ok(ConnectionTestResult {
                    ok: true,
                    message: format!("kubectl OK ({count} resource(s), e.g. {preview})"),
                    duration_ms: res.duration_ms,
                })
            } else {
                let err = if !res.stderr.trim().is_empty() {
                    res.stderr.trim().to_string()
                } else {
                    format!("kubectl exited with {:?}", res.exit_code)
                };
                Ok(ConnectionTestResult {
                    ok: false,
                    message: err,
                    duration_ms: res.duration_ms,
                })
            }
        }
        TargetKind::Gcloud => {
            let probe_cfg = SshConfig {
                timeout_secs: 15,
                connect_timeout_secs: 8,
                max_output_chars: 2000,
            };
            let scoped = apply_gcloud_scope(
                target,
                "gcloud projects describe \"$(gcloud config get-value project 2>/dev/null)\" --format='value(projectId,name)' 2>/dev/null || gcloud auth list --filter=status:ACTIVE --format='value(account)'",
            );
            let res = run_local_shell(&scoped, &probe_cfg).await?;
            Ok(ConnectionTestResult {
                ok: !res.timed_out && res.exit_code == Some(0),
                message: if !res.timed_out && res.exit_code == Some(0) {
                    let info = res.stdout.trim().replace('\t', " · ");
                    let proj = target.access.gcp_project.as_deref().unwrap_or("default");
                    format!("gcloud OK (project={proj}): {info}")
                } else if !res.stderr.trim().is_empty() {
                    res.stderr.trim().to_string()
                } else {
                    format!("gcloud exited with {:?}", res.exit_code)
                },
                duration_ms: res.duration_ms,
            })
        }
        TargetKind::Aws => {
            let probe_cfg = SshConfig {
                timeout_secs: 15,
                connect_timeout_secs: 8,
                max_output_chars: 2000,
            };
            let scoped = apply_aws_scope(
                target,
                "aws sts get-caller-identity --query '[Account,Arn]' --output text",
            );
            let res = run_local_shell(&scoped, &probe_cfg).await?;
            Ok(ConnectionTestResult {
                ok: !res.timed_out && res.exit_code == Some(0),
                message: if !res.timed_out && res.exit_code == Some(0) {
                    format!("AWS OK: {}", res.stdout.trim().replace('\t', " · "))
                } else if !res.stderr.trim().is_empty() {
                    res.stderr.trim().to_string()
                } else {
                    format!("aws exited with {:?}", res.exit_code)
                },
                duration_ms: res.duration_ms,
            })
        }
        TargetKind::Cloudflare => {
            let probe_cfg = SshConfig {
                timeout_secs: 15,
                connect_timeout_secs: 8,
                max_output_chars: 2000,
            };
            let mut envs: Vec<(&str, &str)> =
                vec![("CI", "true"), ("WRANGLER_SEND_METRICS", "false")];
            if let Some(acc) = target.access.cf_account_id.as_deref() {
                if !acc.trim().is_empty() {
                    envs.push(("CLOUDFLARE_ACCOUNT_ID", acc));
                }
            }
            let res = run_local_shell_with_options(
                "wrangler whoami",
                &probe_cfg,
                target.access.working_dir.as_deref(),
                None,
                &envs,
            )
            .await?;
            Ok(ConnectionTestResult {
                ok: !res.timed_out && res.exit_code == Some(0),
                message: if !res.timed_out && res.exit_code == Some(0) {
                    let preview = res
                        .stdout
                        .lines()
                        .find(|l| l.contains("logged in") || l.contains('@'))
                        .unwrap_or("wrangler whoami OK");
                    format!("Cloudflare OK: {}", preview.trim())
                } else if !res.stderr.trim().is_empty() {
                    res.stderr.trim().to_string()
                } else {
                    format!("wrangler exited with {:?}", res.exit_code)
                },
                duration_ms: res.duration_ms,
            })
        }
        TargetKind::Cli => {
            let probe_cfg = SshConfig {
                timeout_secs: 8,
                connect_timeout_secs: 5,
                max_output_chars: 1000,
            };
            let probe_cmd = if let Some(bin) = target
                .access
                .cli_binary
                .as_deref()
                .filter(|s| !s.trim().is_empty())
            {
                format!("which {} && pwd", shell_quote(bin))
            } else {
                "pwd".to_string()
            };
            let res = run_local_shell_with_options(
                &probe_cmd,
                &probe_cfg,
                target.access.working_dir.as_deref(),
                None,
                &[],
            )
            .await?;
            Ok(ConnectionTestResult {
                ok: res.exit_code == Some(0),
                message: if res.exit_code == Some(0) {
                    format!("CLI OK: {}", res.stdout.trim().replace('\n', " · "))
                } else {
                    format!(
                        "CLI check failed: {}",
                        if !res.stderr.trim().is_empty() {
                            res.stderr.trim().to_string()
                        } else {
                            "command not found".to_string()
                        }
                    )
                },
                duration_ms: res.duration_ms,
            })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets::TargetAccess;

    #[test]
    fn injects_k8s_context_and_namespace() {
        let target = TargetRecord {
            id: "w1".into(),
            kind: TargetKind::K8s,
            display_name: "w1".into(),
            env: None,
            role: None,
            services: vec![],
            tags: vec![],
            related: vec![],
            playbooks: vec![],
            access: TargetAccess {
                kube_context: Some("gke-prod".into()),
                namespace: Some("billing".into()),
                ..Default::default()
            },
            shared_access: TargetAccess::default(),
            local_override: None,
            has_local_override: false,
            reference_dirs: Vec::new(),
            group: None,
            relative_path: None,
            is_local_only: false,
            lore_markdown: String::new(),
            path: String::new(),
            exists: true,
            in_ssh_config: false,
        };
        let scoped = apply_k8s_scope(&target, "kubectl get pods | head -n 10");
        assert_eq!(
            scoped,
            "kubectl --context 'gke-prod' -n 'billing' get pods | head -n 10"
        );
    }

    #[test]
    fn injects_gcloud_project_region_and_quiet_before_pipe() {
        let target = TargetRecord {
            id: "c1".into(),
            kind: TargetKind::Gcloud,
            display_name: "c1".into(),
            env: None,
            role: None,
            services: vec![],
            tags: vec![],
            related: vec![],
            playbooks: vec![],
            access: TargetAccess {
                gcp_project: Some("my-prod".into()),
                gcp_region: Some("asia-northeast1".into()),
                service_name: Some("checkout-api".into()),
                ..Default::default()
            },
            shared_access: TargetAccess::default(),
            local_override: None,
            has_local_override: false,
            reference_dirs: Vec::new(),
            group: None,
            relative_path: None,
            is_local_only: false,
            lore_markdown: String::new(),
            path: String::new(),
            exists: true,
            in_ssh_config: false,
        };
        let scoped = apply_gcloud_scope(
            &target,
            "gcloud run services describe checkout-api | head -n 20",
        );
        assert_eq!(
            scoped,
            "gcloud run services describe checkout-api --quiet --project 'my-prod' --region 'asia-northeast1' | head -n 20"
        );

        let log_scoped = apply_gcloud_scope(
            &target,
            "gcloud logging read 'severity>=ERROR' --limit=20",
        );
        assert!(!log_scoped.contains("--region"));
        assert!(log_scoped.contains("--project 'my-prod'"));
    }
}
