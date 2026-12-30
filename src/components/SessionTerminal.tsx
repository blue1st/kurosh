import { useEffect, useMemo, useRef, useState } from "react";
import {
  ChevronDown,
  CornerDownLeft,
  ExternalLink,
  KeyRound,
  Loader2,
  Terminal as TerminalIcon,
  User,
} from "lucide-react";
import type {
  CommandTimelineItem,
  HumanCommandTimelineItem,
  TargetRecord,
  TimelineItem,
} from "../types";

interface SessionTerminalProps {
  target: TargetRecord;
  timeline: TimelineItem[];
  runningHuman: boolean;
  readOnly?: boolean;
  draftCommand?: { text: string; seq: number } | null;
  shareWithAi: boolean;
  onToggleShareWithAi: (val: boolean) => void;
  onRunHumanCommand: (command: string, sudoPassword?: string) => Promise<void>;
  onOpenExternalTerminal?: (command: string) => void;
  onClose: () => void;
}

function commandNeedsSudo(target: TargetRecord, cmd: string): boolean {
  if (target.kind !== "ssh" && target.kind !== "local" && target.kind !== "cli") {
    return false;
  }
  return /(?:^|[;&|]\s*)sudo(?:\s|$)/.test(cmd.trim());
}

function outputNeedsSudoTty(stderr?: string | null): boolean {
  if (!stderr) return false;
  return (
    stderr.includes("a terminal is required to read the password") ||
    stderr.includes("a password is required") ||
    stderr.includes("パスワードが必要です")
  );
}

type ActorFilter = "all" | "ai" | "human";

function promptLabel(target: TargetRecord): string {
  switch (target.kind) {
    case "ssh":
      return `ssh:${target.access.ssh_alias || target.id}`;
    case "local":
      return `local:${target.access.working_dir || "~"}`;
    case "k8s":
      return `k8s:${target.access.namespace || target.access.kube_context || target.id}`;
    case "gcloud":
      return `gcloud:${target.access.gcp_project || target.id}`;
    case "aws":
      return `aws:${target.access.aws_profile || target.id}`;
    case "cloudflare":
      return `wrangler:${target.access.service_name || target.id}`;
    case "cli":
      return `${target.access.cli_binary || "cli"}:${target.id}`;
  }
}

function placeholderFor(target: TargetRecord): string {
  switch (target.kind) {
    case "ssh":
      return "コマンドを入力して Enter（例: tail -n 50 /var/log/nginx/error.log）";
    case "local":
      return "ローカルコマンドを入力して Enter（例: brew outdated / df -h）";
    case "k8s":
      return "kubectl コマンドを入力（--context / -n は自動付与されます。例: kubectl get pods）";
    case "gcloud":
      return "gcloud コマンドを入力（--project / --region 自動付与）";
    case "aws":
      return "aws コマンドを入力（--profile / --region / --no-cli-pager 自動付与）";
    case "cloudflare":
      return "wrangler コマンドを入力（例: wrangler deployments list）";
    case "cli":
      return "CLI コマンドを入力して Enter";
  }
}

export function SessionTerminal({
  target,
  timeline,
  runningHuman,
  readOnly = false,
  draftCommand = null,
  shareWithAi,
  onToggleShareWithAi,
  onRunHumanCommand,
  onOpenExternalTerminal,
  onClose,
}: SessionTerminalProps) {
  const [height, setHeight] = useState(250);
  const [filter, setFilter] = useState<ActorFilter>("all");
  const [cmdInput, setCmdInput] = useState("");
  const [sudoPassword, setSudoPassword] = useState("");
  const [historyIdx, setHistoryIdx] = useState<number>(-1);

  const outputEndRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const sudoPwRef = useRef<HTMLInputElement>(null);
  const draggingRef = useRef<{ startY: number; startHeight: number } | null>(
    null
  );

  const showSudoBar = !readOnly && commandNeedsSudo(target, cmdInput);

  const entries = useMemo(() => {
    const all = timeline.filter(
      (it): it is CommandTimelineItem | HumanCommandTimelineItem =>
        (it.kind === "command" && it.state !== "pending_approval") ||
        it.kind === "human_command"
    );
    if (filter === "ai") return all.filter((it) => it.kind === "command");
    if (filter === "human") {
      return all.filter((it) => it.kind === "human_command");
    }
    return all;
  }, [timeline, filter]);

  const humanHistory = useMemo(() => {
    return timeline
      .filter((it): it is HumanCommandTimelineItem => it.kind === "human_command")
      .map((it) => it.requestedCommand);
  }, [timeline]);

  useEffect(() => {
    outputEndRef.current?.scrollIntoView({ behavior: "smooth" });
  }, [entries.length, runningHuman]);

  useEffect(() => {
    if (!draftCommand || readOnly) return;
    setCmdInput(draftCommand.text);
    setSudoPassword("");
    setHistoryIdx(-1);
    requestAnimationFrame(() => {
      if (commandNeedsSudo(target, draftCommand.text)) {
        sudoPwRef.current?.focus();
      } else {
        inputRef.current?.focus();
      }
    });
  }, [draftCommand, readOnly, target]);

  useEffect(() => {
    const onPointerMove = (e: PointerEvent) => {
      if (!draggingRef.current) return;
      const delta = draggingRef.current.startY - e.clientY;
      const next = Math.min(540, Math.max(160, draggingRef.current.startHeight + delta));
      setHeight(next);
    };
    const onPointerUp = () => {
      draggingRef.current = null;
    };
    window.addEventListener("pointermove", onPointerMove);
    window.addEventListener("pointerup", onPointerUp);
    return () => {
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerup", onPointerUp);
    };
  }, []);

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const trimmed = cmdInput.trim();
    if (!trimmed || runningHuman) return;
    const pw = showSudoBar ? sudoPassword : "";
    setCmdInput("");
    setSudoPassword("");
    setHistoryIdx(-1);
    await onRunHumanCommand(trimmed, pw || undefined);
    inputRef.current?.focus();
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowUp") {
      if (humanHistory.length === 0) return;
      e.preventDefault();
      const nextIdx =
        historyIdx === -1
          ? humanHistory.length - 1
          : Math.max(0, historyIdx - 1);
      setHistoryIdx(nextIdx);
      setCmdInput(humanHistory[nextIdx]);
    } else if (e.key === "ArrowDown") {
      if (historyIdx === -1) return;
      e.preventDefault();
      const nextIdx = historyIdx + 1;
      if (nextIdx >= humanHistory.length) {
        setHistoryIdx(-1);
        setCmdInput("");
      } else {
        setHistoryIdx(nextIdx);
        setCmdInput(humanHistory[nextIdx]);
      }
    }
  };

  return (
    <section
      className="terminal-pane"
      style={{ height: `${height}px` }}
      aria-label="セッションターミナル"
    >
      <div
        className="terminal-resizer"
        onPointerDown={(e) => {
          draggingRef.current = { startY: e.clientY, startHeight: height };
        }}
        title="ドラッグしてターミナルの高さを調整"
      />

      <div className="terminal-header">
        <div className="terminal-header-left">
          <TerminalIcon size={13} color="var(--accent)" />
          <span style={{ fontWeight: 600, fontSize: "12px" }}>ターミナル</span>
          <span className="mono" style={{ fontSize: "11px", color: "var(--text-muted)" }}>
            ({entries.length})
          </span>

          <div className="terminal-filter-group" role="group" aria-label="表示フィルタ">
            {(
              [
                ["all", "すべて"],
                ["ai", "AI"],
                ["human", "手動"],
              ] as const
            ).map(([k, label]) => (
              <button
                key={k}
                type="button"
                className={`terminal-filter-btn ${filter === k ? "active" : ""}`}
                onClick={() => setFilter(k)}
              >
                {label}
              </button>
            ))}
          </div>
        </div>

        <div className="terminal-header-right">
          {readOnly ? (
            <span className="badge badge-muted">読み取り専用</span>
          ) : (
            <label
              className="checkbox-row"
              style={{ fontSize: "11.5px", cursor: "pointer", alignItems: "center" }}
              title="手動実行したコマンドと結果をこのセッションの LLM 会話文脈にも共有します（OFF でも監査ログ JSONL には必ず記録されます）"
            >
              <input
                type="checkbox"
                style={{ marginTop: 0 }}
                checked={shareWithAi}
                onChange={(e) => onToggleShareWithAi(e.target.checked)}
              />
              <span>AI にも結果を共有</span>
            </label>
          )}

          {!readOnly && onOpenExternalTerminal && (
            <button
              type="button"
              className="mini-icon-btn"
              onClick={() => onOpenExternalTerminal(cmdInput)}
              title="macOS Terminal.app で対話セッションを開く"
              aria-label="Terminal.app で開く"
            >
              <ExternalLink size={13} />
            </button>
          )}

          <button
            type="button"
            className="mini-icon-btn"
            onClick={onClose}
            title="ターミナルを閉じる (Cmd+J)"
            aria-label="ターミナルを閉じる"
          >
            <ChevronDown size={15} />
          </button>
        </div>
      </div>

      <div
        className="terminal-scroll"
        onClick={() => {
          const sel = window.getSelection()?.toString();
          if (!sel) inputRef.current?.focus();
        }}
      >
        {entries.length === 0 ? (
          <div className="terminal-empty">
            まだコマンド実行履歴がありません。AI による実行結果と、下のプロンプトからの手動実行結果がここに記録されます（全操作はセッション JSONL に保存されます）。
          </div>
        ) : (
          entries.map((entry) => {
            const isHuman = entry.kind === "human_command";
            const cmdText = entry.executedCommand;
            const res = entry.result;
            const isRunning = entry.state === "running";
            const isSkipped = !isHuman && entry.state === "skipped";

            return (
              <div key={entry.id} className="terminal-entry">
                <div className="terminal-entry-cmd">
                  <span
                    className={
                      isHuman
                        ? "term-tag term-tag-human"
                        : entry.approvalMode === "auto_readonly"
                          ? "term-tag term-tag-ai-ro"
                          : "term-tag term-tag-ai-wr"
                    }
                  >
                    {isHuman ? (
                      <>
                        <User size={10} /> HUMAN
                      </>
                    ) : entry.approvalMode === "auto_readonly" ? (
                      "AI · AUTO"
                    ) : isSkipped ? (
                      "AI · SKIP"
                    ) : (
                      "AI · APPROVED"
                    )}
                  </span>

                  <span className="terminal-prompt-sign">$</span>
                  <span className="terminal-cmd-text">{cmdText}</span>

                  <span className="terminal-entry-meta">
                    {isRunning && <Loader2 size={11} className="spin" />}
                    {res && (
                      <span
                        className={
                          !res.timed_out && res.exit_code === 0
                            ? "term-exit ok"
                            : "term-exit err"
                        }
                      >
                        {res.timed_out ? "timeout" : `exit ${res.exit_code ?? "?"}`}
                      </span>
                    )}
                    {res && <span>{res.duration_ms}ms</span>}
                  </span>
                </div>

                {isSkipped && (
                  <div className="terminal-out muted">
                    (skipped by user)
                  </div>
                )}

                {entry.errorMessage && (
                  <pre className="terminal-out stderr">{entry.errorMessage}</pre>
                )}

                {res && res.stdout && (
                  <pre className="terminal-out">{res.stdout}</pre>
                )}
                {res && res.stderr && (
                  <pre className="terminal-out stderr">{res.stderr}</pre>
                )}
                {!readOnly && res && outputNeedsSudoTty(res.stderr) && (
                  <div className="terminal-sudo-hint">
                    <span>
                      内蔵ターミナルは非対話実行です。下のワンタイム sudo パスワード欄を使うか、Terminal.app で対話実行してください。
                    </span>
                    <div style={{ display: "flex", gap: "6px", flexShrink: 0 }}>
                      <button
                        type="button"
                        className="btn btn-sm"
                        onClick={(ev) => {
                          ev.stopPropagation();
                          setCmdInput(cmdText);
                          requestAnimationFrame(() => sudoPwRef.current?.focus());
                        }}
                      >
                        <KeyRound size={11} />
                        パスワード付きで再実行
                      </button>
                      {onOpenExternalTerminal && (
                        <button
                          type="button"
                          className="btn btn-ghost btn-sm"
                          onClick={(ev) => {
                            ev.stopPropagation();
                            onOpenExternalTerminal(cmdText);
                          }}
                        >
                          <ExternalLink size={11} />
                          Terminal.app
                        </button>
                      )}
                    </div>
                  </div>
                )}
                {res && !res.stdout && !res.stderr && (
                  <div className="terminal-out muted">(no output)</div>
                )}
              </div>
            );
          })
        )}
        <div ref={outputEndRef} />
      </div>

      {!readOnly && (
        <form onSubmit={(e) => void handleSubmit(e)}>
          {showSudoBar && (
            <div className="terminal-sudo-bar">
              <KeyRound size={13} color="var(--warn)" style={{ flexShrink: 0 }} />
              <input
                ref={sudoPwRef}
                type="password"
                className="sudo-pw-input mono"
                value={sudoPassword}
                onChange={(e) => setSudoPassword(e.target.value)}
                placeholder="ワンタイム sudo パスワード（保存・ログ記録されません / 入力後 Enter で実行）"
                disabled={runningHuman}
                autoComplete="off"
              />
              {onOpenExternalTerminal && (
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  style={{ fontSize: "11px", padding: "3px 8px", flexShrink: 0 }}
                  onClick={() => onOpenExternalTerminal(cmdInput)}
                  title="対話が必要なコマンド（apt 確認ダイアログ等）は Terminal.app で開きます"
                >
                  <ExternalLink size={11} />
                  Terminal.app で対話実行
                </button>
              )}
            </div>
          )}
          <div className="terminal-input-row">
            <span className="terminal-input-prompt mono">
              {promptLabel(target)} $
            </span>
            <input
              ref={inputRef}
              type="text"
              className="terminal-input mono"
              value={cmdInput}
              onChange={(e) => setCmdInput(e.target.value)}
              onKeyDown={handleKeyDown}
              placeholder={placeholderFor(target)}
              disabled={runningHuman}
              spellCheck={false}
              autoComplete="off"
            />
            <button
              type="submit"
              className="btn btn-sm"
              disabled={runningHuman || !cmdInput.trim()}
            >
              {runningHuman ? (
                <Loader2 size={13} className="spin" />
              ) : (
                <CornerDownLeft size={13} />
              )}
              実行
            </button>
          </div>
        </form>
      )}
    </section>
  );
}
