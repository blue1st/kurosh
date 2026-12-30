import {
  Box,
  Cloud,
  CloudCog,
  Flame,
  Laptop,
  Server,
  TerminalSquare,
} from "lucide-react";
import type { TargetKind, TargetRecord } from "./types";

export const TARGET_KIND_META: Record<
  TargetKind,
  {
    shortLabel: string;
    fullLabel: string;
    desc: string;
    pillClass: string;
    colorVar: string;
    Icon: typeof Server;
  }
> = {
  ssh: {
    shortLabel: "SSH",
    fullLabel: "SSH サーバ",
    desc: "~/.ssh/config 委譲・Linux / Docker",
    pillClass: "kind-pill kind-ssh",
    colorVar: "var(--kind-ssh-fg)",
    Icon: Server,
  },
  local: {
    shortLabel: "Local",
    fullLabel: "ローカルマシン",
    desc: "この Mac / ワークステーション",
    pillClass: "kind-pill kind-local",
    colorVar: "var(--kind-local-fg)",
    Icon: Laptop,
  },
  k8s: {
    shortLabel: "K8s",
    fullLabel: "Kubernetes",
    desc: "kubectl・context / namespace 固定",
    pillClass: "kind-pill kind-k8s",
    colorVar: "var(--kind-k8s-fg)",
    Icon: Box,
  },
  gcloud: {
    shortLabel: "GCP",
    fullLabel: "Google Cloud (gcloud)",
    desc: "Run / Composer / PubSub / Dataflow 等",
    pillClass: "kind-pill kind-gcloud",
    colorVar: "var(--kind-run-fg)",
    Icon: Cloud,
  },
  aws: {
    shortLabel: "AWS",
    fullLabel: "AWS CLI (aws)",
    desc: "ECS / Lambda / RDS / S3 / CloudWatch 等",
    pillClass: "kind-pill kind-gcp-msg",
    colorVar: "var(--kind-gcp-msg-fg)",
    Icon: CloudCog,
  },
  cloudflare: {
    shortLabel: "CF",
    fullLabel: "Cloudflare (wrangler)",
    desc: "Workers / D1 / R2 / KV / Pages",
    pillClass: "kind-pill kind-gcp-msg",
    colorVar: "var(--kind-gcp-msg-fg)",
    Icon: Flame,
  },
  cli: {
    shortLabel: "CLI",
    fullLabel: "汎用 CLI / その他 SaaS",
    desc: "Playbook で任意の CLI・SaaS に対応",
    pillClass: "kind-pill kind-gcp-data",
    colorVar: "var(--kind-gcp-data-fg)",
    Icon: TerminalSquare,
  },
};

export const ALL_TARGET_KINDS: TargetKind[] = [
  "ssh",
  "local",
  "k8s",
  "gcloud",
  "aws",
  "cloudflare",
  "cli",
];

/** Target kinds shown in the "Add Target" modal (Local Machine is built-in by default). */
export const ADDABLE_TARGET_KINDS: TargetKind[] = [
  "ssh",
  "k8s",
  "gcloud",
  "aws",
  "cloudflare",
  "cli",
];

export function formatTargetAccess(t: TargetRecord): string {
  switch (t.kind) {
    case "ssh":
      return [
        t.access.user ? `${t.access.user}@` : "",
        t.access.hostname ?? t.access.ssh_alias ?? t.id,
        t.access.port && t.access.port !== 22 ? `:${t.access.port}` : "",
      ].join("");
    case "local":
      return t.access.working_dir || "~ (local)";
    case "k8s":
      return [
        t.access.kube_context ? `ctx:${t.access.kube_context}` : "default-ctx",
        t.access.namespace ? `ns:${t.access.namespace}` : null,
        t.access.workload ?? null,
      ]
        .filter(Boolean)
        .join(" · ");
    case "gcloud":
      return [
        t.access.gcp_project ?? "default-proj",
        t.access.gcp_region ?? null,
        t.access.service_name ??
          t.access.composer_env ??
          t.access.pubsub_subscription ??
          t.access.pubsub_topic ??
          t.access.dataflow_job_prefix ??
          null,
      ]
        .filter(Boolean)
        .join(" · ");
    case "aws":
      return [
        t.access.aws_profile ? `prof:${t.access.aws_profile}` : "default-prof",
        t.access.aws_region ?? null,
        t.access.service_name ?? null,
      ]
        .filter(Boolean)
        .join(" · ");
    case "cloudflare":
      return [
        t.access.service_name ?? null,
        t.access.working_dir ?? "~",
      ]
        .filter(Boolean)
        .join(" · ");
    case "cli":
      return [
        t.access.cli_binary ?? "custom-cli",
        t.access.working_dir ?? "~",
      ]
        .filter(Boolean)
        .join(" · ");
  }
}

export const QUICK_PROMPTS_BY_KIND: Record<TargetKind, string[]> = {
  ssh: [
    "直近のエラーログと主要サービスの状態を確認して",
    "ディスク容量・メモリ・ロードアベレージを調べて",
    "nginx の設定構文チェックと稼働状況を確認して",
    "直近で再起動・異常終了したユニットはある？",
  ],
  local: [
    "ディスク空き容量とリスン中のローカルポートを確認して",
    "Homebrew で更新可能なパッケージとサービスの稼働状況を見て",
    "ローカル Docker コンテナの稼働状態と異常終了ログを確認して",
    "CPU やメモリを多く使っているプロセスを調べて",
  ],
  k8s: [
    "Pod の稼働状況と直近の Warning イベントを確認して",
    "直近 30 分のエラーログを集約して見せて",
    "リソース使用量（CPU/メモリ）と再起動回数が多い Pod を調べて",
    "直近のロールアウト履歴と現在のリビジョン状態を確認して",
  ],
  gcloud: [
    "対象サービスの稼働状態と直近のエラーログを Cloud Logging から確認して",
    "Cloud Run のリビジョン一覧とトラフィック配分を調べて",
    "Cloud Composer の DAG インポートエラーや失敗ランを確認して",
    "Pub/Sub 設定や Dataflow の稼働ジョブ・ラグ状況を確認して",
  ],
  aws: [
    "ECS クラスタ・サービスの状態と直近停止タスクの理由を確認して",
    "CloudWatch Logs から直近のエラーログを検索して",
    "Lambda 関数の設定や直近エラーを確認して",
    "RDS インスタンスの状態と直近イベントを調べて",
  ],
  cloudflare: [
    "wrangler の認証状態と最新のデプロイ・バージョン履歴を確認して",
    "D1 / R2 / KV / Queues のリソース一覧を整理して",
    "登録済みの Secret 名一覧（値以外）を確認して",
    "問題時に切り戻せる直前のデプロイバージョンを確認して",
  ],
  cli: [
    "Playbook の手順に沿って現在の稼働状態を確認して",
    "直近のエラーや異常イベントがないか調べて",
  ],
};
