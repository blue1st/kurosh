use crate::config::SafetyConfig;
use crate::playbooks::load_playbooks_by_ids;
use crate::targets::{TargetKind, TargetRecord};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RiskLevel {
    ReadOnly,
    Write,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafetyAssessment {
    pub effective_risk: RiskLevel,
    pub llm_risk: RiskLevel,
    pub escalated: bool,
    pub reason: String,
}

const ALWAYS_BLOCKED_COMMANDS: &[&str] = &[
    "sh", "bash", "zsh", "dash", "ksh", "fish", "csh", "eval", "exec", "source", "xargs", "tee",
    "rm", "rmdir", "mv", "cp", "dd", "mkfs", "fdisk", "parted", "mount", "umount", "chmod",
    "chown", "chgrp", "kill", "pkill", "killall", "reboot", "shutdown", "poweroff", "halt",
    "init", "telinit", "apt", "apt-get", "dpkg", "yum", "dnf", "rpm", "pacman", "apk",
    "pip", "pip3", "npm", "npx", "yarn", "pnpm", "python", "python3", "perl", "ruby", "node",
    "php", "lua", "nc", "ncat", "netcat", "socat", "scp", "rsync", "sftp", "ssh", "useradd",
    "userdel", "usermod", "passwd", "groupadd", "visudo", "iptables", "nft", "ufw", "firewall-cmd",
    "crontab",
];

const SAFE_PIPE_FILTERS: &[&str] = &[
    "grep", "egrep", "fgrep", "rg", "head", "tail", "wc", "sort", "uniq", "cut", "tr", "jq",
    "awk", "sed",
];

/// Evaluate a shell command defensively for SSH (used by unit tests).
#[cfg(test)]
pub fn assess_command(
    command: &str,
    llm_risk: RiskLevel,
    config: &SafetyConfig,
) -> SafetyAssessment {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return SafetyAssessment {
            effective_risk: RiskLevel::Write,
            llm_risk,
            escalated: llm_risk == RiskLevel::ReadOnly,
            reason: "Empty command requires manual review".to_string(),
        };
    }

    if llm_risk == RiskLevel::Write {
        return SafetyAssessment {
            effective_risk: RiskLevel::Write,
            llm_risk,
            escalated: false,
            reason: "Classified as write operation".to_string(),
        };
    }

    match verify_readonly_ssh(trimmed, config) {
        Ok(()) => SafetyAssessment {
            effective_risk: RiskLevel::ReadOnly,
            llm_risk,
            escalated: false,
            reason: "Verified against SSH read-only whitelist".to_string(),
        },
        Err(reason) => SafetyAssessment {
            effective_risk: RiskLevel::Write,
            llm_risk,
            escalated: true,
            reason,
        },
    }
}

/// Evaluate a command defensively according to TargetKind (SSH / K8s / Cloud Run).
pub fn assess_target_command(
    target: &TargetRecord,
    command: &str,
    llm_risk: RiskLevel,
    config: &SafetyConfig,
) -> SafetyAssessment {
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return SafetyAssessment {
            effective_risk: RiskLevel::Write,
            llm_risk,
            escalated: llm_risk == RiskLevel::ReadOnly,
            reason: "Empty command requires manual review".to_string(),
        };
    }

    if llm_risk == RiskLevel::Write {
        return SafetyAssessment {
            effective_risk: RiskLevel::Write,
            llm_risk,
            escalated: false,
            reason: "Classified as write operation".to_string(),
        };
    }

    let check = match target.kind {
        TargetKind::Ssh => verify_readonly_ssh(trimmed, config)
            .map(|_| "Verified against SSH read-only whitelist".to_string()),
        TargetKind::Local => verify_readonly_ssh(trimmed, config)
            .map(|_| "Verified against local read-only whitelist".to_string()),
        TargetKind::K8s => verify_readonly_k8s(target, trimmed)
            .map(|_| "Verified as scoped kubectl read-only command".to_string()),
        TargetKind::Gcloud => verify_readonly_gcp(target, trimmed)
            .map(|_| "Verified as scoped gcloud read-only command".to_string()),
        TargetKind::Aws => verify_readonly_aws(target, trimmed)
            .map(|_| "Verified as scoped aws read-only command".to_string()),
        TargetKind::Cloudflare => verify_readonly_cloudflare(trimmed)
            .map(|_| "Verified as wrangler read-only command".to_string()),
        TargetKind::Cli => verify_readonly_custom_cli(target, trimmed)
            .map(|_| "Verified against Playbook read-only prefix".to_string()),
    };

    match check {
        Ok(reason) => SafetyAssessment {
            effective_risk: RiskLevel::ReadOnly,
            llm_risk,
            escalated: false,
            reason,
        },
        Err(reason) => SafetyAssessment {
            effective_risk: RiskLevel::Write,
            llm_risk,
            escalated: true,
            reason,
        },
    }
}

fn verify_readonly_ssh(command: &str, config: &SafetyConfig) -> Result<(), String> {
    if command.contains('\n') || command.contains('\r') {
        return Err("Multi-line command requires human approval".to_string());
    }

    scan_dangerous_syntax(command)?;

    let segments = split_shell_segments(command)?;
    if segments.is_empty() {
        return Err("No executable segments found".to_string());
    }

    for segment in segments {
        validate_ssh_segment(&segment, config)?;
    }

    Ok(())
}

fn verify_readonly_k8s(target: &TargetRecord, command: &str) -> Result<(), String> {
    if command.contains('\n') || command.contains('\r') {
        return Err("Multi-line command requires human approval".to_string());
    }
    scan_dangerous_syntax(command)?;

    // Only allow simple pipes (|), not ; or && or || chaining
    let segments = split_pipe_only(command)?;
    if segments.is_empty() {
        return Err("Empty kubectl command".to_string());
    }

    let first_tokens = strip_benign_redirects(tokenize(&segments[0])?);
    if first_tokens.is_empty() || first_tokens[0] != "kubectl" {
        return Err("Kubernetes read-only auto-execution only allows 'kubectl' commands".to_string());
    }

    validate_kubectl_tokens(target, &first_tokens)?;

    for pipe_seg in &segments[1..] {
        validate_pipe_filter_segment(pipe_seg)?;
    }

    Ok(())
}

fn validate_kubectl_tokens(target: &TargetRecord, tokens: &[String]) -> Result<(), String> {
    // Extract flags & positional subcommands while enforcing locked context/namespace
    let mut positionals: Vec<&str> = Vec::new();
    let mut i = 1;
    let flags_with_value = [
        "--context",
        "-n",
        "--namespace",
        "-o",
        "--output",
        "-l",
        "--selector",
        "--field-selector",
        "--sort-by",
        "--tail",
        "--since",
        "--since-time",
        "--limit-bytes",
        "-c",
        "--container",
        "--request-timeout",
        "--chunk-size",
        "--revision",
    ];

    while i < tokens.len() {
        let tok = tokens[i].as_str();

        if tok == "-A" || tok == "--all-namespaces" {
            if target.access.namespace.is_some() {
                return Err(
                    "Cannot use --all-namespaces / -A when target namespace is locked".to_string(),
                );
            }
            i += 1;
            continue;
        }

        if tok == "-f" || tok == "--follow" || tok == "-w" || tok == "--watch" || tok == "--watch-only" {
            return Err(format!(
                "Streaming flag '{tok}' cannot run automatically and requires approval"
            ));
        }

        if let Some(val) = tok.strip_prefix("--context=") {
            if let Some(locked) = target.access.kube_context.as_deref() {
                if val != locked {
                    return Err(format!(
                        "Context '{val}' does not match locked target context '{locked}'"
                    ));
                }
            }
            i += 1;
            continue;
        }
        if tok == "--context" {
            let val = tokens
                .get(i + 1)
                .map(|s| s.as_str())
                .ok_or_else(|| "Missing value for --context".to_string())?;
            if let Some(locked) = target.access.kube_context.as_deref() {
                if val != locked {
                    return Err(format!(
                        "Context '{val}' does not match locked target context '{locked}'"
                    ));
                }
            }
            i += 2;
            continue;
        }

        if let Some(val) = tok.strip_prefix("--namespace=") {
            if let Some(locked) = target.access.namespace.as_deref() {
                if val != locked {
                    return Err(format!(
                        "Namespace '{val}' does not match locked target namespace '{locked}'"
                    ));
                }
            }
            i += 1;
            continue;
        }
        if tok == "-n" || tok == "--namespace" {
            let val = tokens
                .get(i + 1)
                .map(|s| s.as_str())
                .ok_or_else(|| format!("Missing value for {tok}"))?;
            if let Some(locked) = target.access.namespace.as_deref() {
                if val != locked {
                    return Err(format!(
                        "Namespace '{val}' does not match locked target namespace '{locked}'"
                    ));
                }
            }
            i += 2;
            continue;
        }

        if tok == "--kubeconfig" || tok.starts_with("--kubeconfig=") || tok == "--token" || tok.starts_with("--token=") {
            return Err(format!("Flag '{tok}' requires human approval"));
        }

        if tok.starts_with('-') {
            if flags_with_value.contains(&tok) && !tok.contains('=') {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        positionals.push(tok);
        i += 1;
    }

    let first = *positionals
        .first()
        .ok_or_else(|| "Missing kubectl subcommand".to_string())?;

    let allowed = match first {
        "get" | "describe" | "logs" | "top" | "events" | "explain" | "api-resources"
        | "api-versions" | "version" | "cluster-info" => true,
        "rollout" => matches!(positionals.get(1).copied(), Some("status" | "history")),
        "auth" => matches!(positionals.get(1).copied(), Some("can-i")),
        "config" => matches!(
            positionals.get(1).copied(),
            Some("current-context" | "get-contexts")
        ),
        _ => false,
    };

    if !allowed {
        let sub = positionals.into_iter().take(2).collect::<Vec<_>>().join(" ");
        return Err(format!(
            "'kubectl {sub}' is not a read-only operation and requires approval"
        ));
    }

    Ok(())
}

fn verify_readonly_gcp(target: &TargetRecord, command: &str) -> Result<(), String> {
    if command.contains('\n') || command.contains('\r') {
        return Err("Multi-line command requires human approval".to_string());
    }
    scan_dangerous_syntax(command)?;

    let segments = split_pipe_only(command)?;
    if segments.is_empty() {
        return Err("Empty gcloud command".to_string());
    }

    let first_tokens = strip_benign_redirects(tokenize(&segments[0])?);
    if first_tokens.is_empty() || first_tokens[0] != "gcloud" {
        return Err("GCP read-only auto-execution only allows 'gcloud' commands".to_string());
    }

    validate_gcloud_tokens(target, &first_tokens)?;

    for pipe_seg in &segments[1..] {
        validate_pipe_filter_segment(pipe_seg)?;
    }

    Ok(())
}

fn validate_gcloud_tokens(target: &TargetRecord, tokens: &[String]) -> Result<(), String> {
    let mut positionals: Vec<&str> = Vec::new();
    let mut after_double_dash: Vec<&str> = Vec::new();
    let mut in_double_dash = false;
    let mut i = 1;
    let flags_with_value = [
        "--project",
        "--region",
        "--location",
        "--platform",
        "--service",
        "--format",
        "--filter",
        "--limit",
        "--order",
        "--freshness",
        "--sort-by",
        "--page-size",
        "--status",
        "--created-after",
        "--created-before",
        "--uri",
    ];

    while i < tokens.len() {
        let tok = tokens[i].as_str();

        if tok == "--" && !in_double_dash {
            in_double_dash = true;
            i += 1;
            continue;
        }
        if in_double_dash {
            after_double_dash.push(tok);
            i += 1;
            continue;
        }

        if let Some(val) = tok.strip_prefix("--project=") {
            if let Some(locked) = target.access.gcp_project.as_deref() {
                if val != locked {
                    return Err(format!(
                        "GCP project '{val}' does not match locked target project '{locked}'"
                    ));
                }
            }
            i += 1;
            continue;
        }
        if tok == "--project" {
            let val = tokens
                .get(i + 1)
                .map(|s| s.as_str())
                .ok_or_else(|| "Missing value for --project".to_string())?;
            if let Some(locked) = target.access.gcp_project.as_deref() {
                if val != locked {
                    return Err(format!(
                        "GCP project '{val}' does not match locked target project '{locked}'"
                    ));
                }
            }
            i += 2;
            continue;
        }

        if let Some(val) = tok
            .strip_prefix("--region=")
            .or_else(|| tok.strip_prefix("--location="))
        {
            if let Some(locked) = target.access.gcp_region.as_deref() {
                if val != locked {
                    return Err(format!(
                        "GCP region/location '{val}' does not match locked target region '{locked}'"
                    ));
                }
            }
            i += 1;
            continue;
        }
        if tok == "--region" || tok == "--location" {
            let val = tokens
                .get(i + 1)
                .map(|s| s.as_str())
                .ok_or_else(|| format!("Missing value for {tok}"))?;
            if let Some(locked) = target.access.gcp_region.as_deref() {
                if val != locked {
                    return Err(format!(
                        "GCP region/location '{val}' does not match locked target region '{locked}'"
                    ));
                }
            }
            i += 2;
            continue;
        }

        if tok == "--account"
            || tok.starts_with("--account=")
            || tok == "--impersonate-service-account"
            || tok.starts_with("--impersonate-service-account=")
        {
            return Err(format!("Auth override flag '{tok}' requires human approval"));
        }

        if tok.starts_with('-') {
            if flags_with_value.contains(&tok) && !tok.contains('=') {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }

        positionals.push(tok);
        i += 1;
    }

    // Strip optional release track prefix (`beta` / `alpha`)
    let pos: &[&str] = match positionals.first().copied() {
        Some("beta" | "alpha") => &positionals[1..],
        _ => &positionals[..],
    };

    // Special-case `gcloud composer environments run <env> <airflow_cmd> [-- <args>...]`
    if let ["composer", "environments", "run", _env, airflow_cmd, rest @ ..] = pos {
        let mut af_pos: Vec<&str> = vec![*airflow_cmd];
        for t in rest.iter().chain(after_double_dash.iter()) {
            if !t.starts_with('-') {
                af_pos.push(*t);
            }
        }
        let ok = matches!(
            af_pos.as_slice(),
            ["dags", "list" | "list-runs" | "state" | "show" | "report" | "next-execution" | "details" | "list-import-errors", ..]
                | ["tasks", "list" | "state" | "states-for-dag-run", ..]
                | ["pools", "list" | "get", ..]
                | ["variables", "list", ..]
                | ["connections", "list", ..]
                | ["version", ..]
                | ["info", ..]
                | ["db", "check", ..]
                | ["jobs", "check", ..]
        );
        if ok {
            return Ok(());
        }
        return Err(format!(
            "Airflow CLI '{}' is not read-only and requires approval",
            af_pos.iter().take(2).copied().collect::<Vec<_>>().join(" ")
        ));
    }

    // Generic verb-based safety guard across ALL gcloud services (Run, Composer, PubSub, Dataflow, SQL, Storage, Tasks, etc.)
    const GCLOUD_MUTATING_VERBS: &[&str] = &[
        "create",
        "delete",
        "destroy",
        "update",
        "deploy",
        "run",
        "execute",
        "cancel",
        "drain",
        "pull",
        "publish",
        "ack",
        "seek",
        "set",
        "add",
        "remove",
        "import",
        "export",
        "restart",
        "restart-web-server",
        "start",
        "stop",
        "patch",
        "modify",
        "modify-push-config",
        "modify-ack-deadline",
        "migrate",
        "trigger",
        "pause",
        "unpause",
        "clear",
        "backfill",
        "set-iam-policy",
        "add-iam-policy-binding",
        "remove-iam-policy-binding",
        "update-traffic",
        "update-options",
        "ssh",
        "scp",
        "submit",
        "mute",
        "reset",
        "resize",
        "rollback",
        "promote",
        "cp",
        "mv",
        "rm",
        "rsync",
        "snapshot",
        "query",
    ];

    const GCLOUD_READONLY_VERBS: &[&str] = &[
        "list",
        "describe",
        "get",
        "show",
        "read",
        "log",
        "logs",
        "get-value",
        "get-iam-policy",
        "list-subscriptions",
        "list-revisions",
        "list-images",
        "list-tags",
        "list-locations",
        "ls",
        "du",
        "version",
        "info",
    ];

    // Never allow `run` as a verb unless it's the top-level product group `gcloud run ...`
    for (idx, word) in pos.iter().enumerate() {
        if *word == "run" && idx == 0 {
            continue;
        }
        if GCLOUD_MUTATING_VERBS.contains(word) {
            return Err(format!(
                "'gcloud {}' contains mutating action '{word}' and requires approval",
                pos.iter().take(4).copied().collect::<Vec<_>>().join(" ")
            ));
        }
    }

    let has_readonly_verb = pos.iter().any(|w| GCLOUD_READONLY_VERBS.contains(w));
    if !has_readonly_verb {
        let sub = pos.iter().take(4).copied().collect::<Vec<_>>().join(" ");
        return Err(format!(
            "'gcloud {sub}' is not a verified read-only operation and requires approval"
        ));
    }

    Ok(())
}

fn verify_readonly_aws(target: &TargetRecord, command: &str) -> Result<(), String> {
    if command.contains('\n') || command.contains('\r') {
        return Err("Multi-line command requires human approval".to_string());
    }
    scan_dangerous_syntax(command)?;

    let segments = split_pipe_only(command)?;
    if segments.is_empty() {
        return Err("Empty aws command".to_string());
    }

    let first_tokens = strip_benign_redirects(tokenize(&segments[0])?);
    if first_tokens.is_empty() || first_tokens[0] != "aws" {
        return Err("AWS read-only auto-execution only allows 'aws' commands".to_string());
    }

    let mut positionals: Vec<&str> = Vec::new();
    let mut has_with_decryption = false;
    let mut has_follow = false;
    let mut i = 1;
    let flags_with_value = [
        "--profile",
        "--region",
        "--output",
        "--query",
        "--endpoint-url",
        "--cluster",
        "--service-name",
        "--services",
        "--tasks",
        "--log-group-name",
        "--log-group-name-prefix",
        "--filter-pattern",
        "--limit",
        "--max-items",
        "--function-name",
        "--db-instance-identifier",
        "--duration",
        "--since",
        "--desired-status",
        "--start-time",
        "--end-time",
        "--name",
    ];

    while i < first_tokens.len() {
        let tok = first_tokens[i].as_str();
        if tok == "--with-decryption" {
            has_with_decryption = true;
            i += 1;
            continue;
        }
        if tok == "--follow" || tok == "-f" {
            has_follow = true;
            i += 1;
            continue;
        }
        if let Some(val) = tok.strip_prefix("--profile=") {
            if let Some(locked) = target.access.aws_profile.as_deref() {
                if val != locked {
                    return Err(format!(
                        "AWS profile '{val}' does not match locked target profile '{locked}'"
                    ));
                }
            }
            i += 1;
            continue;
        }
        if tok == "--profile" {
            let val = first_tokens
                .get(i + 1)
                .map(|s| s.as_str())
                .ok_or_else(|| "Missing value for --profile".to_string())?;
            if let Some(locked) = target.access.aws_profile.as_deref() {
                if val != locked {
                    return Err(format!(
                        "AWS profile '{val}' does not match locked target profile '{locked}'"
                    ));
                }
            }
            i += 2;
            continue;
        }
        if let Some(val) = tok.strip_prefix("--region=") {
            if let Some(locked) = target.access.aws_region.as_deref() {
                if val != locked {
                    return Err(format!(
                        "AWS region '{val}' does not match locked target region '{locked}'"
                    ));
                }
            }
            i += 1;
            continue;
        }
        if tok == "--region" {
            let val = first_tokens
                .get(i + 1)
                .map(|s| s.as_str())
                .ok_or_else(|| "Missing value for --region".to_string())?;
            if let Some(locked) = target.access.aws_region.as_deref() {
                if val != locked {
                    return Err(format!(
                        "AWS region '{val}' does not match locked target region '{locked}'"
                    ));
                }
            }
            i += 2;
            continue;
        }
        if tok.starts_with('-') {
            if flags_with_value.contains(&tok) && !tok.contains('=') {
                i += 2;
            } else {
                i += 1;
            }
            continue;
        }
        positionals.push(tok);
        i += 1;
    }

    if has_follow {
        return Err("Streaming flag '--follow' requires approval".to_string());
    }

    let service = positionals.first().copied().unwrap_or("");
    let op = positionals.get(1).copied().unwrap_or("");

    // Block sensitive secret/credential retrieval from auto-running
    const SENSITIVE_AWS_OPS: &[&str] = &[
        "get-secret-value",
        "get-session-token",
        "get-federation-token",
        "get-authorization-token",
        "get-login-password",
        "get-password-data",
        "get-console-output",
    ];
    if SENSITIVE_AWS_OPS.contains(&op)
        || (service == "ssm" && op.starts_with("get-parameter") && has_with_decryption)
    {
        return Err(format!(
            "'aws {service} {op}' retrieves sensitive credentials/secrets and requires approval"
        ));
    }

    let allowed = match (service, op) {
        ("s3", "ls") => true,
        ("sts", "get-caller-identity") => true,
        ("logs", "filter-log-events" | "tail") => true,
        (_, operation)
            if operation.starts_with("describe-")
                || operation.starts_with("list-")
                || operation.starts_with("get-")
                || operation.starts_with("head-") =>
        {
            true
        }
        _ => false,
    };

    if !allowed {
        return Err(format!(
            "'aws {service} {op}' is not a read-only operation and requires approval"
        ));
    }

    for pipe_seg in &segments[1..] {
        validate_pipe_filter_segment(pipe_seg)?;
    }

    Ok(())
}

fn verify_readonly_cloudflare(command: &str) -> Result<(), String> {
    if command.contains('\n') || command.contains('\r') {
        return Err("Multi-line command requires human approval".to_string());
    }
    scan_dangerous_syntax(command)?;

    let segments = split_pipe_only(command)?;
    if segments.is_empty() {
        return Err("Empty wrangler command".to_string());
    }

    let tokens = strip_benign_redirects(tokenize(&segments[0])?);
    let rest: &[String] = if tokens.first().map(|s| s.as_str()) == Some("wrangler") {
        &tokens[1..]
    } else if tokens.len() >= 2 && tokens[0] == "npx" && tokens[1] == "wrangler" {
        &tokens[2..]
    } else {
        return Err("Cloudflare read-only auto-execution only allows 'wrangler' commands".to_string());
    };

    let positionals: Vec<&str> = rest
        .iter()
        .map(|s| s.as_str())
        .filter(|t| !t.starts_with('-'))
        .collect();

    const CF_MUTATING: &[&str] = &[
        "deploy", "publish", "delete", "create", "put", "update", "rollback", "execute", "tail",
        "dev", "login", "logout", "init", "upload", "bulk", "delete-bucket",
    ];
    for w in &positionals {
        if CF_MUTATING.contains(w) {
            return Err(format!(
                "'wrangler {}' contains mutating/streaming action '{w}' and requires approval",
                positionals.join(" ")
            ));
        }
    }

    let allowed = matches!(positionals.as_slice(), ["whoami"])
        || rest.iter().any(|t| t == "--version" || t == "-v")
        || positionals.iter().any(|w| matches!(*w, "list" | "info"));

    if !allowed {
        return Err(format!(
            "'wrangler {}' is not a read-only operation and requires approval",
            positionals.join(" ")
        ));
    }

    for pipe_seg in &segments[1..] {
        validate_pipe_filter_segment(pipe_seg)?;
    }

    Ok(())
}

fn verify_readonly_custom_cli(target: &TargetRecord, command: &str) -> Result<(), String> {
    if command.contains('\n') || command.contains('\r') {
        return Err("Multi-line command requires human approval".to_string());
    }
    scan_dangerous_syntax(command)?;

    let playbooks = load_playbooks_by_ids(&target.playbooks);
    let prefixes: Vec<String> = playbooks
        .into_iter()
        .flat_map(|p| p.readonly_prefixes)
        .collect();

    if prefixes.is_empty() {
        return Err(
            "Custom CLI target defaults to approval-required (add readonly_prefixes in a Playbook to enable auto read-only)"
                .to_string(),
        );
    }

    let segments = split_pipe_only(command)?;
    if segments.is_empty() {
        return Err("Empty command".to_string());
    }

    let tokens = strip_benign_redirects(tokenize(&segments[0])?);
    if tokens.is_empty() {
        return Err("Empty command".to_string());
    }
    if ALWAYS_BLOCKED_COMMANDS.contains(&tokens[0].as_str()) {
        return Err(format!(
            "Command '{}' is never allowed for auto read-only execution",
            tokens[0]
        ));
    }

    let matched = prefixes.iter().any(|entry| {
        let pat: Vec<&str> = entry.split_whitespace().collect();
        !pat.is_empty()
            && tokens.len() >= pat.len()
            && pat.iter().enumerate().all(|(idx, p)| tokens[idx] == *p)
    });

    if !matched {
        return Err("Command does not match any Playbook readonly_prefixes".to_string());
    }

    for pipe_seg in &segments[1..] {
        validate_pipe_filter_segment(pipe_seg)?;
    }

    Ok(())
}

fn validate_pipe_filter_segment(segment: &str) -> Result<(), String> {
    let tokens = strip_benign_redirects(tokenize(segment)?);
    if tokens.is_empty() {
        return Err("Empty pipeline segment".to_string());
    }
    let bin = tokens[0].as_str();
    if !SAFE_PIPE_FILTERS.contains(&bin) {
        return Err(format!(
            "Pipeline filter '{bin}' is not allowed in auto read-only mode"
        ));
    }
    if bin == "sed" && !tokens.iter().any(|t| t == "-n") {
        return Err("Only 'sed -n' is allowed as a read-only pipeline filter".to_string());
    }
    check_tool_specific_guards(&tokens)?;
    Ok(())
}

fn strip_benign_redirects(tokens: Vec<String>) -> Vec<String> {
    tokens
        .into_iter()
        .filter(|t| t != "2>/dev/null" && t != "2>&1")
        .collect()
}

fn split_pipe_only(command: &str) -> Result<Vec<String>, String> {
    let chars: Vec<char> = command.chars().collect();
    let len = chars.len();
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    while i < len {
        let c = chars[i];
        if escaped {
            current.push(c);
            escaped = false;
            i += 1;
            continue;
        }
        if c == '\\' && !in_single {
            current.push(c);
            escaped = true;
            i += 1;
            continue;
        }
        if c == '\'' && !in_double {
            in_single = !in_single;
            current.push(c);
            i += 1;
            continue;
        }
        if c == '"' && !in_single {
            in_double = !in_double;
            current.push(c);
            i += 1;
            continue;
        }

        if !in_single && !in_double {
            if c == ';' {
                return Err("Command chaining ';' requires human approval".to_string());
            }
            if c == '&' && i + 1 < len && chars[i + 1] == '&' {
                return Err("Command chaining '&&' requires human approval".to_string());
            }
            if c == '|' {
                if i + 1 < len && chars[i + 1] == '|' {
                    return Err("Command chaining '||' requires human approval".to_string());
                }
                let seg = current.trim().to_string();
                if seg.is_empty() {
                    return Err("Malformed pipe requires approval".to_string());
                }
                segments.push(seg);
                current.clear();
                i += 1;
                continue;
            }
        }

        current.push(c);
        i += 1;
    }

    let tail = current.trim().to_string();
    if !tail.is_empty() {
        segments.push(tail);
    }
    Ok(segments)
}

fn scan_dangerous_syntax(command: &str) -> Result<(), String> {
    let chars: Vec<char> = command.chars().collect();
    let len = chars.len();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    while i < len {
        let c = chars[i];
        if escaped {
            escaped = false;
            i += 1;
            continue;
        }

        if c == '\\' && !in_single {
            escaped = true;
            i += 1;
            continue;
        }

        if c == '\'' && !in_double {
            in_single = !in_single;
            i += 1;
            continue;
        }

        if c == '"' && !in_single {
            in_double = !in_double;
            i += 1;
            continue;
        }

        if !in_single {
            if c == '`' {
                return Err("Backtick command substitution requires approval".to_string());
            }
            if c == '$' && i + 1 < len && chars[i + 1] == '(' {
                return Err("$(...) command substitution requires approval".to_string());
            }
        }

        if !in_single && !in_double {
            if c == '(' || c == ')' || c == '{' || c == '}' {
                return Err(format!(
                    "Shell grouping/subshell syntax '{c}' requires approval"
                ));
            }

            if c == '2' && i + 1 < len && chars[i + 1] == '>' {
                let rest: String = chars[i..].iter().collect();
                if rest.starts_with("2>/dev/null")
                    && (rest.len() == "2>/dev/null".len()
                        || rest.as_bytes()["2>/dev/null".len()].is_ascii_whitespace()
                        || matches!(
                            rest.as_bytes()["2>/dev/null".len()],
                            b'|' | b';' | b'&'
                        ))
                {
                    i += "2>/dev/null".len();
                    continue;
                }
                if rest.starts_with("2>&1")
                    && (rest.len() == "2>&1".len()
                        || rest.as_bytes()["2>&1".len()].is_ascii_whitespace()
                        || matches!(rest.as_bytes()["2>&1".len()], b'|' | b';' | b'&'))
                {
                    i += "2>&1".len();
                    continue;
                }
            }

            if c == '>' || c == '<' {
                return Err(format!("Shell redirection '{c}' requires approval"));
            }

            if c == '&' {
                if i + 1 < len && chars[i + 1] == '&' {
                    i += 2;
                    continue;
                }
                return Err("Background execution '&' requires approval".to_string());
            }
        }

        i += 1;
    }

    if in_single || in_double {
        return Err("Unclosed quote in command requires approval".to_string());
    }

    Ok(())
}

fn split_shell_segments(command: &str) -> Result<Vec<String>, String> {
    let chars: Vec<char> = command.chars().collect();
    let len = chars.len();
    let mut segments = Vec::new();
    let mut current = String::new();
    let mut i = 0;
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;

    while i < len {
        let c = chars[i];
        if escaped {
            current.push(c);
            escaped = false;
            i += 1;
            continue;
        }
        if c == '\\' && !in_single {
            current.push(c);
            escaped = true;
            i += 1;
            continue;
        }
        if c == '\'' && !in_double {
            in_single = !in_single;
            current.push(c);
            i += 1;
            continue;
        }
        if c == '"' && !in_single {
            in_double = !in_double;
            current.push(c);
            i += 1;
            continue;
        }

        if !in_single && !in_double {
            if c == ';' {
                let seg = current.trim().to_string();
                if !seg.is_empty() {
                    segments.push(seg);
                }
                current.clear();
                i += 1;
                continue;
            }
            if c == '|' {
                let seg = current.trim().to_string();
                if seg.is_empty() {
                    return Err("Malformed pipe/operator requires approval".to_string());
                }
                segments.push(seg);
                current.clear();
                if i + 1 < len && chars[i + 1] == '|' {
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if c == '&' && i + 1 < len && chars[i + 1] == '&' {
                let seg = current.trim().to_string();
                if seg.is_empty() {
                    return Err("Malformed '&&' operator requires approval".to_string());
                }
                segments.push(seg);
                current.clear();
                i += 2;
                continue;
            }
        }

        current.push(c);
        i += 1;
    }

    let tail = current.trim().to_string();
    if !tail.is_empty() {
        segments.push(tail);
    }

    Ok(segments)
}

pub fn tokenize(segment: &str) -> Result<Vec<String>, String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_single = false;
    let mut in_double = false;
    let mut escaped = false;
    let mut has_token = false;

    for c in segment.chars() {
        if escaped {
            current.push(c);
            escaped = false;
            has_token = true;
            continue;
        }
        if c == '\\' && !in_single {
            escaped = true;
            continue;
        }
        if c == '\'' && !in_double {
            in_single = !in_single;
            has_token = true;
            continue;
        }
        if c == '"' && !in_single {
            in_double = !in_double;
            has_token = true;
            continue;
        }
        if c.is_whitespace() && !in_single && !in_double {
            if has_token {
                tokens.push(std::mem::take(&mut current));
                has_token = false;
            }
            continue;
        }
        current.push(c);
        has_token = true;
    }

    if in_single || in_double {
        return Err("Unclosed quote requires approval".to_string());
    }
    if has_token {
        tokens.push(current);
    }
    Ok(tokens)
}

fn is_safe_env_prefix(token: &str) -> bool {
    if let Some((k, _)) = token.split_once('=') {
        matches!(k, "LANG" | "LC_ALL" | "LC_TIME" | "TZ" | "SYSTEMD_PAGER")
    } else {
        false
    }
}

fn validate_ssh_segment(segment: &str, config: &SafetyConfig) -> Result<(), String> {
    let mut tokens = strip_benign_redirects(tokenize(segment)?);

    while let Some(first) = tokens.first() {
        if first.contains('=') && !first.starts_with('-') {
            if is_safe_env_prefix(first) {
                tokens.remove(0);
            } else {
                return Err(format!(
                    "Environment override '{first}' requires human approval"
                ));
            }
        } else {
            break;
        }
    }

    if tokens.is_empty() {
        return Err("Empty command segment".to_string());
    }

    if tokens[0] == "sudo" {
        if !config.allow_sudo_readonly {
            return Err("Privileged 'sudo' command requires human approval".to_string());
        }
        tokens.remove(0);
        while let Some(t) = tokens.first() {
            if t == "-n" || t == "--non-interactive" {
                tokens.remove(0);
            } else if t.starts_with('-') {
                return Err(format!(
                    "Unsupported sudo option '{t}' requires human approval"
                ));
            } else {
                break;
            }
        }
        if tokens.is_empty() {
            return Err("Incomplete sudo command".to_string());
        }
    }

    let bin = tokens[0].as_str();

    if bin == "crontab" {
        if tokens.len() != 2 || tokens[1] != "-l" {
            return Err(
                "Only 'crontab -l' is read-only; other crontab flags require approval".to_string(),
            );
        }
    } else if bin == "ssh" {
        return Err(
            "Command 'ssh' is not allowed for auto read-only execution (SSH targets already run commands inside the remote host; do not prefix commands with 'ssh <host>')"
                .to_string(),
        );
    } else if ALWAYS_BLOCKED_COMMANDS.contains(&bin) {
        return Err(format!(
            "Command '{bin}' is never allowed for auto read-only execution"
        ));
    }

    let matched = config.readonly_whitelist.iter().any(|entry| {
        let pattern_tokens: Vec<&str> = entry.split_whitespace().collect();
        if pattern_tokens.is_empty() || tokens.len() < pattern_tokens.len() {
            return false;
        }
        pattern_tokens
            .iter()
            .enumerate()
            .all(|(idx, pat)| tokens[idx] == *pat)
    });

    if !matched {
        return Err(format!(
            "Command '{}' is not in the read-only whitelist",
            tokens
                .iter()
                .take(2)
                .cloned()
                .collect::<Vec<_>>()
                .join(" ")
        ));
    }

    check_tool_specific_guards(&tokens)?;

    Ok(())
}

fn check_tool_specific_guards(tokens: &[String]) -> Result<(), String> {
    let bin = tokens[0].as_str();
    let args = &tokens[1..];

    match bin {
        "find" => {
            for arg in args {
                if matches!(
                    arg.as_str(),
                    "-delete"
                        | "-exec"
                        | "-execdir"
                        | "-ok"
                        | "-okdir"
                        | "-fls"
                        | "-fprint"
                        | "-fprint0"
                        | "-fprintf"
                ) {
                    return Err(format!("'find {arg}' can mutate state and requires approval"));
                }
            }
        }
        "sed" => {
            for arg in args {
                if arg == "-i" || arg.starts_with("-i") || arg.starts_with("--in-place") {
                    return Err(
                        "'sed -i' modifies files in-place and requires approval".to_string()
                    );
                }
            }
        }
        "awk" | "gawk" | "mawk" => {
            for arg in args {
                let lower = arg.to_ascii_lowercase();
                if lower.contains("system(") || lower.contains("getline") || arg.contains('>') {
                    return Err(
                        "awk script with system()/getline/output redirection requires approval"
                            .to_string(),
                    );
                }
            }
        }
        "curl" => {
            let mut iter = args.iter();
            while let Some(arg) = iter.next() {
                if matches!(
                    arg.as_str(),
                    "-d" | "--data"
                        | "--data-raw"
                        | "--data-binary"
                        | "--data-urlencode"
                        | "-F"
                        | "--form"
                        | "-T"
                        | "--upload-file"
                        | "-o"
                        | "--output"
                        | "-O"
                        | "--remote-name"
                        | "-K"
                        | "--config"
                ) || arg.starts_with("--data=")
                    || arg.starts_with("--output=")
                {
                    return Err(format!(
                        "'curl {arg}' may modify remote or local state and requires approval"
                    ));
                }
                if arg == "-X" || arg == "--request" {
                    if let Some(method) = iter.next() {
                        if !matches!(method.to_ascii_uppercase().as_str(), "GET" | "HEAD") {
                            return Err(format!(
                                "'curl -X {method}' is not read-only and requires approval"
                            ));
                        }
                    } else {
                        return Err("Incomplete 'curl -X' requires approval".to_string());
                    }
                }
            }
        }
        "journalctl" => {
            for arg in args {
                if arg.starts_with("--vacuum")
                    || matches!(
                        arg.as_str(),
                        "--rotate"
                            | "--flush"
                            | "--relinquish-var"
                            | "--update-catalog"
                            | "--setup-keys"
                    )
                {
                    return Err(format!(
                        "'journalctl {arg}' mutates journal state and requires approval"
                    ));
                }
            }
        }
        "dmesg" => {
            for arg in args {
                if matches!(
                    arg.as_str(),
                    "-c" | "-C"
                        | "--clear"
                        | "--read-clear"
                        | "-D"
                        | "-E"
                        | "-n"
                        | "--console-off"
                        | "--console-on"
                        | "--console-level"
                ) {
                    return Err(format!(
                        "'dmesg {arg}' modifies kernel log buffer and requires approval"
                    ));
                }
            }
        }
        _ => {}
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets::TargetAccess;

    fn cfg() -> SafetyConfig {
        SafetyConfig::default()
    }

    fn k8s_target() -> TargetRecord {
        TargetRecord {
            id: "invoice-worker".to_string(),
            kind: TargetKind::K8s,
            display_name: "Invoice Worker".to_string(),
            env: Some("prod".to_string()),
            role: None,
            services: vec![],
            tags: vec![],
            related: vec![],
            playbooks: vec![],
            access: TargetAccess {
                kube_context: Some("gke-prod".to_string()),
                namespace: Some("billing".to_string()),
                workload: Some("deployment/invoice-worker".to_string()),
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
        }
    }

    fn gcloud_target() -> TargetRecord {
        TargetRecord {
            id: "checkout-api".to_string(),
            kind: TargetKind::Gcloud,
            display_name: "Checkout API".to_string(),
            env: Some("prod".to_string()),
            role: None,
            services: vec![],
            tags: vec![],
            related: vec![],
            playbooks: vec!["gcp-cloudrun".into()],
            access: TargetAccess {
                gcp_project: Some("my-prod".to_string()),
                gcp_region: Some("asia-northeast1".to_string()),
                service_name: Some("checkout-api".to_string()),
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
        }
    }

    #[test]
    fn allows_safe_readonly_commands_and_pipelines() {
        let cases = [
            "tail -n 100 /var/log/nginx/error.log",
            "journalctl -u app-api -n 200 --no-pager",
            "ps aux | grep nginx | head -n 20",
            "nginx -t 2>&1 && systemctl status nginx --no-pager",
            "df -h && free -m && uptime",
            "find /var/log -maxdepth 2 -name '*.log' 2>/dev/null",
            "LC_ALL=C ss -tulpn | head -n 30",
            "docker ps && docker logs --tail 50 api",
            "curl -sI http://127.0.0.1:8080/health",
        ];

        for cmd in cases {
            let res = assess_command(cmd, RiskLevel::ReadOnly, &cfg());
            assert_eq!(res.effective_risk, RiskLevel::ReadOnly, "Failed for `{cmd}`: {}", res.reason);
            assert!(!res.escalated);
        }
    }

    #[test]
    fn escalates_mutations_and_shell_escapes_to_write() {
        let cases = [
            "systemctl restart nginx",
            "rm -rf /tmp/foo",
            "echo test > /tmp/out",
            "ls $(whoami)",
            "find /tmp -name '*.tmp' -delete",
            "sed -i 's/a/b/g' /etc/nginx/nginx.conf",
            "sudo tail -n 50 /var/log/nginx/error.log",
            "journalctl --vacuum-time=1d",
            "curl -X POST http://127.0.0.1/restart",
            "ps aux | tee /tmp/ps.txt",
            "LD_PRELOAD=/tmp/evil.so ls",
        ];

        for cmd in cases {
            let res = assess_command(cmd, RiskLevel::ReadOnly, &cfg());
            assert_eq!(res.effective_risk, RiskLevel::Write, "Expected Write for `{cmd}`");
            assert!(res.escalated);
        }
    }

    #[test]
    fn validates_k8s_readonly_and_enforces_scope() {
        let t = k8s_target();
        let ok_cases = [
            "kubectl get pods -o wide",
            "kubectl logs deployment/invoice-worker --tail=200 | grep -i error",
            "kubectl describe pod invoice-worker-abc",
            "kubectl rollout status deployment/invoice-worker",
            "kubectl --context gke-prod -n billing get events --sort-by=.lastTimestamp",
        ];
        for cmd in ok_cases {
            let res = assess_target_command(&t, cmd, RiskLevel::ReadOnly, &cfg());
            assert_eq!(res.effective_risk, RiskLevel::ReadOnly, "Expected ReadOnly for `{cmd}`: {}", res.reason);
        }

        let blocked_cases = [
            "kubectl rollout restart deployment/invoice-worker",
            "kubectl delete pod invoice-worker-abc",
            "kubectl exec invoice-worker-abc -- env",
            "kubectl get pods -A",
            "kubectl -n kube-system get pods",
            "kubectl --context other-cluster get pods",
            "kubectl logs deployment/invoice-worker -f",
            "ls -la",
        ];
        for cmd in blocked_cases {
            let res = assess_target_command(&t, cmd, RiskLevel::ReadOnly, &cfg());
            assert_eq!(res.effective_risk, RiskLevel::Write, "Expected Write for `{cmd}`");
            assert!(res.escalated);
        }
    }

    #[test]
    fn validates_gcloud_generic_readonly_and_enforces_scope() {
        let t = gcloud_target();
        let ok_cases = [
            "gcloud run services describe checkout-api",
            "gcloud run revisions list --service checkout-api",
            "gcloud logging read 'resource.type=\"cloud_run_revision\" AND severity>=ERROR' --limit=50",
            "gcloud composer environments run etl-prod dags -- list-runs -d daily_etl",
            "gcloud pubsub subscriptions describe orders-sub",
            "gcloud dataflow jobs list --status=active",
            "gcloud sql instances list",
            "gcloud storage ls gs://my-bucket",
        ];
        for cmd in ok_cases {
            let res = assess_target_command(&t, cmd, RiskLevel::ReadOnly, &cfg());
            assert_eq!(res.effective_risk, RiskLevel::ReadOnly, "Expected ReadOnly for `{cmd}`: {}", res.reason);
        }

        let blocked_cases = [
            "gcloud run services update-traffic checkout-api --to-revisions prev=100",
            "gcloud run deploy checkout-api --image gcr.io/foo/bar",
            "gcloud run services describe checkout-api --project other-proj",
            "gcloud run services describe checkout-api --region us-central1",
            "gcloud run jobs execute nightly-job",
            "gcloud composer environments run etl-prod dags -- trigger daily_etl",
            "gcloud pubsub subscriptions pull orders-sub --auto-ack",
            "gcloud dataflow jobs drain 2026-12-30_1234",
            "gcloud storage rm gs://my-bucket/a",
        ];
        for cmd in blocked_cases {
            let res = assess_target_command(&t, cmd, RiskLevel::ReadOnly, &cfg());
            assert_eq!(res.effective_risk, RiskLevel::Write, "Expected Write for `{cmd}`");
            assert!(res.escalated);
        }
    }

    #[test]
    fn validates_aws_cloudflare_and_local_guards() {
        let aws = TargetRecord {
            id: "prod-ecs".into(),
            kind: TargetKind::Aws,
            display_name: "Prod ECS".into(),
            env: Some("prod".into()),
            role: None,
            services: vec![],
            tags: vec![],
            related: vec![],
            playbooks: vec![],
            access: TargetAccess {
                aws_profile: Some("prod".into()),
                aws_region: Some("ap-northeast-1".into()),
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
        assert_eq!(
            assess_target_command(&aws, "aws ecs describe-services --cluster main --services api", RiskLevel::ReadOnly, &cfg()).effective_risk,
            RiskLevel::ReadOnly
        );
        assert_eq!(
            assess_target_command(&aws, "aws s3 ls s3://my-bucket | head -n 20", RiskLevel::ReadOnly, &cfg()).effective_risk,
            RiskLevel::ReadOnly
        );
        assert_eq!(
            assess_target_command(&aws, "aws secretsmanager get-secret-value --secret-id prod/db", RiskLevel::ReadOnly, &cfg()).effective_risk,
            RiskLevel::Write
        );
        assert_eq!(
            assess_target_command(&aws, "aws ecs update-service --cluster main --service api --force-new-deployment", RiskLevel::ReadOnly, &cfg()).effective_risk,
            RiskLevel::Write
        );
        assert_eq!(
            assess_target_command(&aws, "aws ecs list-clusters --profile other", RiskLevel::ReadOnly, &cfg()).effective_risk,
            RiskLevel::Write
        );

        let cf = TargetRecord {
            id: "edge-worker".into(),
            kind: TargetKind::Cloudflare,
            display_name: "Edge Worker".into(),
            env: Some("prod".into()),
            role: None,
            services: vec![],
            tags: vec![],
            related: vec![],
            playbooks: vec![],
            access: TargetAccess::default(),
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
        assert_eq!(
            assess_target_command(&cf, "wrangler deployments list", RiskLevel::ReadOnly, &cfg()).effective_risk,
            RiskLevel::ReadOnly
        );
        assert_eq!(
            assess_target_command(&cf, "wrangler deploy", RiskLevel::ReadOnly, &cfg()).effective_risk,
            RiskLevel::Write
        );
        assert_eq!(
            assess_target_command(&cf, "wrangler d1 execute prod --remote --command 'DELETE FROM x'", RiskLevel::ReadOnly, &cfg()).effective_risk,
            RiskLevel::Write
        );

        let local = TargetRecord {
            id: "this-mac".into(),
            kind: TargetKind::Local,
            display_name: "My Mac".into(),
            env: Some("local".into()),
            role: None,
            services: vec![],
            tags: vec![],
            related: vec![],
            playbooks: vec![],
            access: TargetAccess::default(),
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
        assert_eq!(
            assess_target_command(&local, "brew outdated && df -h", RiskLevel::ReadOnly, &cfg()).effective_risk,
            RiskLevel::ReadOnly
        );
        assert_eq!(
            assess_target_command(&local, "brew upgrade", RiskLevel::ReadOnly, &cfg()).effective_risk,
            RiskLevel::Write
        );
    }

    #[test]
    fn never_downgrades_llm_write_to_readonly() {
        let res = assess_command("ls -la", RiskLevel::Write, &cfg());
        assert_eq!(res.effective_risk, RiskLevel::Write);
        assert!(!res.escalated);
    }

    #[test]
    fn allows_sudo_readonly_only_when_explicitly_enabled() {
        let mut c = cfg();
        c.allow_sudo_readonly = true;
        let ok = assess_command("sudo tail -n 50 /var/log/nginx/error.log", RiskLevel::ReadOnly, &c);
        assert_eq!(ok.effective_risk, RiskLevel::ReadOnly);

        let blocked = assess_command("sudo systemctl restart nginx", RiskLevel::ReadOnly, &c);
        assert_eq!(blocked.effective_risk, RiskLevel::Write);
        assert!(blocked.escalated);
    }
}
