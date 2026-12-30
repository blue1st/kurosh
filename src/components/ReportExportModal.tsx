import { useEffect, useRef, useState } from "react";
import {
  Check,
  Copy,
  Download,
  Edit3,
  Eye,
  FileSpreadsheet,
  FolderOpen,
  Loader2,
  RefreshCw,
  X,
} from "lucide-react";
import { api } from "../api";
import { MarkdownContent } from "./MarkdownContent";
import type { ReportStyle, SessionReport, TargetRecord } from "../types";

interface ReportExportModalProps {
  open: boolean;
  target: TargetRecord;
  sessionId: string;
  onClose: () => void;
}

const STYLES: Array<{ id: ReportStyle; label: string; desc: string }> = [
  {
    id: "standard",
    label: "標準メンテナンス",
    desc: "作業概要・厳選コマンドと解釈・検証結果",
  },
  {
    id: "incident",
    label: "障害調査・原因分析",
    desc: "事象・切り分け経緯・原因・対応・再発防止",
  },
  {
    id: "brief",
    label: "簡潔サマリ",
    desc: "Slack・チケット共有向けの要点まとめ",
  },
];

export function ReportExportModal({
  open,
  target,
  sessionId,
  onClose,
}: ReportExportModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);

  const [style, setStyle] = useState<ReportStyle>("standard");
  const [extraInstruction, setExtraInstruction] = useState("");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const [report, setReport] = useState<SessionReport | null>(null);
  const [markdown, setMarkdown] = useState("");
  const [savePath, setSavePath] = useState("");
  const [savedPath, setSavedPath] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const [mode, setMode] = useState<"preview" | "edit">("preview");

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

  const runGenerate = async (targetStyle: ReportStyle, extra: string) => {
    setLoading(true);
    setError(null);
    setSavedPath(null);
    try {
      const res = await api.generateSessionReport({
        targetId: target.id,
        sessionId,
        style: targetStyle,
        extraInstruction: extra,
      });
      setReport(res);
      setMarkdown(res.markdown);
      setSavePath(res.default_path);
      setMode("preview");
    } catch (err) {
      setError(String(err));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    if (!open) return;
    setReport(null);
    setMarkdown("");
    setSavedPath(null);
    setCopied(false);
    void runGenerate(style, extraInstruction);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, target.id, sessionId]);

  const handleClose = () => {
    if (dialogRef.current) dialogRef.current.returnValue = "";
    onClose();
  };

  const handleCopy = async () => {
    if (!markdown) return;
    try {
      await navigator.clipboard.writeText(markdown);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch (err) {
      setError(`クリップボードへのコピーに失敗しました: ${err}`);
    }
  };

  const handleSaveFile = async () => {
    if (!markdown.trim() || !savePath.trim()) return;
    setSaving(true);
    setError(null);
    try {
      const actualPath = await api.saveSessionReport(savePath, markdown);
      setSavedPath(actualPath);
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
      style={{ width: "min(840px, calc(100vw - 32px))" }}
      aria-labelledby="report-modal-title"
      onClose={handleClose}
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="dialog-header">
        <div>
          <h1
            id="report-modal-title"
            style={{ display: "flex", alignItems: "center", gap: "8px" }}
          >
            <FileSpreadsheet size={17} color="var(--accent)" />
            セッション作業報告書のエクスポート (.md)
          </h1>
          <div className="mono" style={{ fontSize: "11px", color: "var(--text-muted)" }}>
            {target.display_name} · #{sessionId}
            {report
              ? ` · 元ログ ${report.source_command_count} コマンド / ${report.source_event_count} イベントから要点抽出`
              : ""}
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
        <div className="report-controls-box">
          <div className="kind-card-grid">
            {STYLES.map((s) => (
              <button
                key={s.id}
                type="button"
                className={`kind-card ${style === s.id ? "active" : ""}`}
                disabled={loading}
                onClick={() => {
                  setStyle(s.id);
                  void runGenerate(s.id, extraInstruction);
                }}
              >
                <span className="kind-card-title">{s.label}</span>
                <span className="kind-card-desc">{s.desc}</span>
              </button>
            ))}
          </div>

          <div style={{ display: "flex", gap: "8px", alignItems: "center" }}>
            <input
              type="text"
              style={{
                flex: 1,
                background: "var(--bg-input)",
                border: "1px solid var(--border-subtle)",
                borderRadius: "var(--radius-sm)",
                padding: "7px 10px",
                fontSize: "12.5px",
                outline: "none",
              }}
              value={extraInstruction}
              onChange={(e) => setExtraInstruction(e.target.value)}
              placeholder="追加の編集指示（任意・例: チケット報告用に簡潔に / クライアント向けに丁寧語で）"
              disabled={loading}
            />
            <button
              type="button"
              className="btn btn-sm"
              disabled={loading}
              onClick={() => void runGenerate(style, extraInstruction)}
            >
              {loading ? (
                <Loader2 size={13} className="spin" />
              ) : (
                <RefreshCw size={13} />
              )}
              再生成
            </button>
          </div>
        </div>

        {error && <div className="msg-notice error">{error}</div>}

        {loading && (
          <div className="empty-state" style={{ padding: "32px 16px" }}>
            <Loader2 size={24} className="spin" color="var(--accent)" />
            <p>
              操作ミス・重複チェック・本筋でない探索を除外し、重要なコマンドと結果のニュアンスを解説した Markdown 報告書を作成しています...
            </p>
          </div>
        )}

        {!loading && markdown && (
          <>
            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                gap: "10px",
                flexWrap: "wrap",
              }}
            >
              <div className="tab-bar" role="tablist">
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === "preview"}
                  className={`tab-btn ${mode === "preview" ? "active" : ""}`}
                  onClick={() => setMode("preview")}
                >
                  <Eye size={13} /> プレビュー
                </button>
                <button
                  type="button"
                  role="tab"
                  aria-selected={mode === "edit"}
                  className={`tab-btn ${mode === "edit" ? "active" : ""}`}
                  onClick={() => setMode("edit")}
                >
                  <Edit3 size={13} /> Markdown 編集
                </button>
              </div>

              <span style={{ fontSize: "11.5px", color: "var(--text-muted)" }}>
                機密マスク済みログから生成 · 保存前に自由に微調整できます
              </span>
            </div>

            {mode === "preview" ? (
              <div className="report-preview-box">
                <MarkdownContent markdown={markdown} />
              </div>
            ) : (
              <textarea
                className="context-editor"
                style={{ minHeight: "320px" }}
                value={markdown}
                onChange={(e) => {
                  setMarkdown(e.target.value);
                  setSavedPath(null);
                }}
                spellCheck={false}
              />
            )}

            <div className="field">
              <div
                style={{
                  display: "flex",
                  justifyContent: "space-between",
                  alignItems: "center",
                }}
              >
                <label htmlFor="report-save-path">保存先ファイルパス (.md)</label>
                {report && (
                  <div style={{ display: "flex", gap: "6px" }}>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      style={{ padding: "2px 7px", fontSize: "11px" }}
                      onClick={() => {
                        setSavePath(report.default_path);
                        setSavedPath(null);
                      }}
                    >
                      ~/.kurosh/reports
                    </button>
                    <button
                      type="button"
                      className="btn btn-ghost btn-sm"
                      style={{ padding: "2px 7px", fontSize: "11px" }}
                      onClick={() => {
                        setSavePath(`~/Desktop/${report.suggested_filename}`);
                        setSavedPath(null);
                      }}
                    >
                      ~/Desktop
                    </button>
                  </div>
                )}
              </div>
              <input
                id="report-save-path"
                type="text"
                className="mono"
                value={savePath}
                onChange={(e) => {
                  setSavePath(e.target.value);
                  setSavedPath(null);
                }}
              />
            </div>

            {savedPath && (
              <div className="llm-test-banner ok" role="status">
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: "8px",
                    flexWrap: "wrap",
                  }}
                >
                  <span style={{ display: "inline-flex", alignItems: "center", gap: "6px" }}>
                    <Check size={14} /> 保存しました:{" "}
                    <code className="mono">{savedPath}</code>
                  </span>
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={() => void api.revealInFileManager(savedPath)}
                  >
                    <FolderOpen size={13} />
                    Finder で表示
                  </button>
                </div>
              </div>
            )}
          </>
        )}
      </div>

      <div className="dialog-footer" style={{ justifyContent: "space-between" }}>
        <button
          type="button"
          className="btn btn-ghost"
          disabled={loading || !markdown}
          onClick={() => void handleCopy()}
        >
          {copied ? <Check size={14} color="var(--safe)" /> : <Copy size={14} />}
          {copied ? "コピーしました" : "Markdown をコピー"}
        </button>

        <div style={{ display: "flex", gap: "8px" }}>
          <button
            type="button"
            className="btn btn-ghost"
            onClick={() => dialogRef.current?.close()}
          >
            閉じる
          </button>
          <button
            type="button"
            className="btn btn-primary"
            disabled={loading || saving || !markdown.trim() || !savePath.trim()}
            onClick={() => void handleSaveFile()}
          >
            {saving ? (
              <Loader2 size={14} className="spin" />
            ) : (
              <Download size={14} />
            )}
            {saving ? "保存中..." : ".md ファイルを保存"}
          </button>
        </div>
      </div>
    </dialog>
  );
}
