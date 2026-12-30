import type {
  ApprovalMode,
  ChatMessage,
  FilterStats,
  PlannedCommand,
  PlanStep,
  PlanStepStatus,
  RiskLevel,
  SessionLogEntry,
  SessionRuntimeState,
  SnapshotDiff,
  TimelineItem,
} from "./types";

function formatShortTime(ts: string): string {
  const d = new Date(ts);
  if (Number.isNaN(d.getTime())) return ts;
  return d.toLocaleTimeString("ja-JP", {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function asString(v: unknown, fallback = ""): string {
  return typeof v === "string" ? v : fallback;
}

function asNullableString(v: unknown): string | null {
  return typeof v === "string" && v.trim() ? v : null;
}

function asRisk(v: unknown, fallback: RiskLevel = "write"): RiskLevel {
  return v === "read_only" || v === "write" ? v : fallback;
}

/**
 * Reconstruct interactive timeline items and LLM chat history from persisted JSONL audit entries
 * so users can seamlessly switch back into any previous session and continue inspecting or chatting.
 */
export function hydrateSessionFromEntries(
  entries: SessionLogEntry[]
): SessionRuntimeState {
  const timeline: TimelineItem[] = [];
  const history: ChatMessage[] = [];
  let planSteps: PlanStep[] = [];
  let pendingFeedback: string[] = [];

  const flushFeedbackToHistory = () => {
    if (pendingFeedback.length === 0) return;
    const toolMsg = [
      "Command execution results from target:",
      ...pendingFeedback.map((part, i) => `--- Result ${i + 1} ---\n${part}`),
      "Analyze these results and respond in the required JSON format.",
    ].join("\n\n");
    history.push({ role: "user", content: toolMsg });
    pendingFeedback = [];
  };

  entries.forEach((entry, idx) => {
    const p = entry.payload ?? {};
    const id = `hist-${idx}-${entry.timestamp}`;
    const time = formatShortTime(entry.timestamp);

    if (entry.kind === "user_prompt") {
      flushFeedbackToHistory();
      const prompt = asString(p.prompt);
      if (prompt) {
        timeline.push({ id, kind: "user", text: prompt, timestamp: time });
        history.push({ role: "user", content: prompt });
      }
      return;
    }

    if (entry.kind === "llm_plan") {
      flushFeedbackToHistory();
      const thought = asString(p.thought);
      const summary = asString(p.summary);
      const status = asString(p.status, "done");
      const riskLevel = asRisk(p.risk_level, "read_only");
      const rollbackHint = asNullableString(p.rollback_hint);
      const raw = asString(p.raw_response);
      const commands = Array.isArray(p.commands) ? p.commands : [];
      const webFetches = Array.isArray(p.web_fetches) ? p.web_fetches : [];
      const localRefs = Array.isArray(p.local_refs) ? p.local_refs : [];
      if (Array.isArray(p.plan_steps) && p.plan_steps.length > 0) {
        const parsedSteps: PlanStep[] = [];
        for (const item of p.plan_steps) {
          if (!item || typeof item !== "object") continue;
          const rec = item as Record<string, unknown>;
          const title = asString(rec.title).trim();
          if (!title) continue;
          const rawStatus = asString(rec.status, "pending");
          const status: PlanStepStatus =
            rawStatus === "done" ||
            rawStatus === "in_progress" ||
            rawStatus === "blocked" ||
            rawStatus === "skipped"
              ? rawStatus
              : "pending";
          parsedSteps.push({
            title,
            status,
            detail: asNullableString(rec.detail),
          });
        }
        if (parsedSteps.length > 0) {
          planSteps = parsedSteps;
        }
      }

      if (summary.trim() || thought.trim()) {
        timeline.push({
          id,
          kind: "assistant",
          thought,
          summary,
          riskLevel,
          rollbackHint,
          isFinal:
            status === "done" ||
            (commands.length === 0 &&
              webFetches.length === 0 &&
              localRefs.length === 0),
          timestamp: time,
        });
      }

      history.push({
        role: "assistant",
        content:
          raw ||
          JSON.stringify({
            thought,
            status,
            summary,
            risk_level: riskLevel,
            commands,
            rollback_hint: rollbackHint,
          }),
      });
      return;
    }

    if (entry.kind === "command_executed") {
      const executedCmd = asString(p.command);
      const approvalMode = asString(p.approval_mode, "approved") as ApprovalMode;
      const effectiveRisk = asRisk(
        p.effective_risk,
        approvalMode === "auto_readonly" ? "read_only" : "write"
      );
      const escalated = Boolean(p.escalated);
      const reason = asString(p.safety_reason);
      const stdout = asString(p.stdout);
      const stderr = asString(p.stderr);
      const exitCode = typeof p.exit_code === "number" ? p.exit_code : null;
      const timedOut = Boolean(p.timed_out);
      const durationMs = typeof p.duration_ms === "number" ? p.duration_ms : 0;
      const llmOutput =
        asString(p.llm_output) ||
        `EXIT_CODE: ${exitCode ?? "unknown"}\nSTDOUT:\n${stdout}\nSTDERR:\n${stderr}`;

      const planned: PlannedCommand = {
        command: asString(p.original_command) || asString(p.requested_command) || executedCmd,
        purpose: asString(p.purpose),
        risk_level: effectiveRisk,
        impact: asNullableString(p.impact),
        rollback_hint: asNullableString(p.rollback_hint),
        safety: {
          effective_risk: effectiveRisk,
          llm_risk: escalated ? "read_only" : effectiveRisk,
          escalated,
          reason,
        },
      };

      timeline.push({
        id,
        kind: "command",
        planned,
        executedCommand: executedCmd,
        state: "completed",
        approvalMode,
        result: {
          command: executedCmd,
          stdout,
          stderr,
          exit_code: exitCode,
          timed_out: timedOut,
          duration_ms: durationMs,
          llm_output: llmOutput,
          truncated: Boolean(p.truncated),
          filter_stats: (p.filter_stats as FilterStats | null | undefined) ?? null,
          snapshot_diff: (p.snapshot_diff as SnapshotDiff | null | undefined) ?? null,
        },
      });

      pendingFeedback.push(
        `COMMAND: ${executedCmd}\nAPPROVAL: ${approvalMode}\n${llmOutput}`
      );
      return;
    }

    if (entry.kind === "human_command_executed") {
      flushFeedbackToHistory();
      const executedCmd = asString(p.command);
      const requestedCmd = asString(p.requested_command) || executedCmd;
      const shareWithAi = p.share_with_ai !== false;
      const stdout = asString(p.stdout);
      const stderr = asString(p.stderr);
      const exitCode = typeof p.exit_code === "number" ? p.exit_code : null;
      const timedOut = Boolean(p.timed_out);
      const durationMs = typeof p.duration_ms === "number" ? p.duration_ms : 0;
      const llmOutput =
        asString(p.llm_output) ||
        `EXIT_CODE: ${exitCode ?? "unknown"}\nSTDOUT:\n${stdout}\nSTDERR:\n${stderr}`;

      timeline.push({
        id,
        kind: "human_command",
        requestedCommand: requestedCmd,
        executedCommand: executedCmd,
        state: "completed",
        shareWithAi,
        result: {
          command: executedCmd,
          stdout,
          stderr,
          exit_code: exitCode,
          timed_out: timedOut,
          duration_ms: durationMs,
          llm_output: llmOutput,
          truncated: Boolean(p.truncated),
          filter_stats: (p.filter_stats as FilterStats | null | undefined) ?? null,
        },
        timestamp: time,
      });

      if (shareWithAi) {
        history.push({
          role: "user",
          content: `[Human ran command directly in session terminal]\nCOMMAND: ${executedCmd}\n${llmOutput}`,
        });
      }
      return;
    }

    if (entry.kind === "web_fetched") {
      const url = asString(p.url);
      const finalUrl = asString(p.final_url) || url;
      const title = asNullableString(p.title);
      const content = asString(p.content);
      const statusCode = typeof p.status_code === "number" ? p.status_code : 200;
      const durationMs = typeof p.duration_ms === "number" ? p.duration_ms : 0;
      const contentType = asString(p.content_type, "text/html");
      const purpose = asString(p.purpose);
      const initiatedByLlm = Boolean(p.initiated_by_llm);

      timeline.push({
        id,
        kind: "web_fetch",
        url,
        purpose,
        initiatedByLlm,
        state: "completed",
        result: {
          url,
          final_url: finalUrl,
          title,
          content_type: contentType,
          status_code: statusCode,
          content,
          truncated: Boolean(p.truncated),
          duration_ms: durationMs,
        },
        timestamp: time,
      });

      pendingFeedback.push(
        `<external_web_content url="${finalUrl}" title="${title ?? ""}">\n${content}\n</external_web_content>`
      );
      return;
    }

    if (entry.kind === "local_ref_read") {
      const sourceId = asString(p.source_id);
      const sourceLabel = asNullableString(p.source_label);
      const sourceScope = asString(p.source_scope, "target");
      const action = asString(p.action, "read");
      const path = asNullableString(p.path);
      const query = asNullableString(p.query);
      const purpose = asString(p.purpose);
      const summary = asString(p.summary);
      const content = asString(p.content);
      const durationMs = typeof p.duration_ms === "number" ? p.duration_ms : 0;
      const maskedSecrets =
        typeof p.masked_secrets === "number" ? p.masked_secrets : 0;
      const gitBranch = asNullableString(p.git_branch);
      const gitDirty = Boolean(p.git_dirty);

      timeline.push({
        id,
        kind: "local_ref",
        request: {
          source_id: sourceId,
          action,
          path,
          query,
          purpose,
        },
        state: "completed",
        result: {
          source_id: sourceId,
          source_label: sourceLabel,
          source_scope: sourceScope,
          action,
          path,
          query,
          summary,
          content,
          truncated: Boolean(p.truncated),
          masked_secrets: maskedSecrets,
          duration_ms: durationMs,
          git_branch: gitBranch,
          git_dirty: gitDirty,
        },
        timestamp: time,
      });

      const branchAttr = gitBranch
        ? ` git_branch="${gitBranch}"${gitDirty ? ' git_dirty="true"' : ""}`
        : "";
      pendingFeedback.push(
        `<local_reference_content source="${sourceId}" scope="${sourceScope}" action="${action}" summary="${summary}"${branchAttr}>\n${content}\n</local_reference_content>`
      );
      return;
    }

    if (entry.kind === "command_skipped") {
      const cmd = asString(p.command);
      const planned: PlannedCommand = {
        command: cmd,
        purpose: asString(p.purpose),
        risk_level: "write",
        impact: asNullableString(p.impact),
        rollback_hint: asNullableString(p.rollback_hint),
        safety: {
          effective_risk: "write",
          llm_risk: "write",
          escalated: false,
          reason: "Skipped by user",
        },
      };
      timeline.push({
        id,
        kind: "command",
        planned,
        executedCommand: cmd,
        state: "skipped",
      });
      pendingFeedback.push(`COMMAND: ${cmd}\nSTATUS: SKIPPED BY USER`);
      return;
    }

    if (entry.kind === "error") {
      const msg = asString(p.error, "Unknown error");
      timeline.push({
        id,
        kind: "notice",
        tone: "error",
        text: msg,
        timestamp: time,
      });
    }
  });

  flushFeedbackToHistory();
  return {
    loaded: true,
    timeline,
    history,
    planSteps,
    runStatus: "idle",
    statusLabel: null,
    pendingApprovalId: null,
    runningHuman: false,
    hasUnread: false,
  };
}
