import { useEffect, useRef } from "react";
import { AlertTriangle, Archive, X } from "lucide-react";

interface ConfirmDialogProps {
  open: boolean;
  title: string;
  subtitle?: string;
  description: string;
  warning?: string | null;
  confirmLabel: string;
  danger?: boolean;
  busy?: boolean;
  onConfirm: () => void | Promise<void>;
  onCancel: () => void;
}

export function ConfirmDialog({
  open,
  title,
  subtitle,
  description,
  warning = null,
  confirmLabel,
  danger = false,
  busy = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);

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
      if (pressedOutside && isOutside(e) && !busy) dialog.close();
      pressedOutside = false;
    };
    dialog.addEventListener("pointerdown", onDown);
    dialog.addEventListener("pointerup", onUp);
    return () => {
      dialog.removeEventListener("pointerdown", onDown);
      dialog.removeEventListener("pointerup", onUp);
    };
  }, [busy]);

  return (
    <dialog
      ref={dialogRef}
      className="kurosh-dialog"
      style={{ width: "min(460px, calc(100vw - 32px))" }}
      aria-labelledby="confirm-dialog-title"
      onClose={onCancel}
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="dialog-header">
        <div style={{ minWidth: 0 }}>
          <h1
            id="confirm-dialog-title"
            style={{ display: "flex", alignItems: "center", gap: "8px" }}
          >
            <Archive size={16} color={danger ? "var(--danger)" : "var(--accent)"} />
            {title}
          </h1>
          {subtitle && (
            <div
              className="mono"
              style={{
                fontSize: "11.5px",
                color: "var(--text-muted)",
                marginTop: "2px",
                overflow: "hidden",
                textOverflow: "ellipsis",
                whiteSpace: "nowrap",
              }}
            >
              {subtitle}
            </div>
          )}
        </div>
        <button
          type="button"
          className="icon-btn"
          disabled={busy}
          onClick={() => dialogRef.current?.close()}
          aria-label="閉じる"
        >
          <X size={16} />
        </button>
      </div>

      <div className="dialog-body" style={{ gap: "10px" }}>
        <p style={{ margin: 0, fontSize: "13px", lineHeight: 1.6, color: "var(--text-secondary)" }}>
          {description}
        </p>
        {warning && (
          <div className="msg-notice warn" style={{ margin: 0 }}>
            <AlertTriangle size={15} style={{ flexShrink: 0 }} />
            <span>{warning}</span>
          </div>
        )}
      </div>

      <div className="dialog-footer">
        <button
          type="button"
          className="btn btn-ghost"
          disabled={busy}
          onClick={() => dialogRef.current?.close()}
        >
          キャンセル
        </button>
        <button
          type="button"
          className={`btn ${danger ? "btn-danger" : "btn-primary"}`}
          disabled={busy}
          onClick={() => void onConfirm()}
        >
          <Archive size={14} />
          {confirmLabel}
        </button>
      </div>
    </dialog>
  );
}
