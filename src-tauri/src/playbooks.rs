use crate::config::{ensure_initialized, playbooks_dir};
use crate::hosts::validate_alias;
use crate::targets::split_frontmatter;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybookFrontmatter {
    pub title: String,
    #[serde(default)]
    pub drivers: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readonly_prefixes: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlaybookRecord {
    pub id: String,
    pub title: String,
    pub drivers: Vec<String>,
    pub description: String,
    pub readonly_prefixes: Vec<String>,
    pub content: String,
    pub path: String,
    pub builtin: bool,
    /// True when a built-in playbook has been customized via an override file in `playbooks/`.
    #[serde(default)]
    pub customized: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SavePlaybookInput {
    pub id: String,
    pub title: String,
    #[serde(default)]
    pub drivers: Vec<String>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub readonly_prefixes: Vec<String>,
    pub content: String,
}

const BUILTIN_PLAYBOOKS: &[(&str, &str)] = &[
    (
        "gcp-cloudrun",
        r#"---
title: GCP Cloud Run
drivers:
  - gcloud
description: リビジョン・トラフィック配分・Cloud Logging・即時ロールバック手順
---

## よく使う確認コマンド (Read-only)
- サービス状態・トラフィック配分: `gcloud run services describe <service> --format=yaml`
- リビジョン履歴: `gcloud run revisions list --service <service> --limit=10`
- エラーログ:
  `gcloud logging read 'resource.type="cloud_run_revision" AND resource.labels.service_name="<service>" AND severity>=WARNING' --limit=50 --format='table(timestamp,severity,textPayload,jsonPayload.message)'`

## 変更・ロールバック時の注意点 (Write)
- 即時ロールバック: `gcloud run services update-traffic <service> --to-revisions <prev-revision>=100`
- カナリア確認を挟む場合は `--no-traffic` で新リビジョンを上げてからトラフィックを切り替える。
"#,
    ),
    (
        "gcp-composer",
        r#"---
title: GCP Cloud Composer (Airflow 2)
drivers:
  - gcloud
description: Airflow CLI 構文・DAG インポートエラー・Scheduler/Worker ログ確認手順
---

## よく使う確認コマンド (Read-only)
- 環境状態・Airflow イメージ・GCS DAG バケット・PyPI パッケージ確認:
  `gcloud composer environments describe <env> --format=yaml`
- GCS 上の DAG ファイル一覧:
  `gcloud composer environments storage dags list --environment <env>`
- Airflow CLI（`--` の後ろに Airflow サブコマンド引数を渡す）:
  - DAG 一覧: `gcloud composer environments run <env> dags -- list`
  - DAG パース／インポートエラー確認: `gcloud composer environments run <env> dags -- list-import-errors`
  - 直近 DAG 実行一覧: `gcloud composer environments run <env> dags -- list-runs -d <dag_id>`
  - タスク状態確認: `gcloud composer environments run <env> tasks -- states-for-dag-run <dag_id> <run_id>`
- Cloud Logging:
  - Scheduler / DAG Processor: `gcloud logging read 'resource.type="cloud_composer_environment" AND resource.labels.environment_name="<env>" AND (log_id("airflow-scheduler") OR log_id("airflow-dag-processor")) AND severity>=WARNING' --limit=50 --format='table(timestamp,logName.basename(),severity,textPayload)'`
  - Worker / Task エラー: `gcloud logging read 'resource.type="cloud_composer_environment" AND resource.labels.environment_name="<env>" AND log_id("airflow-worker") AND severity>=ERROR' --limit=50 --format='table(timestamp,severity,textPayload)'`

## 運用の落とし穴 (Write 注意)
- DAG 構文エラー（`dags list-import-errors`）とタスク実行エラー（`airflow-worker`）を切り分けて確認する。
- `gcloud composer environments update`（PyPI 更新・環境変数変更）は 15〜30 分かかりコンポーネントが再起動するため、時間帯と影響範囲を必ず確認する。
"#,
    ),
    (
        "gcp-pubsub",
        r#"---
title: GCP Cloud Pub/Sub
drivers:
  - gcloud
description: Topic / Subscription / DLQ / Snapshot 確認と --auto-ack 禁忌ルール
---

## よく使う確認コマンド (Read-only)
- Topic / Subscription 一覧: `gcloud pubsub topics list` / `gcloud pubsub subscriptions list`
- Topic 配下の Subscription: `gcloud pubsub topics list-subscriptions <topic>`
- Subscription 詳細（`ackDeadlineSeconds`, `deadLetterPolicy`, `retryPolicy`, `pushConfig`, `filter`, `messageRetentionDuration`）:
  `gcloud pubsub subscriptions describe <subscription> --format=yaml`
- Snapshot / Schema 一覧: `gcloud pubsub snapshots list` / `gcloud pubsub schemas list`
- 配信エラーログ:
  `gcloud logging read 'resource.type="pubsub_subscription" AND severity>=WARNING' --limit=50 --format='table(timestamp,resource.labels.subscription_id,severity,textPayload,protoPayload.status.message)'`

## 重要な安全ルール (Write 注意)
- **`gcloud pubsub subscriptions pull --auto-ack` はメッセージを破壊的に削除するため調査目的で絶対に提案しない。**
- `gcloud pubsub subscriptions seek`（リプレイ／スキップ）を実行する前は、必ず `gcloud pubsub snapshots create <snap> --subscription=<sub_name>` で退避 Snapshot を作成してロールバック可能にする。
"#,
    ),
    (
        "gcp-dataflow",
        r#"---
title: GCP Cloud Dataflow
drivers:
  - gcloud
description: Beam ジョブ一覧・メトリクス・Worker/Shuffler ログと drain vs cancel
---

## よく使う確認コマンド (Read-only)
- 稼働中／直近ジョブ一覧: `gcloud dataflow jobs list --status=active --limit=20`（履歴含める場合は `--status=all`）
- ジョブ詳細（SDK・ワーカー構成・オートスケール・オプション）: `gcloud dataflow jobs describe <job_id> --full`
- メトリクス（Watermark Lag / System Lag / 要素数）: `gcloud dataflow metrics list <job_id>`
- Snapshot 一覧: `gcloud dataflow snapshots list`
- Cloud Logging（`job_id` 特定後に絞り込む）:
  - ジョブ制御メッセージ: `gcloud logging read 'resource.type="dataflow_step" AND resource.labels.job_id="<job_id>" AND log_id("dataflow.googleapis.com/job-message") AND severity>=WARNING' --limit=50 --format='table(timestamp,severity,textPayload)'`
  - Worker 例外 / OOM: `gcloud logging read 'resource.type="dataflow_step" AND resource.labels.job_id="<job_id>" AND log_id("dataflow.googleapis.com/worker") AND severity>=ERROR' --limit=50 --format='table(timestamp,severity,textPayload,jsonPayload.message)'`

## 重要な安全ルール (Write 注意)
- ストリーミングジョブ停止時は原則 `cancel` ではなく **`drain`**（`gcloud dataflow jobs drain <job_id>`）を使い、処理中ウィンドウを安全にフラッシュする。`cancel` はバッファ内データを失う恐れがあるため完全スタック時のみ。
"#,
    ),
    (
        "aws-ecs-cloudwatch",
        r#"---
title: AWS ECS & CloudWatch Logs
drivers:
  - aws
description: ECS クラスタ・サービス・停止タスク理由・CloudWatch Logs の調査手順
---

## よく使う確認コマンド (Read-only)
- クラスタ / サービス一覧: `aws ecs list-clusters` / `aws ecs list-services --cluster <cluster>`
- サービス詳細（desiredCount / runningCount /直近イベント）:
  `aws ecs describe-services --cluster <cluster> --services <service>`
- 稼働中・停止済みタスク確認（停止理由 `stoppedReason` や `exitCode` 確認）:
  `aws ecs list-tasks --cluster <cluster> --service-name <service> --desired-status STOPPED`
  `aws ecs describe-tasks --cluster <cluster> --tasks <task_arn>`
- CloudWatch Logs 検索（直近エラー）:
  `aws logs describe-log-groups --log-group-name-prefix /ecs/`
  `aws logs filter-log-events --log-group-name <group> --filter-pattern "ERROR" --limit 50`

## 変更時の注意点 (Write)
- ローリング再デプロイ: `aws ecs update-service --cluster <cluster> --service <service> --force-new-deployment`
- 変更前に現行 Task Definition ARN を控えておき、異常時は `--task-definition <prev_arn>` で切り戻す。
"#,
    ),
    (
        "aws-lambda-rds",
        r#"---
title: AWS Lambda & RDS
drivers:
  - aws
description: Lambda 設定・CloudWatch エラー・RDS インスタンス状態とイベント確認
---

## よく使う確認コマンド (Read-only)
- Lambda 関数一覧・詳細設定: `aws lambda list-functions` / `aws lambda get-function-configuration --function-name <fn>`
- Lambda ログ検索: `aws logs filter-log-events --log-group-name /aws/lambda/<fn> --filter-pattern "?ERROR ?Exception ?Task timed out" --limit 50`
- RDS インスタンス状態・直近イベント:
  `aws rds describe-db-instances --query 'DBInstances[].{ID:DBInstanceIdentifier,Status:DBInstanceStatus,Class:DBInstanceClass,MultiAZ:MultiAZ}'`
  `aws rds describe-events --duration 180`

## 注意点 (Write)
- `aws secretsmanager get-secret-value` や `aws ssm get-parameter --with-decryption` は機密取得のため承認必須。
- RDS の `reboot-db-instance` や `modify-db-instance --apply-immediately` は接続断を伴うため必ず停止影響を明記する。
"#,
    ),
    (
        "cloudflare-workers",
        r#"---
title: Cloudflare Workers / D1 / R2 / KV
drivers:
  - cloudflare
description: wrangler CLI によるデプロイ履歴・バインディング・リソース一覧とロールバック
---

## よく使う確認コマンド (Read-only)
- 認証・アカウント確認: `wrangler whoami`
- Workers デプロイ／バージョン履歴: `wrangler deployments list` / `wrangler versions list`
- 登録済み Secret 名一覧（値は非表示）: `wrangler secret list`
- D1 / R2 / KV / Queues / Pages 確認:
  - `wrangler d1 list` / `wrangler d1 info <db_name>`
  - `wrangler r2 bucket list`
  - `wrangler kv namespace list`
  - `wrangler queues list`
  - `wrangler pages project list` / `wrangler pages deployment list --project-name <project>`

## 変更・ロールバック時の注意点 (Write)
- `wrangler tail` はストリーミング待機するため自動実行不可（対話ターミナルまたは短時間実行）。
- 本番 Workers の即時ロールバック: `wrangler rollback`（直前バージョンを指定可能）。
- `wrangler d1 execute <db> --remote` は本番 DB へ直接 SQL を流すため必ずクエリ内容と影響範囲を確認する。
"#,
    ),
    (
        "k8s-troubleshooting",
        r#"---
title: Kubernetes 基本トラブルシュート
drivers:
  - k8s
description: CrashLoopBackOff・OOMKilled・Event 調査と安全なロールバック手順
---

## よく使う確認コマンド (Read-only)
- Pod 状態と再起動回数: `kubectl get pods -o wide`
- 時系列イベント（Scheduling / ImagePull / OOM / Probe 失敗）: `kubectl get events --sort-by=.lastTimestamp | tail -n 30`
- CrashLoopBackOff 時は直前コンテナのログを確認: `kubectl logs <pod> --previous --tail=150`
- リソース消費: `kubectl top pods`
- ロールアウト履歴: `kubectl rollout history <deployment>`

## 変更時の注意点 (Write)
- 即時切り戻し: `kubectl rollout undo <deployment>`
- 再起動（`kubectl rollout restart`）前に Replica 数と PodDisruptionBudget を確認する。
"#,
    ),
];

fn builtin_raw(id: &str) -> Option<&'static str> {
    BUILTIN_PLAYBOOKS
        .iter()
        .find(|(bid, _)| *bid == id)
        .map(|(_, content)| *content)
}

fn playbook_path(id: &str) -> Result<PathBuf, String> {
    validate_alias(id)?;
    Ok(playbooks_dir()?.join(format!("{id}.md")))
}

fn parse_playbook_raw(
    id: &str,
    raw: &str,
    path: String,
    builtin: bool,
    customized: bool,
) -> PlaybookRecord {
    let (fm_yaml, body) = split_frontmatter(raw);

    if let Some(yaml) = fm_yaml {
        if let Ok(fm) = serde_yaml::from_str::<PlaybookFrontmatter>(&yaml) {
            return PlaybookRecord {
                id: id.to_string(),
                title: if fm.title.trim().is_empty() {
                    id.to_string()
                } else {
                    fm.title
                },
                drivers: fm.drivers,
                description: fm.description,
                readonly_prefixes: fm.readonly_prefixes,
                content: body,
                path,
                builtin,
                customized,
            };
        }
    }

    PlaybookRecord {
        id: id.to_string(),
        title: id.to_string(),
        drivers: Vec::new(),
        description: String::new(),
        readonly_prefixes: Vec::new(),
        content: body,
        path,
        builtin,
        customized,
    }
}

fn parse_playbook_file(id: &str, path: &Path) -> Option<PlaybookRecord> {
    let raw = fs::read_to_string(path).ok()?;
    let builtin_content = builtin_raw(id);
    let is_builtin = builtin_content.is_some();
    let customized = builtin_content.is_some_and(|b| raw.trim() != b.trim());
    Some(parse_playbook_raw(
        id,
        &raw,
        path.to_string_lossy().to_string(),
        is_builtin,
        customized,
    ))
}

fn collect_playbook_files_inner(current: &Path, out: &mut Vec<(String, PathBuf)>) {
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
            collect_playbook_files_inner(&path, out);
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                out.push((stem.to_string(), path));
            }
        }
    }
}

/// Built-in playbooks are now served in-memory so shared Git repositories are never
/// polluted with auto-generated files. Custom or edited playbooks live in `<workspace>/playbooks/`.
pub fn list_playbooks() -> Result<Vec<PlaybookRecord>, String> {
    ensure_initialized()?;

    let mut map: BTreeMap<String, PlaybookRecord> = BTreeMap::new();

    // 1. In-memory built-in playbooks as base layer
    for (id, raw) in BUILTIN_PLAYBOOKS {
        map.insert(
            (*id).to_string(),
            parse_playbook_raw(id, raw, "(builtin)".to_string(), true, false),
        );
    }

    // 2. Overlay any workspace/custom playbooks on disk
    let dir = playbooks_dir()?;
    if dir.exists() {
        let mut files = Vec::new();
        collect_playbook_files_inner(&dir, &mut files);
        for (stem, path) in files {
            if let Some(rec) = parse_playbook_file(&stem, &path) {
                map.insert(rec.id.clone(), rec);
            }
        }
    }

    Ok(map.into_values().collect())
}

pub fn load_playbooks_by_ids(ids: &[String]) -> Vec<PlaybookRecord> {
    let Ok(all) = list_playbooks() else {
        return Vec::new();
    };
    ids.iter()
        .filter_map(|id| all.iter().find(|p| &p.id == id).cloned())
        .collect()
}

pub fn save_playbook(input: SavePlaybookInput) -> Result<PlaybookRecord, String> {
    ensure_initialized()?;
    let id = input.id.trim().to_string();
    validate_alias(&id)?;

    let fm = PlaybookFrontmatter {
        title: if input.title.trim().is_empty() {
            id.clone()
        } else {
            input.title.trim().to_string()
        },
        drivers: input
            .drivers
            .into_iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect(),
        description: input.description.trim().to_string(),
        readonly_prefixes: input
            .readonly_prefixes
            .into_iter()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
    };

    let yaml = serde_yaml::to_string(&fm)
        .map_err(|e| format!("Failed to serialize playbook frontmatter: {e}"))?;
    let body = input.content.trim();
    let doc = format!("---\n{yaml}---\n\n{body}\n");

    let dir = playbooks_dir()?;
    fs::create_dir_all(&dir)
        .map_err(|e| format!("Failed to create playbooks directory {}: {e}", dir.display()))?;

    // Preserve nested path if this playbook already exists in a subdirectory
    let mut target_path = playbook_path(&id)?;
    let mut existing = Vec::new();
    collect_playbook_files_inner(&dir, &mut existing);
    if let Some((_, found_path)) = existing.into_iter().find(|(stem, _)| stem == &id) {
        target_path = found_path;
    }

    fs::write(&target_path, doc)
        .map_err(|e| format!("Failed to write playbook {}: {e}", target_path.display()))?;

    parse_playbook_file(&id, &target_path)
        .ok_or_else(|| "Failed to read saved playbook".to_string())
}

pub fn delete_playbook(id: &str) -> Result<(), String> {
    validate_alias(id)?;
    let dir = playbooks_dir()?;
    if dir.exists() {
        let mut existing = Vec::new();
        collect_playbook_files_inner(&dir, &mut existing);
        for (stem, path) in existing {
            if stem == id && path.exists() {
                fs::remove_file(&path)
                    .map_err(|e| format!("Failed to delete playbook {}: {e}", path.display()))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_playbooks_have_valid_frontmatter() {
        for (id, raw) in BUILTIN_PLAYBOOKS {
            let (yaml, body) = split_frontmatter(raw);
            assert!(yaml.is_some(), "Missing frontmatter in builtin {id}");
            let fm: PlaybookFrontmatter =
                serde_yaml::from_str(&yaml.unwrap()).expect("valid yaml");
            assert!(!fm.title.is_empty());
            assert!(!body.trim().is_empty());
        }
    }

    #[test]
    fn detects_customized_builtin_playbook_file() {
        let tmp = std::env::temp_dir().join(format!(
            "kurosh_pb_test_{}.md",
            std::process::id()
        ));
        let custom = "---\ntitle: Custom Cloud Run\ndrivers:\n  - gcloud\ndescription: team custom\n---\n\n## Custom\n";
        fs::write(&tmp, custom).unwrap();
        let rec = parse_playbook_file("gcp-cloudrun", &tmp).unwrap();
        assert!(rec.builtin);
        assert!(rec.customized);
        assert_eq!(rec.title, "Custom Cloud Run");
        let _ = fs::remove_file(&tmp);
    }
}
