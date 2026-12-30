import { useEffect, useRef, useState } from "react";
import { BookOpen, Plus, RotateCcw, Save, Trash2, X } from "lucide-react";
import { api } from "../api";
import { ALL_TARGET_KINDS, TARGET_KIND_META } from "../targetKinds";
import type { PlaybookRecord, WorkspaceStatus } from "../types";

interface PlaybooksModalProps {
  open: boolean;
  workspaceStatus?: WorkspaceStatus | null;
  onClose: () => void;
  onChanged?: () => void;
}

export function PlaybooksModal({
  open,
  workspaceStatus,
  onClose,
  onChanged,
}: PlaybooksModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);
  const [playbooks, setPlaybooks] = useState<PlaybookRecord[]>([]);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [creatingNew, setCreatingNew] = useState(false);

  const [id, setId] = useState("");
  const [title, setTitle] = useState("");
  const [description, setDescription] = useState("");
  const [drivers, setDrivers] = useState<string[]>(["gcloud"]);
  const [readonlyText, setReadonlyText] = useState("");
  const [content, setContent] = useState("");

  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [savedMsg, setSavedMsg] = useState<string | null>(null);

  const loadList = async (pickId?: string) => {
    try {
      const list = await api.listPlaybooks();
      setPlaybooks(list);
      const targetId = pickId ?? selectedId ?? list[0]?.id ?? null;
      const found = list.find((p) => p.id === targetId) ?? list[0] ?? null;
      if (found) {
        selectPlaybook(found);
      }
    } catch (e) {
      setError(String(e));
    }
  };

  const selectPlaybook = (pb: PlaybookRecord) => {
    setCreatingNew(false);
    setSelectedId(pb.id);
    setId(pb.id);
    setTitle(pb.title);
    setDescription(pb.description);
    setDrivers(pb.drivers);
    setReadonlyText(pb.readonly_prefixes.join("\n"));
    setContent(pb.content);
    setError(null);
    setSavedMsg(null);
  };

  const startNew = () => {
    setCreatingNew(true);
    setSelectedId(null);
    setId("");
    setTitle("");
    setDescription("");
    setDrivers(["cli"]);
    setReadonlyText("");
    setContent(
      "## よく使う確認コマンド (Read-only)\n- \n\n## 変更・運用時の注意点 (Write)\n- \n"
    );
    setError(null);
    setSavedMsg(null);
  };

  useEffect(() => {
    if (!open) return;
    void loadList();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) dialog.showModal();
    else if (!open && dialog.open) dialog.close();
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

  const toggleDriver = (d: string) => {
    setDrivers((prev) =>
      prev.includes(d) ? prev.filter((x) => x !== d) : [...prev, d]
    );
  };

  const handleSave = async (e: React.FormEvent) => {
    e.preventDefault();
    if (!id.trim()) {
      setError("Playbook ID（英数字・ハイフン）を入力してください。");
      return;
    }
    setSaving(true);
    setError(null);
    setSavedMsg(null);
    try {
      const saved = await api.savePlaybook({
        id: id.trim(),
        title: title.trim() || id.trim(),
        drivers,
        description: description.trim(),
        readonly_prefixes: readonlyText
          .split("\n")
          .map((l) => l.trim())
          .filter(Boolean),
        content,
      });
      await loadList(saved.id);
      setSavedMsg("保存しました");
      onChanged?.();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async () => {
    if (!selectedId) return;
    setSaving(true);
    setError(null);
    try {
      await api.deletePlaybook(selectedId);
      setSelectedId(null);
      await loadList();
      onChanged?.();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const selectedPb = playbooks.find((p) => p.id === selectedId) ?? null;

  return (
    <dialog
      ref={dialogRef}
      className="kurosh-dialog"
      style={{ width: "min(900px, calc(100vw - 32px))" }}
      aria-labelledby="playbooks-modal-title"
      onClose={() => {
        if (dialogRef.current) dialogRef.current.returnValue = "";
        onClose();
      }}
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="dialog-header">
        <div>
          <h1
            id="playbooks-modal-title"
            style={{ display: "flex", alignItems: "center", gap: "8px" }}
          >
            <BookOpen size={17} color="var(--accent)" />
            Playbook マニュアル管理
          </h1>
          <div className="mono" style={{ fontSize: "11px", color: "var(--text-muted)" }}>
            {workspaceStatus?.playbooks_dir
              ? `${workspaceStatus.playbooks_dir}/*.md`
              : "~/.kurosh/playbooks/*.md"}{" "}
            — ビルトインはアプリ内蔵、追加・カスタマイズ分のみ保存されます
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

      <div className="dialog-body" style={{ padding: "14px 18px" }}>
        {error && <div className="msg-notice error">{error}</div>}
        {savedMsg && <div className="llm-test-banner ok">{savedMsg}</div>}

        <div className="playbooks-split">
          <div className="playbooks-list">
            <button
              type="button"
              className="btn btn-primary btn-sm"
              style={{ width: "100%", marginBottom: "6px" }}
              onClick={startNew}
            >
              <Plus size={13} /> 新規マニュアル作成
            </button>
            {playbooks.map((pb) => (
              <button
                key={pb.id}
                type="button"
                className={`audit-file-btn ${!creatingNew && selectedId === pb.id ? "active" : ""}`}
                onClick={() => selectPlaybook(pb)}
              >
                <span style={{ display: "flex", alignItems: "center", gap: "5px", fontSize: "12.5px", fontWeight: 600 }}>
                  <span>{pb.title}</span>
                  {pb.builtin && pb.customized && (
                    <span className="badge badge-warn" style={{ fontSize: "9px", padding: "0 4px" }}>
                      上書き
                    </span>
                  )}
                  {!pb.builtin && (
                    <span className="badge badge-human" style={{ fontSize: "9px", padding: "0 4px" }}>
                      カスタム
                    </span>
                  )}
                </span>
                <span className="mono" style={{ fontSize: "10.5px", color: "var(--text-muted)" }}>
                  {pb.id} · {pb.drivers.join(", ") || "all"}
                </span>
              </button>
            ))}
          </div>

          <form className="playbooks-editor" onSubmit={(e) => void handleSave(e)}>
            <div className="field-grid">
              <div className="field">
                <label htmlFor="pb-id">Playbook ID (ファイル名)</label>
                <input
                  id="pb-id"
                  type="text"
                  className="mono"
                  value={id}
                  disabled={!creatingNew}
                  onChange={(e) => setId(e.target.value)}
                  placeholder="例: fly-io / internal-cli"
                  required
                />
              </div>
              <div className="field">
                <label htmlFor="pb-title">タイトル</label>
                <input
                  id="pb-title"
                  type="text"
                  value={title}
                  onChange={(e) => setTitle(e.target.value)}
                  placeholder="例: Fly.io / 社内デプロイ CLI"
                  required
                />
              </div>
              <div className="field full">
                <label htmlFor="pb-desc">概要</label>
                <input
                  id="pb-desc"
                  type="text"
                  value={description}
                  onChange={(e) => setDescription(e.target.value)}
                  placeholder="このマニュアルが扱う CLI・SaaS の概要"
                />
              </div>
              <div className="field full">
                <label>対象ドライバ</label>
                <div className="discovery-chips">
                  {ALL_TARGET_KINDS.map((k) => {
                    const active = drivers.includes(k);
                    return (
                      <button
                        key={k}
                        type="button"
                        className={`filter-pill ${active ? "active" : ""}`}
                        style={{ flex: "0 0 auto", padding: "3px 9px" }}
                        onClick={() => toggleDriver(k)}
                      >
                        {TARGET_KIND_META[k].shortLabel}
                      </button>
                    );
                  })}
                </div>
              </div>
              <div className="field full">
                <label htmlFor="pb-ro">
                  自動 Read-only 許可プレフィックス（汎用 CLI 向け・1行1エントリ・任意）
                </label>
                <textarea
                  id="pb-ro"
                  className="mono"
                  rows={2}
                  value={readonlyText}
                  onChange={(e) => setReadonlyText(e.target.value)}
                  placeholder={"例:\nfly status\nfly logs --no-tail"}
                  spellCheck={false}
                />
              </div>
              <div className="field full">
                <label htmlFor="pb-body">マニュアル本文 (Markdown)</label>
                <textarea
                  id="pb-body"
                  className="mono"
                  rows={10}
                  value={content}
                  onChange={(e) => setContent(e.target.value)}
                  spellCheck={false}
                />
              </div>
            </div>

            <div
              style={{
                display: "flex",
                justifyContent: "space-between",
                alignItems: "center",
                marginTop: "10px",
              }}
            >
              <div>
                {selectedPb && !selectedPb.builtin && (
                  <button
                    type="button"
                    className="btn btn-danger btn-sm"
                    onClick={() => void handleDelete()}
                    disabled={saving}
                  >
                    <Trash2 size={13} /> 削除
                  </button>
                )}
                {selectedPb && selectedPb.builtin && selectedPb.customized && (
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    onClick={() => void handleDelete()}
                    disabled={saving}
                    title="ワークスペース上のカスタム上書きファイルを削除してアプリ内蔵ビルトインに戻します"
                  >
                    <RotateCcw size={13} /> ビルトイン標準に戻す
                  </button>
                )}
              </div>
              <button
                type="submit"
                className="btn btn-primary btn-sm"
                disabled={saving}
              >
                <Save size={13} />
                {saving ? "保存中..." : "Playbook を保存"}
              </button>
            </div>
          </form>
        </div>
      </div>
    </dialog>
  );
}
