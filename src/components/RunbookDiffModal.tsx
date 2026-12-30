import { useEffect, useRef, useState } from "react";
import {
  BookOpenCheck,
  Check,
  Edit3,
  Eye,
  Loader2,
  Sparkles,
  X,
} from "lucide-react";
import { api } from "../api";
import type { RunbookProposal, TargetRecord } from "../types";

interface RunbookDiffModalProps {
  open: boolean;
  target: TargetRecord;
  sessionId: string;
  onClose: () => void;
  onApplied: (updated: TargetRecord) => Promise<void>;
}

export function RunbookDiffModal({
  open,
  target,
  sessionId,
  onClose,
  onApplied,
}: RunbookDiffModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [proposal, setProposal] = useState<RunbookProposal | null>(null);
  const [editedMarkdown, setEditedMarkdown] = useState("");
  const [mode, setMode] = useState<"diff" | "edit">("diff");

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  // Fallback light-dismiss for WKWebView / Safari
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
    const onDown = (e: PointerEvent) => {
      pressedOutside = isOutside(e);
    };
    const onUp = (e: PointerEvent) => {
      if (pressedOutside && isOutside(e)) dialog.close();
      pressedOutside = false;
    };
    dialog.addEventListener("pointerdown", onDown);
    dialog.addEventListener("pointerup", onUp);
    return () => {
      dialog.removeEventListener("pointerdown", onDown);
      dialog.removeEventListener("pointerup", onUp);
    };
  }, []);

  useEffect(() => {
    if (!open) return;
    let active = true;
    setLoading(true);
    setError(null);
    setProposal(null);
    setMode("diff");

    api
      .proposeRunbookUpdate(target.id, sessionId)
      .then((res) => {
        if (!active) return;
        setProposal(res);
        setEditedMarkdown(res.proposed_markdown);
      })
      .catch((err) => {
        if (!active) return;
        setError(String(err));
      })
      .finally(() => {
        if (active) setLoading(false);
      });

    return () => {
      active = false;
    };
  }, [open, target.id, sessionId]);

  const handleClose = () => {
    if (dialogRef.current) dialogRef.current.returnValue = "";
    onClose();
  };

  const handleAccept = async () => {
    setSaving(true);
    setError(null);
    try {
      const updated = await api.applyRunbookUpdate(target.id, editedMarkdown);
      await onApplied(updated);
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
      style={{ width: "min(780px, calc(100vw - 32px))" }}
      aria-labelledby="runbook-modal-title"
      onClose={handleClose}
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="dialog-header">
        <div>
          <h1
            id="runbook-modal-title"
            style={{ display: "flex", alignItems: "center", gap: "8px" }}
          >
            <BookOpenCheck size={17} color="var(--accent)" />
            Living Runbook: 運用ノート更新提案
          </h1>
          <div className="mono" style={{ fontSize: "11px", color: "var(--text-muted)" }}>
            {target.path}
          </div>
        </div>
        <button
          type="button"
          className="icon-btn"
          onClick={() => dialogRef.current?.close()}
          aria-label="閉じる"
        >
          <X size={16} />
        </button>
      </div>

      <div className="dialog-body">
        {loading && (
          <div className="empty-state" style={{ padding: "28px 16px" }}>
            <Loader2 size={24} className="spin" color="var(--accent)" />
            <p>
              セッション履歴から恒久的な運用知識（ログパス・更新手順・注意点・既知ノイズ）を抽出し、
              既存 Markdown との差分を作成しています...
            </p>
          </div>
        )}

        {error && <div className="msg-notice error">{error}</div>}

        {proposal && !loading && (
          <>
            <div className="runbook-summary-box">
              <div style={{ display: "flex", alignItems: "center", gap: "6px", fontWeight: 600 }}>
                <Sparkles size={14} color="var(--accent)" />
                <span>{proposal.rationale || "セッションから抽出した知見"}</span>
              </div>
              {proposal.highlights.length > 0 && (
                <ul className="runbook-highlights">
                  {proposal.highlights.map((h, i) => (
                    <li key={i}>{h}</li>
                  ))}
                </ul>
              )}
            </div>

            {!proposal.has_changes && mode === "diff" ? (
              <div className="msg-notice info">
                既存ノートからの新規追記候補はありませんでした（必要であれば「直接編集」タブから手動で追記できます）。
              </div>
            ) : null}

            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <div className="tab-bar" role="tablist">
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === "diff"}
                  className={`tab-btn ${mode === "diff" ? "active" : ""}`}
                  onClick={() => setMode("diff")}
                >
                  <Eye size={13} /> Diff プレビュー
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === "edit"}
                  className={`tab-btn ${mode === "edit" ? "active" : ""}`}
                  onClick={() => setMode("edit")}
                >
                  <Edit3 size={13} /> 直接編集
                </button>
              </div>
              <span style={{ fontSize: "11.5px", color: "var(--text-muted)" }}>
                YAML Frontmatter は保持されたまま本文のみ更新されます
              </span>
            </div>

            {mode === "diff" ? (
              <div className="runbook-diff-view mono">
                {proposal.diff.map((line, i) => (
                  <div key={i} className={`diff-line diff-${line.kind}`}>
                    <span className="diff-gutter">
                      {line.kind === "add" ? "+" : line.kind === "del" ? "-" : " "}
                    </span>
                    <span className="diff-text">{line.text || " "}</span>
                  </div>
                ))}
              </div>
            ) : (
              <textarea
                className="context-editor"
                style={{ minHeight: "300px" }}
                value={editedMarkdown}
                onChange={(e) => setEditedMarkdown(e.target.value)}
                spellCheck={false}
              />
            )}
          </>
        )}
      </div>

      <div className="dialog-footer">
        <button
          type="button"
          className="btn btn-ghost"
          onClick={() => dialogRef.current?.close()}
        >
          キャンセル
        </button>
        <button
          type="button"
          className="btn btn-primary"
          disabled={loading || saving || !proposal}
          onClick={() => void handleAccept()}
        >
          {saving ? <Loader2 size={14} className="spin" /> : <Check size={14} />}
          {saving ? "保存中..." : "Accept & .md に反映"}
        </button>
      </div>
    </dialog>
  );
}
