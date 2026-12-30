import { useEffect, useState } from "react";
import { ArrowUpRight, RefreshCw, ScrollText } from "lucide-react";
import { api } from "../api";
import type { SessionLogEntry, SessionSummary } from "../types";

interface AuditLogViewerProps {
  targetId: string;
  initialSessionId: string | null;
  onJumpToSession: (targetId: string, sessionId: string) => void;
}

export function AuditLogViewer({
  targetId,
  initialSessionId,
  onJumpToSession,
}: AuditLogViewerProps) {
  const [sessions, setSessions] = useState<SessionSummary[]>([]);
  const [selected, setSelected] = useState<{
    targetId: string;
    sessionId: string;
  } | null>(
    initialSessionId ? { targetId, sessionId: initialSessionId } : null
  );
  const [entries, setEntries] = useState<SessionLogEntry[]>([]);
  const [showAllTargets, setShowAllTargets] = useState(false);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const loadList = async () => {
    setLoading(true);
    setError(null);
    try {
      const list = await api.listSessions(showAllTargets ? undefined : targetId);
      setSessions(list);
      if (list.length > 0) {
        const matchCurrent = selected
          ? list.find(
              (s) =>
                s.target_id === selected.targetId &&
                s.session_id === selected.sessionId
            )
          : null;
        const matchInitial = initialSessionId
          ? list.find(
              (s) => s.target_id === targetId && s.session_id === initialSessionId
            )
          : null;
        const pick = matchCurrent ?? matchInitial ?? list[0];
        setSelected({ targetId: pick.target_id, sessionId: pick.session_id });
      } else {
        setSelected(null);
        setEntries([]);
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    void loadList();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [targetId, initialSessionId, showAllTargets]);

  useEffect(() => {
    if (!selected) {
      setEntries([]);
      return;
    }
    let active = true;
    api
      .readSessionEntries(selected.targetId, selected.sessionId)
      .then((res) => {
        if (active) setEntries(res);
      })
      .catch((e) => {
        if (active) setError(String(e));
      });
    return () => {
      active = false;
    };
  }, [selected]);

  const badgeForKind = (kind: string) => {
    switch (kind) {
      case "command_executed":
        return "badge badge-safe";
      case "human_command_executed":
        return "badge badge-human";
      case "web_fetched":
        return "badge badge-web";
      case "local_ref_read":
      case "session_refs_updated":
        return "badge badge-ref";
      case "command_skipped":
        return "badge badge-warn";
      case "error":
        return "badge badge-danger";
      default:
        return "badge badge-muted";
    }
  };

  return (
    <div className="panel-body">
      <div className="panel-toolbar">
        <div style={{ display: "flex", alignItems: "center", gap: "10px" }}>
          <ScrollText size={16} color="var(--accent)" />
          <span style={{ fontSize: "13px", color: "var(--text-secondary)" }}>
            セッション監査ログ (<code className="mono">~/.kurosh/sessions/&lt;target&gt;/&lt;session&gt;.jsonl</code>)
          </span>
        </div>
        <div style={{ display: "flex", alignItems: "center", gap: "10px" }}>
          <label className="checkbox-row" style={{ cursor: "pointer" }}>
            <input
              type="checkbox"
              checked={showAllTargets}
              onChange={(e) => setShowAllTargets(e.target.checked)}
            />
            <span>全ターゲット表示</span>
          </label>
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            onClick={() => void loadList()}
            disabled={loading}
          >
            <RefreshCw size={13} className={loading ? "spin" : ""} />
            更新
          </button>
        </div>
      </div>

      {error && <div className="msg-notice error">{error}</div>}

      <div className="audit-grid">
        <div className="audit-list">
          {sessions.length === 0 ? (
            <div style={{ padding: "16px", color: "var(--text-muted)", fontSize: "12.5px" }}>
              まだセッションログがありません。
            </div>
          ) : (
            sessions.map((s) => {
              const active =
                selected?.targetId === s.target_id &&
                selected?.sessionId === s.session_id;
              return (
                <button
                  key={`${s.target_id}-${s.session_id}`}
                  type="button"
                  className={`audit-file-btn ${active ? "active" : ""}`}
                  onClick={() =>
                    setSelected({
                      targetId: s.target_id,
                      sessionId: s.session_id,
                    })
                  }
                >
                  <span style={{ fontSize: "12.5px", fontWeight: 600 }}>
                    {s.title}
                  </span>
                  <span className="mono" style={{ fontSize: "10.5px", color: "var(--text-muted)" }}>
                    {showAllTargets ? `${s.target_id} / ` : ""}
                    {s.session_id}
                  </span>
                  <span style={{ fontSize: "11px", color: "var(--text-muted)" }}>
                    {s.command_count} cmds · {s.entry_count} events ·{" "}
                    {(s.bytes / 1024).toFixed(1)} KB
                  </span>
                </button>
              );
            })
          )}
        </div>

        <div className="audit-entries">
          {selected && (
            <div
              style={{
                display: "flex",
                alignItems: "center",
                justifyContent: "space-between",
                paddingBottom: "8px",
                borderBottom: "1px solid var(--border-subtle)",
                marginBottom: "4px",
              }}
            >
              <span className="mono" style={{ fontSize: "12px", color: "var(--text-secondary)" }}>
                {selected.targetId} / {selected.sessionId}.jsonl
              </span>
              <button
                type="button"
                className="btn btn-ghost btn-sm"
                onClick={() =>
                  onJumpToSession(selected.targetId, selected.sessionId)
                }
              >
                セッション画面で開く <ArrowUpRight size={13} />
              </button>
            </div>
          )}

          {entries.length === 0 ? (
            <div style={{ padding: "16px", color: "var(--text-muted)", fontSize: "12.5px" }}>
              左からセッションを選択してください。
            </div>
          ) : (
            entries.map((entry, idx) => (
              <div key={`${entry.timestamp}-${idx}`} className="audit-entry">
                <div className="audit-entry-head">
                  <div style={{ display: "flex", alignItems: "center", gap: "8px" }}>
                    <span className={badgeForKind(entry.kind)}>{entry.kind}</span>
                    {typeof entry.payload.approval_mode === "string" && (
                      <span className="badge badge-muted">
                        {entry.payload.approval_mode}
                      </span>
                    )}
                    {typeof entry.payload.exit_code === "number" && (
                      <span
                        className={
                          entry.payload.exit_code === 0
                            ? "badge badge-safe"
                            : "badge badge-danger"
                        }
                      >
                        exit {entry.payload.exit_code}
                      </span>
                    )}
                  </div>
                  <span className="mono" style={{ fontSize: "11px", color: "var(--text-muted)" }}>
                    {entry.timestamp}
                  </span>
                </div>

                {typeof entry.payload.prompt === "string" && (
                  <div style={{ fontSize: "13px" }}>{entry.payload.prompt}</div>
                )}

                {typeof entry.payload.command === "string" && (
                  <pre className="cmd-code">{entry.payload.command}</pre>
                )}

                {typeof entry.payload.url === "string" && (
                  <div className="mono" style={{ fontSize: "12px", color: "var(--text-secondary)", wordBreak: "break-all" }}>
                    {typeof entry.payload.title === "string" && entry.payload.title
                      ? `${entry.payload.title} — `
                      : ""}
                    {entry.payload.url}
                  </div>
                )}

                <details className="kurosh-details">
                  <summary>JSON ペイロードを表示</summary>
                  <div className="details-body">
                    <pre className="raw-log">
                      {JSON.stringify(entry.payload, null, 2)}
                    </pre>
                  </div>
                </details>
              </div>
            ))
          )}
        </div>
      </div>
    </div>
  );
}
