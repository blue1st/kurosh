import { useEffect, useState } from "react";
import {
  Check,
  ChevronDown,
  ChevronRight,
  FileText,
  FolderOpen,
  RotateCcw,
  Save,
  SlidersHorizontal,
  UserCog,
} from "lucide-react";
import { api } from "../api";
import type {
  HostSummary,
  KubeContextInfo,
  LocalTargetOverride,
  TargetRecord,
  WorkspaceStatus,
} from "../types";
import {
  isOverrideEmpty,
  kindSupportsPersonalOverride,
  LocalOverrideFields,
  normalizeOverrideDraft,
  overridesEqual,
} from "./LocalOverrideFields";

interface TargetConfigPanelProps {
  target: TargetRecord;
  workspaceStatus?: WorkspaceStatus | null;
  onSaved: (updated: TargetRecord) => Promise<void>;
  onOpenFullModal: () => void;
}

export function TargetConfigPanel({
  target,
  workspaceStatus,
  onSaved,
  onOpenFullModal,
}: TargetConfigPanelProps) {
  const [role, setRole] = useState(target.role ?? "");
  const [servicesText, setServicesText] = useState(target.services.join(", "));
  const [lore, setLore] = useState(target.lore_markdown);
  const [saving, setSaving] = useState(false);
  const [savedAt, setSavedAt] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);

  // Personal override state (strictly local ~/.kurosh/local-overrides.yaml)
  const [overrideOpen, setOverrideOpen] = useState(
    Boolean(target.has_local_override)
  );
  const [overrideDraft, setOverrideDraft] = useState<LocalTargetOverride>(
    target.local_override ?? {}
  );
  const [savingOverride, setSavingOverride] = useState(false);
  const [overrideSavedAt, setOverrideSavedAt] = useState<string | null>(null);
  const [overrideError, setOverrideError] = useState<string | null>(null);
  const [sshHosts, setSshHosts] = useState<HostSummary[]>([]);
  const [kubeContexts, setKubeContexts] = useState<KubeContextInfo[]>([]);

  useEffect(() => {
    setRole(target.role ?? "");
    setServicesText(target.services.join(", "));
    setLore(target.lore_markdown);
    setSavedAt(null);
    setError(null);

    setOverrideDraft(target.local_override ?? {});
    setOverrideOpen(Boolean(target.has_local_override));
    setOverrideSavedAt(null);
    setOverrideError(null);
  }, [target]);

  useEffect(() => {
    if (!overrideOpen) return;
    if (target.kind === "ssh") {
      api.discoverSshHosts().then(setSshHosts).catch(() => setSshHosts([]));
    } else if (target.kind === "k8s") {
      api
        .discoverKubeContexts()
        .then(setKubeContexts)
        .catch(() => setKubeContexts([]));
    }
  }, [overrideOpen, target.kind]);

  const isDirty =
    role !== (target.role ?? "") ||
    servicesText !== target.services.join(", ") ||
    lore !== target.lore_markdown;

  const isOverrideDirty = !overridesEqual(
    overrideDraft,
    target.local_override ?? {}
  );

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
        // Always write shared_access so personal overrides & ~/.ssh/config fallbacks never leak to Git!
        access: target.shared_access ?? target.access,
        group: target.group ?? null,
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

  const handleSaveOverride = async () => {
    setSavingOverride(true);
    setOverrideError(null);
    try {
      const normalized = normalizeOverrideDraft(overrideDraft);
      const updated = isOverrideEmpty(normalized)
        ? await api.deleteTargetOverride(target.id)
        : await api.saveTargetOverride(target.id, normalized);
      await onSaved(updated);
      setOverrideSavedAt(new Date().toLocaleTimeString("ja-JP"));
    } catch (e) {
      setOverrideError(String(e));
    } finally {
      setSavingOverride(false);
    }
  };

  const handleClearOverride = async () => {
    setSavingOverride(true);
    setOverrideError(null);
    try {
      const updated = await api.deleteTargetOverride(target.id);
      setOverrideDraft({});
      await onSaved(updated);
      setOverrideSavedAt(new Date().toLocaleTimeString("ja-JP"));
    } catch (e) {
      setOverrideError(String(e));
    } finally {
      setSavingOverride(false);
    }
  };

  const supportsOverride = kindSupportsPersonalOverride(target.kind);

  return (
    <div className="panel-body">
      <div className="panel-toolbar">
        <div
          style={{
            display: "flex",
            alignItems: "center",
            gap: "8px",
            minWidth: 0,
            flexWrap: "wrap",
          }}
        >
          <FileText size={16} color="var(--accent)" />
          <span
            className="mono"
            style={{
              fontSize: "12.5px",
              color: "var(--text-secondary)",
              overflow: "hidden",
              textOverflow: "ellipsis",
            }}
            title={target.path}
          >
            {target.path}
          </span>
          {target.is_local_only ? (
            <span className="badge badge-muted">ローカル専用</span>
          ) : workspaceStatus?.is_shared_workspace ? (
            <span className="badge badge-safe">共有ワークスペース</span>
          ) : null}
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

        <div style={{ display: "flex", gap: "8px", flexShrink: 0 }}>
          {target.exists && (
            <button
              type="button"
              className="btn btn-ghost btn-sm"
              onClick={() => void api.revealInFileManager(target.path)}
              title="Finder でファイルを表示"
            >
              <FolderOpen size={13} />
              Finder
            </button>
          )}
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

      {supportsOverride && (
        <div className="local-override-card">
          <button
            type="button"
            className="local-override-toggle"
            onClick={() => setOverrideOpen((v) => !v)}
            aria-expanded={overrideOpen}
          >
            <span style={{ display: "inline-flex", alignItems: "center", gap: "7px" }}>
              {overrideOpen ? (
                <ChevronDown size={14} />
              ) : (
                <ChevronRight size={14} />
              )}
              <UserCog size={14} color="var(--accent)" />
              <span style={{ fontWeight: 600, fontSize: "12.5px" }}>
                自分の環境向け上書き（ローカル専用 / Git 対象外）
              </span>
              {target.has_local_override && (
                <span className="badge badge-human">適用中</span>
              )}
              {isOverrideDirty && (
                <span className="badge badge-warn">未保存</span>
              )}
              {overrideSavedAt && !isOverrideDirty && (
                <span className="badge badge-safe">
                  <Check size={11} /> {overrideSavedAt} 保存済み
                </span>
              )}
            </span>
            <span
              className="mono"
              style={{ fontSize: "11px", color: "var(--text-muted)" }}
            >
              ~/.kurosh/local-overrides.yaml
            </span>
          </button>

          {overrideOpen && (
            <div className="local-override-body">
              <p
                style={{
                  margin: 0,
                  fontSize: "12px",
                  color: "var(--text-secondary)",
                }}
              >
                ここで設定した値は{" "}
                <code className="mono">~/.kurosh/local-overrides.yaml</code>{" "}
                のみに保存され、チーム共有の <code className="mono">.md</code>{" "}
                ファイルには一切書き込まれません（Git 差分を汚さずに自分のプロファイル名やパスに合わせられます）。
              </p>

              {overrideError && (
                <div className="msg-notice error">{overrideError}</div>
              )}

              <LocalOverrideFields
                kind={target.kind}
                sharedAccess={target.shared_access ?? target.access}
                value={overrideDraft}
                onChange={setOverrideDraft}
                idPrefix="tcp"
                sshHosts={sshHosts}
                kubeContexts={kubeContexts}
              />

              <div className="local-override-actions">
                {target.has_local_override && (
                  <button
                    type="button"
                    className="btn btn-ghost btn-sm"
                    disabled={savingOverride}
                    onClick={() => void handleClearOverride()}
                  >
                    <RotateCcw size={12} />
                    上書きをクリア
                  </button>
                )}
                <button
                  type="button"
                  className="btn btn-primary btn-sm"
                  disabled={savingOverride || !isOverrideDirty}
                  onClick={() => void handleSaveOverride()}
                >
                  <Save size={12} />
                  {savingOverride ? "保存中..." : "ローカル上書きを保存"}
                </button>
              </div>
            </div>
          )}
        </div>
      )}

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
