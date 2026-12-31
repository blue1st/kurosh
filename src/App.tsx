import {
  useCallback,
  useEffect,
  useMemo,
  useState,
  useSyncExternalStore,
} from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import {
  ArrowUpCircle,
  Check,
  Copy,
  ExternalLink,
  FileText,
  Folder,
  Loader2,
  MessageSquare,
  MessageSquarePlus,
  PlugZap,
  Plus,
  ScrollText,
  Server,
  SlidersHorizontal,
  UserCog,
} from "lucide-react";
import { api } from "./api";
import { AuditLogViewer } from "./components/AuditLogViewer";
import { ConfirmDialog } from "./components/ConfirmDialog";
import { OnboardingModal } from "./components/OnboardingModal";
import { PlaybooksModal } from "./components/PlaybooksModal";
import { SessionWorkspace } from "./components/SessionWorkspace";
import { SettingsModal } from "./components/SettingsModal";
import { TargetConfigPanel } from "./components/TargetConfigPanel";
import { TargetModal } from "./components/TargetModal";
import { TargetSidebar } from "./components/TargetSidebar";
import { sessionKeyOf, sessionRunner } from "./sessionRunner";
import { formatTargetAccess, TARGET_KIND_META } from "./targetKinds";
import type {
  AppInfo,
  ConnectionTestResult,
  KuroshConfig,
  SessionRunStatus,
  SessionSummary,
  TargetRecord,
  UpdateCheckResult,
  WorkspaceStatus,
} from "./types";

const HOMEBREW_UPGRADE_CMD = "brew upgrade --cask kurosh";
const UPDATE_POLL_INTERVAL_MS = 60 * 60 * 1000; // Re-evaluate 24h cooldown hourly while app stays open

type ActiveTab = "session" | "config" | "logs";

export function App() {
  const [appInfo, setAppInfo] = useState<AppInfo | null>(null);
  const [config, setConfig] = useState<KuroshConfig | null>(null);
  const [workspaceStatus, setWorkspaceStatus] =
    useState<WorkspaceStatus | null>(null);
  const [targets, setTargets] = useState<TargetRecord[]>([]);
  const [allSessions, setAllSessions] = useState<SessionSummary[]>([]);

  const [selectedTargetId, setSelectedTargetId] = useState<string | null>(null);
  const [selectedSessionId, setSelectedSessionId] = useState<string | null>(null);
  const [activeTab, setActiveTab] = useState<ActiveTab>("session");

  const [loadingData, setLoadingData] = useState(false);
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [onboardingOpen, setOnboardingOpen] = useState(false);
  const [playbooksOpen, setPlaybooksOpen] = useState(false);
  const [targetModalState, setTargetModalState] = useState<{
    open: boolean;
    editing: TargetRecord | null;
  }>({ open: false, editing: null });
  const [archiveConfirm, setArchiveConfirm] = useState<{
    targetId: string;
    targetName: string;
    sessionId: string;
    sessionTitle: string;
    isBusy: boolean;
  } | null>(null);
  const [archiving, setArchiving] = useState(false);

  const runnerVersion = useSyncExternalStore(
    sessionRunner.subscribe,
    sessionRunner.getVersion
  );

  const [testingConn, setTestingConn] = useState(false);
  const [connResult, setConnResult] = useState<{
    targetId: string;
    result: ConnectionTestResult;
  } | null>(null);
  const [bootError, setBootError] = useState<string | null>(null);
  const [updateInfo, setUpdateInfo] = useState<UpdateCheckResult | null>(null);
  const [updateBannerClosed, setUpdateBannerClosed] = useState(false);
  const [copiedUpgradeCmd, setCopiedUpgradeCmd] = useState(false);

  const sessionsByTarget = useMemo(() => {
    const grouped: Record<string, SessionSummary[]> = {};
    for (const s of allSessions) {
      if (!grouped[s.target_id]) grouped[s.target_id] = [];
      grouped[s.target_id].push(s);
    }
    return grouped;
  }, [allSessions]);

  const refreshSessions = useCallback(async () => {
    try {
      const list = await api.listSessions();
      setAllSessions(list);
      return list;
    } catch (e) {
      setBootError(String(e));
      return [];
    }
  }, []);

  useEffect(() => {
    sessionRunner.setSessionsMutatedCallback(() => {
      void refreshSessions();
    });
    return () => sessionRunner.setSessionsMutatedCallback(null);
  }, [refreshSessions]);

  const { sessionStatuses, unreadSessions } = useMemo(() => {
    void runnerVersion;
    const statuses: Record<string, SessionRunStatus> = {};
    const unread: Record<string, boolean> = {};
    for (const [k, st] of sessionRunner.getAllStates()) {
      statuses[k] = st.runStatus;
      if (st.hasUnread) {
        unread[k] = true;
      }
    }
    return { sessionStatuses: statuses, unreadSessions: unread };
  }, [runnerVersion]);

  const currentViewedSessionKey =
    activeTab === "session" && selectedTargetId && selectedSessionId
      ? sessionKeyOf(selectedTargetId, selectedSessionId)
      : null;

  useEffect(() => {
    const syncActiveView = () => {
      sessionRunner.setActiveView(
        document.hidden ? null : currentViewedSessionKey
      );
    };
    syncActiveView();
    document.addEventListener("visibilitychange", syncActiveView);
    window.addEventListener("focus", syncActiveView);
    return () => {
      document.removeEventListener("visibilitychange", syncActiveView);
      window.removeEventListener("focus", syncActiveView);
    };
  }, [currentViewedSessionKey]);

  const ensureRuntimeLoaded = useCallback(
    async (targetId: string, sessionId: string) => {
      await sessionRunner.ensureLoaded(targetId, sessionId);
    },
    []
  );

  const loadWorkspaceData = useCallback(
    async (preferredTargetId?: string) => {
      setLoadingData(true);
      try {
        const [targetList, sessionList, wsStatus] = await Promise.all([
          api.listTargets(),
          api.listSessions(),
          api.getWorkspaceStatus().catch(() => null),
        ]);
        setTargets(targetList);
        setAllSessions(sessionList);
        if (wsStatus) setWorkspaceStatus(wsStatus);

        const nextTargetId =
          preferredTargetId &&
          targetList.some((t) => t.id === preferredTargetId)
            ? preferredTargetId
            : selectedTargetId &&
                targetList.some((t) => t.id === selectedTargetId)
              ? selectedTargetId
              : targetList[0]?.id ?? null;

        setSelectedTargetId(nextTargetId);
        if (nextTargetId) {
          const targetSessions = sessionList.filter(
            (s) => s.target_id === nextTargetId
          );
          const keepCurrent =
            selectedSessionId &&
            targetSessions.some((s) => s.session_id === selectedSessionId);
          if (!keepCurrent) {
            const pick = targetSessions[0]?.session_id ?? null;
            setSelectedSessionId(pick);
            if (pick) {
              void ensureRuntimeLoaded(nextTargetId, pick);
            }
          }
        }
      } catch (e) {
        setBootError(String(e));
      } finally {
        setLoadingData(false);
      }
    },
    [selectedTargetId, selectedSessionId, ensureRuntimeLoaded]
  );

  const runUpdateCheck = useCallback(async (force = false) => {
    try {
      const res = await api.checkForUpdates(force);
      setUpdateInfo(res);
      if (force && res.update_available) {
        setUpdateBannerClosed(false);
      }
    } catch {
      // Background auto-check failures (e.g. offline) stay silent.
    }
  }, []);

  useEffect(() => {
    Promise.all([api.getAppInfo(), api.getConfig()])
      .then(([info, cfg]) => {
        setAppInfo(info);
        setConfig(cfg);
        if (cfg.onboarding_completed === false) {
          setOnboardingOpen(true);
        }
      })
      .catch((e) => setBootError(String(e)));

    void loadWorkspaceData();
    void runUpdateCheck(false);

    const timer = window.setInterval(() => {
      void runUpdateCheck(false);
    }, UPDATE_POLL_INTERVAL_MS);

    const handleVisibility = () => {
      if (document.visibilityState === "visible") {
        void runUpdateCheck(false);
        void loadWorkspaceData();
      }
    };
    document.addEventListener("visibilitychange", handleVisibility);

    return () => {
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", handleVisibility);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const handleOpenReleaseUrl = async (url: string) => {
    try {
      await openUrl(url);
    } catch {
      window.open(url, "_blank", "noopener,noreferrer");
    }
  };

  const handleCopyUpgradeCmd = async () => {
    try {
      await navigator.clipboard.writeText(HOMEBREW_UPGRADE_CMD);
      setCopiedUpgradeCmd(true);
      window.setTimeout(() => setCopiedUpgradeCmd(false), 2000);
    } catch {
      // Ignore clipboard permission errors
    }
  };

  const handleDismissUpdate = async () => {
    const version = updateInfo?.latest_version;
    setUpdateBannerClosed(true);
    if (!version) return;
    try {
      await api.dismissUpdateVersion(version);
      setUpdateInfo((prev) => (prev ? { ...prev, dismissed: true } : prev));
    } catch {
      // Non-fatal
    }
  };

  const selectedTarget =
    targets.find((t) => t.id === selectedTargetId) ?? null;

  const selectedSessionMeta =
    selectedTarget && selectedSessionId
      ? (sessionsByTarget[selectedTarget.id] ?? []).find(
          (s) => s.session_id === selectedSessionId
        ) ?? null
      : null;

  const handleNewSession = async (targetId: string) => {
    try {
      const created = await api.createSession(targetId);
      sessionRunner.initFreshSession(targetId, created.session_id);
      await refreshSessions();
      setSelectedTargetId(targetId);
      setSelectedSessionId(created.session_id);
      setActiveTab("session");
      setConnResult(null);
    } catch (e) {
      setBootError(String(e));
    }
  };

  const handleSelectTarget = (targetId: string) => {
    setSelectedTargetId(targetId);
    setConnResult(null);
    const list = sessionsByTarget[targetId] ?? [];
    if (list.length > 0) {
      const latest = list.find((s) => !s.archived) ?? list[0];
      setSelectedSessionId(latest.session_id);
      void ensureRuntimeLoaded(targetId, latest.session_id);
    } else {
      setSelectedSessionId(null);
    }
  };

  const handleRequestArchiveSession = (targetId: string, sessionId: string) => {
    const t = targets.find((x) => x.id === targetId);
    const s = (sessionsByTarget[targetId] ?? []).find(
      (x) => x.session_id === sessionId
    );
    const st = sessionStatuses[sessionKeyOf(targetId, sessionId)] ?? "idle";
    setArchiveConfirm({
      targetId,
      targetName: t?.display_name ?? targetId,
      sessionId,
      sessionTitle: s?.title ?? sessionId,
      isBusy: st === "running" || st === "waiting_approval",
    });
  };

  const handleConfirmArchiveSession = async () => {
    if (!archiveConfirm || archiving) return;
    setArchiving(true);
    try {
      const { targetId, sessionId } = archiveConfirm;
      const sKey = sessionKeyOf(targetId, sessionId);
      sessionRunner.stopSession(sKey);
      sessionRunner.markRead(sKey);
      await api.archiveSession(targetId, sessionId);
      await refreshSessions();
      setArchiveConfirm(null);
    } catch (e) {
      setBootError(String(e));
    } finally {
      setArchiving(false);
    }
  };

  const handleUnarchiveSession = async (targetId: string, sessionId: string) => {
    try {
      await api.unarchiveSession(targetId, sessionId);
      await refreshSessions();
    } catch (e) {
      setBootError(String(e));
    }
  };

  const handleSelectSession = (targetId: string, sessionId: string) => {
    setSelectedTargetId(targetId);
    setSelectedSessionId(sessionId);
    setActiveTab("session");
    setConnResult(null);
    void ensureRuntimeLoaded(targetId, sessionId);
  };

  const handleDeleteSession = async (targetId: string, sessionId: string) => {
    try {
      sessionRunner.disposeSession(targetId, sessionId);
      await api.deleteSession(targetId, sessionId);
      const updated = await refreshSessions();
      if (selectedTargetId === targetId && selectedSessionId === sessionId) {
        const remaining = updated.filter((s) => s.target_id === targetId);
        const nextSess = remaining[0]?.session_id ?? null;
        setSelectedSessionId(nextSess);
        if (nextSess) {
          void ensureRuntimeLoaded(targetId, nextSess);
        }
      }
    } catch (e) {
      setBootError(String(e));
    }
  };

  const handleTestConnection = async () => {
    if (!selectedTarget || testingConn) return;
    setTestingConn(true);
    setConnResult(null);
    try {
      const res = await api.testTargetConnection(selectedTarget.id);
      setConnResult({ targetId: selectedTarget.id, result: res });
    } catch (e) {
      setConnResult({
        targetId: selectedTarget.id,
        result: { ok: false, message: String(e), duration_ms: 0 },
      });
    } finally {
      setTestingConn(false);
    }
  };

  const handleSaveConfig = async (updated: KuroshConfig) => {
    const prevWsPath = (config?.workspace?.path ?? "").trim();
    const nextWsPath = (updated.workspace?.path ?? "").trim();
    const saved = await api.updateConfig(updated);
    setConfig(saved);
    if (prevWsPath !== nextWsPath) {
      await loadWorkspaceData();
    } else {
      api
        .getWorkspaceStatus()
        .then(setWorkspaceStatus)
        .catch(() => {});
    }
    if (saved.updates?.auto_check === false) {
      setUpdateInfo((prev) =>
        prev ? { ...prev, update_available: false } : prev
      );
    } else if (saved.updates?.auto_check) {
      void runUpdateCheck(false);
    }
  };

  return (
    <div className="app-shell">
      <TargetSidebar
        targets={targets}
        sessionsByTarget={sessionsByTarget}
        sessionStatuses={sessionStatuses}
        unreadSessions={unreadSessions}
        selectedTargetId={selectedTargetId}
        selectedSessionId={selectedSessionId}
        config={config}
        appVersion={appInfo?.app_version ?? updateInfo?.current_version ?? null}
        updateAvailableVersion={
          updateInfo?.update_available
            ? updateInfo.latest_tag ||
              (updateInfo.latest_version ? `v${updateInfo.latest_version}` : null)
            : null
        }
        workspaceStatus={workspaceStatus}
        loading={loadingData}
        onSelectTarget={handleSelectTarget}
        onSelectSession={handleSelectSession}
        onNewSession={(tid) => void handleNewSession(tid)}
        onArchiveSession={(tid, sid) => handleRequestArchiveSession(tid, sid)}
        onDeleteSession={(tid, sid) => void handleDeleteSession(tid, sid)}
        onAddTarget={() => setTargetModalState({ open: true, editing: null })}
        onEditTarget={(t) => setTargetModalState({ open: true, editing: t })}
        onReload={() => void loadWorkspaceData()}
        onOpenPlaybooks={() => setPlaybooksOpen(true)}
        onOpenSettings={() => setSettingsOpen(true)}
      />

      <main className="main-area">
        {updateInfo &&
          updateInfo.update_available &&
          !updateInfo.dismissed &&
          !updateBannerClosed && (
            <div
              className="conn-banner update-banner"
              role="status"
              aria-live="polite"
            >
              <div className="update-banner-text">
                <ArrowUpCircle size={15} />
                <span>
                  新しいバージョン{" "}
                  <strong className="mono">
                    {updateInfo.latest_tag || `v${updateInfo.latest_version}`}
                  </strong>{" "}
                  が利用可能です（現在:{" "}
                  <span className="mono">v{updateInfo.current_version}</span>）
                </span>
              </div>
              <div className="update-banner-actions">
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  onClick={() => void handleOpenReleaseUrl(updateInfo.release_url)}
                >
                  <ExternalLink size={12} />
                  リリースページを開く
                </button>
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={() => void handleCopyUpgradeCmd()}
                  title={HOMEBREW_UPGRADE_CMD}
                >
                  {copiedUpgradeCmd ? <Check size={12} /> : <Copy size={12} />}
                  {copiedUpgradeCmd ? "コピー済み" : "brew upgrade"}
                </button>
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={() => void handleDismissUpdate()}
                >
                  この版を非表示
                </button>
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={() => setUpdateBannerClosed(true)}
                >
                  閉じる
                </button>
              </div>
            </div>
          )}

        {bootError && (
          <div className="conn-banner fail" role="alert">
            <span>{bootError}</span>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => setBootError(null)}
            >
              閉じる
            </button>
          </div>
        )}

        {!selectedTarget ? (
          <div className="empty-state">
            <Server size={36} color="var(--text-muted)" />
            <h2>ターゲットを選択または追加してください</h2>
            <p>
              SSH サーバ・Kubernetes・Cloud Run をすべて同じ <strong>Target</strong>{" "}
              として管理し、ターゲットごとに複数の調査・メンテナンスセッションを開いて切り替えられます。
            </p>
            <button
              type="button"
              className="btn btn-primary"
              onClick={() => setTargetModalState({ open: true, editing: null })}
            >
              <Plus size={15} /> 新しいターゲットを追加
            </button>
          </div>
        ) : (
          <>
            <header className="workspace-header">
              <div className="workspace-host-info">
                <div style={{ minWidth: 0 }}>
                  <div style={{ display: "flex", alignItems: "center", gap: "8px", flexWrap: "wrap" }}>
                    {(() => {
                      const m = TARGET_KIND_META[selectedTarget.kind];
                      const Icon = m.Icon;
                      return (
                        <span className={m.pillClass}>
                          <Icon size={11} /> {m.shortLabel}
                        </span>
                      );
                    })()}
                    <h1 className="workspace-host-title">
                      {selectedTarget.display_name}
                    </h1>
                    {selectedTarget.env && (
                      <span
                        className={
                          selectedTarget.env.toLowerCase() === "prod"
                            ? "env-pill env-prod"
                            : selectedTarget.env.toLowerCase() === "stg"
                              ? "env-pill env-stg"
                              : "env-pill"
                        }
                      >
                        {selectedTarget.env}
                      </span>
                    )}
                    {selectedTarget.group && (
                      <span
                        className="badge badge-muted mono"
                        title={`フォルダ: targets/${selectedTarget.group}`}
                      >
                        <Folder size={10} />
                        {selectedTarget.group}
                      </span>
                    )}
                    {selectedTarget.has_local_override && (
                      <span
                        className="badge badge-human"
                        title="このマシン向けの個人オーバーライドが適用されています (Git 非共有)"
                      >
                        <UserCog size={11} />
                        個人上書き
                      </span>
                    )}
                  </div>

                  <div className="workspace-host-sub" style={{ marginTop: "3px" }}>
                    <span className="mono">{formatTargetAccess(selectedTarget)}</span>
                    {selectedTarget.role && <span>· {selectedTarget.role}</span>}
                    {selectedTarget.playbooks.length > 0 && (
                      <span className="mono" style={{ color: "var(--text-muted)" }}>
                        · playbooks: {selectedTarget.playbooks.join(", ")}
                      </span>
                    )}
                  </div>

                  {selectedTarget.related.length > 0 && (
                    <div className="related-row" style={{ marginTop: "4px" }}>
                      <span style={{ fontSize: "11px", color: "var(--text-muted)" }}>
                        関連:
                      </span>
                      {selectedTarget.related.map((relId) => (
                        <button
                          key={relId}
                          type="button"
                          className="related-pill"
                          onClick={() => {
                            if (targets.some((t) => t.id === relId)) {
                              handleSelectTarget(relId);
                            }
                          }}
                        >
                          → {relId}
                        </button>
                      ))}
                    </div>
                  )}
                </div>
              </div>

              <div className="workspace-controls">
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={() => void handleTestConnection()}
                  disabled={testingConn}
                  title="アクセス疎通確認"
                >
                  {testingConn ? (
                    <Loader2 size={13} className="spin" />
                  ) : (
                    <PlugZap size={13} />
                  )}
                  疎通確認
                </button>

                <div className="tab-bar" role="tablist">
                  <button
                    type="button"
                    role="tab"
                    aria-selected={activeTab === "session"}
                    className={`tab-btn ${activeTab === "session" ? "active" : ""}`}
                    onClick={() => setActiveTab("session")}
                  >
                    <MessageSquare size={14} />
                    セッション
                    {activeTab !== "session" &&
                      selectedTarget &&
                      selectedSessionId &&
                      unreadSessions[
                        sessionKeyOf(selectedTarget.id, selectedSessionId)
                      ] && (
                        <span
                          className="status-dot unread"
                          title="このセッションに未確認の更新があります"
                        />
                      )}
                  </button>
                  <button
                    type="button"
                    role="tab"
                    aria-selected={activeTab === "config"}
                    className={`tab-btn ${activeTab === "config" ? "active" : ""}`}
                    onClick={() => setActiveTab("config")}
                  >
                    <FileText size={14} />
                    設定・知識
                  </button>
                  <button
                    type="button"
                    role="tab"
                    aria-selected={activeTab === "logs"}
                    className={`tab-btn ${activeTab === "logs" ? "active" : ""}`}
                    onClick={() => setActiveTab("logs")}
                  >
                    <ScrollText size={14} />
                    監査ログ
                  </button>
                </div>
              </div>
            </header>

            {connResult && connResult.targetId === selectedTarget.id && (
              <div
                className={`conn-banner ${connResult.result.ok ? "ok" : "fail"}`}
              >
                <span className="mono">
                  {connResult.result.message} ({connResult.result.duration_ms}{" "}
                  ms)
                </span>
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={() => setConnResult(null)}
                >
                  閉じる
                </button>
              </div>
            )}

            {activeTab === "session" && config && (
              selectedSessionMeta ? (
                <SessionWorkspace
                  key={sessionKeyOf(selectedTarget.id, selectedSessionMeta.session_id)}
                  target={selectedTarget}
                  sessionMeta={selectedSessionMeta}
                  config={config}
                  runtime={sessionRunner.getRuntime(
                    sessionKeyOf(selectedTarget.id, selectedSessionMeta.session_id)
                  )}
                  onRenameSession={async (newTitle) => {
                    await api.renameSession(
                      selectedTarget.id,
                      selectedSessionMeta.session_id,
                      newTitle
                    );
                    await refreshSessions();
                  }}
                  onArchiveSession={async () => {
                    handleRequestArchiveSession(
                      selectedTarget.id,
                      selectedSessionMeta.session_id
                    );
                  }}
                  onUnarchiveSession={() =>
                    handleUnarchiveSession(
                      selectedTarget.id,
                      selectedSessionMeta.session_id
                    )
                  }
                  onTargetUpdated={async (updated) => {
                    await loadWorkspaceData(updated.id);
                  }}
                />
              ) : (
                <div className="empty-state">
                  <h2>
                    <code className="mono">{selectedTarget.display_name}</code> のセッションを作成
                  </h2>
                  <p>
                    インシデント調査や定期メンテナンスごとに個別のセッションを作成し、履歴・実行ログを追跡できます。
                  </p>
                  <div style={{ display: "flex", gap: "10px", marginTop: "4px" }}>
                    <button
                      type="button"
                      className="btn btn-primary"
                      onClick={() => void handleNewSession(selectedTarget.id)}
                    >
                      <MessageSquarePlus size={15} />
                      新しいセッションを開始
                    </button>
                    <button
                      type="button"
                      className="btn btn-ghost"
                      onClick={() =>
                        setTargetModalState({ open: true, editing: selectedTarget })
                      }
                    >
                      <SlidersHorizontal size={14} />
                      ターゲット設定を編集
                    </button>
                  </div>
                </div>
              )
            )}

            {activeTab === "config" && (
              <TargetConfigPanel
                target={selectedTarget}
                workspaceStatus={workspaceStatus}
                onSaved={async (updated) => {
                  await loadWorkspaceData(updated.id);
                }}
                onOpenFullModal={() =>
                  setTargetModalState({ open: true, editing: selectedTarget })
                }
              />
            )}

            {activeTab === "logs" && (
              <AuditLogViewer
                targetId={selectedTarget.id}
                initialSessionId={selectedSessionId}
                onJumpToSession={handleSelectSession}
              />
            )}
          </>
        )}
      </main>

      <TargetModal
        open={targetModalState.open}
        editingTarget={targetModalState.editing}
        allTargets={targets}
        workspaceStatus={workspaceStatus}
        onClose={() => setTargetModalState({ open: false, editing: null })}
        onSaved={async (saved) => {
          await loadWorkspaceData(saved.id);
        }}
        onDeleted={async () => {
          await loadWorkspaceData();
        }}
        onOpenPlaybooks={() => setPlaybooksOpen(true)}
      />

      <ConfirmDialog
        open={Boolean(archiveConfirm)}
        title="セッションをアーカイブしますか？"
        subtitle={
          archiveConfirm
            ? `${archiveConfirm.targetName} / ${archiveConfirm.sessionTitle}`
            : undefined
        }
        description="アーカイブするとこのセッションは読み取り専用のログ状態になり、追加の指示やコマンド実行はできなくなります（あとから「復元」できます）。"
        warning={
          archiveConfirm?.isBusy
            ? "現在このセッションは実行中または承認待ちです。アーカイブすると進行中の処理は中断されます。"
            : null
        }
        confirmLabel={archiving ? "アーカイブ中..." : "アーカイブする"}
        danger={Boolean(archiveConfirm?.isBusy)}
        busy={archiving}
        onConfirm={handleConfirmArchiveSession}
        onCancel={() => {
          if (!archiving) setArchiveConfirm(null);
        }}
      />

      <PlaybooksModal
        open={playbooksOpen}
        workspaceStatus={workspaceStatus}
        onClose={() => setPlaybooksOpen(false)}
      />

      {config && (
        <OnboardingModal
          open={onboardingOpen}
          config={config}
          appInfo={appInfo}
          onClose={() => setOnboardingOpen(false)}
          onComplete={handleSaveConfig}
        />
      )}

      {config && (
        <SettingsModal
          open={settingsOpen}
          config={config}
          appInfo={appInfo}
          workspaceStatus={workspaceStatus}
          updateInfo={updateInfo}
          onUpdateInfoChange={(next) => {
            setUpdateInfo(next);
            if (next.update_available && !next.dismissed) {
              setUpdateBannerClosed(false);
            }
          }}
          onOpenOnboarding={() => setOnboardingOpen(true)}
          onClose={() => setSettingsOpen(false)}
          onSave={handleSaveConfig}
        />
      )}
    </div>
  );
}

export default App;
