use crate::config::PrivacyConfig;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct FilterStats {
    pub masked_secrets: usize,
    pub deduplicated_lines: usize,
    pub collapsed_trace_lines: usize,
}

pub struct FilteredText {
    pub text: String,
    pub stats: FilterStats,
}

struct SecretRules {
    pem_block: Regex,
    bearer: Regex,
    url_creds: Regex,
    known_tokens: Regex,
    kv_secret: Regex,
    email: Regex,
    lead_timestamp: Regex,
    hex_or_pid: Regex,
    trace_frame: Regex,
}

fn rules() -> &'static SecretRules {
    static RULES: OnceLock<SecretRules> = OnceLock::new();
    RULES.get_or_init(|| SecretRules {
        pem_block: Regex::new(
            r"(?s)-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----.*?-----END [A-Z0-9 ]*PRIVATE KEY-----",
        )
        .unwrap(),
        bearer: Regex::new(r"(?i)(Authorization\s*:\s*(?:Bearer|Basic)\s+)([^\s\r\n]+)").unwrap(),
        url_creds: Regex::new(r"([a-zA-Z][a-zA-Z0-9+.-]*://[^/\s:@]+:)([^/\s@]+)(@)").unwrap(),
        known_tokens: Regex::new(
            r"\b(?:sk-(?:proj-|ant-)?[A-Za-z0-9_-]{18,}|gh[pousr]_[A-Za-z0-9]{20,}|xox[baprs]-[A-Za-z0-9-]{12,}|AKIA[0-9A-Z]{16}|AIza[0-9A-Za-z_-]{35}|eyJ[A-Za-z0-9_-]{15,}\.[A-Za-z0-9_-]{15,}\.[A-Za-z0-9_-]{10,})\b",
        )
        .unwrap(),
        kv_secret: Regex::new(
            r#"(?i)\b([A-Z0-9_]*(?:PASSWORD|PASSWD|SECRET|API_KEY|APIKEY|ACCESS_KEY|AUTH_TOKEN|PRIVATE_KEY|CLIENT_SECRET)[A-Z0-9_]*\s*[:=]\s*["']?)([^\s"',;}{]{6,})(["']?)"#,
        )
        .unwrap(),
        email: Regex::new(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b").unwrap(),
        lead_timestamp: Regex::new(
            r"^(?:\d{4}[-/]\d{2}[-/]\d{2}[T ]\d{2}:\d{2}:\d{2}(?:\.\d+)?(?:Z|[+-]\d{2}:?\d{2})?|[A-Z][a-z]{2}\s+\d{1,2}\s+\d{2}:\d{2}:\d{2})\s+",
        )
        .unwrap(),
        hex_or_pid: Regex::new(r"(?:\[\d+\]|0x[0-9a-fA-F]+|\bpid=\d+\b)").unwrap(),
        trace_frame: Regex::new(
            r#"^\s*(?:at\s+\S+|File\s+"[^"]+",\s+line\s+\d+|#\d+\s+0x|\.\.\.\s+\d+\s+more|goroutine\s+\d+)"#,
        )
        .unwrap(),
    })
}

pub fn filter_for_llm(input: &str, cfg: &PrivacyConfig) -> FilteredText {
    let mut text = input.to_string();
    let mut stats = FilterStats::default();

    if cfg.mask_secrets {
        let (redacted, count) = redact_secrets(&text, cfg.mask_emails);
        text = redacted;
        stats.masked_secrets = count;
    }

    if cfg.compact_logs {
        let (compacted, dedup_saved, trace_saved) = compact_infra_logs(&text);
        text = compacted;
        stats.deduplicated_lines = dedup_saved;
        stats.collapsed_trace_lines = trace_saved;
    }

    FilteredText { text, stats }
}

pub fn redact_secrets(input: &str, mask_emails: bool) -> (String, usize) {
    let r = rules();
    let mut count = 0usize;

    let out = r.pem_block.replace_all(input, |_: &regex::Captures| {
        count += 1;
        "[REDACTED_PRIVATE_KEY]"
    });

    let out = r.bearer.replace_all(&out, |caps: &regex::Captures| {
        count += 1;
        format!("{}[REDACTED_TOKEN]", &caps[1])
    });

    let out = r.url_creds.replace_all(&out, |caps: &regex::Captures| {
        count += 1;
        format!("{}[REDACTED_PASSWORD]{}", &caps[1], &caps[3])
    });

    let out = r.known_tokens.replace_all(&out, |_: &regex::Captures| {
        count += 1;
        "[REDACTED_SECRET]"
    });

    let out = r.kv_secret.replace_all(&out, |caps: &regex::Captures| {
        let val = &caps[2];
        if val.starts_with("[REDACTED") || val.eq_ignore_ascii_case("true") || val.eq_ignore_ascii_case("false") {
            return caps[0].to_string();
        }
        count += 1;
        format!("{}[REDACTED]{}", &caps[1], &caps[3])
    });

    let final_out = if mask_emails {
        r.email
            .replace_all(&out, |_: &regex::Captures| {
                count += 1;
                "[REDACTED_EMAIL]"
            })
            .into_owned()
    } else {
        out.into_owned()
    };

    (final_out, count)
}

fn normalize_log_line(line: &str) -> String {
    let r = rules();
    let trimmed = line.trim();
    let no_ts = r.lead_timestamp.replace(trimmed, "");
    let normalized = r.hex_or_pid.replace_all(&no_ts, "<ID>");
    normalized.trim().to_string()
}

/// Compact verbose infrastructure logs:
/// 1. Collapse deep stack trace blocks (> 4 frames) into head + omitted count + tail.
/// 2. Deduplicate consecutive or repeated normalized log lines with `[×N]` markers.
pub fn compact_infra_logs(input: &str) -> (String, usize, usize) {
    let r = rules();
    let lines: Vec<&str> = input.lines().collect();
    if lines.len() < 8 {
        return (input.to_string(), 0, 0);
    }

    // Pass 1: Collapse long stack traces (> 5 consecutive trace frames -> keep first 3 + last 1)
    let mut after_traces: Vec<String> = Vec::with_capacity(lines.len());
    let mut collapsed_trace_lines = 0usize;
    let mut i = 0;

    while i < lines.len() {
        if r.trace_frame.is_match(lines[i]) {
            let start = i;
            while i < lines.len() && r.trace_frame.is_match(lines[i]) {
                i += 1;
            }
            let block_len = i - start;
            if block_len > 5 {
                after_traces.push(lines[start].to_string());
                after_traces.push(lines[start + 1].to_string());
                after_traces.push(lines[start + 2].to_string());
                let omitted = block_len - 4;
                collapsed_trace_lines += omitted;
                after_traces.push(format!("    ... [collapsed {omitted} stack trace frames] ..."));
                after_traces.push(lines[i - 1].to_string());
            } else {
                for l in &lines[start..i] {
                    after_traces.push((*l).to_string());
                }
            }
        } else {
            after_traces.push(lines[i].to_string());
            i += 1;
        }
    }

    // Pass 2: Fold consecutive & frequent duplicate normalized lines
    let mut result: Vec<String> = Vec::with_capacity(after_traces.len());
    let mut dedup_saved = 0usize;
    let mut global_counts: HashMap<String, usize> = HashMap::new();

    // Pre-count occurrences of non-empty normalized lines (ignoring very short lines like "}" or "OK")
    for line in &after_traces {
        let norm = normalize_log_line(line);
        if norm.len() >= 14 {
            *global_counts.entry(norm).or_insert(0) += 1;
        }
    }

    let mut emitted_frequent: HashMap<String, usize> = HashMap::new();
    let mut idx = 0;
    while idx < after_traces.len() {
        let line = &after_traces[idx];
        let norm = normalize_log_line(line);

        // Collapse consecutive identical normalized lines
        if norm.len() >= 10 {
            let mut run_end = idx + 1;
            while run_end < after_traces.len()
                && normalize_log_line(&after_traces[run_end]) == norm
            {
                run_end += 1;
            }
            let run_len = run_end - idx;
            if run_len >= 3 {
                dedup_saved += run_len - 1;
                result.push(format!("{line}  [×{run_len} consecutive]"));
                idx = run_end;
                continue;
            }
        }

        // Collapse non-consecutive noisy repeats appearing >= 5 times across output
        if let Some(&total) = global_counts.get(&norm) {
            if total >= 5 {
                let seen = emitted_frequent.entry(norm.clone()).or_insert(0);
                *seen += 1;
                if *seen == 1 {
                    result.push(format!("{line}  [×{total} total occurrences]"));
                } else {
                    dedup_saved += 1;
                }
                idx += 1;
                continue;
            }
        }

        result.push(line.clone());
        idx += 1;
    }

    (result.join("\n"), dedup_saved, collapsed_trace_lines)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn masks_api_keys_bearer_and_db_passwords() {
        let sample = "\
Authorization: Bearer eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiIxMjM0NTY3ODkwIn0.abc123def456
OPENAI_API_KEY=sk-proj-abc12345678901234567890
DATABASE_URL=postgres://admin:SuperSecretPass123@db.internal:5432/prod
";
        let res = filter_for_llm(sample, &PrivacyConfig::default());
        assert!(res.stats.masked_secrets >= 3);
        assert!(!res.text.contains("SuperSecretPass123"));
        assert!(!res.text.contains("sk-proj-abc"));
        assert!(!res.text.contains("eyJhbGci"));
        assert!(res.text.contains("[REDACTED"));
    }

    #[test]
    fn compacts_repeated_logs_and_stack_traces() {
        let mut lines = Vec::new();
        for sec in 10..22 {
            lines.push(format!(
                "2026-12-30T13:00:{sec}Z ERROR [1234] upstream connect failed: Connection refused"
            ));
        }
        lines.push("Traceback (most recent call last):".to_string());
        for n in 1..=9 {
            lines.push(format!("  File \"/app/handler.py\", line {n}, in run"));
        }
        lines.push("RuntimeError: boom".to_string());

        let sample = lines.join("\n");
        let res = filter_for_llm(&sample, &PrivacyConfig::default());
        assert!(res.stats.deduplicated_lines >= 10);
        assert!(res.stats.collapsed_trace_lines >= 4);
        assert!(res.text.contains("[×12 consecutive]"));
        assert!(res.text.contains("collapsed 5 stack trace frames"));
        assert!(res.text.contains("RuntimeError: boom"));
    }
}
