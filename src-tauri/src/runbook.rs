use crate::config::KuroshConfig;
use crate::llm::{chat_complete, extract_json_candidate, strip_think_tags, ChatMessage};
use crate::log_filter::filter_for_llm;
use crate::session::SessionLogEntry;
use crate::targets::TargetRecord;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiffLine {
    pub kind: String, // "same" | "add" | "del"
    pub text: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunbookProposal {
    pub has_changes: bool,
    pub rationale: String,
    pub highlights: Vec<String>,
    pub current_markdown: String,
    pub proposed_markdown: String,
    pub diff: Vec<DiffLine>,
}

#[derive(Debug, Deserialize)]
struct RawRunbookResponse {
    #[serde(default)]
    has_changes: bool,
    #[serde(default)]
    rationale: String,
    #[serde(default)]
    highlights: Vec<String>,
    #[serde(default)]
    proposed_markdown: String,
}

/// Simple LCS-based line diff for clean human review in the Runbook modal.
pub fn compute_line_diff(before: &str, after: &str) -> Vec<DiffLine> {
    let a: Vec<&str> = before.lines().collect();
    let b: Vec<&str> = after.lines().collect();
    let m = a.len();
    let n = b.len();

    let mut dp = vec![vec![0usize; n + 1]; m + 1];
    for i in (0..m).rev() {
        for j in (0..n).rev() {
            if a[i] == b[j] {
                dp[i][j] = dp[i + 1][j + 1] + 1;
            } else {
                dp[i][j] = dp[i + 1][j].max(dp[i][j + 1]);
            }
        }
    }

    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while i < m && j < n {
        if a[i] == b[j] {
            out.push(DiffLine {
                kind: "same".to_string(),
                text: a[i].to_string(),
            });
            i += 1;
            j += 1;
        } else if dp[i + 1][j] >= dp[i][j + 1] {
            out.push(DiffLine {
                kind: "del".to_string(),
                text: a[i].to_string(),
            });
            i += 1;
        } else {
            out.push(DiffLine {
                kind: "add".to_string(),
                text: b[j].to_string(),
            });
            j += 1;
        }
    }
    while i < m {
        out.push(DiffLine {
            kind: "del".to_string(),
            text: a[i].to_string(),
        });
        i += 1;
    }
    while j < n {
        out.push(DiffLine {
            kind: "add".to_string(),
            text: b[j].to_string(),
        });
        j += 1;
    }
    out
}

fn build_session_digest(entries: &[SessionLogEntry], cfg: &KuroshConfig) -> String {
    let mut parts = Vec::new();
    for e in entries {
        match e.kind.as_str() {
            "user_prompt" => {
                if let Some(p) = e.payload.get("prompt").and_then(|v| v.as_str()) {
                    parts.push(format!("USER: {p}"));
                }
            }
            "llm_plan" => {
                if let Some(s) = e.payload.get("summary").and_then(|v| v.as_str()) {
                    if !s.trim().is_empty() {
                        parts.push(format!("ASSISTANT: {s}"));
                    }
                }
            }
            "command_executed" | "human_command_executed" => {
                let actor = if e.kind == "human_command_executed" {
                    "HUMAN"
                } else {
                    "AI"
                };
                let cmd = e
                    .payload
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let code = e
                    .payload
                    .get("exit_code")
                    .and_then(|v| v.as_i64())
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "?".to_string());
                let out_raw = e
                    .payload
                    .get("llm_output")
                    .or_else(|| e.payload.get("stdout"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let filtered = filter_for_llm(out_raw, &cfg.privacy);
                let snippet: String = filtered.text.chars().take(1000).collect();
                parts.push(format!(
                    "[{actor} CMD exit={code}] $ {cmd}\n{snippet}"
                ));
            }
            "web_fetched" => {
                let title = e
                    .payload
                    .get("title")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let url = e
                    .payload
                    .get("url")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                parts.push(format!("[WEB REF] {title} ({url})"));
            }
            "local_ref_read" => {
                let src = e
                    .payload
                    .get("source_id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let action = e
                    .payload
                    .get("action")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let summary = e
                    .payload
                    .get("summary")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                parts.push(format!("[LOCAL REF] {src} ({action}): {summary}"));
            }
            _ => {}
        }
    }
    let joined = parts.join("\n\n");
    let max = 14000;
    if joined.chars().count() > max {
        joined.chars().take(max).collect()
    } else {
        joined
    }
}

pub async fn propose_update(
    target: &TargetRecord,
    entries: &[SessionLogEntry],
    cfg: &KuroshConfig,
) -> Result<RunbookProposal, String> {
    if cfg.llm.model.trim().is_empty() {
        return Err("LLM 設定が未入力です。設定モーダルからプロバイダと Model を設定してください。".to_string());
    }

    let digest = build_session_digest(entries, cfg);
    if digest.trim().is_empty() {
        return Ok(RunbookProposal {
            has_changes: false,
            rationale: "セッション内に抽出可能な操作ログがありませんでした。".to_string(),
            highlights: Vec::new(),
            current_markdown: target.lore_markdown.clone(),
            proposed_markdown: target.lore_markdown.clone(),
            diff: compute_line_diff(&target.lore_markdown, &target.lore_markdown),
        });
    }

    let system_prompt = r#"You are Kurosh's Living Runbook curator.
Your job is to inspect an infrastructure maintenance session transcript and propose concise, durable updates to the target's Markdown operational knowledge file.

Rules:
- ONLY add durable, reusable operational knowledge discovered during the session:
  1. Confirmed log paths, config paths, install methods, service names, or reference URLs
  2. Verified update / restart / rollback procedures and gotchas
  3. Useful verified inspection one-liners
  4. Known harmless baseline noise patterns (so future sessions can ignore them)
- NEVER include ephemeral timestamps, temporary metrics (e.g. "CPU was 12% today"), one-off incident chat chatter, or ANY secrets/passwords/tokens.
- Preserve existing useful notes in the current Markdown; merge cleanly without duplication.
- Match the language of the existing document (Japanese if Japanese).
- Respond with STRICT JSON ONLY:
{
  "has_changes": true | false,
  "rationale": "Brief explanation of what new operational knowledge was learned (or why no update is needed)",
  "highlights": ["bullet summary of each durable addition"],
  "proposed_markdown": "The full updated Markdown body (without YAML frontmatter)"
}"#;

    let user_msg = format!(
        "## Target\n- ID: {}\n- Name: {}\n- Kind: {:?}\n\n## Current Markdown Knowledge (`{}`)\n```markdown\n{}\n```\n\n## Session Transcript\n{}\n\nReturn the strict JSON object now.",
        target.id,
        target.display_name,
        target.kind,
        target.path,
        target.lore_markdown,
        digest
    );

    let content = chat_complete(
        &cfg.llm,
        vec![
            ChatMessage {
                role: "system".to_string(),
                content: system_prompt.to_string(),
            },
            ChatMessage {
                role: "user".to_string(),
                content: user_msg,
            },
        ],
        Some(0.1),
        None,
        90,
    )
    .await?;

    let (_, cleaned) = strip_think_tags(&content);
    let json_str = extract_json_candidate(&cleaned)
        .ok_or_else(|| "LLM の応答から JSON を抽出できませんでした".to_string())?;
    let raw: RawRunbookResponse = serde_json::from_str(&json_str)
        .map_err(|e| format!("Runbook JSON 解析失敗: {e}"))?;

    let proposed = if raw.proposed_markdown.trim().is_empty() {
        target.lore_markdown.clone()
    } else {
        raw.proposed_markdown.trim().to_string()
    };
    let current = target.lore_markdown.trim().to_string();
    let diff = compute_line_diff(&current, &proposed);
    let actual_diff = diff.iter().any(|d| d.kind != "same");

    Ok(RunbookProposal {
        has_changes: raw.has_changes && actual_diff,
        rationale: raw.rationale,
        highlights: raw.highlights,
        current_markdown: current,
        proposed_markdown: proposed,
        diff,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn computes_clean_line_diff() {
        let before = "# web-prod-01\n- Role: Web server\n- Notes:\n  - old note";
        let after = "# web-prod-01\n- Role: Web server\n- Notes:\n  - old note\n  - nginx は `sudo nginx -t && sudo systemctl reload nginx` で反映する";
        let diff = compute_line_diff(before, after);
        assert_eq!(diff.iter().filter(|d| d.kind == "add").count(), 1);
        assert_eq!(diff.iter().filter(|d| d.kind == "del").count(), 0);
    }
}
