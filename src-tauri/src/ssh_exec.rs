use crate::config::SshConfig;
use crate::hosts::validate_alias;
use crate::log_filter::FilterStats;
use crate::snapshot::SnapshotDiff;
use serde::{Deserialize, Serialize};
use std::process::Stdio;
use std::time::{Duration, Instant};
use tokio::io::AsyncWriteExt;
use tokio::process::Command;
use tokio::time::timeout;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshExecutionResult {
    pub command: String,
    pub stdout: String,
    pub stderr: String,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub duration_ms: u64,
    pub llm_output: String,
    pub truncated: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub filter_stats: Option<FilterStats>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snapshot_diff: Option<SnapshotDiff>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionTestResult {
    pub ok: bool,
    pub message: String,
    pub duration_ms: u64,
}

pub fn truncate_for_llm(text: &str, max_chars: usize) -> (String, bool) {
    let total_chars = text.chars().count();
    if total_chars <= max_chars || max_chars < 200 {
        return (text.to_string(), false);
    }

    let head_len = (max_chars as f64 * 0.4) as usize;
    let tail_len = max_chars.saturating_sub(head_len);
    let omitted = total_chars.saturating_sub(head_len + tail_len);

    let head: String = text.chars().take(head_len).collect();
    let tail: String = text
        .chars()
        .skip(total_chars.saturating_sub(tail_len))
        .collect();

    let combined = format!(
        "{head}\n\n... [Kurosh truncated {omitted} characters; showing first {head_len} and last {tail_len} chars] ...\n\n{tail}"
    );
    (combined, true)
}

/// Rewrite `sudo ` command invocations into `sudo -S -p '' ` so a one-time password
/// can be safely piped over stdin (never in argv, never stored or logged).
pub fn inject_sudo_stdin_flag(command: &str) -> String {
    let mut out = String::with_capacity(command.len() + 16);
    let chars: Vec<char> = command.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut expect_cmd = true;

    while i < len {
        let c = chars[i];
        if escaped {
            out.push(c);
            escaped = false;
            i += 1;
            continue;
        }
        if c == '\\' && !in_single {
            out.push(c);
            escaped = true;
            i += 1;
            continue;
        }
        if c == '\'' && !in_double {
            in_single = !in_single;
            out.push(c);
            expect_cmd = false;
            i += 1;
            continue;
        }
        if c == '"' && !in_single {
            in_double = !in_double;
            out.push(c);
            expect_cmd = false;
            i += 1;
            continue;
        }

        if !in_single && !in_double {
            if c == ';' || c == '|' || c == '&' {
                out.push(c);
                expect_cmd = true;
                i += 1;
                continue;
            }
            if expect_cmd && c.is_whitespace() {
                out.push(c);
                i += 1;
                continue;
            }
            if expect_cmd {
                let rest: String = chars[i..].iter().collect();
                if let Some(after_sudo) = rest.strip_prefix("sudo") {
                    if after_sudo.starts_with(char::is_whitespace) {
                        let trimmed_after = after_sudo.trim_start();
                        if trimmed_after.starts_with("-S") || trimmed_after.starts_with("--stdin") {
                            out.push_str("sudo");
                        } else {
                            out.push_str("sudo -S -p ''");
                        }
                        i += 4;
                        expect_cmd = false;
                        continue;
                    }
                }
                expect_cmd = false;
            }
        }

        out.push(c);
        i += 1;
    }

    out
}

pub async fn execute_ssh(
    alias: &str,
    command: &str,
    ssh_cfg: &SshConfig,
) -> Result<SshExecutionResult, String> {
    execute_ssh_with_sudo(alias, command, ssh_cfg, None).await
}

pub async fn execute_ssh_with_sudo(
    alias: &str,
    command: &str,
    ssh_cfg: &SshConfig,
    sudo_password: Option<&str>,
) -> Result<SshExecutionResult, String> {
    validate_alias(alias)?;
    let start = Instant::now();

    let use_sudo_stdin = sudo_password.is_some_and(|p| !p.is_empty());
    let remote_cmd = if use_sudo_stdin {
        inject_sudo_stdin_flag(command)
    } else {
        command.to_string()
    };

    let mut cmd = Command::new("ssh");
    cmd.arg("-o")
        .arg("BatchMode=yes")
        .arg("-o")
        .arg(format!("ConnectTimeout={}", ssh_cfg.connect_timeout_secs))
        .arg("-o")
        .arg("ServerAliveInterval=5")
        .arg("-o")
        .arg("ServerAliveCountMax=2")
        .arg("--")
        .arg(alias)
        .arg(&remote_cmd)
        .stdin(if use_sudo_stdin {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);

    let mut child = cmd
        .spawn()
        .map_err(|e| format!("Failed to spawn ssh process: {e}"))?;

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

            let combined = format_combined_output(&stdout, &stderr, exit_code, false);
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
        Ok(Err(e)) => Err(format!("Failed while waiting for ssh: {e}")),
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

fn format_combined_output(
    stdout: &str,
    stderr: &str,
    exit_code: Option<i32>,
    timed_out: bool,
) -> String {
    let mut buf = String::new();
    if timed_out {
        buf.push_str("EXIT_CODE: timeout\n");
    } else if let Some(code) = exit_code {
        buf.push_str(&format!("EXIT_CODE: {code}\n"));
    } else {
        buf.push_str("EXIT_CODE: terminated_by_signal\n");
    }

    if !stdout.trim().is_empty() {
        buf.push_str("STDOUT:\n");
        buf.push_str(stdout);
        if !stdout.ends_with('\n') {
            buf.push('\n');
        }
    } else {
        buf.push_str("STDOUT: (empty)\n");
    }

    if !stderr.trim().is_empty() {
        buf.push_str("STDERR:\n");
        buf.push_str(stderr);
        if !stderr.ends_with('\n') {
            buf.push('\n');
        }
    }

    buf
}

pub async fn test_connection(alias: &str, ssh_cfg: &SshConfig) -> Result<ConnectionTestResult, String> {
    let probe_cfg = SshConfig {
        timeout_secs: ssh_cfg.connect_timeout_secs.min(12).max(5),
        connect_timeout_secs: ssh_cfg.connect_timeout_secs.min(8).max(3),
        max_output_chars: 2000,
    };
    let res = execute_ssh(alias, "echo \"$(hostname) ($(uname -srm))\"", &probe_cfg).await?;
    if !res.timed_out && res.exit_code == Some(0) {
        let info = res.stdout.trim();
        Ok(ConnectionTestResult {
            ok: true,
            message: if info.is_empty() {
                "Connected successfully".to_string()
            } else {
                format!("Connected: {info}")
            },
            duration_ms: res.duration_ms,
        })
    } else {
        let err = if !res.stderr.trim().is_empty() {
            res.stderr.trim().to_string()
        } else if res.timed_out {
            "SSH connection timed out".to_string()
        } else {
            format!("SSH exited with code {:?}", res.exit_code)
        };
        Ok(ConnectionTestResult {
            ok: false,
            message: err,
            duration_ms: res.duration_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn truncates_utf8_safely_preserving_head_and_tail() {
        let s = "あ".repeat(1500);
        let (out, truncated) = truncate_for_llm(&s, 500);
        assert!(truncated);
        assert!(out.contains("Kurosh truncated"));
        assert!(out.starts_with("あああ"));
        assert!(out.ends_with("あああ"));
    }

    #[test]
    fn leaves_short_text_untouched() {
        let s = "hello world";
        let (out, truncated) = truncate_for_llm(s, 500);
        assert!(!truncated);
        assert_eq!(out, s);
    }

    #[test]
    fn rewrites_sudo_invocations_for_stdin_password() {
        assert_eq!(
            inject_sudo_stdin_flag("sudo apt update && sudo systemctl reload nginx"),
            "sudo -S -p '' apt update && sudo -S -p '' systemctl reload nginx"
        );
        assert_eq!(
            inject_sudo_stdin_flag("echo 'sudo test'"),
            "echo 'sudo test'"
        );
        assert_eq!(
            inject_sudo_stdin_flag("sudo -S id"),
            "sudo -S id"
        );
    }
}
