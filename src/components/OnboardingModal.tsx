import { useEffect, useMemo, useRef, useState } from "react";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Check,
  CheckCircle2,
  Copy,
  ExternalLink,
  Eye,
  EyeOff,
  Loader2,
  Network,
  PlugZap,
  RefreshCw,
  ShieldCheck,
  Sparkles,
  Terminal,
  X,
  XCircle,
} from "lucide-react";
import { api } from "../api";
import { inferProvider, LLM_PRESETS } from "../llmPresets";
import type {
  AppInfo,
  EnvironmentReadiness,
  KuroshConfig,
  LlmProvider,
  LlmTestResult,
  MacosPrivacyPane,
} from "../types";

interface OnboardingModalProps {
  open: boolean;
  config: KuroshConfig;
  appInfo: AppInfo | null;
  onClose: () => void;
  onComplete: (updated: KuroshConfig) => Promise<void>;
}

type OnboardingStep = "llm" | "security";

export function OnboardingModal({
  open,
  config,
  appInfo,
  onClose,
  onComplete,
}: OnboardingModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [step, setStep] = useState<OnboardingStep>("llm");
  const [draft, setDraft] = useState<KuroshConfig>(config);
  const [showKey, setShowKey] = useState(false);

  const [fetchedModels, setFetchedModels] = useState<string[]>([]);
  const [fetchingModels, setFetchingModels] = useState(false);
  const [modelFetchError, setModelFetchError] = useState<string | null>(null);

  const [testingLlm, setTestingLlm] = useState(false);
  const [testResult, setTestResult] = useState<LlmTestResult | null>(null);

  const [envInfo, setEnvInfo] = useState<EnvironmentReadiness | null>(null);
  const [loadingEnv, setLoadingEnv] = useState(false);
  const [paneError, setPaneError] = useState<string | null>(null);
  const [copiedQuarantineCmd, setCopiedQuarantineCmd] = useState(false);

  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadEnvironment = async () => {
    setLoadingEnv(true);
    try {
      const res = await api.checkEnvironmentReadiness();
      setEnvInfo(res);
    } catch {
      // Non-fatal
    } finally {
      setLoadingEnv(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    setStep("llm");
    setDraft({
      ...config,
      llm: {
        ...config.llm,
        provider: inferProvider(config.llm),
      },
      privacy: config.privacy ?? {
        mask_secrets: true,
        compact_logs: true,
        mask_emails: false,
      },
      updates: config.updates ?? {
        auto_check: true,
        check_interval_hours: 24,
      },
    });
    setTestResult(null);
    setModelFetchError(null);
    setFetchedModels([]);
    setPaneError(null);
    setError(null);
    void loadEnvironment();
  }, [open, config]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  const activeProvider: LlmProvider = inferProvider(draft.llm);
  const activePreset = useMemo(
    () =>
      LLM_PRESETS.find((p) => p.provider === activeProvider) ??
      LLM_PRESETS[LLM_PRESETS.length - 1],
    [activeProvider]
  );

  const detectedEnvKeys = appInfo?.detected_env_keys ?? [];
  const matchingEnvVars = activePreset.envVars.filter((v) =>
    detectedEnvKeys.includes(v)
  );

  const handleSelectProvider = (provider: LlmProvider) => {
    const preset = LLM_PRESETS.find((p) => p.provider === provider);
    if (!preset) return;
    setFetchedModels([]);
    setModelFetchError(null);
    setTestResult(null);
    setDraft((prev) => ({
      ...prev,
      llm: {
        ...prev.llm,
        provider,
        base_url:
          provider === "custom" && prev.llm.base_url.trim()
            ? prev.llm.base_url
            : preset.base_url,
        model:
          provider === "custom" && prev.llm.model.trim()
            ? prev.llm.model
            : preset.model,
      },
    }));
  };

  const handleFetchModels = async () => {
    setFetchingModels(true);
    setModelFetchError(null);
    try {
      const list = await api.fetchLlmModels(
        activeProvider,
        draft.llm.base_url,
        draft.llm.api_key
      );
      setFetchedModels(list);
      if (list.length === 0) {
        setModelFetchError("エンドポイントからモデルが返されませんでした。");
      } else if (!draft.llm.model.trim()) {
        setDraft((prev) => ({
          ...prev,
          llm: { ...prev.llm, model: list[0] },
        }));
      }
    } catch (err) {
      setModelFetchError(String(err));
    } finally {
      setFetchingModels(false);
    }
  };

  const handleTestLlm = async () => {
    setTestingLlm(true);
    setTestResult(null);
    try {
      const res = await api.testLlmConnection(
        activeProvider,
        draft.llm.base_url,
        draft.llm.api_key,
        draft.llm.model
      );
      setTestResult(res);
    } catch (err) {
      setTestResult({
        ok: false,
        message: String(err),
        reply_preview: null,
        duration_ms: 0,
        endpoint: draft.llm.base_url,
      });
    } finally {
      setTestingLlm(false);
    }
  };

  const handleOpenPrivacyPane = async (pane: MacosPrivacyPane) => {
    setPaneError(null);
    try {
      await api.openMacosPrivacyPane(pane);
    } catch (err) {
      setPaneError(String(err));
    }
  };

  const quarantineCmd = `xattr -cr "${envInfo?.app_bundle_path || "/Applications/Kurosh.app"}"`;

  const handleCopyQuarantineCmd = async () => {
    try {
      await navigator.clipboard.writeText(quarantineCmd);
      setCopiedQuarantineCmd(true);
      window.setTimeout(() => setCopiedQuarantineCmd(false), 2000);
    } catch {
      // Ignore clipboard permission errors
    }
  };

  const handleFinish = async (skipChanges: boolean) => {
    setSaving(true);
    setError(null);
    try {
      const nextConfig: KuroshConfig = skipChanges
        ? { ...config, onboarding_completed: true }
        : {
            ...draft,
            onboarding_completed: true,
          };
      await onComplete(nextConfig);
      dialogRef.current?.close();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleDialogClose = () => {
    const dialog = dialogRef.current;
    if (dialog) {
      dialog.returnValue = "";
    }
    onClose();
  };

  const looksLikeLocalNetworkError =
    testResult &&
    !testResult.ok &&
    (testResult.message.includes("os error 65") ||
      testResult.message.toLowerCase().includes("no route to host") ||
      testResult.message.includes("ローカルネットワーク"));

  return (
    <dialog
      ref={dialogRef}
      className="kurosh-dialog onboarding-dialog"
      aria-labelledby="onboarding-dialog-title"
      onClose={handleDialogClose}
    >
      <div className="dialog-header">
        <div>
          <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
            <Sparkles size={17} color="var(--accent)" />
            <h1 id="onboarding-dialog-title">Kurosh 初期セットアップ</h1>
          </div>
          <div style={{ fontSize: "12px", color: "var(--text-muted)", marginTop: "2px" }}>
            最初に LLM 接続先と OS のアクセス権限を確認しておくと、すぐに調査・運用を始められます。
          </div>
        </div>
        <button
          type="button"
          className="icon-btn"
          onClick={() => void handleFinish(true)}
          aria-label="セットアップをスキップして閉じる"
          disabled={saving}
        >
          <X size={16} />
        </button>
      </div>

      <nav className="onboarding-stepper" aria-label="セットアップ手順">
        <button
          type="button"
          className={`stepper-tab ${step === "llm" ? "active" : ""}`}
          onClick={() => setStep("llm")}
          aria-current={step === "llm" ? "step" : undefined}
        >
          <span className="stepper-num">1</span>
          <span>LLM 接続設定</span>
          {testResult?.ok && <CheckCircle2 size={13} color="var(--safe)" />}
        </button>
        <button
          type="button"
          className={`stepper-tab ${step === "security" ? "active" : ""}`}
          onClick={() => setStep("security")}
          aria-current={step === "security" ? "step" : undefined}
        >
          <span className="stepper-num">2</span>
          <span>OS 権限・環境確認</span>
        </button>
      </nav>

      <div className="dialog-body">
        {error && (
          <div className="conn-banner fail" role="alert">
            <span>{error}</span>
          </div>
        )}

        {step === "llm" ? (
          <section className="form-section">
            <h2>1. 利用する LLM プロバイダを選択</h2>
            <div className="provider-preset-grid">
              {LLM_PRESETS.map((preset) => {
                const isActive = preset.provider === activeProvider;
                const hasEnv = preset.envVars.some((v) =>
                  detectedEnvKeys.includes(v)
                );
                return (
                  <button
                    key={preset.provider}
                    type="button"
                    className={`provider-preset-btn ${isActive ? "active" : ""}`}
                    onClick={() => handleSelectProvider(preset.provider)}
                    autoFocus={isActive}
                  >
                    <span className="provider-preset-name">{preset.label}</span>
                    {hasEnv && (
                      <span
                        className="provider-env-dot"
                        title="環境変数の API Key を検出済み"
                      />
                    )}
                  </button>
                );
              })}
            </div>

            {matchingEnvVars.length > 0 && (
              <div className="env-key-notice">
                <CheckCircle2 size={13} color="var(--safe)" />
                <span>
                  環境変数{" "}
                  <code className="mono">{matchingEnvVars.join(" / ")}</code>{" "}
                  が検出されているため、API Key 欄は空欄のままでも利用できます。
                </span>
              </div>
            )}

            <div className="field-grid">
              <div className="field full">
                <label htmlFor="onb-base-url">
                  Base URL{" "}
                  <span className="field-hint">({activePreset.protocolLabel})</span>
                </label>
                <input
                  id="onb-base-url"
                  className="mono"
                  type="text"
                  value={draft.llm.base_url}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      llm: { ...draft.llm, base_url: e.target.value },
                    })
                  }
                  placeholder={activePreset.base_url}
                />
              </div>

              <div className="field full">
                <label htmlFor="onb-api-key">API Key</label>
                <div style={{ display: "flex", gap: "6px" }}>
                  <input
                    id="onb-api-key"
                    className="mono"
                    style={{ flex: 1 }}
                    type={showKey ? "text" : "password"}
                    value={draft.llm.api_key}
                    onChange={(e) =>
                      setDraft({
                        ...draft,
                        llm: { ...draft.llm, api_key: e.target.value },
                      })
                    }
                    placeholder={activePreset.keyPlaceholder}
                    autoComplete="off"
                  />
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={() => setShowKey((v) => !v)}
                    aria-label={showKey ? "API Key を隠す" : "API Key を表示"}
                  >
                    {showKey ? <EyeOff size={14} /> : <Eye size={14} />}
                  </button>
                </div>
              </div>

              <div className="field full">
                <div className="field-label-row">
                  <label htmlFor="onb-model">Model</label>
                  <div style={{ display: "flex", gap: "6px" }}>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => void handleFetchModels()}
                      disabled={fetchingModels}
                    >
                      {fetchingModels ? (
                        <Loader2 size={12} className="spin" />
                      ) : (
                        <RefreshCw size={12} />
                      )}
                      モデル取得
                    </button>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => void handleTestLlm()}
                      disabled={testingLlm || !draft.llm.model.trim()}
                    >
                      {testingLlm ? (
                        <Loader2 size={12} className="spin" />
                      ) : (
                        <PlugZap size={12} />
                      )}
                      疎通チェック
                    </button>
                  </div>
                </div>
                <input
                  id="onb-model"
                  className="mono"
                  type="text"
                  list="onb-model-list"
                  value={draft.llm.model}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      llm: { ...draft.llm, model: e.target.value },
                    })
                  }
                  placeholder={activePreset.model}
                />
                {fetchedModels.length > 0 && (
                  <datalist id="onb-model-list">
                    {fetchedModels.map((m) => (
                      <option key={m} value={m} />
                    ))}
                  </datalist>
                )}
              </div>
            </div>

            {modelFetchError && (
              <div className="llm-test-banner fail" role="alert">
                <XCircle size={14} />
                <span>{modelFetchError}</span>
              </div>
            )}

            {testResult && (
              <div
                className={`llm-test-banner ${testResult.ok ? "ok" : "fail"}`}
                role="status"
              >
                {testResult.ok ? (
                  <CheckCircle2 size={14} />
                ) : (
                  <XCircle size={14} />
                )}
                <div style={{ flex: 1, minWidth: 0 }}>
                  <div>
                    {testResult.message} ({testResult.duration_ms} ms)
                  </div>
                  {looksLikeLocalNetworkError && (
                    <div style={{ marginTop: "6px" }}>
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        onClick={() => setStep("security")}
                      >
                        <Network size={12} />
                        ステップ 2 で macOS ローカルネットワーク権限を開く
                      </button>
                    </div>
                  )}
                </div>
              </div>
            )}
          </section>
        ) : (
          <>
            <section className="form-section">
              <div className="field-label-row">
                <h2>
                  2. OS セキュリティ・アクセス権限
                  {envInfo?.os_version ? ` (macOS ${envInfo.os_version})` : ""}
                </h2>
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={() => void loadEnvironment()}
                  disabled={loadingEnv}
                >
                  {loadingEnv ? (
                    <Loader2 size={12} className="spin" />
                  ) : (
                    <RefreshCw size={12} />
                  )}
                  再確認
                </button>
              </div>

              {paneError && (
                <div className="llm-test-banner fail" role="alert">
                  <XCircle size={14} />
                  <span>{paneError}</span>
                </div>
              )}

              <div className="permission-card-list">
                <div className="permission-card">
                  <div className="permission-card-icon">
                    <Network size={16} color="var(--accent)" />
                  </div>
                  <div className="permission-card-body">
                    <div className="permission-card-title">
                      ローカルネットワーク権限
                      <span className="badge badge-info">LAN / .local 接続に必須</span>
                    </div>
                    <p className="permission-card-desc">
                      <code className="mono">*.local</code> や{" "}
                      <code className="mono">192.168.x.x</code> などのローカル LLM サーバー・SSH
                      ホストへ接続するには、macOS の「ローカルネットワーク」で Kurosh を許可する必要があります。
                    </p>
                  </div>
                  <div className="permission-card-action">
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => void handleOpenPrivacyPane("local_network")}
                    >
                      <ExternalLink size={12} />
                      設定を開く
                    </button>
                  </div>
                </div>

                <div className="permission-card">
                  <div className="permission-card-icon">
                    <Terminal size={16} color="var(--accent)" />
                  </div>
                  <div className="permission-card-body">
                    <div className="permission-card-title">
                      Terminal.app 連携（オートメーション）
                      <span className="badge badge-muted">任意</span>
                    </div>
                    <p className="permission-card-desc">
                      対話 TTY が必要なコマンドをワンクリックで Terminal.app へ引き渡す際に、初回のみ macOS のオートメーション許可が求められます。
                    </p>
                  </div>
                  <div className="permission-card-action">
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => void handleOpenPrivacyPane("automation")}
                    >
                      <ExternalLink size={12} />
                      設定を開く
                    </button>
                  </div>
                </div>

                {envInfo?.has_quarantine_xattr && (
                  <div className="permission-card warn">
                    <div className="permission-card-icon">
                      <AlertTriangle size={16} color="var(--warn)" />
                    </div>
                    <div className="permission-card-body">
                      <div className="permission-card-title">
                        Gatekeeper 検疫属性（com.apple.quarantine）を検出
                      </div>
                      <p className="permission-card-desc">
                        未公証ビルドで動作制限が出る場合は、ターミナルで以下を実行して検疫属性を解除してください：
                      </p>
                      <code className="mono" style={{ fontSize: "11.5px", display: "block", marginTop: "4px" }}>
                        {quarantineCmd}
                      </code>
                    </div>
                    <div className="permission-card-action">
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        onClick={() => void handleCopyQuarantineCmd()}
                      >
                        {copiedQuarantineCmd ? <Check size={12} /> : <Copy size={12} />}
                        {copiedQuarantineCmd ? "コピー済み" : "コピー"}
                      </button>
                    </div>
                  </div>
                )}
              </div>
            </section>

            <section className="form-section">
              <h2>ローカル環境・CLI ツール検出状況</h2>
              <div className="env-check-grid">
                <div className="env-check-item">
                  <span style={{ color: "var(--text-muted)" }}>~/.ssh/config</span>
                  <strong className="mono">
                    {envInfo?.ssh_config_exists
                      ? `検出済み (${envInfo.ssh_host_count} ホスト)`
                      : "未検出（後で追加可）"}
                  </strong>
                </div>
                <div className="env-check-item">
                  <span style={{ color: "var(--text-muted)" }}>SSH Agent</span>
                  <strong className="mono">
                    {envInfo?.ssh_agent_running ? "稼働中" : "未検出"}
                  </strong>
                </div>
              </div>

              {envInfo && envInfo.cli_tools.length > 0 && (
                <div className="cli-pill-row">
                  {envInfo.cli_tools.map((tool) => (
                    <span
                      key={tool.name}
                      className={`cli-pill ${tool.available ? "ok" : "missing"}`}
                      title={tool.path ?? "PATH に見つかりませんでした"}
                    >
                      {tool.available ? (
                        <CheckCircle2 size={11} />
                      ) : (
                        <XCircle size={11} />
                      )}
                      <span className="mono">{tool.name}</span>
                    </span>
                  ))}
                </div>
              )}
            </section>

            <section className="form-section">
              <h2>
                <ShieldCheck
                  size={14}
                  style={{ verticalAlign: "-2px", marginRight: "6px" }}
                />
                安全ガード・自動アップデート
              </h2>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={draft.privacy?.mask_secrets ?? true}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      privacy: {
                        ...(draft.privacy ?? {
                          mask_secrets: true,
                          compact_logs: true,
                          mask_emails: false,
                        }),
                        mask_secrets: e.target.checked,
                      },
                    })
                  }
                />
                <span>
                  LLM 送信前に API キー・パスワード・秘密鍵を自動マスクする（推奨 ON）
                </span>
              </label>
              <label className="checkbox-row">
                <input
                  type="checkbox"
                  checked={draft.updates?.auto_check ?? true}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      updates: {
                        check_interval_hours:
                          draft.updates?.check_interval_hours ?? 24,
                        auto_check: e.target.checked,
                      },
                    })
                  }
                />
                <span>
                  GitHub Releases を 1 日 1 回自動確認してアップデートを通知する
                </span>
              </label>
            </section>
          </>
        )}
      </div>

      <div className="dialog-footer onboarding-footer">
        <button
          type="button"
          className="btn btn-ghost"
          onClick={() => void handleFinish(true)}
          disabled={saving}
        >
          あとで設定する
        </button>

        <div style={{ display: "flex", gap: "8px" }}>
          {step === "llm" ? (
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => setStep("security")}
            >
              次へ：OS 権限・環境確認
              <ArrowRight size={14} />
            </button>
          ) : (
            <>
              <button
                type="button"
                className="btn btn-ghost"
                onClick={() => setStep("llm")}
                disabled={saving}
              >
                <ArrowLeft size={14} />
                戻る
              </button>
              <button
                type="button"
                className="btn btn-primary"
                onClick={() => void handleFinish(false)}
                disabled={saving}
              >
                {saving ? <Loader2 size={14} className="spin" /> : <Check size={14} />}
                {saving ? "保存中..." : "設定を保存して始める"}
              </button>
            </>
          )}
        </div>
      </div>
    </dialog>
  );
}
