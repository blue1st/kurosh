import { useEffect, useState } from "react";
import { Check, FileText, RotateCcw, Save, SlidersHorizontal } from "lucide-react";
import { api } from "../api";
import type { TargetRecord } from "../types";

interface TargetConfigPanelProps {
  target: TargetRecord;
  onSaved: (updated: TargetRecord) => Promise<void>;
  onOpenFullModal: () => void;
}

export function TargetConfigPanel({
  target,
  onSaved,
  onOpenFullModal,
}: TargetConfigPanelProps) {
  const [role, setRole] = useState(target.role ?? "");
  const [servicesText, setServicesText] = useState(target.services.join(", "));
  const [lore, setLore] = useState(target.lore_markdown);
  const [saving, setSaving] = useState(false);
  const [savedAt, setSavedAt] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    setRole(target.role ?? "");
    setServicesText(target.services.join(", "));
    setLore(target.lore_markdown);
    setSavedAt(null);
    setError(null);
  }, [target]);

  const isDirty =
    role !== (target.role ?? "") ||
    servicesText !== target.services.join(", ") ||
    lore !== target.lore_markdown;

  const handleSave = async () => {
    setSaving(true);
    setError(null);
    try {
      const updated = await api.saveTarget({
        id: target.id,
        kind: target.kind,
        display_name: target.display_name,
        env: target.env,
        role: role.trim() || null,
        services: servicesText
          .split(",")
          .map((s) => s.trim())
          .filter(Boolean),
        tags: target.tags,
        related: target.related,
        playbooks: target.playbooks,
        access: target.access,
        lore_markdown: lore,
      });
      await onSaved(updated);
      setSavedAt(new Date().toLocaleTimeString("ja-JP"));
    } catch (e) {
      setError(String(e));
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="panel-body">
      <div className="panel-toolbar">
        <div style={{ display: "flex", alignItems: "center", gap: "8px", minWidth: 0 }}>
          <FileText size={16} color="var(--accent)" />
          <span className="mono" style={{ fontSize: "12.5px", color: "var(--text-secondary)" }}>
            {target.path}
          </span>
          {!target.exists && (
            <span className="badge badge-warn">未保存（自動検出テンプレート）</span>
          )}
          {isDirty && <span className="badge badge-muted">未保存の変更</span>}
          {savedAt && !isDirty && (
            <span className="badge badge-safe">
              <Check size={12} /> {savedAt} 保存済み
            </span>
          )}
        </div>

        <div style={{ display: "flex", gap: "8px" }}>
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            onClick={onOpenFullModal}
          >
            <SlidersHorizontal size={13} />
            アクセス・詳細設定
          </button>
          <button
            type="button"
            className="btn btn-ghost btn-sm"
            disabled={!isDirty || saving}
            onClick={() => {
              setRole(target.role ?? "");
              setServicesText(target.services.join(", "));
              setLore(target.lore_markdown);
            }}
          >
            <RotateCcw size={13} />
            戻す
          </button>
          <button
            type="button"
            className="btn btn-primary btn-sm"
            disabled={saving || (!isDirty && target.exists)}
            onClick={() => void handleSave()}
          >
            <Save size={13} />
            {saving ? "保存中..." : "保存"}
          </button>
        </div>
      </div>

      {error && <div className="msg-notice error">{error}</div>}

      <div className="field-grid">
        <div className="field">
          <label htmlFor="tcp-role">役割 (Role)</label>
          <input
            id="tcp-role"
            type="text"
            value={role}
            onChange={(e) => setRole(e.target.value)}
            placeholder="例: 決済 Webhook 受信 API / Webフロント"
          />
        </div>
        <div className="field">
          <label htmlFor="tcp-services">動いているもの・主要サービス（カンマ区切り）</label>
          <input
            id="tcp-services"
            type="text"
            className="mono"
            value={servicesText}
            onChange={(e) => setServicesText(e.target.value)}
            placeholder="nginx, app-api.service"
          />
        </div>
      </div>

      <p style={{ margin: 0, fontSize: "12.5px", color: "var(--text-secondary)" }}>
        下の Markdown とアクセス設定は <code className="mono">{target.display_name}</code>{" "}
        での毎回の推論時にシステムプロンプトへ自動注入されます。
      </p>

      <textarea
        className="context-editor"
        value={lore}
        onChange={(e) => setLore(e.target.value)}
        spellCheck={false}
        aria-label="ターゲット固有知識 Markdown"
      />
    </div>
  );
}
