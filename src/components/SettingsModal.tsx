import { useEffect, useMemo, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ArrowUpCircle,
  Check,
  CheckCircle2,
  Copy,
  ExternalLink,
  Eye,
  EyeOff,
  FolderGit2,
  FolderOpen,
  FolderPlus,
  GitBranch,
  Loader2,
  PlugZap,
  RefreshCw,
  RotateCcw,
  Save,
  Sparkles,
  X,
  XCircle,
} from "lucide-react";
import { api } from "../api";
import { inferProvider, LLM_PRESETS as PRESETS } from "../llmPresets";
import type {
  AppInfo,
  KuroshConfig,
  LlmTestResult,
  UpdateCheckResult,
  WorkspaceStatus,
} from "../types";

interface SettingsModalProps {
  open: boolean;
  config: KuroshConfig;
  appInfo: AppInfo | null;
  workspaceStatus?: WorkspaceStatus | null;
  updateInfo?: UpdateCheckResult | null;
  onUpdateInfoChange?: (info: UpdateCheckResult) => void;
  onOpenOnboarding?: () => void;
  onClose: () => void;
  onSave: (updated: KuroshConfig) => Promise<void>;
}

export function SettingsModal({
  open,
  config,
  appInfo,
  workspaceStatus,
  updateInfo,
  onUpdateInfoChange,
  onOpenOnboarding,
  onClose,
  onSave,
}: SettingsModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [draft, setDraft] = useState<KuroshConfig>(config);
  const [whitelistText, setWhitelistText] = useState(
    config.safety.readonly_whitelist.join("\n")
  );
  const [showKey, setShowKey] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updateCheckError, setUpdateCheckError] = useState<string | null>(null);
  const [localUpdateInfo, setLocalUpdateInfo] =
    useState<UpdateCheckResult | null>(updateInfo ?? null);
  const [copiedBrew, setCopiedBrew] = useState(false);

  useEffect(() => {
    setLocalUpdateInfo(updateInfo ?? null);
  }, [updateInfo]);

  const [fetchedModels, setFetchedModels] = useState<string[]>([]);
  const [modelFilter, setModelFilter] = useState("");
  const [fetchingModels, setFetchingModels] = useState(false);
  const [modelFetchError, setModelFetchError] = useState<string | null>(null);

  const [testingLlm, setTestingLlm] = useState(false);
  const [testResult, setTestResult] = useState<LlmTestResult | null>(null);

  const [wsPreview, setWsPreview] = useState<WorkspaceStatus | null>(
    workspaceStatus ?? null
  );
  const [wsBusy, setWsBusy] = useState(false);
  const [wsNotice, setWsNotice] = useState<{
    tone: "ok" | "fail";
    text: string;
  } | null>(null);
  const [showDirtyFiles, setShowDirtyFiles] = useState(false);

  useEffect(() => {
    setDraft({
      ...config,
      llm: {
        ...config.llm,
        provider: inferProvider(config.llm),
      },
      workspace: {
        path: config.workspace?.path ?? "",
      },
    });
    setWhitelistText(config.safety.readonly_whitelist.join("\n"));
    if (open) {
      setError(null);
      setModelFetchError(null);
      setTestResult(null);
      setWsNotice(null);
      setShowDirtyFiles(false);
      setWsPreview(workspaceStatus ?? null);
    }
  }, [config, open, workspaceStatus]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;

    if (open && !dialog.open) {
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  // Fallback light-dismiss for Safari / WKWebView without native `closedby`
  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog || "closedBy" in HTMLDialogElement.prototype) return;

    const isOutside = (e: PointerEvent) => {
      const r = dialog.getBoundingClientRect();
      return (
        e.clientX < r.left ||
        e.clientX > r.right ||
        e.clientY < r.top ||
        e.clientY > r.bottom
      );
    };

    let pressedOutside = false;
    const onPointerDown = (e: PointerEvent) => {
      pressedOutside = isOutside(e);
    };
    const onPointerUp = (e: PointerEvent) => {
      if (pressedOutside && isOutside(e)) {
        dialog.close();
      }
      pressedOutside = false;
    };

    dialog.addEventListener("pointerdown", onPointerDown);
    dialog.addEventListener("pointerup", onPointerUp);
    return () => {
      dialog.removeEventListener("pointerdown", onPointerDown);
      dialog.removeEventListener("pointerup", onPointerUp);
    };
  }, []);

  const activeProvider = inferProvider(draft.llm);
  const activePreset =
    PRESETS.find((p) => p.provider === activeProvider) ?? PRESETS[PRESETS.length - 1];
  const detectedEnvKeys = useMemo(() => {
    const keys = new Set(appInfo?.detected_env_keys ?? []);
    if (appInfo?.has_env_openai_key) keys.add("OPENAI_API_KEY");
    return keys;
  }, [appInfo]);
  const matchedEnvVar = activePreset.envVars.find((v) => detectedEnvKeys.has(v));

  const visibleModels = useMemo(() => {
    const q = modelFilter.trim().toLowerCase();
    if (!q) return fetchedModels;
    return fetchedModels.filter((m) => m.toLowerCase().includes(q));
  }, [fetchedModels, modelFilter]);

  const handleClose = () => {
    const dialog = dialogRef.current;
    if (dialog) {
      dialog.returnValue = "";
    }
    setError(null);
    onClose();
  };

  const handleFetchModels = async () => {
    setFetchingModels(true);
    setModelFetchError(null);
    setModelFilter("");
    try {
      const list = await api.fetchLlmModels(
        activeProvider,
        draft.llm.base_url,
        draft.llm.api_key
      );
      setFetchedModels(list);
      if (list.length === 0) {
        setModelFetchError("エンドポイントからモデルが返されませんでした。");
      } else if (!list.includes(draft.llm.model) && list.length > 0 && !draft.llm.model.trim()) {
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

  const handleCheckUpdateNow = async () => {
    setCheckingUpdate(true);
    setUpdateCheckError(null);
    try {
      const res = await api.checkForUpdates(true);
      setLocalUpdateInfo(res);
      onUpdateInfoChange?.(res);
    } catch (err) {
      setUpdateCheckError(String(err));
    } finally {
      setCheckingUpdate(false);
    }
  };

  const handleOpenRelease = async (url: string) => {
    try {
      await openUrl(url);
    } catch {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  };

  const handleCopyBrewUpgrade = async () => {
    try {
      await navigator.clipboard.writeText("brew upgrade --cask kurosh");
      setCopiedBrew(true);
      window.setTimeout(() => setCopiedBrew(false), 2000);
    } catch {
      // Ignore clipboard errors
    }
  };

  const handleInspectWorkspace = async (rawPath?: string) => {
    setWsBusy(true);
    setWsNotice(null);
    try {
      const targetPath = (rawPath ?? draft.workspace?.path ?? "").trim();
      const st = await api.inspectWorkspacePath(targetPath || null);
      setWsPreview(st);
    } catch (err) {
      setWsNotice({ tone: "fail", text: String(err) });
    } finally {
      setWsBusy(false);
    }
  };

  const handlePickWorkspaceDir = async () => {
    setWsBusy(true);
    setWsNotice(null);
    try {
      const picked = await api.pickWorkspaceDirectory();
      if (picked) {
        setDraft((prev) => ({
          ...prev,
          workspace: { path: picked },
        }));
        const st = await api.inspectWorkspacePath(picked);
        setWsPreview(st);
      }
    } catch (err) {
      setWsNotice({ tone: "fail", text: String(err) });
    } finally {
      setWsBusy(false);
    }
  };

  const handleInitWorkspace = async () => {
    const targetPath = (draft.workspace?.path ?? "").trim();
    if (!targetPath) {
      setWsNotice({
        tone: "fail",
        text: "初期化するディレクトリパスを入力するか「フォルダ選択」で指定してください。",
      });
      return;
    }
    setWsBusy(true);
    setWsNotice(null);
    try {
      const st = await api.initWorkspaceDirectory(targetPath);
      setWsPreview(st);
      setWsNotice({
        tone: "ok",
        text: "targets/・playbooks/・workspace.yaml を作成しました。「設定を保存」で切り替わります。",
      });
    } catch (err) {
      setWsNotice({ tone: "fail", text: String(err) });
    } finally {
      setWsBusy(false);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaving(true);
    setError(null);
    try {
      const parsedWhitelist = whitelistText
        .split("\n")
        .map((line) => line.trim())
        .filter(Boolean);

      const cleanWsPath = (draft.workspace?.path ?? "").trim();

      await onSave({
        ...draft,
        onboarding_completed: true,
        workspace: {
          path: cleanWsPath || null,
        },
        safety: {
          ...draft.safety,
          readonly_whitelist: parsedWhitelist,
        },
      });
      dialogRef.current?.close();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  return (
    <dialog
      ref={dialogRef}
      className="kurosh-dialog"
      aria-labelledby="settings-dialog-title"
      onClose={handleClose}
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="dialog-header">
        <div>
          <h1 id="settings-dialog-title">Kurosh 設定</h1>
          {appInfo && (
            <div className="mono" style={{ fontSize: "11px", color: "var(--text-muted)" }}>
              {appInfo.app_version ? `v${appInfo.app_version} · ` : ""}
              {appInfo.config_path}
            </div>
          )}
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
          {onOpenOnboarding && (
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => {
                dialogRef.current?.close();
                onOpenOnboarding();
              }}
            >
              <Sparkles size={13} />
              初期セットアップガイド
            </button>
          )}
          <button
            type="button"
            className="icon-btn"
            onClick={() => dialogRef.current?.close()}
            aria-label="設定を閉じる"
          >
            <X size={16} />
          </button>
        </div>
      </div>

      <form onSubmit={handleSubmit} style={{ display: "contents" }}>
        <div className="dialog-body">
          {error && <div className="msg-notice error">{error}</div>}

          <section className="form-section">
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "8px", flexWrap: "wrap" }}>
              <h2>LLM プロバイダ設定</h2>
              <span className="mono" style={{ fontSize: "11px", color: "var(--text-muted)" }}>
                {activePreset.protocolLabel}
              </span>
            </div>
            <div className="preset-row">
              {PRESETS.map((p) => {
                const isActive = p.provider === activeProvider;
                return (
                  <button
                    key={p.provider}
                    type="button"
                    className={`btn btn-ghost btn-sm preset-pill ${isActive ? "active" : ""}`}
                    aria-pressed={isActive}
                    onClick={() => {
                      setDraft((prev) => ({
                        ...prev,
                        llm: {
                          ...prev.llm,
                          provider: p.provider,
                          base_url:
                            p.provider === "custom" && prev.llm.base_url.trim()
                              ? prev.llm.base_url
                              : p.base_url,
                          model:
                            p.provider === "custom" && prev.llm.model.trim()
                              ? prev.llm.model
                              : p.model,
                        },
                      }));
                      setFetchedModels([]);
                      setModelFetchError(null);
                      setTestResult(null);
                    }}
                  >
                    {p.label}
                  </button>
                );
              })}
            </div>

            <div className="field-grid">
              <div className="field full">
                <label htmlFor="cfg-base-url">Base URL</label>
                <input
                  id="cfg-base-url"
                  type="text"
                  className="mono"
                  value={draft.llm.base_url}
                  onChange={(e) => {
                    setDraft({
                      ...draft,
                      llm: { ...draft.llm, base_url: e.target.value },
                    });
                    setTestResult(null);
                  }}
                  placeholder={activePreset.base_url}
                  required
                  autoFocus
                />
              </div>

              <div className="field full">
                <label htmlFor="cfg-api-key">
                  API Key{" "}
                  <span style={{ color: "var(--text-muted)" }}>
                    {activePreset.local
                      ? "(ローカル LLM は空欄可)"
                      : `(未入力時は環境変数 ${activePreset.envVars.join(" / ")} を参照${
                          matchedEnvVar ? ` — ${matchedEnvVar} 検出済み` : ""
                        })`}
                  </span>
                </label>
                <div style={{ display: "flex", gap: "6px" }}>
                  <input
                    id="cfg-api-key"
                    type={showKey ? "text" : "password"}
                    className="mono"
                    style={{ flex: 1 }}
                    value={draft.llm.api_key}
                    onChange={(e) => {
                      setDraft({
                        ...draft,
                        llm: { ...draft.llm, api_key: e.target.value },
                      });
                      setTestResult(null);
                    }}
                    placeholder={activePreset.keyPlaceholder}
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
                <label htmlFor="cfg-model">Model</label>
                <div style={{ display: "flex", gap: "6px", flexWrap: "wrap" }}>
                  <input
                    id="cfg-model"
                    type="text"
                    className="mono"
                    style={{ flex: "1 1 220px" }}
                    value={draft.llm.model}
                    onChange={(e) => {
                      setDraft({
                        ...draft,
                        llm: { ...draft.llm, model: e.target.value },
                      });
                      setTestResult(null);
                    }}
                    placeholder={activePreset.model}
                    required
                  />
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={() => void handleFetchModels()}
                    disabled={fetchingModels || !draft.llm.base_url.trim()}
                    title="選択中のプロバイダから利用可能なモデル一覧を取得"
                  >
                    {fetchingModels ? (
                      <Loader2 size={13} className="spin" />
                    ) : (
                      <RefreshCw size={13} />
                    )}
                    モデル取得
                  </button>
                  <button
                    type="button"
                    className="btn btn-sm"
                    onClick={() => void handleTestLlm()}
                    disabled={
                      testingLlm ||
                      !draft.llm.base_url.trim() ||
                      !draft.llm.model.trim()
                    }
                    title="現在の入力内容で LLM 疎通チェックを実行"
                  >
                    {testingLlm ? (
                      <Loader2 size={13} className="spin" />
                    ) : (
                      <PlugZap size={13} />
                    )}
                    疎通チェック
                  </button>
                </div>
              </div>

              {modelFetchError && (
                <div className="field full">
                  <div className="llm-test-banner fail">{modelFetchError}</div>
                </div>
              )}

              {fetchedModels.length > 0 && (
                <div className="field full">
                  <label htmlFor="cfg-model-picker">
                    取得したモデル一覧 ({visibleModels.length} / {fetchedModels.length} 件)
                  </label>
                  <div style={{ display: "flex", gap: "6px", flexWrap: "wrap" }}>
                    {fetchedModels.length > 12 && (
                      <input
                        type="text"
                        value={modelFilter}
                        onChange={(e) => setModelFilter(e.target.value)}
                        placeholder="モデル名を絞り込み..."
                        style={{ flex: "0 1 180px" }}
                        aria-label="取得したモデル一覧を絞り込み"
                      />
                    )}
                    <select
                      id="cfg-model-picker"
                      className="mono"
                      style={{ flex: "1 1 260px" }}
                      value={
                        visibleModels.includes(draft.llm.model)
                          ? draft.llm.model
                          : ""
                      }
                      onChange={(e) => {
                        if (!e.target.value) return;
                        setDraft({
                          ...draft,
                          llm: { ...draft.llm, model: e.target.value },
                        });
                        setTestResult(null);
                      }}
                    >
                      <option value="">— 取得したモデルから選択 —</option>
                      {visibleModels.map((m) => (
                        <option key={m} value={m}>
                          {m}
                        </option>
                      ))}
                    </select>
                  </div>
                </div>
              )}

              {testResult && (
                <div className="field full">
                  <div
                    className={`llm-test-banner ${testResult.ok ? "ok" : "fail"}`}
                    role="status"
                  >
                    <div style={{ display: "flex", alignItems: "center", gap: "6px", fontWeight: 600 }}>
                      {testResult.ok ? (
                        <CheckCircle2 size={14} />
                      ) : (
                        <XCircle size={14} />
                      )}
                      <span>
                        {testResult.message} ({testResult.duration_ms} ms)
                      </span>
                    </div>
                    {testResult.reply_preview && (
                      <div className="mono" style={{ opacity: 0.9 }}>
                        応答プレビュー: {testResult.reply_preview}
                      </div>
                    )}
                  </div>
                </div>
              )}

              <div className="field">
                <label htmlFor="cfg-max-steps">最大自律ステップ数</label>
                <input
                  id="cfg-max-steps"
                  type="number"
                  min={1}
                  max={20}
                  value={draft.llm.max_steps}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      llm: {
                        ...draft.llm,
                        max_steps: Math.max(1, Number(e.target.value) || 6),
                      },
                    })
                  }
                />
              </div>

              <div className="field">
                <label htmlFor="cfg-temp">Temperature</label>
                <input
                  id="cfg-temp"
                  type="number"
                  min={0}
                  max={2}
                  step={0.1}
                  value={draft.llm.temperature}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      llm: {
                        ...draft.llm,
                        temperature: Number(e.target.value) || 0,
                      },
                    })
                  }
                />
              </div>
            </div>
          </section>

          <section className="form-section">
            <div style={{ display: "flex", alignItems: "center", justifyContent: "space-between", gap: "8px", flexWrap: "wrap" }}>
              <h2 style={{ display: "flex", alignItems: "center", gap: "6px" }}>
                <FolderGit2 size={15} color="var(--accent)" />
                チーム共有ワークスペース (Git 管理)
              </h2>
              {wsPreview?.is_shared_workspace && (
                <span className="badge badge-safe">共有モード</span>
              )}
            </div>
            <p style={{ margin: 0, fontSize: "12px", color: "var(--text-secondary)", lineHeight: 1.55 }}>
              チームで Git 管理しているディレクトリを指定すると、<code className="mono">targets/</code>・
              <code className="mono">playbooks/</code>・<code className="mono">workspace.yaml</code>{" "}
              をそこから読み書きします。API Key・監査ログ・個人オーバーライド（
              <code className="mono">local-overrides.yaml</code>）は常に{" "}
              <code className="mono">~/.kurosh/</code> にローカル保存されます。
            </p>

            <div className="field-grid">
              <div className="field full">
                <label htmlFor="cfg-workspace-path">
                  共有ワークスペースパス（空欄でデフォルト <code className="mono">~/.kurosh</code>）
                </label>
                <div style={{ display: "flex", gap: "6px", flexWrap: "wrap" }}>
                  <input
                    id="cfg-workspace-path"
                    type="text"
                    className="mono"
                    style={{ flex: "1 1 260px" }}
                    value={draft.workspace?.path ?? ""}
                    onChange={(e) => {
                      setDraft({
                        ...draft,
                        workspace: { path: e.target.value },
                      });
                      setWsNotice(null);
                    }}
                    placeholder="例: ~/src/team-infra-ops"
                  />
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={() => void handlePickWorkspaceDir()}
                    disabled={wsBusy}
                  >
                    <FolderOpen size={13} />
                    フォルダ選択
                  </button>
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={() => void handleInspectWorkspace()}
                    disabled={wsBusy}
                  >
                    {wsBusy ? (
                      <Loader2 size={13} className="spin" />
                    ) : (
                      <RefreshCw size={13} />
                    )}
                    状態確認
                  </button>
                  {(draft.workspace?.path ?? "").trim() && (
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => {
                        setDraft({ ...draft, workspace: { path: "" } });
                        setWsNotice(null);
                        void handleInspectWorkspace("");
                      }}
                      title="デフォルト (~/.kurosh) に戻す"
                    >
                      <RotateCcw size={13} />
                      戻す
                    </button>
                  )}
                </div>
              </div>
            </div>

            {wsNotice && (
              <div className={`llm-test-banner ${wsNotice.tone}`}>
                {wsNotice.text}
              </div>
            )}

            {wsPreview && (
              <div className="workspace-status-card">
                <div className="workspace-status-top">
                  <div style={{ display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" }}>
                    <strong className="mono" style={{ fontSize: "12px" }}>
                      {wsPreview.resolved_path}
                    </strong>
                    {wsPreview.exists ? (
                      <span className="badge badge-safe">存在</span>
                    ) : (
                      <span className="badge badge-warn">未作成</span>
                    )}
                    {wsPreview.is_git_repo && (
                      <span className="badge badge-human">
                        <GitBranch size={11} />
                        {wsPreview.git_branch || "git"}
                      </span>
                    )}
                    {wsPreview.is_git_repo && wsPreview.git_dirty_count > 0 && (
                      <button
                        type="button"
                        className="badge badge-warn"
                        style={{ cursor: "pointer" }}
                        onClick={() => setShowDirtyFiles((v) => !v)}
                        title="クリックして未コミットの変更ファイルを表示"
                      >
                        未コミット {wsPreview.git_dirty_count} 件
                      </button>
                    )}
                    {wsPreview.extra_readonly_count > 0 && (
                      <span className="badge badge-muted">
                        共有 Read-only +{wsPreview.extra_readonly_count}
                      </span>
                    )}
                  </div>

                  <div style={{ display: "flex", gap: "6px" }}>
                    {(draft.workspace?.path ?? "").trim() && (
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        onClick={() => void handleInitWorkspace()}
                        disabled={wsBusy}
                        title="targets/・playbooks/・workspace.yaml を作成"
                      >
                        <FolderPlus size={12} />
                        雛形を初期化
                      </button>
                    )}
                    {wsPreview.exists && (
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        onClick={() =>
                          void api.revealInFileManager(wsPreview.resolved_path)
                        }
                      >
                        <FolderOpen size={12} />
                        Finder
                      </button>
                    )}
                  </div>
                </div>

                <div className="workspace-status-paths mono">
                  <div>targets: {wsPreview.targets_dir}</div>
                  <div>playbooks: {wsPreview.playbooks_dir}</div>
                  <div>個人上書き (ローカル専用): {wsPreview.overrides_path}</div>
                </div>

                {showDirtyFiles && wsPreview.git_dirty_files.length > 0 && (
                  <pre className="workspace-dirty-pre mono">
                    {wsPreview.git_dirty_files.join("\n")}
                  </pre>
                )}
              </div>
            )}
          </section>

          <section className="form-section">
            <h2>SSH / コマンド実行設定</h2>
            <div className="field-grid">
              <div className="field">
                <label htmlFor="cfg-ssh-timeout">コマンドタイムアウト (秒)</label>
                <input
                  id="cfg-ssh-timeout"
                  type="number"
                  min={3}
                  max={300}
                  value={draft.ssh.timeout_secs}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      ssh: {
                        ...draft.ssh,
                        timeout_secs: Math.max(3, Number(e.target.value) || 20),
                      },
                    })
                  }
                />
              </div>

              <div className="field">
                <label htmlFor="cfg-max-chars">LLM 返却出力上限 (文字数)</label>
                <input
                  id="cfg-max-chars"
                  type="number"
                  min={1000}
                  max={100000}
                  step={1000}
                  value={draft.ssh.max_output_chars}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      ssh: {
                        ...draft.ssh,
                        max_output_chars: Math.max(
                          1000,
                          Number(e.target.value) || 12000
                        ),
                      },
                    })
                  }
                />
              </div>
            </div>
          </section>

          <section className="form-section">
            <h2>Web 記事・ドキュメント取得</h2>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={draft.web?.enabled ?? true}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    web: {
                      ...(draft.web ?? { enabled: true, timeout_secs: 15, max_chars: 8000 }),
                      enabled: e.target.checked,
                    },
                  })
                }
              />
              <span>
                プロンプト内の URL や Runbook リンクから Web 記事本文を自動取得する（クラウドメタデータ IP 等の SSRF は常時ブロック）
              </span>
            </label>
            <div className="field-grid">
              <div className="field">
                <label htmlFor="cfg-web-timeout">取得タイムアウト (秒)</label>
                <input
                  id="cfg-web-timeout"
                  type="number"
                  min={3}
                  max={60}
                  value={draft.web?.timeout_secs ?? 15}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      web: {
                        ...(draft.web ?? { enabled: true, timeout_secs: 15, max_chars: 8000 }),
                        timeout_secs: Math.max(3, Number(e.target.value) || 15),
                      },
                    })
                  }
                />
              </div>
              <div className="field">
                <label htmlFor="cfg-web-chars">1 ページあたり最大文字数</label>
                <input
                  id="cfg-web-chars"
                  type="number"
                  min={1000}
                  max={50000}
                  step={1000}
                  value={draft.web?.max_chars ?? 8000}
                  onChange={(e) =>
                    setDraft({
                      ...draft,
                      web: {
                        ...(draft.web ?? { enabled: true, timeout_secs: 15, max_chars: 8000 }),
                        max_chars: Math.max(1000, Number(e.target.value) || 8000),
                      },
                    })
                  }
                />
              </div>
            </div>
          </section>

          <section className="form-section">
            <h2>ログ前処理・プライバシー・Preflight 検証</h2>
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
                LLM 送信前に API キー・Bearer トークン・DB パスワード・秘密鍵を自動マスクする（推奨 ON）
              </span>
            </label>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={draft.privacy?.compact_logs ?? true}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    privacy: {
                      ...(draft.privacy ?? {
                        mask_secrets: true,
                        compact_logs: true,
                        mask_emails: false,
                      }),
                      compact_logs: e.target.checked,
                    },
                  })
                }
              />
              <span>
                重複ログの回数集約（<code className="mono">[×N]</code>）およびスタックトレース折りたたみを有効にする
              </span>
            </label>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={draft.privacy?.mask_emails ?? false}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    privacy: {
                      ...(draft.privacy ?? {
                        mask_secrets: true,
                        compact_logs: true,
                        mask_emails: false,
                      }),
                      mask_emails: e.target.checked,
                    },
                  })
                }
              />
              <span>ログ内のメールアドレスも自動マスクする</span>
            </label>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={draft.safety.auto_snapshot_on_write ?? true}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    safety: {
                      ...draft.safety,
                      auto_snapshot_on_write: e.target.checked,
                    },
                  })
                }
              />
              <span>
                Write コマンド承認実行時に Preflight / Postflight スナップショットを自動取得して実測 Diff を表示する
              </span>
            </label>
          </section>

          <section className="form-section">
            <h2>安全ガード・Read-only ホワイトリスト (SSH)</h2>
            <label className="checkbox-row">
              <input
                type="checkbox"
                checked={draft.safety.allow_sudo_readonly}
                onChange={(e) =>
                  setDraft({
                    ...draft,
                    safety: {
                      ...draft.safety,
                      allow_sudo_readonly: e.target.checked,
                    },
                  })
                }
              />
              <span>
                ホワイトリスト合致コマンドに限り <code className="mono">sudo</code>{" "}
                付き Read-only 自動実行を許可する（デフォルト OFF 推奨）
              </span>
            </label>

            <div className="field">
              <label htmlFor="cfg-whitelist">
                許可する Read-only コマンドプレフィックス（1行に1エントリ）
              </label>
              <textarea
                id="cfg-whitelist"
                className="mono"
                rows={7}
                value={whitelistText}
                onChange={(e) => setWhitelistText(e.target.value)}
                spellCheck={false}
              />
            </div>
          </section>

          <section className="form-section">
            <h2>アップデート確認</h2>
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
                GitHub Releases を 1 日 1 回自動確認して新しいバージョンを通知する
              </span>
            </label>

            <div className="update-status-card">
              <div className="update-status-meta">
                <div>
                  <span style={{ color: "var(--text-muted)" }}>現在のバージョン: </span>
                  <strong className="mono">
                    v{localUpdateInfo?.current_version ?? appInfo?.app_version ?? "-"}
                  </strong>
                  {localUpdateInfo?.last_checked_at && (
                    <span
                      className="mono"
                      style={{
                        marginLeft: "10px",
                        fontSize: "11px",
                        color: "var(--text-muted)",
                      }}
                    >
                      最終確認:{" "}
                      {new Date(localUpdateInfo.last_checked_at).toLocaleString("ja-JP", {
                        month: "2-digit",
                        day: "2-digit",
                        hour: "2-digit",
                        minute: "2-digit",
                      })}
                    </span>
                  )}
                </div>

                {updateCheckError ? (
                  <div style={{ color: "var(--danger)", fontSize: "12px", marginTop: "4px" }}>
                    {updateCheckError}
                  </div>
                ) : localUpdateInfo?.update_available ? (
                  <div
                    style={{
                      color: "var(--accent)",
                      fontSize: "12.5px",
                      marginTop: "4px",
                      display: "flex",
                      alignItems: "center",
                      gap: "6px",
                    }}
                  >
                    <ArrowUpCircle size={14} />
                    <span>
                      新しいバージョン{" "}
                      <strong className="mono">
                        {localUpdateInfo.latest_tag ||
                          `v${localUpdateInfo.latest_version}`}
                      </strong>{" "}
                      が公開されています
                    </span>
                  </div>
                ) : localUpdateInfo?.last_checked_at ? (
                  <div
                    style={{
                      color: "var(--safe)",
                      fontSize: "12px",
                      marginTop: "4px",
                      display: "flex",
                      alignItems: "center",
                      gap: "6px",
                    }}
                  >
                    <CheckCircle2 size={13} />
                    <span>最新バージョンを利用中です</span>
                  </div>
                ) : null}
              </div>

              <div className="update-status-actions">
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={() => void handleCheckUpdateNow()}
                  disabled={checkingUpdate}
                >
                  {checkingUpdate ? (
                    <Loader2 size={12} className="spin" />
                  ) : (
                    <RefreshCw size={12} />
                  )}
                  {checkingUpdate ? "確認中..." : "今すぐ確認"}
                </button>
                {localUpdateInfo?.update_available && (
                  <>
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      onClick={() =>
                        void handleOpenRelease(localUpdateInfo.release_url)
                      }
                    >
                      <ExternalLink size={12} />
                      リリースページ
                    </button>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      onClick={() => void handleCopyBrewUpgrade()}
                      title="brew upgrade --cask kurosh"
                    >
                      {copiedBrew ? <Check size={12} /> : <Copy size={12} />}
                      {copiedBrew ? "コピー済み" : "brew upgrade"}
                    </button>
                  </>
                )}
              </div>
            </div>
          </section>
        </div>

        <div className="dialog-footer">
          <button
            type="button"
            className="btn btn-ghost"
            onClick={() => dialogRef.current?.close()}
          >
            キャンセル
          </button>
          <button type="submit" className="btn btn-primary" disabled={saving}>
            <Save size={14} />
            {saving ? "保存中..." : "設定を保存"}
          </button>
        </div>
      </form>
    </dialog>
  );
}
