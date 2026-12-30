use crate::config::{ensure_initialized, reports_dir, KuroshConfig};
use crate::llm::{chat_complete, strip_think_tags, ChatMessage};
use crate::log_filter::filter_for_llm;
use crate::session::SessionLogEntry;
use crate::targets::TargetRecord;
use chrono::Local;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SessionReport {
    pub suggested_filename: String,
    pub default_path: String,
    pub markdown: String,
    pub source_command_count: usize,
    pub source_event_count: usize,
}

pub fn unwrap_outer_markdown_fence(raw: &str) -> String {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("```markdown\n")
        .or_else(|| trimmed.strip_prefix("```md\n"))
        .or_else(|| trimmed.strip_prefix("```\n"))
    {
        if let Some(inner) = rest.strip_suffix("\n```") {
            return inner.trim().to_string();
        }
    }
    trimmed.to_string()
}

fn expand_save_path(raw_path: &str) -> Result<PathBuf, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err("保存先パスが空です。".to_string());
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        let home = dirs::home_dir().ok_or_else(|| "ホームディレクトリを特定できません".to_string())?;
        return Ok(home.join(rest));
    }
    Ok(PathBuf::from(trimmed))
}

pub fn save_report_file(raw_path: &str, markdown: &str) -> Result<String, String> {
    ensure_initialized()?;
    let mut path = expand_save_path(raw_path)?;
    if path.extension().and_then(|e| e.to_str()) != Some("md") {
        path.set_extension("md");
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("保存先ディレクトリの作成に失敗しました: {e}"))?;
        }
    }
    fs::write(&path, markdown)
        .map_err(|e| format!("報告書の保存に失敗しました ({}): {e}", path.display()))?;
    Ok(path.to_string_lossy().to_string())
}

fn build_report_transcript(
    entries: &[SessionLogEntry],
    cfg: &KuroshConfig,
) -> (String, usize, Option<String>, Option<String>) {
    let mut blocks = Vec::new();
    let mut cmd_count = 0usize;
    let mut first_ts: Option<String> = None;
    let mut last_ts: Option<String> = None;

    for e in entries {
        if !e.timestamp.is_empty() {
            if first_ts.is_none() {
                first_ts = Some(e.timestamp.clone());
            }
            last_ts = Some(e.timestamp.clone());
        }

        match e.kind.as_str() {
            "user_prompt" => {
                if let Some(p) = e.payload.get("prompt").and_then(|v| v.as_str()) {
                    blocks.push(format!("[{}] USER REQUEST:\n{}", e.timestamp, p));
                }
            }
            "llm_plan" => {
                let summary = e
                    .payload
                    .get("summary")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .trim();
                let status = e
                    .payload
                    .get("status")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                if !summary.is_empty() {
                    blocks.push(format!(
                        "[{}] ASSISTANT ({status}):\n{summary}",
                        e.timestamp
                    ));
                }
            }
            "command_executed" | "human_command_executed" => {
                cmd_count += 1;
                let actor = if e.kind == "human_command_executed" {
                    "HUMAN TERMINAL"
                } else {
                    match e.payload.get("approval_mode").and_then(|v| v.as_str()) {
                        Some("auto_readonly") => "AI READ-ONLY",
                        Some("edited_and_approved") => "AI WRITE (EDITED & APPROVED)",
                        _ => "AI WRITE (APPROVED)",
                    }
                };
                let cmd = e
                    .payload
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let purpose = e
                    .payload
                    .get("purpose")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let code = e
                    .payload
                    .get("exit_code")
                    .and_then(|v| v.as_i64())
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "timeout/unknown".to_string());
                let raw_out = e
                    .payload
                    .get("llm_output")
                    .or_else(|| e.payload.get("stdout"))
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                let filtered = filter_for_llm(raw_out, &cfg.privacy);
                let out_snippet: String = filtered.text.chars().take(1200).collect();

                let mut entry_txt = format!(
                    "[{}] {actor} (exit={code}):\n$ {cmd}",
                    e.timestamp
                );
                if !purpose.is_empty() {
                    entry_txt.push_str(&format!("\nPurpose: {purpose}"));
                }
                if !out_snippet.trim().is_empty() {
                    entry_txt.push_str(&format!("\nOutput:\n{out_snippet}"));
                }

                if let Some(diff) = e.payload.get("snapshot_diff") {
                    if let Some(sum) = diff.get("summary").and_then(|v| v.as_str()) {
                        entry_txt.push_str(&format!("\nPreflight/Postflight Diff: {sum}"));
                        if let Some(arr) = diff.get("changes").and_then(|v| v.as_array()) {
                            for ch in arr {
                                let k = ch.get("key").and_then(|v| v.as_str()).unwrap_or("");
                                let b = ch.get("before").and_then(|v| v.as_str()).unwrap_or("");
                                let a = ch.get("after").and_then(|v| v.as_str()).unwrap_or("");
                                entry_txt.push_str(&format!("\n  - {k}: {b} -> {a}"));
                            }
                        }
                    }
                }
                blocks.push(entry_txt);
            }
            "command_skipped" => {
                let cmd = e
                    .payload
                    .get("command")
                    .and_then(|v| v.as_str())
                    .unwrap_or("");
                blocks.push(format!("[{}] SKIPPED BY USER: $ {cmd}", e.timestamp));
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
                blocks.push(format!("[{}] WEB REFERENCE: {title} ({url})", e.timestamp));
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
                let branch = e
                    .payload
                    .get("git_branch")
                    .and_then(|v| v.as_str())
                    .map(|b| format!(" [branch: {b}]"))
                    .unwrap_or_default();
                blocks.push(format!(
                    "[{}] LOCAL REFERENCE ({src} · {action}{branch}): {summary}",
                    e.timestamp
                ));
            }
            _ => {}
        }
    }

    let joined = blocks.join("\n\n---\n\n");
    let max_chars = 22000;
    let transcript = if joined.chars().count() > max_chars {
        joined.chars().take(max_chars).collect()
    } else {
        joined
    };
    (transcript, cmd_count, first_ts, last_ts)
}

pub async fn generate_report(
    target: &TargetRecord,
    session_id: &str,
    entries: &[SessionLogEntry],
    style: &str,
    extra_instruction: Option<&str>,
    cfg: &KuroshConfig,
) -> Result<SessionReport, String> {
    ensure_initialized()?;

    if cfg.llm.model.trim().is_empty() {
        return Err("LLM 設定が未入力です。設定モーダルからプロバイダと Model を設定してください。".to_string());
    }

    let (transcript, cmd_count, first_ts, last_ts) = build_report_transcript(entries, cfg);
    if transcript.trim().is_empty() {
        return Err("報告書を生成できる操作ログがまだセッション内にありません。".to_string());
    }

    let style_guide = match style {
        "incident" => {
            "スタイル: 障害調査・原因分析レポート。\n\
             構成例: 1. 概要・結論 / 2. 対象環境・実施日時 / 3. 調査経緯と主要な確認コマンド（解釈・ニュアンス付き） / 4. 原因分析 / 5. 実施した対応と変更前後検証 / 6. 今後の対策・参考リンク"
        }
        "brief" => {
            "スタイル: Slack / チケット共有向けの簡潔な報告書。\n\
             構成例: 1. 要点（3〜5行） / 2. 主要な確認・実施コマンドと結果の意味 / 3. 結論・次のアクション（必要時のみ）"
        }
        _ => {
            "スタイル: 標準メンテナンス・作業報告書。\n\
             構成例: 1. 作業概要・結論 / 2. 対象ターゲット情報 / 3. 実施内容と確認結果（厳選コマンド＋結果のニュアンス解説） / 4. 変更操作と前後検証（Write 操作があった場合） / 5. 所見・残課題・参考リンク"
        }
    };

    let extra_block = extra_instruction
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
        .map(|s| format!("\n\n## 追加の編集指示\n{s}"))
        .unwrap_or_default();

    let system_prompt = format!(
        r#"あなたは熟練の SRE / インフラエンジニアとして、作業セッションログから「他のエンジニアや管理者が読んで状況と根拠を一目で理解できる Markdown 作業報告書」を作成します。

## 最重要編集方針
1. **ノイズの大胆な除去**:
   - コマンドの打ち間違い・タイポ・オプションミスなどの単純な操作ミスは除外する。
   - 同じ対象を何度も見直した重複チェックや、空振りした本質的でない探索コマンド（単なる `ls` 連打など）は省き、結論や原因特定・変更実施に寄与した本質的なコマンドだけを厳選する。
   - ただし、スキップされた変更操作や重要なエラーなど「判断の根拠になった事実」は簡潔に残す。
2. **コマンド＋結果のニュアンスを言葉で丁寧に解説する**:
   - 単にコマンドと生出力を並べるのではなく、「何を確認するために実行し、出力から何が読み取れたか（なぜ正常／異常と判断したか、どのようなニュアンス・背景があるか）」を自然な日本語の文章で補足する。
   - 出力の引用は要点が分かる最小限の抜粋（数行）にとどめ、長大な生ログは貼らない。
3. **変更操作（Write）と検証の明示**:
   - Write 操作（承認実行）や人間の手動操作で状態を変更した場合は、変更内容・Preflight/Postflight の実測検証結果・ロールバック観点を明記する。
4. **正確性とセキュリティ**:
   - ログに現れていない事実や数値を捏造しない。
   - パスワード・API キー・トークン等の機密情報は絶対に書かない（`[REDACTED]` のままにするか省略する）。
5. **出力形式**:
   - そのまま `.md` ファイルとして保存・共有できる純粋な GitHub Flavored Markdown のみを出力する（全体をコードフェンスで囲まない）。

## 適用スタイル
{style_guide}{extra_block}"#
    );

    let time_span = match (first_ts, last_ts) {
        (Some(a), Some(b)) if a != b => format!("{a} 〜 {b}"),
        (Some(a), _) => a,
        _ => Local::now().to_rfc3339(),
    };

    let user_prompt = format!(
        "## 対象ターゲット\n- ID: `{}`\n- 名称: {}\n- 種別: {:?}\n- 環境: {}\n- 役割: {}\n- セッション ID: `{}`\n- 実施期間: {}\n\n## セッション実行ログ（機密マスク済み）\n{}\n\n上記をもとに、洗練された Markdown 報告書を日本語で作成してください。",
        target.id,
        target.display_name,
        target.kind,
        target.env.as_deref().unwrap_or("(未指定)"),
        target.role.as_deref().unwrap_or("(未指定)"),
        session_id,
        time_span,
        transcript
    );

    let content = chat_complete(
        &cfg.llm,
        vec![
            ChatMessage {
                role: "system".to_string(),
                content: system_prompt,
            },
            ChatMessage {
                role: "user".to_string(),
                content: user_prompt,
            },
        ],
        Some(0.2),
        None,
        120,
    )
    .await?;

    let (_, without_think) = strip_think_tags(&content);
    let markdown = unwrap_outer_markdown_fence(&without_think);

    let date = Local::now().format("%Y%m%d");
    let suggested_filename = format!("{date}-{}-{session_id}-report.md", target.id);
    let default_path = reports_dir()?
        .join(&suggested_filename)
        .to_string_lossy()
        .to_string();

    Ok(SessionReport {
        suggested_filename,
        default_path,
        markdown,
        source_command_count: cmd_count,
        source_event_count: entries.len(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unwraps_outer_markdown_fence_cleanly() {
        let wrapped = "```markdown\n# 作業報告書\n\n問題なし\n```";
        assert_eq!(unwrap_outer_markdown_fence(wrapped), "# 作業報告書\n\n問題なし");

        let plain = "# 作業報告書\n\n```bash\nnginx -t\n```";
        assert_eq!(unwrap_outer_markdown_fence(plain), plain);
    }
}
