<p align="center">
  <img src="public/kurosh-icon.png" alt="Kurosh Icon" width="128" height="128" />
</p>

<h1 align="center">Kurosh</h1>

<p align="center">
  <strong>Local-first, safety-guarded infrastructure maintenance workspace</strong><br />
  SSH・ローカルマシン・Kubernetes・Google Cloud・AWS・Cloudflare・カスタム CLI を統一管理し、<br />
  ターゲット固有の運用ナレッジと二重安全ガードで安全に調査・メンテナンスを行えるデスクトップアプリ（Tauri v2 + Rust + React/TypeScript）。
</p>

<p align="center">
  <img src="docs/screenshots/01-main-approval.png" alt="Kurosh メイン画面 — マルチターゲット管理・自動調査・Write 承認ゲート・計画進捗サイドバー" width="960" />
</p>

---

## 主な特徴

### 1. マルチターゲット統一管理（Target → Session 構造）

インフラ種別を問わず、すべての運用対象を **Target** としてサイドバーに統一配置できます。

| Target Driver | 委譲先 CLI / 設定 | スコープ自動強制・ディスカバリ補助 |
| --- | --- | --- |
| **SSH** (`ssh`) | `~/.ssh/config`, `ssh -o BatchMode=yes` | `~/.ssh/config` 自動検出、ホワイトリスト検証 |
| **Local** (`local`) | ローカルシェル (`sh -c`) | 作業ディレクトリ指定、macOS 診断支援 |
| **Kubernetes** (`k8s`) | `~/.kube/config`, `kubectl` | `--context` / `-n` 自動注入・スコープ外変更ブロック |
| **Google Cloud** (`gcloud`) | `gcloud` | `--project` / `--region` / `--location` / `--quiet` 自動注入、Cloud Run 一覧取り込み |
| **AWS** (`aws`) | `aws` | `--profile` / `--region` / `--no-cli-pager` 自動注入 |
| **Cloudflare** (`cloudflare`) | `wrangler` | `CLOUDFLARE_ACCOUNT_ID`・作業ディレクトリ指定 |
| **Custom CLI** (`cli`) | 任意 CLI | Playbook の `readonly_prefixes` で安全な確認コマンドを定義 |

各ターゲット配下には複数の **セッション** を作成・リネーム・アーカイブ・再開でき、過去セッションの対話・コマンド出力・計画ステップを復元できます。

### 2. 二重安全ガードと変更前後検証（Preflight / Postflight）

- **Rust 側コマンド安全解析**: LLM の自己申告リスクに依存せず、POSIX シェル構文解析とホワイトリスト／スコープ検査で **Read-only 自動実行** と **Write 承認必須** を厳密に分離します。
- **Write 承認ゲート (`Approve / Edit / Skip`)**: 変更系コマンド・スコープ外操作・`sudo`・機密取得（Secrets Manager / SSM 等）は必ず人間の承認待ちで停止します。承認画面ではコマンドの編集や、1 回限りの `sudo` パスワード入力（メモリ内のみ使用・ログ非保存）も可能です。
- **Blast Radius & Preflight/Postflight Diff**: Write コマンド実行前後に自動でスナップショットを取得し、状態変化や回帰（Regression）を実測 Diff として表示します。
- **内蔵ターミナル & Terminal.app ハンドオフ**: セッション内から手動コマンドを直接実行したり、対話 TTY が必要なコマンドを macOS `Terminal.app` へワンクリックで引き渡せます。

<p align="center">
  <img src="docs/screenshots/02-postflight-diff-terminal.png" alt="Preflight / Postflight 実測 Diff と内蔵ターミナル" width="920" /><br />
  <sub>Write コマンド承認実行後の PRE / POST 実測 Diff 検証と、AI 文脈共有に対応した内蔵ターミナル</sub>
</p>

### 3. 運用ナレッジの継続的蓄積（Target Lore / Playbooks / Reports）

- **Target Lore (`~/.kurosh/targets/<id>.md`)**: YAML Frontmatter + Markdown でターゲット定義・注意点・ログパス・手順を 1 ファイルに集約。
- **Playbooks (`~/.kurosh/playbooks/<id>.md`)**: GCP (Cloud Run / Composer / Pub/Sub / Dataflow)、AWS (ECS / CloudWatch / Lambda / RDS)、Cloudflare Workers、Kubernetes などのビルトイン Playbook を同梱し、独自 Playbook の追加・紐づけも可能。
- **Living Runbook 更新提案**: セッション終了後に AI がセッションログから恒久的な運用知見を抽出し、行単位 Diff でレビューして Target Markdown へ反映できます。
- **作業報告書エクスポート**: セッションログからノイズを省いた Markdown 作業報告書（標準 / 障害調査 / 簡潔版）を生成・保存できます。
- **プライバシー保護 & ログ圧縮**: LLM 送信前に API キー・Bearer トークン・DB パスワード・秘密鍵を自動マスク（`[REDACTED]`）し、重複ログの集約とスタックトレース折りたたみを行います。
- **Web リファレンス取得**: Runbook 内のドキュメント URL を取得して参照可能（プライベート IP・クラウドメタデータ IP への SSRF は常時ブロック）。

<p align="center">
  <img src="docs/screenshots/03-target-lore-config.png" alt="ターゲット設定と Target Lore（運用ナレッジ）" width="920" /><br />
  <sub>共有ワークスペース上の Target Lore (Markdown) と、Git 非共有の個人オーバーライド・参照資料設定</sub>
</p>

<p align="center">
  <img src="docs/screenshots/04-living-runbook-diff.png" alt="Living Runbook 更新提案モーダル（行単位 Diff）" width="920" /><br />
  <sub>セッションの調査結果から恒久的な運用知見を抽出し、行単位 Diff でレビューして Target Markdown へ反映</sub>
</p>

<p align="center">
  <img src="docs/screenshots/05-report-export.png" alt="作業報告書エクスポートモーダル" width="920" /><br />
  <sub>監査ログからノイズを除いた Markdown 作業報告書（標準 / 障害調査 / 簡潔版）を生成・エクスポート</sub>
</p>

### 4. メジャーな LLM プロバイダに標準対応

設定モーダルからワンクリックでプロバイダを切り替え、モデル一覧の自動取得と疎通チェックが行えます。

| プロバイダ | API プロトコル | 環境変数フォールバック |
| --- | --- | --- |
| **Google Gemini** | Gemini Native API (`generateContent`) | `GEMINI_API_KEY` / `GOOGLE_API_KEY` |
| **OpenAI** | OpenAI API (`chat/completions`) | `OPENAI_API_KEY` |
| **Anthropic Claude** | Anthropic Messages API (`messages`) | `ANTHROPIC_API_KEY` |
| **OpenRouter** | OpenAI 互換 API | `OPENROUTER_API_KEY` |
| **Groq** | OpenAI 互換 API | `GROQ_API_KEY` |
| **DeepSeek** | OpenAI 互換 API | `DEEPSEEK_API_KEY` |
| **Ollama (Local)** | OpenAI 互換 API (`localhost:11434/v1`) | 不要 |
| **LM Studio (Local)** | OpenAI 互換 API (`localhost:1234/v1`) | 不要 |
| **Custom** | 任意の OpenAI 互換エンドポイント | `OPENAI_API_KEY` |

<p align="center">
  <img src="docs/screenshots/06-settings-workspace.png" alt="設定モーダル — LLM プロバイダ切替とチーム共有ワークスペース" width="920" /><br />
  <sub>LLM プロバイダ切替・疎通チェックおよび Git 管理のチーム共有ワークスペース設定</sub>
</p>

---

## インストール（macOS / Apple Silicon）

### Homebrew Cask（推奨）

```bash
brew tap blue1st/taps
brew install --cask kurosh
```

アップデート時:

```bash
brew upgrade --cask kurosh
```

### GitHub Releases から直接ダウンロード

[Releases](https://github.com/blue1st/kurosh/releases) ページから Apple Silicon（`aarch64`）macOS 向け `.dmg` をダウンロードし、`Kurosh.app` を `Applications` フォルダへコピーしてください。

> **macOS Gatekeeper に関する注意**
> 本アプリは現在 Apple 公証（Notarization）を行っていません。初回起動時に「開発元を確認できないため開けません」と表示された場合は、以下を実行してください:
> ```bash
> xattr -cr "/Applications/Kurosh.app"
> ```

---

## クイックスタート

1. **Kurosh を起動**し、左下の **設定（歯車アイコン）** を開きます。
2. 利用する **LLM プロバイダ**（Gemini / OpenAI / Claude / Ollama 等）を選択し、API Key（または環境変数）とモデルを設定して **疎通チェック** を行います。
3. サイドバーから自動検出された `Local Machine` や `~/.ssh/config` ホストを選択するか、`+` ボタンから Kubernetes / GCP / AWS / Cloudflare / Custom CLI ターゲットを追加します。
4. チャット欄に調査・確認したい内容を入力してセッションを開始します。Read-only コマンドは自動実行され、Write コマンドは承認カードで安全にレビューできます。

---

## ランタイムデータ構成 & チーム共有（Git 管理）

初回起動時に `~/.kurosh/`（環境変数 `KUROSH_HOME` で変更可能）が自動生成されます。すべての設定・ナレッジ・監査ログはローカルにプレーンテキスト（YAML / Markdown / JSONL）で保存されます。

設定モーダルの **「チーム共有ワークスペース (Git 管理)」**（または環境変数 `KUROSH_WORKSPACE`）で Git リポジトリ等のディレクトリを指定すると、共有資産と個人データを明確に分離してチーム運用できます。

```text
# 個人ローカル専用 (~/.kurosh/) — Git 共有対象外
~/.kurosh/
├── config.yaml                         # LLM API Key・共有ワークスペースパス・個人設定
├── local-overrides.yaml                # ターゲット単位の個人オーバーライド（aws_profile / kube_context / ssh_alias / working_dir 等）
├── targets/
│   └── local.md                        # このローカルマシン専用ノート（共有モード時もローカル保持）
├── sessions/
│   └── <target_id>/
│       └── YYYYMMDD-HHMMSS-xxxx.jsonl  # セッション単位の監査ログ
└── reports/
    └── YYYYMMDD-<target_id>-...-report.md

# チーム共有ワークスペース（任意の Git リポジトリ等）
<team-ops-repo>/
├── workspace.yaml                      # 任意: ワークスペース名・共有追加 Read-only ホワイトリスト
├── targets/                            # サブディレクトリ階層に対応
│   ├── prod/
│   │   ├── web-prod-01.md
│   │   └── checkout-api.md
│   └── stg/
│       └── checkout-api.md
└── playbooks/                          # ビルトインはアプリ内蔵のため、追加・上書き分のみ配置
    └── company-deploy.md
```

---

## 開発・ビルド・テスト

### 前提条件

- Node.js (LTS)
- Rust toolchain (`rustup` / `cargo`, Apple Silicon ターゲット `aarch64-apple-darwin`)

### コマンド

```bash
# 依存関係のインストール
npm install

# 開発モードで起動
npm run tauri dev

# フロントエンド型チェック & ビルド
npm run build

# Rust バックエンドのユニットテスト
cargo test --manifest-path src-tauri/Cargo.toml --lib

# 本番アプリバンドル作成
npm run tauri build

# ローカルのビルド生成物（dist / src-tauri/target）を削除して容量を解放
npm run clean
```

### リリース・バージョン管理（`release-it`）

`release-it` でバージョン更新・同期・タグ付け・push を一括実行できます（`package.json` / `package-lock.json` / `src-tauri/tauri.conf.json` / `src-tauri/Cargo.toml` / `src-tauri/Cargo.lock` が自動同期されます）：

```bash
# 対話形式でバージョン選択してリリース
npm run release

# patch / minor / major を直接指定してリリース
npm run release:patch
npm run release:minor

# 変更を反映せずに動作確認のみ行う（Dry Run）
npm run release:dry
```

`v*` タグが push されると、GitHub Actions (`.github/workflows/release.yml`) が以下を自動実行します:

1. macOS（Apple Silicon / `aarch64`）DMG のビルドとユニットテスト実行
2. GitHub Release の作成および DMG アセットの公開
3. `blue1st/homebrew-taps` の `Casks/kurosh.rb` 自動更新（リポジトリの Variables に `TAP_APP_ID`、Secrets に `TAP_APP_PRIVATE_KEY` が設定されている場合）

---

## ライセンス

[MIT License](LICENSE)
