import { useMemo } from "react";
import {
  AlertCircle,
  BookOpenCheck,
  CheckCircle2,
  Circle,
  FileSpreadsheet,
  ListChecks,
  Loader2,
  Play,
  SkipForward,
  Square,
} from "lucide-react";
import type {
  CommandTimelineItem,
  HumanCommandTimelineItem,
  LocalRefTimelineItem,
  PlanStep,
  SessionRuntimeState,
  WebFetchTimelineItem,
} from "../types";

interface PlanProgressSidebarProps {
  runtime: SessionRuntimeState;
  archived: boolean;
  maxSteps: number;
  onContinue: () => void;
  onStop: () => void;
  onProposeRunbook: () => void;
  onExportReport: () => void;
}

function deriveFallbackSteps(runtime: SessionRuntimeState): PlanStep[] {
  const steps: PlanStep[] = [];
  for (const item of runtime.timeline) {
    if (item.kind === "web_fetch") {
      steps.push({
        title: item.result?.title || `Web 参照: ${item.url}`,
        status:
          item.state === "completed"
            ? "done"
            : item.state === "fetching"
              ? "in_progress"
              : "blocked",
        detail: item.purpose || item.url,
      });
    } else if (item.kind === "local_ref") {
      steps.push({
        title:
          item.request.purpose ||
          `資料参照: ${item.request.source_id} (${item.request.action})`,
        status:
          item.state === "completed"
            ? "done"
            : item.state === "reading"
              ? "in_progress"
              : "blocked",
        detail:
          item.result?.summary ||
          item.request.path ||
          item.request.query ||
          item.request.source_id,
      });
    } else if (item.kind === "command") {
      const status =
        item.state === "completed"
          ? "done"
          : item.state === "running"
            ? "in_progress"
            : item.state === "pending_approval"
              ? "blocked"
              : item.state === "skipped"
                ? "skipped"
                : "blocked";
      steps.push({
        title: item.planned.purpose || item.executedCommand,
        status,
        detail: item.executedCommand,
      });
    } else if (item.kind === "human_command") {
      steps.push({
        title: `手動実行: ${item.requestedCommand}`,
        status:
          item.state === "completed"
            ? "done"
            : item.state === "running"
              ? "in_progress"
              : "blocked",
        detail: item.executedCommand,
      });
    }
  }
  return steps;
}

export function PlanProgressSidebar({
  runtime,
  archived,
  maxSteps,
  onContinue,
  onStop,
  onProposeRunbook,
  onExportReport,
}: PlanProgressSidebarProps) {
  const hasExplicitPlan = runtime.planSteps.length > 0;

  const steps = useMemo(
    () => (hasExplicitPlan ? runtime.planSteps : deriveFallbackSteps(runtime)),
    [hasExplicitPlan, runtime]
  );

  const stats = useMemo(() => {
    let readonlyAuto = 0;
    let writeApproved = 0;
    let human = 0;
    let web = 0;
    let localRef = 0;

    for (const item of runtime.timeline) {
      if (item.kind === "command") {
        const c = item as CommandTimelineItem;
        if (c.state === "completed") {
          if (c.approvalMode === "auto_readonly") readonlyAuto += 1;
          else writeApproved += 1;
        }
      } else if (item.kind === "human_command") {
        if ((item as HumanCommandTimelineItem).state === "completed") human += 1;
      } else if (item.kind === "web_fetch") {
        if ((item as WebFetchTimelineItem).state === "completed") web += 1;
      } else if (item.kind === "local_ref") {
        if ((item as LocalRefTimelineItem).state === "completed") localRef += 1;
      }
    }

    return { readonlyAuto, writeApproved, human, web, localRef };
  }, [runtime.timeline]);

  const doneCount = steps.filter(
    (s) => s.status === "done" || s.status === "skipped"
  ).length;
  const pct = steps.length > 0 ? Math.round((doneCount / steps.length) * 100) : 0;

  const busy =
    runtime.runStatus === "running" ||
    runtime.runStatus === "waiting_approval";

  const statusMeta = (() => {
    if (archived) {
      return { label: "アーカイブ済み", cls: "badge badge-muted" };
    }
    switch (runtime.runStatus) {
      case "running":
        return { label: "実行中", cls: "badge badge-human" };
      case "waiting_approval":
        return { label: "承認待ち", cls: "badge badge-warn" };
      case "paused_max_steps":
        return { label: "一時停止", cls: "badge badge-warn" };
      default:
        return steps.length > 0 && doneCount === steps.length
          ? { label: "完了", cls: "badge badge-safe" }
          : { label: "待機中", cls: "badge badge-muted" };
    }
  })();

  const statSummary = [
    stats.readonlyAuto > 0 ? `RO ${stats.readonlyAuto}` : null,
    stats.writeApproved > 0 ? `Write ${stats.writeApproved}` : null,
    stats.human > 0 ? `手動 ${stats.human}` : null,
    stats.localRef > 0 ? `資料 ${stats.localRef}` : null,
    stats.web > 0 ? `Web ${stats.web}` : null,
  ]
    .filter(Boolean)
    .join(" · ");

  return (
    <aside className="plan-sidebar" aria-label="作業計画と進捗状況">
      <div className="plan-sidebar-header">
        <div style={{ display: "flex", alignItems: "center", gap: "6px" }}>
          <ListChecks size={14} color="var(--accent)" />
          <span style={{ fontWeight: 600, fontSize: "12.5px" }}>計画・進捗</span>
        </div>
      </div>

      <div className="plan-sidebar-body">
        <div className="plan-status-card">
          <div className="plan-status-top">
            <span className={statusMeta.cls}>
              {runtime.runStatus === "running" && (
                <Loader2 size={10} className="spin" />
              )}
              {statusMeta.label}
            </span>
            {steps.length > 0 && (
              <span className="mono" style={{ fontSize: "11px", color: "var(--text-secondary)" }}>
                {doneCount}/{steps.length} ({pct}%)
              </span>
            )}
          </div>

          {steps.length > 0 && (
            <div
              className="progress-track"
              role="progressbar"
              aria-valuenow={pct}
              aria-valuemin={0}
              aria-valuemax={100}
            >
              <div className="progress-fill" style={{ width: `${pct}%` }} />
            </div>
          )}

          {runtime.statusLabel && (
            <div className="plan-live-label">{runtime.statusLabel}</div>
          )}

          {statSummary && (
            <div className="mono" style={{ fontSize: "10.5px", color: "var(--text-muted)" }}>
              {statSummary}
            </div>
          )}

          {!archived && runtime.runStatus === "paused_max_steps" && (
            <button
              type="button"
              className="btn btn-primary btn-sm"
              style={{ width: "100%", marginTop: "2px" }}
              onClick={onContinue}
            >
              <Play size={12} />
              作業を続ける (+{maxSteps})
            </button>
          )}

          {!archived && busy && (
            <button
              type="button"
              className="btn btn-danger btn-sm"
              style={{ width: "100%", marginTop: "2px" }}
              onClick={onStop}
            >
              <Square size={11} />
              停止
            </button>
          )}
        </div>

        <section className="plan-section">
          {steps.length === 0 ? (
            <div className="plan-empty">
              指示を送信すると、作業計画と各ステップの進捗が表示されます。
            </div>
          ) : (
            <ol className="plan-step-list">
              {steps.map((step, idx) => (
                <li key={`${step.title}-${idx}`} className={`plan-step-item ${step.status}`}>
                  <span className="plan-step-icon" aria-hidden="true">
                    {step.status === "done" && (
                      <CheckCircle2 size={13} color="var(--safe)" />
                    )}
                    {step.status === "in_progress" && (
                      <Loader2 size={13} className="spin" color="var(--accent)" />
                    )}
                    {step.status === "blocked" && (
                      <AlertCircle size={13} color="var(--warn)" />
                    )}
                    {step.status === "skipped" && (
                      <SkipForward size={13} color="var(--text-muted)" />
                    )}
                    {step.status === "pending" && (
                      <Circle size={13} color="var(--text-muted)" />
                    )}
                  </span>
                  <div className="plan-step-text">
                    <div className="plan-step-title">{step.title}</div>
                    {step.detail && (
                      <div className="plan-step-detail mono">{step.detail}</div>
                    )}
                  </div>
                </li>
              ))}
            </ol>
          )}
        </section>
      </div>

      <div className="plan-sidebar-footer">
        <button
          type="button"
          className="btn btn-sm"
          style={{ width: "100%" }}
          disabled={busy || runtime.timeline.length === 0}
          onClick={onExportReport}
          title="操作ミスや重複を除いた Markdown 作業報告書を生成・保存"
        >
          <FileSpreadsheet size={13} color="var(--accent)" />
          作業報告書 (.md)
        </button>
        <button
          type="button"
          className="btn btn-ghost btn-sm"
          style={{ width: "100%" }}
          disabled={busy || runtime.timeline.length === 0}
          onClick={onProposeRunbook}
          title="このセッションの知見を targets/<id>.md へ追記提案"
        >
          <BookOpenCheck size={13} color="var(--accent)" />
          運用ノート更新
        </button>
      </div>
    </aside>
  );
}
