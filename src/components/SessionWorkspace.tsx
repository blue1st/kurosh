import { useEffect, useRef, useState } from "react";
import {
  Activity,
  AlertTriangle,
  Archive,
  ArchiveRestore,
  Check,
  CheckCircle2,
  ChevronUp,
  Copy,
  Edit3,
  ExternalLink,
  Filter,
  FolderGit2,
  FolderOpen,
  FolderPlus,
  GitBranch,
  Globe,
  KeyRound,
  Loader2,
  Lock,
  PanelRightClose,
  PanelRightOpen,
  Play,
  Send,
  ShieldAlert,
  ShieldCheck,
  SkipForward,
  Square,
  Terminal,
  User,
  X,
} from "lucide-react";
import { api } from "../api";
import {
  sessionKeyOf,
  sessionRunner,
} from "../sessionRunner";
import { QUICK_PROMPTS_BY_KIND } from "../targetKinds";
import { MarkdownContent } from "./MarkdownContent";
import { PlanProgressSidebar } from "./PlanProgressSidebar";
import { ReportExportModal } from "./ReportExportModal";
import { RunbookDiffModal } from "./RunbookDiffModal";
import { SessionTerminal } from "./SessionTerminal";
import type {
  CommandTimelineItem,
  KuroshConfig,
  ReferenceDir,
  ResolvedReferenceDir,
  SessionRuntimeState,
  SessionSummary,
  TargetRecord,
} from "../types";

interface SessionWorkspaceProps {
  target: TargetRecord;
  sessionMeta: SessionSummary;
  config: KuroshConfig;
  runtime: SessionRuntimeState;
  onRenameSession: (newTitle: string) => Promise<void>;
  onArchiveSession: () => Promise<void>;
  onUnarchiveSession: () => Promise<void>;
  onTargetUpdated: (updated: TargetRecord) => Promise<void>;
}

export function SessionWorkspace({
  target,
  sessionMeta,
  config,
  runtime,
  onRenameSession,
  onArchiveSession,
  onUnarchiveSession,
  onTargetUpdated,
}: SessionWorkspaceProps) {
  const sKey = sessionKeyOf(target.id, sessionMeta.session_id);
  const isArchived = sessionMeta.archived;
  const busy =
    !isArchived &&
    (runtime.runStatus === "running" ||
      runtime.runStatus === "waiting_approval");

  const [input, setInput] = useState("");
  const [editingCmdId, setEditingCmdId] = useState<string | null>(null);
  const [editDraft, setEditDraft] = useState("");
  const [sudoPassword, setSudoPassword] = useState("");
  const [copiedCmdId, setCopiedCmdId] = useState<string | null>(null);
  const [terminalDraft, setTerminalDraft] = useState<{
    text: string;
    seq: number;
  } | null>(null);
  const [bridgeNotice, setBridgeNotice] = useState<string | null>(null);

  const [renaming, setRenaming] = useState(false);
  const [titleDraft, setTitleDraft] = useState(sessionMeta.title);
  const [terminalOpen, setTerminalOpen] = useState(true);
  const [planOpen, setPlanOpen] = useState(true);
  const [runbookOpen, setRunbookOpen] = useState(false);
  const [reportOpen, setReportOpen] = useState(false);
  const [shareHumanWithAi, setShareHumanWithAi] = useState(true);

  // Reference directories (target-level + session-level)
  const [resolvedRefs, setResolvedRefs] = useState<ResolvedReferenceDir[]>([]);
  const [manualRefOpen, setManualRefOpen] = useState(false);
  const [manualRefPath, setManualRefPath] = useState("");
  const [manualRefLabel, setManualRefLabel] = useState("");
  const [refsBusy, setRefsBusy] = useState(false);
  const [refsNotice, setRefsNotice] = useState<string | null>(null);

  const timelineEndRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    setTitleDraft(sessionMeta.title);
  }, [sessionMeta.title]);

  useEffect(() => {
    let active = true;
    setRefsNotice(null);
    setManualRefOpen(false);
    setManualRefPath("");
    setManualRefLabel("");
    api
      .getSessionReferenceDirs(target.id, sessionMeta.session_id)
      .then((list) => {
        if (active) setResolvedRefs(list);
      })
      .catch(() => {
        if (active) setResolvedRefs([]);
      });
    return () => {
      active = false;
    };
  }, [target.id, target.reference_dirs, sessionMeta.session_id]);

  const currentSessionRefDirs = (): ReferenceDir[] =>
    resolvedRefs
      .filter((r) => r.scope === "session")
      .map((r) => ({ id: r.id, path: r.path, label: r.label ?? null }));

  const updateSessionRefs = async (next: ReferenceDir[]) => {
    setRefsBusy(true);
    setRefsNotice(null);
    try {
      const updated = await api.setSessionReferenceDirs(
        target.id,
        sessionMeta.session_id,
        next
      );
      setResolvedRefs(updated);
    } catch (err) {
      setRefsNotice(String(err));
    } finally {
      setRefsBusy(false);
    }
  };

  const handlePickSessionRefDir = async () => {
    if (isArchived || refsBusy) return;
    setRefsNotice(null);
    try {
      const picked = await api.pickReferenceDirectory(
        "このセッションで参照する資料ディレクトリを選択"
      );
      if (!picked) return;
      const existing = currentSessionRefDirs();
      if (resolvedRefs.some((r) => r.path === picked)) {
        return;
      }
      await updateSessionRefs([
        ...existing,
        { id: "", path: picked, label: null },
      ]);
    } catch (err) {
      setRefsNotice(String(err));
    }
  };

  const handleAddManualSessionRef = async () => {
    const trimmed = manualRefPath.trim();
    if (!trimmed || isArchived || refsBusy) return;
    const existing = currentSessionRefDirs();
    await updateSessionRefs([
      ...existing,
      { id: "", path: trimmed, label: manualRefLabel.trim() || null },
    ]);
    setManualRefPath("");
    setManualRefLabel("");
    setManualRefOpen(false);
  };

  const handleRemoveSessionRef = async (refId: string) => {
    if (isArchived || refsBusy) return;
    const next = currentSessionRefDirs().filter((r) => r.id !== refId);
    await updateSessionRefs(next);
  };

  useEffect(() => {
    const onGlobalKey = (e: KeyboardEvent) => {
      if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "j") {
        e.preventDefault();
        setTerminalOpen((v) => !v);
      } else if ((e.metaKey || e.ctrlKey) && e.key === ".") {
        e.preventDefault();
        setPlanOpen((v) => !v);
      }
    };
    window.addEventListener("keydown", onGlobalKey);
    return () => window.removeEventListener("keydown", onGlobalKey);
  }, []);

  useEffect(() => {
    const raf = requestAnimationFrame(() => {
      timelineEndRef.current?.scrollIntoView({
        behavior: "smooth",
        block: "end",
      });
    });
    return () => cancelAnimationFrame(raf);
  }, [runtime.timeline.length, runtime.pendingApprovalId]);

  const submitRename = async () => {
    const clean = titleDraft.trim();
    setRenaming(false);
    if (!clean || clean === sessionMeta.title) {
      setTitleDraft(sessionMeta.title);
      return;
    }
    await onRenameSession(clean);
  };

  const handleSend = (text: string) => {
    const trimmed = text.trim();
    if (!trimmed || busy || isArchived) return;
    setInput("");
    void sessionRunner.startPrompt(target, sessionMeta.session_id, config, trimmed);
  };

  const handleContinue = () => {
    if (busy || isArchived) return;
    void sessionRunner.continuePausedSession(
      target,
      sessionMeta.session_id,
      config
    );
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLTextAreaElement>) => {
    if ((e.metaKey || e.ctrlKey) && e.key === "Enter") {
      e.preventDefault();
      handleSend(input);
    }
  };

  const handleSendToTerminal = (code: string) => {
    if (isArchived) return;
    // Collapse multi-line commands safely with && if user clicks Send to Terminal
    const oneLine = code
      .split("\n")
      .map((l) => l.trim())
      .filter((l) => l && !l.startsWith("#"))
      .join(" && ");
    if (!oneLine) return;
    setTerminalOpen(true);
    setTerminalDraft((prev) => ({ text: oneLine, seq: (prev?.seq ?? 0) + 1 }));
  };

  const handleOpenExternalTerminal = async (cmd: string) => {
    setBridgeNotice(null);
    try {
      await api.openInLocalTerminal(target.id, cmd);
    } catch (err) {
      setBridgeNotice(String(err));
    }
  };

  const handleCopyCommand = async (id: string, cmd: string) => {
    try {
      await navigator.clipboard.writeText(cmd);
      setCopiedCmdId(id);
      setTimeout(() => setCopiedCmdId(null), 1500);
    } catch {
      // ignore
    }
  };

  const quickPrompts = QUICK_PROMPTS_BY_KIND[target.kind];
  const maxSteps = Math.max(1, config.llm.max_steps || 6);
  const terminalEntryCount = runtime.timeline.filter(
    (it) =>
      (it.kind === "command" && it.state !== "pending_approval") ||
      it.kind === "human_command"
  ).length;

  return (
    <div className="session-container">
      <div className="session-strip">
        <div className="session-strip-left">
          {isArchived ? (
            <span className="session-title-text" style={{ fontWeight: 600 }}>
              {sessionMeta.title}
            </span>
          ) : renaming ? (
            <form
              style={{ display: "flex", alignItems: "center", gap: "6px" }}
              onSubmit={(e) => {
                e.preventDefault();
                void submitRename();
              }}
            >
              <input
                type="text"
                className="session-title-input"
                value={titleDraft}
                onChange={(e) => setTitleDraft(e.target.value)}
                onBlur={() => void submitRename()}
                autoFocus
              />
              <button type="submit" className="btn btn-primary btn-sm">
                <Check size={12} />
              </button>
            </form>
          ) : (
            <button
              type="button"
              className="session-title-trigger"
              onClick={() => setRenaming(true)}
              title={`クリックしてセッション名を変更 (#${sessionMeta.session_id})`}
            >
              <span className="session-title-text">{sessionMeta.title}</span>
              <Edit3 size={11} color="var(--text-muted)" />
            </button>
          )}
          {isArchived && (
            <span className="badge badge-muted">
              <Archive size={10} /> アーカイブ済み
            </span>
          )}
          {!isArchived && runtime.runStatus === "running" && (
            <span className="badge badge-human">
              <Loader2 size={10} className="spin" /> 実行中
            </span>
          )}
          {!isArchived && runtime.runStatus === "waiting_approval" && (
            <span className="badge badge-warn">承認待ち</span>
          )}
        </div>

        <div style={{ display: "flex", alignItems: "center", gap: "6px", flexShrink: 0 }}>
          {isArchived ? (
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => void onUnarchiveSession()}
              title="アーカイブを解除して再度操作可能にする"
            >
              <ArchiveRestore size={13} />
              復元
            </button>
          ) : (
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => void onArchiveSession()}
              title="このセッションを切断してアーカイブ（読み取り専用ログ化）"
            >
              <Archive size={13} />
              アーカイブ
            </button>
          )}
          <button
            type="button"
            className={`btn btn-sm btn-icon-only ${planOpen ? "" : "btn-ghost"}`}
            onClick={() => setPlanOpen((v) => !v)}
            title={
              planOpen
                ? "右サイドバーを閉じる (Cmd + .)"
                : "右サイドバーを開く (Cmd + .)"
            }
            aria-label={
              planOpen ? "右サイドバーを閉じる" : "右サイドバーを開く"
            }
            aria-pressed={planOpen}
          >
            {planOpen ? (
              <PanelRightClose size={14} />
            ) : (
              <PanelRightOpen size={14} />
            )}
          </button>
        </div>
      </div>

      <div className="session-split">
        <div className="session-main-col">
      <div className="timeline">
        {!runtime.loaded ? (
          <div className="empty-state">
            <Loader2 size={24} className="spin" color="var(--accent)" />
            <p>セッションログを読み込んでいます...</p>
          </div>
        ) : runtime.timeline.length === 0 ? (
          <div className="empty-state">
            <h2>
              <code className="mono">{target.display_name}</code> のメンテナンスを開始
            </h2>
            <p>
              {target.kind === "ssh" &&
                "調査系（Read-only）はホワイトリスト検証済みコマンドのみ自動実行し、変更系（Write）は必ず承認待ちで停止します。"}
              {target.kind === "local" &&
                `ローカルマシン（作業ディレクトリ: ${target.access.working_dir || "~"}）上で Read-only 調査を自動実行し、変更系は承認後に実行します。`}
              {target.kind === "k8s" &&
                `kubectl はロックされた context (${target.access.kube_context || "default"}) / namespace (${target.access.namespace || "default"}) に自動固定して実行します。`}
              {target.kind === "gcloud" &&
                `gcloud はロックされた project (${target.access.gcp_project || "default"})${target.access.gcp_region ? ` / region (${target.access.gcp_region})` : ""} に自動固定し、紐づいた Playbook に沿って調査・提案します。`}
              {target.kind === "aws" &&
                `aws CLI はロックされた profile (${target.access.aws_profile || "default"}) / region (${target.access.aws_region || "default"}) に自動固定して実行します。`}
              {target.kind === "cloudflare" &&
                `wrangler CLI を使って Cloudflare リソースの参照系を自動収集し、デプロイや変更は承認後に実行します。`}
              {target.kind === "cli" &&
                "Playbook マニュアルに沿って操作を計画します。Playbook で許可した Read-only 以外はすべて承認待ちで停止します。"}
            </p>
            <div className="quick-prompts">
              {quickPrompts.map((q) => (
                <button
                  key={q}
                  type="button"
                  className="quick-chip"
                  disabled={busy}
                  onClick={() => handleSend(q)}
                >
                  {q}
                </button>
              ))}
            </div>
          </div>
        ) : (
          runtime.timeline.map((item) => {
            if (item.kind === "user") {
              return (
                <div key={item.id} className="msg-user">
                  {item.text}
                </div>
              );
            }

            if (item.kind === "notice") {
              return (
                <div
                  key={item.id}
                  className={`msg-notice ${item.tone}`}
                  style={{ justifyContent: "space-between", flexWrap: "wrap" }}
                >
                  <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
                    <AlertTriangle size={15} />
                    <span>{item.text}</span>
                  </div>
                  {item.action === "continue_steps" && !busy && !isArchived && (
                    <button
                      type="button"
                      className="btn btn-primary btn-sm"
                      onClick={handleContinue}
                    >
                      <Play size={12} />
                      作業を続ける (+{maxSteps} ステップ)
                    </button>
                  )}
                </div>
              );
            }

            if (item.kind === "assistant") {
              return (
                <div key={item.id} className="msg-assistant">
                  {item.thought.trim() && (
                    <details className="kurosh-details">
                      <summary>思考メモ (thought)</summary>
                      <div
                        className="details-body"
                        style={{
                          fontSize: "12.5px",
                          color: "var(--text-secondary)",
                          whiteSpace: "pre-wrap",
                        }}
                      >
                        {item.thought}
                      </div>
                    </details>
                  )}
                  {item.summary.trim() && (
                    <div className="msg-assistant-summary">
                      <MarkdownContent
                        markdown={item.summary}
                        onSendToTerminal={
                          isArchived ? undefined : handleSendToTerminal
                        }
                        onOpenExternalTerminal={(code) =>
                          void handleOpenExternalTerminal(code)
                        }
                      />
                    </div>
                  )}
                  {item.rollbackHint && (
                    <div
                      style={{
                        fontSize: "12px",
                        color: "var(--warn)",
                        background: "var(--warn-soft)",
                        border: "1px solid var(--warn-border)",
                        borderRadius: "var(--radius-sm)",
                        padding: "6px 10px",
                      }}
                    >
                      <strong>全体ロールバック案:</strong> {item.rollbackHint}
                    </div>
                  )}
                </div>
              );
            }

            if (item.kind === "web_fetch") {
              return (
                <article key={item.id} className="cmd-card web">
                  <div className="cmd-card-header">
                    <div className="cmd-card-badges">
                      <span className="badge badge-web">
                        <Globe size={12} /> WEB ·{" "}
                        {item.initiatedByLlm ? "LLM FETCH" : "LINK REF"}
                      </span>
                      {item.state === "fetching" && (
                        <span className="badge badge-muted">
                          <Loader2 size={12} className="spin" /> 取得中...
                        </span>
                      )}
                      {item.state === "completed" && item.result && (
                        <span className="badge badge-safe">
                          HTTP {item.result.status_code}
                        </span>
                      )}
                      {item.state === "error" && (
                        <span className="badge badge-danger">取得失敗</span>
                      )}
                    </div>
                    <div className="cmd-card-meta">
                      {item.result && (
                        <span className="mono">{item.result.duration_ms} ms</span>
                      )}
                      {item.result?.truncated && <span>truncated</span>}
                      <span>{item.timestamp}</span>
                    </div>
                  </div>
                  <div className="cmd-card-body">
                    {item.result?.title && (
                      <div style={{ fontWeight: 600, fontSize: "13px" }}>
                        {item.result.title}
                      </div>
                    )}
                    <div
                      className="mono"
                      style={{
                        fontSize: "11.5px",
                        color: "var(--text-secondary)",
                        wordBreak: "break-all",
                      }}
                    >
                      {item.result?.final_url || item.url}
                    </div>
                    {item.purpose && (
                      <div style={{ fontSize: "12px", color: "var(--text-muted)" }}>
                        {item.purpose}
                      </div>
                    )}
                    {item.errorMessage && (
                      <div className="msg-notice error">{item.errorMessage}</div>
                    )}
                    {item.result && (
                      <details className="kurosh-details">
                        <summary>
                          取得テキストを展開 ({item.result.content.length} chars)
                        </summary>
                        <div className="details-body">
                          <pre className="raw-log">{item.result.content}</pre>
                        </div>
                      </details>
                    )}
                  </div>
                </article>
              );
            }

            if (item.kind === "local_ref") {
              const actionLabel = item.request.action.toUpperCase();
              const scopeTag =
                item.result?.source_scope === "session" ? "Session" : "Target";
              return (
                <article key={item.id} className="cmd-card ref">
                  <div className="cmd-card-header">
                    <div className="cmd-card-badges">
                      <span className="badge badge-ref">
                        <FolderGit2 size={12} /> 資料 · {actionLabel}
                      </span>
                      <span className="badge badge-muted mono">
                        {item.result?.source_label || item.request.source_id}
                      </span>
                      {item.result && (
                        <span className="badge badge-muted">{scopeTag}</span>
                      )}
                      {item.result?.git_branch && (
                        <span
                          className="badge badge-muted mono"
                          title={
                            item.result.git_dirty
                              ? "ローカルに未コミット変更あり"
                              : "Git ブランチ"
                          }
                        >
                          <GitBranch size={10} /> {item.result.git_branch}
                          {item.result.git_dirty ? "*" : ""}
                        </span>
                      )}
                      {item.state === "reading" && (
                        <span className="badge badge-muted">
                          <Loader2 size={12} className="spin" /> 読み取り中...
                        </span>
                      )}
                      {item.state === "error" && (
                        <span className="badge badge-danger">読み取り失敗</span>
                      )}
                      {item.result && item.result.masked_secrets > 0 && (
                        <span
                          className="badge badge-safe"
                          title="LLM 送信前に機密情報を自動マスクしました"
                        >
                          <Lock size={10} /> {item.result.masked_secrets}件マスク
                        </span>
                      )}
                    </div>
                    <div className="cmd-card-meta">
                      {item.result && (
                        <span className="mono">{item.result.duration_ms} ms</span>
                      )}
                      {item.result?.truncated && <span>truncated</span>}
                      <span>{item.timestamp}</span>
                    </div>
                  </div>
                  <div className="cmd-card-body">
                    <div
                      className="mono"
                      style={{
                        fontSize: "12px",
                        color: "var(--text-primary)",
                        wordBreak: "break-all",
                      }}
                    >
                      {item.result?.summary ||
                        `${item.request.source_id}: ${item.request.action} ${item.request.path || item.request.query || "."}`}
                    </div>
                    {item.request.purpose && (
                      <div style={{ fontSize: "12px", color: "var(--text-muted)" }}>
                        {item.request.purpose}
                      </div>
                    )}
                    {item.errorMessage && (
                      <div className="msg-notice error">{item.errorMessage}</div>
                    )}
                    {item.result && (
                      <details className="kurosh-details">
                        <summary>
                          参照内容を展開 ({item.result.content.length} chars)
                        </summary>
                        <div className="details-body">
                          <pre className="raw-log">{item.result.content}</pre>
                        </div>
                      </details>
                    )}
                  </div>
                </article>
              );
            }

            if (item.kind === "human_command") {
              return (
                <article key={item.id} className="cmd-card human">
                  <div className="cmd-card-header">
                    <div className="cmd-card-badges">
                      <span className="badge badge-human">
                        <User size={12} /> HUMAN · TERMINAL
                      </span>
                      {item.shareWithAi && (
                        <span className="badge badge-muted">AI 文脈に共有済み</span>
                      )}
                      {item.state === "running" && (
                        <span className="badge badge-muted">
                          <Loader2 size={12} className="spin" /> 実行中...
                        </span>
                      )}
                      {item.state === "completed" && item.result && (
                        <span
                          className={
                            !item.result.timed_out && item.result.exit_code === 0
                              ? "badge badge-safe"
                              : "badge badge-danger"
                          }
                        >
                          {item.result.timed_out
                            ? "TIMEOUT"
                            : `exit ${item.result.exit_code ?? "?"}`}
                        </span>
                      )}
                    </div>
                    <div className="cmd-card-meta">
                      {item.result && (
                        <span className="mono">{item.result.duration_ms} ms</span>
                      )}
                      <span>{item.timestamp}</span>
                    </div>
                  </div>
                  <div className="cmd-card-body">
                    <pre className="cmd-code">$ {item.executedCommand}</pre>
                    {item.errorMessage && (
                      <div className="msg-notice error">{item.errorMessage}</div>
                    )}
                    {item.result && (
                      <details className="kurosh-details">
                        <summary>
                          実行出力を展開 (stdout {item.result.stdout.length} chars
                          {item.result.stderr.length > 0
                            ? ` / stderr ${item.result.stderr.length} chars`
                            : ""}
                          )
                        </summary>
                        <div
                          className="details-body"
                          style={{ display: "flex", flexDirection: "column", gap: "10px" }}
                        >
                          {item.result.stdout ? (
                            <pre className="raw-log">{item.result.stdout}</pre>
                          ) : (
                            <span style={{ fontSize: "12px", color: "var(--text-muted)" }}>
                              (stdout is empty)
                            </span>
                          )}
                          {item.result.stderr && (
                            <pre className="raw-log stderr">{item.result.stderr}</pre>
                          )}
                        </div>
                      </details>
                    )}
                  </div>
                </article>
              );
            }

            const isReadOnly = item.planned.safety.effective_risk === "read_only";
            const isEscalated = item.planned.safety.escalated;
            const isPending =
              item.state === "pending_approval" &&
              runtime.pendingApprovalId === item.id;
            const isEditing = editingCmdId === item.id;

            const cardClass = [
              "cmd-card",
              isReadOnly ? "readonly" : "write",
              isEscalated ? "escalated" : "",
            ]
              .filter(Boolean)
              .join(" ");

            return (
              <article key={item.id} className={cardClass}>
                <div className="cmd-card-header">
                  <div className="cmd-card-badges">
                    {isReadOnly ? (
                      <span className="badge badge-safe">
                        <ShieldCheck size={12} /> READ-ONLY · AUTO
                      </span>
                    ) : (
                      <span className="badge badge-warn">
                        <ShieldAlert size={12} /> WRITE · APPROVAL REQUIRED
                      </span>
                    )}

                    {isEscalated && (
                      <span className="badge badge-danger">
                        SAFETY GUARD ESCALATED
                      </span>
                    )}

                    {item.state === "running" && (
                      <span className="badge badge-muted">
                        <Loader2 size={12} className="spin" /> 実行中...
                      </span>
                    )}
                    {item.state === "skipped" && (
                      <span className="badge badge-muted">SKIPPED</span>
                    )}
                    {item.state === "completed" && item.result && (
                      <span
                        className={
                          !item.result.timed_out && item.result.exit_code === 0
                            ? "badge badge-safe"
                            : "badge badge-danger"
                        }
                      >
                        {item.result.timed_out
                          ? "TIMEOUT"
                          : `exit ${item.result.exit_code ?? "?"}`}
                      </span>
                    )}
                    {item.approvalMode === "edited_and_approved" && (
                      <span className="badge badge-muted">EDITED</span>
                    )}
                    {item.result?.filter_stats &&
                      item.result.filter_stats.masked_secrets > 0 && (
                        <span
                          className="badge badge-safe"
                          title="LLM 送信前に機密情報を自動マスクしました"
                        >
                          <Lock size={10} />{" "}
                          {item.result.filter_stats.masked_secrets}件マスク
                        </span>
                      )}
                    {item.result?.filter_stats &&
                      item.result.filter_stats.deduplicated_lines +
                        item.result.filter_stats.collapsed_trace_lines >
                        0 && (
                        <span
                          className="badge badge-muted"
                          title="重複ログ・スタックトレースを自動圧縮しました"
                        >
                          <Filter size={10} />{" "}
                          {item.result.filter_stats.deduplicated_lines +
                            item.result.filter_stats.collapsed_trace_lines}
                          行集約
                        </span>
                      )}
                  </div>

                  <div className="cmd-card-meta">
                    {item.result && (
                      <span className="mono">{item.result.duration_ms} ms</span>
                    )}
                    {item.result?.truncated && (
                      <span title="LLM への返却分のみトランケートされました">
                        truncated for LLM
                      </span>
                    )}
                  </div>
                </div>

                <div className="cmd-card-body">
                  {isEscalated && (
                    <div className="escalation-alert">
                      <AlertTriangle size={14} />
                      <span>
                        ローカル安全ガードが Write に引き上げました:{" "}
                        <strong>{item.planned.safety.reason}</strong>
                      </span>
                    </div>
                  )}

                  {!isReadOnly && (
                    <div className="blast-radius-grid">
                      <div className="blast-cell">
                        <span className="blast-label">対象環境</span>
                        <span
                          className={`blast-val ${
                            target.env?.toLowerCase() === "prod" ? "danger" : ""
                          }`}
                        >
                          {target.env || "未指定"}
                        </span>
                      </div>
                      <div className="blast-cell">
                        <span className="blast-label">停止見込み</span>
                        <span className="blast-val">
                          {item.planned.blast_radius?.downtime || "要確認"}
                        </span>
                      </div>
                      <div className="blast-cell">
                        <span className="blast-label">影響範囲</span>
                        <span className="blast-val">
                          {item.planned.blast_radius?.scope ||
                            item.planned.impact ||
                            "要確認"}
                        </span>
                      </div>
                      <div className="blast-cell">
                        <span className="blast-label">ロールバック</span>
                        <span className="blast-val">
                          {item.planned.rollback_hint
                            ? "可（手順あり）"
                            : item.planned.blast_radius?.reversible === false
                              ? "不可 / 要注意"
                              : "要確認"}
                        </span>
                      </div>
                    </div>
                  )}

                  {isEditing ? (
                    <textarea
                      className="cmd-edit-textarea"
                      value={editDraft}
                      onChange={(e) => setEditDraft(e.target.value)}
                      spellCheck={false}
                      autoFocus
                    />
                  ) : (
                    <div className="cmd-code-wrap">
                      <pre className="cmd-code">$ {item.executedCommand}</pre>
                      <button
                        type="button"
                        className="cmd-copy-btn"
                        onClick={() =>
                          void handleCopyCommand(item.id, item.executedCommand)
                        }
                        title="コマンドをコピー"
                        aria-label="コマンドをコピー"
                      >
                        {copiedCmdId === item.id ? (
                          <Check size={12} color="var(--safe)" />
                        ) : (
                          <Copy size={12} />
                        )}
                      </button>
                    </div>
                  )}

                  <div className="cmd-details-grid">
                    {item.planned.purpose && (
                      <div className="cmd-detail-row">
                        <span className="cmd-detail-label">目的</span>
                        <span>{item.planned.purpose}</span>
                      </div>
                    )}
                    {item.planned.impact && (
                      <div className="cmd-detail-row">
                        <span className="cmd-detail-label">影響範囲</span>
                        <span style={{ color: "var(--warn)" }}>
                          {item.planned.impact}
                        </span>
                      </div>
                    )}
                    {item.planned.rollback_hint && (
                      <div className="cmd-detail-row">
                        <span className="cmd-detail-label">ロールバック</span>
                        <span className="mono" style={{ fontSize: "12px" }}>
                          {item.planned.rollback_hint}
                        </span>
                      </div>
                    )}
                  </div>

                  {isPending &&
                    (target.kind === "ssh" || target.kind === "local") &&
                    /\bsudo\b/.test(
                      isEditing ? editDraft : item.planned.command
                    ) && (
                      <div className="sudo-pw-row">
                        <KeyRound size={13} color="var(--warn)" />
                        <input
                          type="password"
                          className="sudo-pw-input mono"
                          value={sudoPassword}
                          onChange={(e) => setSudoPassword(e.target.value)}
                          placeholder="1回限りの sudo パスワード（任意・保存＆ログ記録なし）"
                          autoComplete="off"
                        />
                      </div>
                    )}

                  {isPending && (
                    <div className="approval-actions">
                      {isEditing ? (
                        <>
                          <button
                            type="button"
                            className="btn btn-approve"
                            disabled={!editDraft.trim()}
                            onClick={() => {
                              const pw = sudoPassword || undefined;
                              setSudoPassword("");
                              setEditingCmdId(null);
                              sessionRunner.resolveApproval(sKey, {
                                action: "approve",
                                command: editDraft.trim(),
                                edited:
                                  editDraft.trim() !== item.planned.command,
                                sudoPassword: pw,
                              });
                            }}
                          >
                            <Play size={13} />
                            編集したコマンドを実行
                          </button>
                          <button
                            type="button"
                            className="btn btn-ghost"
                            onClick={() => setEditingCmdId(null)}
                          >
                            編集キャンセル
                          </button>
                        </>
                      ) : (
                        <>
                          <button
                            type="button"
                            className="btn btn-approve"
                            onClick={() => {
                              const pw = sudoPassword || undefined;
                              setSudoPassword("");
                              sessionRunner.resolveApproval(sKey, {
                                action: "approve",
                                command: item.planned.command,
                                edited: false,
                                sudoPassword: pw,
                              });
                            }}
                          >
                            <CheckCircle2 size={14} />
                            Approve &amp; Run
                          </button>
                          <button
                            type="button"
                            className="btn"
                            onClick={() => {
                              setEditingCmdId(item.id);
                              setEditDraft(item.planned.command);
                            }}
                          >
                            <Edit3 size={13} />
                            Edit
                          </button>
                          <button
                            type="button"
                            className="btn btn-ghost"
                            onClick={() => {
                              setSudoPassword("");
                              sessionRunner.resolveApproval(sKey, {
                                action: "skip",
                              });
                            }}
                          >
                            <SkipForward size={13} />
                            Skip
                          </button>
                          <button
                            type="button"
                            className="btn btn-ghost btn-sm"
                            style={{ marginLeft: "auto" }}
                            onClick={() =>
                              void handleOpenExternalTerminal(
                                item.planned.command
                              )
                            }
                            title="macOS Terminal.app (対話 TTY) で直接実行する"
                          >
                            <ExternalLink size={12} />
                            Terminal.app で開く
                          </button>
                        </>
                      )}
                    </div>
                  )}

                  {item.result &&
                    /a terminal is required|a password is required/i.test(
                      item.result.stderr
                    ) && (
                      <div className="sudo-tty-hint">
                        <span>
                          対話 TTY が必要なため失敗しました。次回承認時に 1 回限りの sudo パスワードを入力するか、Terminal.app で実行できます。
                        </span>
                        <button
                          type="button"
                          className="btn btn-sm"
                          onClick={() =>
                            void handleOpenExternalTerminal(
                              item.executedCommand
                            )
                          }
                        >
                          <ExternalLink size={12} />
                          Terminal.app で実行
                        </button>
                      </div>
                    )}

                  {item.errorMessage && (
                    <div className="msg-notice error">{item.errorMessage}</div>
                  )}

                  {item.result?.snapshot_diff?.captured && (
                    <div
                      className={`snapshot-diff-box ${
                        item.result.snapshot_diff.has_regression
                          ? "danger"
                          : item.result.snapshot_diff.changes.length > 0
                            ? "warn"
                            : "safe"
                      }`}
                    >
                      <div className="snapshot-diff-head">
                        <Activity size={13} />
                        <strong>PRE / POST 実測検証:</strong>
                        <span>{item.result.snapshot_diff.summary}</span>
                      </div>
                      {item.result.snapshot_diff.changes.length > 0 && (
                        <div className="snapshot-change-list mono">
                          {item.result.snapshot_diff.changes.map((ch, idx) => (
                            <div
                              key={`${ch.key}-${idx}`}
                              className={`snapshot-change-row sev-${ch.severity}`}
                            >
                              <span className="snapshot-key">{ch.key}</span>
                              <span>
                                {ch.before} → <strong>{ch.after}</strong>
                              </span>
                            </div>
                          ))}
                        </div>
                      )}
                    </div>
                  )}

                  {item.result && (
                    <details
                      className="kurosh-details"
                      open={item.result.exit_code !== 0 || item.result.timed_out}
                    >
                      <summary>
                        実行出力を展開 (stdout {item.result.stdout.length} chars
                        {item.result.stderr.length > 0
                          ? ` / stderr ${item.result.stderr.length} chars`
                          : ""}
                        )
                      </summary>
                      <div
                        className="details-body"
                        style={{ display: "flex", flexDirection: "column", gap: "10px" }}
                      >
                        {item.result.stdout ? (
                          <pre className="raw-log">{item.result.stdout}</pre>
                        ) : (
                          <span style={{ fontSize: "12px", color: "var(--text-muted)" }}>
                            (stdout is empty)
                          </span>
                        )}
                        {item.result.stderr && (
                          <div>
                            <div
                              style={{
                                fontSize: "11px",
                                color: "var(--danger)",
                                marginBottom: "4px",
                                fontWeight: 600,
                              }}
                            >
                              STDERR
                            </div>
                            <pre className="raw-log stderr">
                              {item.result.stderr}
                            </pre>
                          </div>
                        )}
                      </div>
                    </details>
                  )}
                </div>
              </article>
            );
          })
        )}
        <div ref={timelineEndRef} />
      </div>

      {(() => {
        if (!runtime.pendingApprovalId) return null;
        const pendingItem = runtime.timeline.find(
          (it): it is CommandTimelineItem =>
            it.kind === "command" && it.id === runtime.pendingApprovalId
        );
        if (!pendingItem) return null;
        const isEscalated = pendingItem.planned.safety.escalated;
        return (
          <div
            className={`pinned-approval-bar ${isEscalated ? "escalated" : ""}`}
            role="region"
            aria-label="承認待ちのコマンド"
          >
            <div className="pinned-approval-info">
              <ShieldAlert
                size={16}
                color={isEscalated ? "var(--danger)" : "var(--warn)"}
              />
              <strong>承認待ち:</strong>
              <code
                className="pinned-approval-cmd"
                title={pendingItem.planned.command}
              >
                $ {pendingItem.planned.command}
              </code>
            </div>
            <div style={{ display: "flex", alignItems: "center", gap: "6px" }}>
              <button
                type="button"
                className="btn btn-approve btn-sm"
                onClick={() => {
                  const pw = sudoPassword || undefined;
                  setSudoPassword("");
                  sessionRunner.resolveApproval(sKey, {
                    action: "approve",
                    command: pendingItem.planned.command,
                    edited: false,
                    sudoPassword: pw,
                  });
                }}
              >
                <CheckCircle2 size={13} />
                Approve &amp; Run
              </button>
              <button
                type="button"
                className="btn btn-sm"
                onClick={() => {
                  setEditingCmdId(pendingItem.id);
                  setEditDraft(pendingItem.planned.command);
                  timelineEndRef.current?.scrollIntoView({
                    behavior: "smooth",
                    block: "end",
                  });
                }}
              >
                <Edit3 size={12} />
                Edit
              </button>
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() =>
                  sessionRunner.resolveApproval(sKey, { action: "skip" })
                }
              >
                <SkipForward size={12} />
                Skip
              </button>
            </div>
          </div>
        );
      })()}

      {isArchived ? (
        <div className="archived-banner" role="status">
          <Archive size={15} />
          <span>
            このセッションはアーカイブ済み（切断済み・読み取り専用）です。追加の指示やコマンド実行はできません。ログ閲覧・作業報告書出力・運用ノート更新提案のみ利用できます。
          </span>
        </div>
      ) : (
        <div className="composer">
          <div className="ref-context-bar" aria-label="参照資料ディレクトリ">
            <span className="ref-context-label">
              <FolderOpen size={12} />
              参照資料:
            </span>
            {resolvedRefs.map((refDir) => (
              <span
                key={`${refDir.scope}-${refDir.id}`}
                className={`ref-chip ${refDir.scope === "session" ? "session" : ""} ${!refDir.exists ? "missing" : ""}`}
                title={`${refDir.path} (${refDir.scope === "target" ? "ターゲット常設" : "このセッション限定"})${refDir.is_git_repo ? ` · git:${refDir.git_branch ?? "detached"}${refDir.git_dirty ? " (dirty)" : ""}` : ""}${!refDir.exists ? " · ディレクトリが見つかりません" : ""}`}
              >
                <FolderGit2 size={11} />
                <span className="mono">{refDir.label || refDir.id}</span>
                {refDir.is_git_repo && refDir.git_branch && (
                  <span className="ref-chip-branch">
                    <GitBranch size={10} />
                    {refDir.git_branch}
                    {refDir.git_dirty ? "*" : ""}
                  </span>
                )}
                <span className="ref-chip-scope">
                  {refDir.scope === "target" ? "Target" : "Session"}
                </span>
                {!refDir.exists && <span>(未検出)</span>}
                {refDir.scope === "session" && (
                  <button
                    type="button"
                    className="ref-chip-remove"
                    disabled={refsBusy}
                    onClick={() => void handleRemoveSessionRef(refDir.id)}
                    title="このセッションから参照を解除"
                    aria-label={`${refDir.id} の参照を解除`}
                  >
                    <X size={11} />
                  </button>
                )}
              </span>
            ))}
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              style={{ padding: "2px 8px", fontSize: "11px" }}
              disabled={refsBusy}
              onClick={() => void handlePickSessionRefDir()}
              title="このセッションで AI が Read-only 参照できるローカルフォルダを追加"
            >
              <FolderPlus size={12} />
              資料フォルダを追加
            </button>
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              style={{ padding: "2px 7px", fontSize: "11px" }}
              disabled={refsBusy}
              onClick={() => setManualRefOpen((v) => !v)}
              title="パスを直接入力して追加"
            >
              パス入力
            </button>
          </div>

          {manualRefOpen && (
            <form
              className="ref-manual-form"
              onSubmit={(e) => {
                e.preventDefault();
                void handleAddManualSessionRef();
              }}
            >
              <input
                type="text"
                className="mono"
                style={{ flex: "1 1 220px" }}
                value={manualRefPath}
                onChange={(e) => setManualRefPath(e.target.value)}
                placeholder="例: ~/src/composer-dags"
                autoFocus
              />
              <input
                type="text"
                style={{ flex: "0 1 150px" }}
                value={manualRefLabel}
                onChange={(e) => setManualRefLabel(e.target.value)}
                placeholder="ラベル（任意）"
              />
              <button
                type="submit"
                className="btn btn-primary btn-sm"
                disabled={!manualRefPath.trim() || refsBusy}
              >
                追加
              </button>
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() => setManualRefOpen(false)}
              >
                キャンセル
              </button>
            </form>
          )}

          {refsNotice && (
            <div
              className="msg-notice error"
              style={{ marginBottom: "6px", padding: "5px 10px", fontSize: "12px" }}
            >
              {refsNotice}
            </div>
          )}

          <div className="composer-box">
            <textarea
              value={input}
              onChange={(e) => setInput(e.target.value)}
              onKeyDown={handleKeyDown}
              placeholder={`${target.display_name} への指示を自然言語で入力（Cmd + Enter で送信）`}
              disabled={busy || !runtime.loaded}
              rows={2}
            />
            {busy ? (
              <button
                type="button"
                className="btn btn-danger"
                onClick={() => sessionRunner.stopSession(sKey)}
                title="このセッションの処理を停止"
              >
                <Square size={14} />
                停止
              </button>
            ) : (
              <button
                type="button"
                className="btn btn-primary"
                disabled={!input.trim() || !runtime.loaded}
                onClick={() => handleSend(input)}
              >
                <Send size={14} />
                送信
              </button>
            )}
          </div>
          {(runtime.statusLabel || (runtime.runStatus === "paused_max_steps" && !busy)) && (
            <div className="composer-hint">
              <span>
                {runtime.statusLabel && (
                  <span style={{ color: "var(--accent)" }}>
                    ● {runtime.statusLabel}
                  </span>
                )}
              </span>
              {runtime.runStatus === "paused_max_steps" && !busy && (
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  style={{ padding: "2px 9px", fontSize: "11.5px" }}
                  onClick={handleContinue}
                >
                  <Play size={11} />
                  作業を続ける (+{maxSteps})
                </button>
              )}
            </div>
          )}
        </div>
      )}

      {bridgeNotice && (
        <div className="conn-banner fail" style={{ padding: "6px 18px" }}>
          <span>{bridgeNotice}</span>
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            onClick={() => setBridgeNotice(null)}
          >
            閉じる
          </button>
        </div>
      )}

      {terminalOpen ? (
        <SessionTerminal
          target={target}
          timeline={runtime.timeline}
          runningHuman={runtime.runningHuman}
          readOnly={isArchived}
          draftCommand={terminalDraft}
          shareWithAi={shareHumanWithAi}
          onToggleShareWithAi={setShareHumanWithAi}
          onRunHumanCommand={(cmd, sudoPassword) =>
            sessionRunner.runHumanCommand(
              target,
              sessionMeta.session_id,
              cmd,
              shareHumanWithAi,
              sudoPassword
            )
          }
          onOpenExternalTerminal={(cmd) => void handleOpenExternalTerminal(cmd)}
          onClose={() => setTerminalOpen(false)}
        />
      ) : (
        <button
          type="button"
          className="terminal-collapsed-bar"
          onClick={() => setTerminalOpen(true)}
          title="ターミナルを開く (Cmd+J)"
          aria-label="ターミナルを開く"
        >
          <span className="terminal-header-left">
            <Terminal size={13} color="var(--accent)" />
            <span style={{ fontWeight: 600, fontSize: "12px" }}>ターミナル</span>
            <span className="mono" style={{ fontSize: "11px", color: "var(--text-muted)" }}>
              ({terminalEntryCount})
            </span>
            {runtime.runningHuman && (
              <span className="badge badge-human" style={{ padding: "0 6px", fontSize: "10px" }}>
                <Loader2 size={10} className="spin" /> 実行中
              </span>
            )}
          </span>
          <span className="terminal-header-right">
            <span className="mono" style={{ fontSize: "10.5px", color: "var(--text-muted)" }}>
              ⌘J
            </span>
            <ChevronUp size={15} color="var(--text-muted)" />
          </span>
        </button>
      )}
        </div>

        {planOpen && (
          <PlanProgressSidebar
            runtime={runtime}
            archived={isArchived}
            maxSteps={maxSteps}
            onContinue={handleContinue}
            onStop={() => sessionRunner.stopSession(sKey)}
            onProposeRunbook={() => setRunbookOpen(true)}
            onExportReport={() => setReportOpen(true)}
          />
        )}
      </div>

      <RunbookDiffModal
        open={runbookOpen}
        target={target}
        sessionId={sessionMeta.session_id}
        onClose={() => setRunbookOpen(false)}
        onApplied={onTargetUpdated}
      />

      <ReportExportModal
        open={reportOpen}
        target={target}
        sessionId={sessionMeta.session_id}
        onClose={() => setReportOpen(false)}
      />
    </div>
  );
}
