import { useEffect, useRef, useState } from "react";
import {
  BookOpen,
  Loader2,
  RefreshCw,
  Save,
  Trash2,
  UserCog,
  X,
} from "lucide-react";
import { api } from "../api";
import { ADDABLE_TARGET_KINDS, TARGET_KIND_META } from "../targetKinds";
import type {
  CloudRunServiceInfo,
  HostSummary,
  KubeContextInfo,
  LocalTargetOverride,
  PlaybookRecord,
  SaveTargetInput,
  TargetAccess,
  TargetKind,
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

interface TargetModalProps {
  open: boolean;
  editingTarget: TargetRecord | null;
  allTargets: TargetRecord[];
  workspaceStatus?: WorkspaceStatus | null;
  onClose: () => void;
  onSaved: (saved: TargetRecord) => Promise<void>;
  onDeleted?: (targetId: string) => Promise<void>;
  onOpenPlaybooks?: () => void;
}

const DEFAULT_LORE: Record<TargetKind, string> = {
  ssh: `- Log Paths:\n  - \n- Notes / Warnings:\n  - 再起動前に設定構文チェックを実施すること\n`,
  local: `- 主な管理対象:\n  - Homebrew パッケージ・launchd サービス・ローカル Docker\n- Notes / Warnings:\n  - システム設定変更前はバックアップを取ること\n`,
  k8s: `- 確認コマンド / ログ:\n  - \`kubectl get pods\` / \`kubectl logs ... --tail=200\`\n- Notes / Warnings:\n  - rollout restart やスケール変更前は影響範囲を確認すること\n`,
  gcloud: `- 対象リソース / サービス:\n  - \n- Notes / Warnings:\n  - 関連する GCP Playbook を選択して利用してください\n`,
  aws: `- 対象クラスタ / 関数 / DB:\n  - \n- Notes / Warnings:\n  - 変更前に現行 Task Definition や設定値を控えること\n`,
  cloudflare: `- 対象 Workers / D1 / R2 / KV:\n  - \n- Notes / Warnings:\n  - 異常時は \`wrangler rollback\` で即時切り戻し可能\n`,
  cli: `- 利用する CLI と主な操作:\n  - \n- Notes / Warnings:\n  - 未知の CLI は既定で承認必須です。Playbook に手順を記述すると精度が上がります\n`,
};

function splitCsv(raw: string): string[] {
  return raw
    .split(",")
    .map((s) => s.trim())
    .filter(Boolean);
}

export function TargetModal({
  open,
  editingTarget,
  allTargets,
  workspaceStatus,
  onClose,
  onSaved,
  onDeleted,
  onOpenPlaybooks,
}: TargetModalProps) {
  const dialogRef = useRef<HTMLDialogElement>(null);

  const [kind, setKind] = useState<TargetKind>("ssh");
  const [id, setId] = useState("");
  const [group, setGroup] = useState("");
  const [displayName, setDisplayName] = useState("");
  const [env, setEnv] = useState("prod");
  const [role, setRole] = useState("");
  const [servicesText, setServicesText] = useState("");
  const [tagsText, setTagsText] = useState("");
  const [relatedText, setRelatedText] = useState("");
  const [selectedPlaybooks, setSelectedPlaybooks] = useState<string[]>([]);
  const [availablePlaybooks, setAvailablePlaybooks] = useState<PlaybookRecord[]>([]);
  const [access, setAccess] = useState<TargetAccess>({});
  const [localOverride, setLocalOverride] = useState<LocalTargetOverride>({});
  const [lore, setLore] = useState(DEFAULT_LORE.ssh);

  const [sshHosts, setSshHosts] = useState<HostSummary[]>([]);
  const [kubeContexts, setKubeContexts] = useState<KubeContextInfo[]>([]);
  const [cloudrunServices, setCloudrunServices] = useState<CloudRunServiceInfo[]>([]);
  const [loadingCloudrun, setLoadingCloudrun] = useState(false);

  const [saving, setSaving] = useState(false);
  const [error, setError] = useState<string | null>(null);

  useEffect(() => {
    if (!open) return;
    setError(null);
    setCloudrunServices([]);

    if (editingTarget) {
      setKind(editingTarget.kind);
      setId(editingTarget.id);
      setGroup(editingTarget.group ?? "");
      setDisplayName(editingTarget.display_name);
      setEnv(editingTarget.env ?? "");
      setRole(editingTarget.role ?? "");
      setServicesText(editingTarget.services.join(", "));
      setTagsText(editingTarget.tags.join(", "));
      setRelatedText(editingTarget.related.join(", "));
      setSelectedPlaybooks(editingTarget.playbooks ?? []);
      // Edit raw team-shared access so personal overrides & ~/.ssh/config fallbacks never pollute .md
      setAccess(editingTarget.shared_access ?? editingTarget.access ?? {});
      setLocalOverride(editingTarget.local_override ?? {});
      setLore(editingTarget.lore_markdown);
    } else {
      setKind("ssh");
      setId("");
      setGroup("");
      setDisplayName("");
      setEnv("prod");
      setRole("");
      setServicesText("");
      setTagsText("");
      setRelatedText("");
      setSelectedPlaybooks([]);
      setAccess({});
      setLocalOverride({});
      setLore(DEFAULT_LORE.ssh);
    }

    api.discoverSshHosts().then(setSshHosts).catch(() => setSshHosts([]));
    api.discoverKubeContexts().then(setKubeContexts).catch(() => setKubeContexts([]));
    api.listPlaybooks().then(setAvailablePlaybooks).catch(() => setAvailablePlaybooks([]));
  }, [open, editingTarget]);

  useEffect(() => {
    const dialog = dialogRef.current;
    if (!dialog) return;
    if (open && !dialog.open) {
      dialog.showModal();
    } else if (!open && dialog.open) {
      dialog.close();
    }
  }, [open]);

  // Fallback light-dismiss for Safari / WKWebView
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
    const onPointerDown = (e: PointerEvent) => {
      pressedOutside = isOutside(e);
    };
    const onPointerUp = (e: PointerEvent) => {
      if (pressedOutside && isOutside(e)) dialog.close();
      pressedOutside = false;
    };

    dialog.addEventListener("pointerdown", onPointerDown);
    dialog.addEventListener("pointerup", onPointerUp);
    return () => {
      dialog.removeEventListener("pointerdown", onPointerDown);
      dialog.removeEventListener("pointerup", onPointerUp);
    };
  }, []);

  const handleKindChange = (nextKind: TargetKind) => {
    setKind(nextKind);
    if (!editingTarget) {
      setLore(DEFAULT_LORE[nextKind]);
    }
  };

  const handleFetchCloudrun = async () => {
    setLoadingCloudrun(true);
    setError(null);
    try {
      const list = await api.discoverCloudrunServices(
        access.gcp_project ?? undefined,
        access.gcp_region ?? undefined
      );
      setCloudrunServices(list);
      if (list.length === 0) {
        setError("指定条件で Cloud Run サービスが見つかりませんでした。");
      }
    } catch (e) {
      setError(String(e));
    } finally {
      setLoadingCloudrun(false);
    }
  };

  const handleClose = () => {
    if (dialogRef.current) dialogRef.current.returnValue = "";
    onClose();
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    const cleanId = id.trim();
    if (!cleanId) {
      setError("ターゲット ID を入力してください（英数字・ハイフン・アンダースコア）。");
      return;
    }

    setSaving(true);
    setError(null);
    try {
      const cleanGroup = group.trim().replace(/^\/+|\/+$/g, "") || null;
      const nextServices = splitCsv(servicesText);
      const nextTags = splitCsv(tagsText);
      const nextRelated = splitCsv(relatedText);
      const nextDisplayName = displayName.trim() || cleanId;
      const nextEnv = env.trim() || null;
      const nextRole = role.trim() || null;

      const sharedUnchanged =
        Boolean(editingTarget?.exists) &&
        editingTarget !== null &&
        editingTarget.kind === kind &&
        (editingTarget.group ?? null) === cleanGroup &&
        editingTarget.display_name === nextDisplayName &&
        (editingTarget.env ?? null) === nextEnv &&
        (editingTarget.role ?? null) === nextRole &&
        editingTarget.services.join(",") === nextServices.join(",") &&
        editingTarget.tags.join(",") === nextTags.join(",") &&
        editingTarget.related.join(",") === nextRelated.join(",") &&
        editingTarget.playbooks.join(",") === selectedPlaybooks.join(",") &&
        JSON.stringify(editingTarget.shared_access ?? {}) ===
          JSON.stringify(access) &&
        editingTarget.lore_markdown === lore;

      const overrideChanged = !overridesEqual(
        localOverride,
        editingTarget?.local_override ?? {}
      );

      let saved: TargetRecord;
      if (!sharedUnchanged || !editingTarget) {
        const input: SaveTargetInput = {
          id: cleanId,
          kind,
          display_name: nextDisplayName,
          env: nextEnv,
          role: nextRole,
          services: nextServices,
          tags: nextTags,
          related: nextRelated,
          playbooks: selectedPlaybooks,
          access,
          group: cleanGroup,
          lore_markdown: lore,
        };
        saved = await api.saveTarget(input);
      } else {
        saved = editingTarget;
      }

      if (overrideChanged) {
        const normOv = normalizeOverrideDraft(localOverride);
        saved = isOverrideEmpty(normOv)
          ? await api.deleteTargetOverride(cleanId)
          : await api.saveTargetOverride(cleanId, normOv);
      }

      await onSaved(saved);
      dialogRef.current?.close();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const handleDelete = async () => {
    if (!editingTarget || !onDeleted) return;
    setSaving(true);
    setError(null);
    try {
      await api.deleteTarget(editingTarget.id);
      await onDeleted(editingTarget.id);
      dialogRef.current?.close();
    } catch (err) {
      setError(String(err));
    } finally {
      setSaving(false);
    }
  };

  const otherTargetIds = allTargets
    .map((t) => t.id)
    .filter((tid) => tid !== id.trim());

  return (
    <dialog
      ref={dialogRef}
      className="kurosh-dialog"
      style={{ width: "min(760px, calc(100vw - 32px))" }}
      aria-labelledby="target-modal-title"
      onClose={handleClose}
      {...({ closedby: "any" } as Record<string, string>)}
    >
      <div className="dialog-header">
        <div>
          <h1 id="target-modal-title">
            {editingTarget
              ? `ターゲット設定: ${editingTarget.display_name}`
              : "新しいターゲットを追加"}
          </h1>
          <div className="mono" style={{ fontSize: "11px", color: "var(--text-muted)" }}>
            {editingTarget?.path
              ? editingTarget.path
              : `${workspaceStatus?.targets_dir || "~/.kurosh/targets"}/${
                  group.trim().replace(/^\/+|\/+$/g, "")
                    ? `${group.trim().replace(/^\/+|\/+$/g, "")}/`
                    : ""
                }${id.trim() || "<target-id>"}.md`}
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

      <form onSubmit={handleSubmit} style={{ display: "contents" }}>
        <div className="dialog-body">
          {error && <div className="msg-notice error">{error}</div>}

          {editingTarget?.kind === "local" ? (
            <section className="form-section">
              <h2>1. ターゲット種別</h2>
              <div className="msg-notice" style={{ display: "flex", alignItems: "center", gap: "8px" }}>
                <span className={TARGET_KIND_META.local.pillClass}>
                  {TARGET_KIND_META.local.shortLabel}
                </span>
                <span>
                  組み込みのローカルマシンターゲットです（この Mac 上で直接コマンドを実行します）。
                </span>
              </div>
            </section>
          ) : (
            <section className="form-section">
              <h2>1. ターゲット種別</h2>
              <div className="kind-card-grid kind-card-grid-many">
                {ADDABLE_TARGET_KINDS.map((k) => {
                  const m = TARGET_KIND_META[k];
                  const Icon = m.Icon;
                  return (
                    <button
                      key={k}
                      type="button"
                      className={`kind-card ${kind === k ? "active" : ""}`}
                      onClick={() => handleKindChange(k)}
                    >
                      <span className="kind-card-title">
                        <Icon size={14} color={m.colorVar} /> {m.fullLabel}
                      </span>
                      <span className="kind-card-desc">{m.desc}</span>
                    </button>
                  );
                })}
              </div>
            </section>
          )}

          <section className="form-section">
            <h2>
              2. アクセス方法（スコープ固定
              {workspaceStatus?.is_shared_workspace && editingTarget?.kind !== "local"
                ? "・チーム共有"
                : ""}
              ）
            </h2>

            {kind === "local" && (
              <div className="field-grid">
                <div className="field full">
                  <label htmlFor="tm-local-cwd">
                    作業ディレクトリ（任意・デフォルトはホーム `~`）
                  </label>
                  <input
                    id="tm-local-cwd"
                    type="text"
                    className="mono"
                    value={access.working_dir ?? ""}
                    onChange={(e) =>
                      setAccess({ ...access, working_dir: e.target.value })
                    }
                    placeholder="~"
                  />
                </div>
              </div>
            )}

            {kind === "ssh" && (
              <>
                <div className="field-grid">
                  <div className="field full">
                    <label htmlFor="tm-ssh-alias">SSH Alias (~/.ssh/config)</label>
                    <input
                      id="tm-ssh-alias"
                      type="text"
                      className="mono"
                      value={access.ssh_alias ?? ""}
                      onChange={(e) => {
                        const val = e.target.value;
                        setAccess({
                          ...access,
                          ssh_alias: val,
                          hostname: null,
                          user: null,
                          port: null,
                          proxy_jump: null,
                        });
                        if (!editingTarget && !id) setId(val);
                      }}
                      placeholder="web-prod-01"
                    />
                  </div>
                </div>
                {sshHosts.length > 0 && (
                  <div className="discovery-chips">
                    {sshHosts.slice(0, 12).map((h) => (
                      <button
                        key={h.alias}
                        type="button"
                        className="discovery-chip mono"
                        onClick={() => {
                          setAccess({
                            ...access,
                            ssh_alias: h.alias,
                            hostname: null,
                            user: null,
                            port: null,
                            proxy_jump: null,
                          });
                          if (!editingTarget) {
                            setId(h.alias);
                            if (!displayName) setDisplayName(h.alias);
                          }
                        }}
                      >
                        {h.alias}
                        {h.hostname ? ` (${h.hostname})` : ""}
                      </button>
                    ))}
                  </div>
                )}
              </>
            )}

            {kind === "k8s" && (
              <>
                <div className="field-grid">
                  <div className="field">
                    <label htmlFor="tm-k8s-ctx">Kube Context (ロック対象)</label>
                    <input
                      id="tm-k8s-ctx"
                      type="text"
                      className="mono"
                      value={access.kube_context ?? ""}
                      onChange={(e) =>
                        setAccess({ ...access, kube_context: e.target.value })
                      }
                      placeholder="gke_my-prod_asia-northeast1_main"
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="tm-k8s-ns">Namespace (ロック対象)</label>
                    <input
                      id="tm-k8s-ns"
                      type="text"
                      className="mono"
                      value={access.namespace ?? ""}
                      onChange={(e) =>
                        setAccess({ ...access, namespace: e.target.value })
                      }
                      placeholder="billing"
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="tm-k8s-workload">
                      主要 Workload（任意・例: deployment/api）
                    </label>
                    <input
                      id="tm-k8s-workload"
                      type="text"
                      className="mono"
                      value={access.workload ?? ""}
                      onChange={(e) =>
                        setAccess({ ...access, workload: e.target.value })
                      }
                      placeholder="deployment/invoice-worker"
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="tm-k8s-container">Container 名（任意）</label>
                    <input
                      id="tm-k8s-container"
                      type="text"
                      className="mono"
                      value={access.container ?? ""}
                      onChange={(e) =>
                        setAccess({ ...access, container: e.target.value })
                      }
                      placeholder="app"
                    />
                  </div>
                </div>

                {kubeContexts.length > 0 && (
                  <div>
                    <div style={{ fontSize: "11.5px", color: "var(--text-muted)" }}>
                      ~/.kube/config から検出（クリックで入力）:
                    </div>
                    <div className="discovery-chips">
                      {kubeContexts.map((ctx) => (
                        <button
                          key={ctx.name}
                          type="button"
                          className="discovery-chip mono"
                          onClick={() =>
                            setAccess({
                              ...access,
                              kube_context: ctx.name,
                              namespace: ctx.namespace || access.namespace || "default",
                            })
                          }
                        >
                          {ctx.is_current ? "★ " : ""}
                          {ctx.name}
                          {ctx.namespace ? ` (${ctx.namespace})` : ""}
                        </button>
                      ))}
                    </div>
                  </div>
                )}
              </>
            )}

            {kind === "gcloud" && (
              <>
                <div className="field-grid">
                  <div className="field">
                    <label htmlFor="tm-gcp-proj">GCP Project (ロック対象)</label>
                    <input
                      id="tm-gcp-proj"
                      type="text"
                      className="mono"
                      value={access.gcp_project ?? ""}
                      onChange={(e) =>
                        setAccess({ ...access, gcp_project: e.target.value })
                      }
                      placeholder="my-prod-gcp"
                    />
                  </div>
                  <div className="field">
                    <label htmlFor="tm-gcp-reg">Region / Location (ロック対象・任意)</label>
                    <input
                      id="tm-gcp-reg"
                      type="text"
                      className="mono"
                      value={access.gcp_region ?? ""}
                      onChange={(e) =>
                        setAccess({ ...access, gcp_region: e.target.value })
                      }
                      placeholder="asia-northeast1"
                    />
                  </div>
                  <div className="field full">
                    <label htmlFor="tm-gcp-svc">
                      主要サービス / リソース名（任意・例: checkout-api / etl-prod / orders-sub）
                    </label>
                    <div style={{ display: "flex", gap: "8px" }}>
                      <input
                        id="tm-gcp-svc"
                        type="text"
                        className="mono"
                        style={{ flex: 1 }}
                        value={access.service_name ?? ""}
                        onChange={(e) => {
                          const val = e.target.value;
                          setAccess({ ...access, service_name: val });
                          if (!editingTarget && !id) setId(val);
                        }}
                        placeholder="checkout-api"
                      />
                      <button
                        type="button"
                        className="btn btn-ghost btn-sm"
                        onClick={() => void handleFetchCloudrun()}
                        disabled={loadingCloudrun}
                      >
                        {loadingCloudrun ? (
                          <Loader2 size={13} className="spin" />
                        ) : (
                          <RefreshCw size={13} />
                        )}
                        Cloud Run 一覧取得
                      </button>
                    </div>
                  </div>
                </div>

                {cloudrunServices.length > 0 && (
                  <div className="discovery-chips">
                    {cloudrunServices.map((svc) => (
                      <button
                        key={`${svc.project}-${svc.region}-${svc.name}`}
                        type="button"
                        className="discovery-chip mono"
                        onClick={() => {
                          setAccess({
                            ...access,
                            gcp_project: svc.project || access.gcp_project,
                            gcp_region: svc.region || access.gcp_region,
                            service_name: svc.name,
                          });
                          if (!selectedPlaybooks.includes("gcp-cloudrun")) {
                            setSelectedPlaybooks((prev) => [...prev, "gcp-cloudrun"]);
                          }
                          if (!editingTarget) {
                            setId(svc.name);
                            setDisplayName(svc.name);
                          }
                        }}
                      >
                        {svc.name} ({svc.region})
                      </button>
                    ))}
                  </div>
                )}
              </>
            )}

            {kind === "aws" && (
              <div className="field-grid">
                <div className="field">
                  <label htmlFor="tm-aws-prof">AWS Profile (ロック対象)</label>
                  <input
                    id="tm-aws-prof"
                    type="text"
                    className="mono"
                    value={access.aws_profile ?? ""}
                    onChange={(e) =>
                      setAccess({ ...access, aws_profile: e.target.value })
                    }
                    placeholder="prod"
                  />
                </div>
                <div className="field">
                  <label htmlFor="tm-aws-reg">AWS Region (ロック対象)</label>
                  <input
                    id="tm-aws-reg"
                    type="text"
                    className="mono"
                    value={access.aws_region ?? ""}
                    onChange={(e) =>
                      setAccess({ ...access, aws_region: e.target.value })
                    }
                    placeholder="ap-northeast-1"
                  />
                </div>
                <div className="field full">
                  <label htmlFor="tm-aws-svc">
                    主要リソース名（任意・例: ECS クラスタ / Lambda 関数 / RDS ID）
                  </label>
                  <input
                    id="tm-aws-svc"
                    type="text"
                    className="mono"
                    value={access.service_name ?? ""}
                    onChange={(e) => {
                      const val = e.target.value;
                      setAccess({ ...access, service_name: val });
                      if (!editingTarget && !id) setId(val);
                    }}
                    placeholder="prod-api-cluster"
                  />
                </div>
              </div>
            )}

            {kind === "cloudflare" && (
              <div className="field-grid">
                <div className="field">
                  <label htmlFor="tm-cf-dir">作業ディレクトリ (wrangler.toml の場所)</label>
                  <input
                    id="tm-cf-dir"
                    type="text"
                    className="mono"
                    value={access.working_dir ?? ""}
                    onChange={(e) =>
                      setAccess({ ...access, working_dir: e.target.value })
                    }
                    placeholder="~/src/my-worker"
                  />
                </div>
                <div className="field">
                  <label htmlFor="tm-cf-acc">Account ID（任意）</label>
                  <input
                    id="tm-cf-acc"
                    type="text"
                    className="mono"
                    value={access.cf_account_id ?? ""}
                    onChange={(e) =>
                      setAccess({ ...access, cf_account_id: e.target.value })
                    }
                    placeholder="wrangler デフォルト認証を使用時は空欄可"
                  />
                </div>
                <div className="field full">
                  <label htmlFor="tm-cf-svc">Worker / Pages プロジェクト名（任意）</label>
                  <input
                    id="tm-cf-svc"
                    type="text"
                    className="mono"
                    value={access.service_name ?? ""}
                    onChange={(e) => {
                      const val = e.target.value;
                      setAccess({ ...access, service_name: val });
                      if (!editingTarget && !id) setId(val);
                    }}
                    placeholder="edge-api-worker"
                  />
                </div>
              </div>
            )}

            {kind === "cli" && (
              <div className="field-grid">
                <div className="field">
                  <label htmlFor="tm-cli-bin">主に使う CLI コマンド名</label>
                  <input
                    id="tm-cli-bin"
                    type="text"
                    className="mono"
                    value={access.cli_binary ?? ""}
                    onChange={(e) =>
                      setAccess({ ...access, cli_binary: e.target.value })
                    }
                    placeholder="flyctl / supabase / gh / terraform"
                  />
                </div>
                <div className="field">
                  <label htmlFor="tm-cli-dir">作業ディレクトリ（任意）</label>
                  <input
                    id="tm-cli-dir"
                    type="text"
                    className="mono"
                    value={access.working_dir ?? ""}
                    onChange={(e) =>
                      setAccess({ ...access, working_dir: e.target.value })
                    }
                    placeholder="~"
                  />
                </div>
              </div>
            )}

            {kindSupportsPersonalOverride(kind) && (
              <div className="modal-override-box">
                <div
                  style={{
                    display: "flex",
                    alignItems: "center",
                    justifyContent: "space-between",
                    gap: "8px",
                    flexWrap: "wrap",
                  }}
                >
                  <span
                    style={{
                      display: "inline-flex",
                      alignItems: "center",
                      gap: "6px",
                      fontSize: "12px",
                      fontWeight: 600,
                    }}
                  >
                    <UserCog size={13} color="var(--accent)" />
                    個人オーバーライド（このマシン専用・Git 対象外）
                  </span>
                  <span
                    className="mono"
                    style={{ fontSize: "10.5px", color: "var(--text-muted)" }}
                  >
                    ~/.kurosh/local-overrides.yaml
                  </span>
                </div>
                <p
                  style={{
                    margin: 0,
                    fontSize: "11.5px",
                    color: "var(--text-secondary)",
                  }}
                >
                  チーム共有値と自分の環境が異なる項目（AWS プロファイル名・kube context・SSH Alias・作業ディレクトリ等）だけここで上書きできます。ここだけ変更して保存しても{" "}
                  <code className="mono">.md</code> ファイルは変更されません。
                </p>
                <LocalOverrideFields
                  kind={kind}
                  sharedAccess={access}
                  value={localOverride}
                  onChange={setLocalOverride}
                  idPrefix="tm"
                  sshHosts={sshHosts}
                  kubeContexts={kubeContexts}
                />
              </div>
            )}
          </section>

          <section className="form-section">
            <div style={{ display: "flex", justifyContent: "space-between", alignItems: "center" }}>
              <h2>3. 適用する Playbook マニュアル（複数選択可）</h2>
              {onOpenPlaybooks && (
                <button
                  type="button"
                  className="btn btn-ghost btn-sm"
                  onClick={() => {
                    dialogRef.current?.close();
                    onOpenPlaybooks();
                  }}
                >
                  <BookOpen size={12} /> Playbook を編集・追加
                </button>
              )}
            </div>
            <div className="playbook-picker-grid">
              {[...availablePlaybooks]
                .sort((a, b) => {
                  const aMatch = a.drivers.includes(kind) ? 0 : 1;
                  const bMatch = b.drivers.includes(kind) ? 0 : 1;
                  return aMatch - bMatch || a.id.localeCompare(b.id);
                })
                .map((pb) => {
                  const checked = selectedPlaybooks.includes(pb.id);
                  const recommended = pb.drivers.includes(kind);
                  return (
                    <label
                      key={pb.id}
                      className={`playbook-check-card ${checked ? "active" : ""}`}
                    >
                      <input
                        type="checkbox"
                        checked={checked}
                        onChange={() =>
                          setSelectedPlaybooks((prev) =>
                            prev.includes(pb.id)
                              ? prev.filter((x) => x !== pb.id)
                              : [...prev, pb.id]
                          )
                        }
                      />
                      <div style={{ minWidth: 0 }}>
                        <div style={{ display: "flex", alignItems: "center", gap: "5px", fontSize: "12px", fontWeight: 600 }}>
                          <span>{pb.title}</span>
                          {recommended && (
                            <span className="badge badge-safe" style={{ fontSize: "9.5px", padding: "0 5px" }}>
                              推奨
                            </span>
                          )}
                        </div>
                        {pb.description && (
                          <div style={{ fontSize: "11px", color: "var(--text-muted)" }}>
                            {pb.description}
                          </div>
                        )}
                      </div>
                    </label>
                  );
                })}
            </div>
          </section>

          <section className="form-section">
            <h2>4. 役割・動いているもの</h2>
            <div className="field-grid">
              <div className="field">
                <label htmlFor="tm-id">ターゲット ID（英数字・-_）</label>
                <input
                  id="tm-id"
                  type="text"
                  className="mono"
                  value={id}
                  onChange={(e) => setId(e.target.value)}
                  disabled={Boolean(editingTarget)}
                  placeholder="checkout-api"
                  required
                />
              </div>
              {editingTarget?.kind !== "local" && (
                <div className="field">
                  <label htmlFor="tm-group">
                    フォルダ / グループ（任意・例: <code className="mono">prod</code>）
                  </label>
                  <input
                    id="tm-group"
                    type="text"
                    className="mono"
                    value={group}
                    onChange={(e) => setGroup(e.target.value)}
                    placeholder="空欄 = targets/ 直下"
                  />
                </div>
              )}
              <div className="field">
                <label htmlFor="tm-display-name">表示名</label>
                <input
                  id="tm-display-name"
                  type="text"
                  value={displayName}
                  onChange={(e) => setDisplayName(e.target.value)}
                  placeholder="Checkout API (Cloud Run)"
                />
              </div>
              <div className="field">
                <label htmlFor="tm-env">環境 (env)</label>
                <input
                  id="tm-env"
                  type="text"
                  value={env}
                  onChange={(e) => setEnv(e.target.value)}
                  placeholder="prod / stg / dev"
                />
              </div>
              <div className="field">
                <label htmlFor="tm-role">役割 (Role)</label>
                <input
                  id="tm-role"
                  type="text"
                  value={role}
                  onChange={(e) => setRole(e.target.value)}
                  placeholder="決済 Webhook 受信 API / Webフロント"
                />
              </div>
              <div className="field full">
                <label htmlFor="tm-services">
                  動いているもの・主要サービス（カンマ区切り）
                </label>
                <input
                  id="tm-services"
                  type="text"
                  className="mono"
                  value={servicesText}
                  onChange={(e) => setServicesText(e.target.value)}
                  placeholder="nginx, app-api.service  /  deployment/invoice-worker, redis"
                />
              </div>
              <div className="field">
                <label htmlFor="tm-tags">タグ（カンマ区切り）</label>
                <input
                  id="tm-tags"
                  type="text"
                  value={tagsText}
                  onChange={(e) => setTagsText(e.target.value)}
                  placeholder="payments, critical"
                />
              </div>
              <div className="field">
                <label htmlFor="tm-related">
                  関連ターゲット ID（カンマ区切り）
                </label>
                <input
                  id="tm-related"
                  type="text"
                  className="mono"
                  value={relatedText}
                  onChange={(e) => setRelatedText(e.target.value)}
                  placeholder={otherTargetIds.slice(0, 3).join(", ") || "web-prod-01"}
                />
              </div>
            </div>
          </section>

          <section className="form-section">
            <h2>5. 固有知識・注意点・ログパス (Markdown)</h2>
            <div className="field">
              <textarea
                className="mono"
                rows={7}
                value={lore}
                onChange={(e) => setLore(e.target.value)}
                spellCheck={false}
              />
            </div>
          </section>
        </div>

        <div className="dialog-footer" style={{ justifyContent: "space-between" }}>
          <div>
            {editingTarget?.exists && onDeleted && (
              <button
                type="button"
                className="btn btn-danger btn-sm"
                onClick={() => void handleDelete()}
                disabled={saving}
              >
                <Trash2 size={13} />
                {editingTarget.kind === "local"
                  ? "カスタム設定をリセット"
                  : "ターゲット定義を削除"}
              </button>
            )}
          </div>
          <div style={{ display: "flex", gap: "8px" }}>
            <button
              type="button"
              className="btn btn-ghost"
              onClick={() => dialogRef.current?.close()}
            >
              キャンセル
            </button>
            <button type="submit" className="btn btn-primary" disabled={saving}>
              <Save size={14} />
              {saving ? "保存中..." : "ターゲットを保存"}
            </button>
          </div>
        </div>
      </form>
    </dialog>
  );
}
