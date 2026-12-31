import { useState } from "react";
import {
  Archive,
  BookOpen,
  ChevronDown,
  ChevronRight,
  Folder,
  FolderGit2,
  GitBranch,
  Loader2,
  MessageSquarePlus,
  Plus,
  RefreshCw,
  Search,
  Settings,
  SlidersHorizontal,
  Terminal,
  Trash2,
  UserCog,
} from "lucide-react";
import { MAX_CONCURRENT_RUNNING, sessionKeyOf } from "../sessionRunner";
import { formatTargetAccess, TARGET_KIND_META } from "../targetKinds";
import type {
  KuroshConfig,
  SessionRunStatus,
  SessionSummary,
  TargetKind,
  TargetRecord,
  WorkspaceStatus,
} from "../types";

interface TargetSidebarProps {
  targets: TargetRecord[];
  sessionsByTarget: Record<string, SessionSummary[]>;
  sessionStatuses: Record<string, SessionRunStatus>;
  unreadSessions: Record<string, boolean>;
  selectedTargetId: string | null;
  selectedSessionId: string | null;
  config: KuroshConfig | null;
  appVersion?: string | null;
  updateAvailableVersion?: string | null;
  workspaceStatus?: WorkspaceStatus | null;
  loading: boolean;
  onSelectTarget: (targetId: string) => void;
  onSelectSession: (targetId: string, sessionId: string) => void;
  onNewSession: (targetId: string) => void;
  onArchiveSession: (targetId: string, sessionId: string) => void;
  onDeleteSession: (targetId: string, sessionId: string) => void;
  onAddTarget: () => void;
  onEditTarget: (target: TargetRecord) => void;
  onReload: () => void;
  onOpenPlaybooks: () => void;
  onOpenSettings: () => void;
}

function formatSessionDate(ts: string): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return "";
  return d.toLocaleString("ja-JP", {
    month: "2-digit",
    day: "2-digit",
    hour: "2-digit",
    minute: "2-digit",
  });
}

export function TargetSidebar({
  targets,
  sessionsByTarget,
  sessionStatuses,
  unreadSessions,
  selectedTargetId,
  selectedSessionId,
  config,
  appVersion,
  updateAvailableVersion,
  workspaceStatus,
  loading,
  onSelectTarget,
  onSelectSession,
  onNewSession,
  onArchiveSession,
  onDeleteSession,
  onAddTarget,
  onEditTarget,
  onReload,
  onOpenPlaybooks,
  onOpenSettings,
}: TargetSidebarProps) {
  const [query, setQuery] = useState("");
  const [kindFilter, setKindFilter] = useState<TargetKind | "all">("all");
  const [groupFilter, setGroupFilter] = useState<string>("all");
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [archivedOpen, setArchivedOpen] = useState<Record<string, boolean>>({});

  const runningTotal = Object.values(sessionStatuses).filter(
    (s) => s === "running"
  ).length;
  const waitingTotal = Object.values(sessionStatuses).filter(
    (s) => s === "waiting_approval"
  ).length;
  const unreadTotal = Object.entries(sessionsByTarget).reduce(
    (acc, [tid, list]) =>
      acc +
      list.filter((s) => {
        if (s.archived) return false;
        const key = sessionKeyOf(tid, s.session_id);
        const st = sessionStatuses[key] ?? "idle";
        return (
          Boolean(unreadSessions[key]) &&
          st !== "running" &&
          st !== "waiting_approval"
        );
      }).length,
    0
  );

  const presentKinds = Array.from(new Set(targets.map((t) => t.kind)));
  const presentGroups = Array.from(
    new Set(targets.map((t) => t.group).filter((g): g is string => Boolean(g)))
  ).sort();

  const filtered = targets.filter((t) => {
    if (kindFilter !== "all" && t.kind !== kindFilter) return false;
    if (groupFilter !== "all" && (t.group ?? "") !== groupFilter) return false;
    const q = query.trim().toLowerCase();
    if (!q) return true;
    return (
      t.id.toLowerCase().includes(q) ||
      t.display_name.toLowerCase().includes(q) ||
      (t.group?.toLowerCase().includes(q) ?? false) ||
      (t.role?.toLowerCase().includes(q) ?? false) ||
      (t.env?.toLowerCase().includes(q) ?? false) ||
      t.services.some((s) => s.toLowerCase().includes(q)) ||
      t.tags.some((tag) => tag.toLowerCase().includes(q)) ||
      formatTargetAccess(t).toLowerCase().includes(q)
    );
  });

  const isExpanded = (targetId: string) => {
    if (collapsed[targetId] !== undefined) return !collapsed[targetId];
    return targetId === selectedTargetId || (sessionsByTarget[targetId]?.length ?? 0) > 0;
  };

  const toggleExpand = (targetId: string) => {
    setCollapsed((prev) => ({
      ...prev,
      [targetId]: isExpanded(targetId),
    }));
  };

  return (
    <aside className="sidebar" aria-label="Targets and Sessions">
      <div className="sidebar-header">
        <div className="brand">
          <div className="brand-mark" aria-hidden="true">
            <Terminal size={15} />
          </div>
          <div className="brand-text">
            <span className="brand-name">Kurosh</span>
            {appVersion && (
              <button
                type="button"
                className={`brand-sub brand-version mono${updateAvailableVersion ? " has-update" : ""}`}
                onClick={onOpenSettings}
                title={
                  updateAvailableVersion
                    ? `現在のバージョン: v${appVersion}（最新 ${updateAvailableVersion} が利用可能 — クリックして設定を開く）`
                    : `現在のバージョン: v${appVersion}（クリックして設定・アップデート確認を開く）`
                }
              >
                v{appVersion}
                {updateAvailableVersion && (
                  <span className="brand-version-dot" aria-hidden="true" />
                )}
              </button>
            )}
          </div>
        </div>
        <div className="sidebar-actions">
          <button
            type="button"
            className="icon-btn"
            onClick={onAddTarget}
            title="新しいターゲットを追加 (SSH / K8s / GCP / AWS / CF / CLI)"
            aria-label="新しいターゲットを追加"
          >
            <Plus size={16} />
          </button>
          <button
            type="button"
            className="icon-btn"
            onClick={onReload}
            title="ターゲットとセッションを再読み込み"
            aria-label="再読み込み"
            disabled={loading}
          >
            <RefreshCw size={15} className={loading ? "spin" : ""} />
          </button>
          <button
            type="button"
            className="icon-btn"
            onClick={onOpenPlaybooks}
            title="Playbook マニュアルを管理 (~/.kurosh/playbooks)"
            aria-label="Playbook マニュアルを開く"
          >
            <BookOpen size={15} />
          </button>
          <button
            type="button"
            className="icon-btn"
            onClick={onOpenSettings}
            title="LLM / 安全設定"
            aria-label="全体設定を開く"
          >
            <Settings size={16} />
          </button>
        </div>
      </div>

      {workspaceStatus &&
        (workspaceStatus.is_shared_workspace || workspaceStatus.is_git_repo) && (
          <button
            type="button"
            className="sidebar-workspace-bar"
            onClick={onOpenSettings}
            title={`共有ワークスペース: ${workspaceStatus.resolved_path}（クリックして設定を開く）`}
          >
            <span className="sidebar-ws-name">
              <FolderGit2 size={12} color="var(--accent)" />
              <span>{workspaceStatus.workspace_name || "Workspace"}</span>
            </span>
            <span className="sidebar-ws-meta">
              {workspaceStatus.is_git_repo && workspaceStatus.git_branch && (
                <span className="sidebar-git-pill mono">
                  <GitBranch size={10} />
                  {workspaceStatus.git_branch}
                </span>
              )}
              {workspaceStatus.is_git_repo &&
                workspaceStatus.git_dirty_count > 0 && (
                  <span
                    className="sidebar-dirty-pill mono"
                    title={`未コミット変更 ${workspaceStatus.git_dirty_count} 件`}
                  >
                    ●{workspaceStatus.git_dirty_count}
                  </span>
                )}
            </span>
          </button>
        )}

      <div className="sidebar-search">
        <div className="search-box">
          <Search size={14} aria-hidden="true" />
          <input
            type="search"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="ターゲット・フォルダ・タグ検索..."
            aria-label="ターゲットを検索"
          />
        </div>

        {presentKinds.length > 1 && (
          <div className="kind-filter-row" role="group" aria-label="種別フィルタ">
            <button
              type="button"
              className={`filter-pill ${kindFilter === "all" ? "active" : ""}`}
              onClick={() => setKindFilter("all")}
            >
              All
            </button>
            {presentKinds.map((k) => (
              <button
                key={k}
                type="button"
                className={`filter-pill ${kindFilter === k ? "active" : ""}`}
                onClick={() => setKindFilter(k)}
              >
                {TARGET_KIND_META[k].shortLabel}
              </button>
            ))}
          </div>
        )}

        {presentGroups.length > 0 && (
          <div className="kind-filter-row" role="group" aria-label="フォルダフィルタ">
            <button
              type="button"
              className={`filter-pill ${groupFilter === "all" ? "active" : ""}`}
              onClick={() => setGroupFilter("all")}
            >
              全フォルダ
            </button>
            {presentGroups.map((g) => (
              <button
                key={g}
                type="button"
                className={`filter-pill mono ${groupFilter === g ? "active" : ""}`}
                onClick={() => setGroupFilter(g)}
                style={{ fontSize: "10.5px" }}
              >
                {g}
              </button>
            ))}
          </div>
        )}
      </div>

      <div className="host-list">
        {filtered.length === 0 ? (
          <div
            style={{
              padding: "24px 12px",
              color: "var(--text-muted)",
              fontSize: "12.5px",
              textAlign: "center",
              display: "flex",
              flexDirection: "column",
              alignItems: "center",
              gap: "10px",
            }}
          >
            <span>
              {targets.length === 0
                ? "ターゲットがありません。SSH / Kubernetes / Cloud Run ターゲットを追加してください。"
                : "一致するターゲットがありません。"}
            </span>
            <button
              type="button"
              className="btn btn-primary btn-sm"
              onClick={onAddTarget}
            >
              <Plus size={14} /> ターゲットを追加
            </button>
          </div>
        ) : (
          filtered.map((target) => {
            const meta = TARGET_KIND_META[target.kind];
            const Icon = meta.Icon;
            const label = meta.shortLabel;
            const cls = meta.pillClass;
            const targetSessions = sessionsByTarget[target.id] ?? [];
            const expanded = isExpanded(target.id);
            const isActiveTarget = selectedTargetId === target.id;
            const targetHasWaiting = targetSessions.some(
              (s) =>
                !s.archived &&
                sessionStatuses[sessionKeyOf(target.id, s.session_id)] ===
                  "waiting_approval"
            );
            const targetHasRunning = targetSessions.some(
              (s) =>
                !s.archived &&
                sessionStatuses[sessionKeyOf(target.id, s.session_id)] ===
                  "running"
            );
            const targetUnreadCount = targetSessions.filter((s) => {
              if (s.archived) return false;
              const key = sessionKeyOf(target.id, s.session_id);
              const st = sessionStatuses[key] ?? "idle";
              return (
                Boolean(unreadSessions[key]) &&
                st !== "running" &&
                st !== "waiting_approval"
              );
            }).length;
            const envClass =
              target.env?.toLowerCase() === "prod"
                ? "env-pill env-prod"
                : target.env?.toLowerCase() === "stg" ||
                    target.env?.toLowerCase() === "staging"
                  ? "env-pill env-stg"
                  : "env-pill";

            return (
              <div key={target.id} className="target-group">
                <div
                  className={`target-row ${isActiveTarget ? "active" : ""}`}
                >
                  <button
                    type="button"
                    className="target-expand-btn"
                    onClick={() => toggleExpand(target.id)}
                    aria-label={expanded ? "セッションを折りたたむ" : "セッションを展開"}
                    aria-expanded={expanded}
                  >
                    {expanded ? (
                      <ChevronDown size={14} />
                    ) : (
                      <ChevronRight size={14} />
                    )}
                  </button>

                  <button
                    type="button"
                    className="target-main-btn"
                    onClick={() => onSelectTarget(target.id)}
                  >
                    <div className="host-item-top">
                      <span
                        style={{
                          display: "inline-flex",
                          alignItems: "center",
                          gap: "6px",
                          minWidth: 0,
                        }}
                      >
                        <span className={cls}>
                          <Icon size={10} />
                          {label}
                        </span>
                        <span className="host-alias">{target.display_name}</span>
                        {target.has_local_override && (
                          <span
                            className="override-dot-badge"
                            title="このマシン向けの個人オーバーライドが適用されています (Git 非共有)"
                          >
                            <UserCog size={10} />
                          </span>
                        )}
                        {targetHasWaiting && (
                          <span
                            className="status-dot waiting"
                            title="承認待ちのセッションがあります"
                          />
                        )}
                        {!targetHasWaiting && targetHasRunning && (
                          <Loader2
                            size={11}
                            className="spin"
                            color="var(--accent)"
                          />
                        )}
                        {targetUnreadCount > 0 && (
                          <span
                            className="status-dot unread"
                            title={`未確認の更新があるセッションが ${targetUnreadCount} 件あります`}
                          />
                        )}
                      </span>
                      {target.env && <span className={envClass}>{target.env}</span>}
                    </div>
                    <span className="host-meta mono">
                      {target.group && (
                        <span className="target-group-inline" title={`フォルダ: targets/${target.group}`}>
                          <Folder size={9} />
                          {target.group}/
                        </span>
                      )}
                      {formatTargetAccess(target)}
                    </span>
                    {(target.role || target.services.length > 0) && (
                      <span className="host-role">
                        {target.role || target.services.join(", ")}
                      </span>
                    )}
                  </button>

                  <div className="target-row-actions">
                    <button
                      type="button"
                      className="mini-icon-btn"
                      onClick={() => onNewSession(target.id)}
                      title="このターゲットで新しいセッションを開始"
                      aria-label="新しいセッションを開始"
                    >
                      <MessageSquarePlus size={14} />
                    </button>
                    <button
                      type="button"
                      className="mini-icon-btn"
                      onClick={() => onEditTarget(target)}
                      title="ターゲット設定・固有知識を編集"
                      aria-label="ターゲット設定を編集"
                    >
                      <SlidersHorizontal size={13} />
                    </button>
                  </div>
                </div>

                {expanded && targetSessions.length > 0 && (() => {
                  const activeSessions = targetSessions.filter((s) => !s.archived);
                  const archivedSessions = targetSessions.filter((s) => s.archived);
                  const hasSelectedArchived =
                    isActiveTarget &&
                    archivedSessions.some(
                      (s) => s.session_id === selectedSessionId
                    );
                  const showArchived =
                    archivedOpen[target.id] ?? hasSelectedArchived;

                  const renderSessionRow = (sess: SessionSummary) => {
                    const isActiveSess =
                      isActiveTarget && selectedSessionId === sess.session_id;
                    const sKey = sessionKeyOf(target.id, sess.session_id);
                    const sessStatus = sessionStatuses[sKey] ?? "idle";
                    const hasUnread =
                      !sess.archived &&
                      Boolean(unreadSessions[sKey]) &&
                      sessStatus !== "running" &&
                      sessStatus !== "waiting_approval";
                    return (
                      <div
                        key={sess.session_id}
                        className={`session-item ${isActiveSess ? "active" : ""} ${sess.archived ? "archived" : ""} ${hasUnread ? "unread" : ""}`}
                      >
                        <button
                          type="button"
                          className="session-item-btn"
                          onClick={() =>
                            onSelectSession(target.id, sess.session_id)
                          }
                        >
                          <span className="session-item-title">
                            {hasUnread && (
                              <span
                                className="status-dot unread inline"
                                aria-hidden="true"
                              />
                            )}
                            <span className="session-item-title-text">
                              {sess.title}
                            </span>
                          </span>
                          <span className="session-item-meta">
                            <span>{formatSessionDate(sess.updated_at)}</span>
                            {sess.command_count > 0 && (
                              <span className="mono">
                                {sess.command_count} cmd
                              </span>
                            )}
                            {!sess.archived && sessStatus === "running" && (
                              <span className="sess-status-pill running">
                                <Loader2 size={9} className="spin" /> 実行中
                              </span>
                            )}
                            {!sess.archived &&
                              sessStatus === "waiting_approval" && (
                                <span className="sess-status-pill waiting">
                                  承認待ち
                                </span>
                              )}
                            {!sess.archived &&
                              sessStatus === "paused_max_steps" && (
                                <span className="sess-status-pill paused">
                                  一時停止
                                </span>
                              )}
                            {hasUnread && (
                              <span
                                className="sess-status-pill unread"
                                title="未確認の更新があります"
                              >
                                未確認
                              </span>
                            )}
                          </span>
                        </button>
                        {!sess.archived && (
                          <button
                            type="button"
                            className="session-act-btn"
                            title="アーカイブ（切断・読み取り専用化）"
                            aria-label="セッションをアーカイブ"
                            onClick={(e) => {
                              e.stopPropagation();
                              onArchiveSession(target.id, sess.session_id);
                            }}
                          >
                            <Archive size={11} />
                          </button>
                        )}
                        <button
                          type="button"
                          className="session-del-btn"
                          title="セッションを削除"
                          aria-label="セッションを削除"
                          onClick={(e) => {
                            e.stopPropagation();
                            onDeleteSession(target.id, sess.session_id);
                          }}
                        >
                          <Trash2 size={11} />
                        </button>
                      </div>
                    );
                  };

                  return (
                    <div className="session-tree">
                      {activeSessions.map(renderSessionRow)}
                      {archivedSessions.length > 0 && (
                        <div className="archived-group">
                          <button
                            type="button"
                            className="archived-toggle-btn"
                            onClick={() =>
                              setArchivedOpen((prev) => ({
                                ...prev,
                                [target.id]: !showArchived,
                              }))
                            }
                          >
                            {showArchived ? (
                              <ChevronDown size={11} />
                            ) : (
                              <ChevronRight size={11} />
                            )}
                            <Archive size={11} />
                            <span>アーカイブ済み ({archivedSessions.length})</span>
                          </button>
                          {showArchived && archivedSessions.map(renderSessionRow)}
                        </div>
                      )}
                    </div>
                  );
                })()}
              </div>
            );
          })
        )}
      </div>

      <div className="sidebar-footer">
        <button
          type="button"
          className="llm-pill"
          onClick={onOpenSettings}
          title="クリックして LLM 接続先を変更"
        >
          <span className="llm-pill-model">
            {config?.llm.model || "LLM 未設定"}
          </span>
          {waitingTotal > 0 || runningTotal > 0 || unreadTotal > 0 ? (
            <span className="sidebar-footer-badges">
              {waitingTotal > 0 && (
                <span style={{ color: "var(--warn)", fontWeight: 600 }}>
                  承認待ち {waitingTotal}
                </span>
              )}
              {runningTotal > 0 && (
                <span style={{ color: "var(--accent)", fontWeight: 600 }}>
                  実行中 {runningTotal}/{MAX_CONCURRENT_RUNNING}
                </span>
              )}
              {unreadTotal > 0 && (
                <span style={{ color: "var(--safe)", fontWeight: 600 }}>
                  未確認 {unreadTotal}
                </span>
              )}
            </span>
          ) : (
            <span style={{ color: "var(--text-muted)", flexShrink: 0 }}>
              設定
            </span>
          )}
        </button>
      </div>
    </aside>
  );
}
