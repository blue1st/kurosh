import type {
  HostSummary,
  KubeContextInfo,
  LocalTargetOverride,
  TargetAccess,
  TargetKind,
} from "../types";

export function kindSupportsPersonalOverride(kind: TargetKind): boolean {
  return kind !== "gcloud";
}

export function normalizeOverrideDraft(
  ov: LocalTargetOverride
): LocalTargetOverride {
  const clean = (v?: string | null) => {
    const trimmed = v?.trim();
    return trimmed ? trimmed : null;
  };
  return {
    ssh_alias: clean(ov.ssh_alias),
    hostname: clean(ov.hostname),
    user: clean(ov.user),
    port: ov.port && ov.port > 0 ? ov.port : null,
    proxy_jump: clean(ov.proxy_jump),
    kube_context: clean(ov.kube_context),
    aws_profile: clean(ov.aws_profile),
    working_dir: clean(ov.working_dir),
    cli_binary: clean(ov.cli_binary),
  };
}

export function isOverrideEmpty(ov: LocalTargetOverride | null | undefined): boolean {
  if (!ov) return true;
  const n = normalizeOverrideDraft(ov);
  return (
    !n.ssh_alias &&
    !n.hostname &&
    !n.user &&
    !n.port &&
    !n.proxy_jump &&
    !n.kube_context &&
    !n.aws_profile &&
    !n.working_dir &&
    !n.cli_binary
  );
}

export function overridesEqual(
  a: LocalTargetOverride | null | undefined,
  b: LocalTargetOverride | null | undefined
): boolean {
  const na = normalizeOverrideDraft(a ?? {});
  const nb = normalizeOverrideDraft(b ?? {});
  return (
    na.ssh_alias === nb.ssh_alias &&
    na.hostname === nb.hostname &&
    na.user === nb.user &&
    na.port === nb.port &&
    na.proxy_jump === nb.proxy_jump &&
    na.kube_context === nb.kube_context &&
    na.aws_profile === nb.aws_profile &&
    na.working_dir === nb.working_dir &&
    na.cli_binary === nb.cli_binary
  );
}

interface LocalOverrideFieldsProps {
  kind: TargetKind;
  sharedAccess: TargetAccess;
  value: LocalTargetOverride;
  onChange: (next: LocalTargetOverride) => void;
  idPrefix: string;
  sshHosts?: HostSummary[];
  kubeContexts?: KubeContextInfo[];
}

export function LocalOverrideFields({
  kind,
  sharedAccess,
  value,
  onChange,
  idPrefix,
  sshHosts,
  kubeContexts,
}: LocalOverrideFieldsProps) {
  if (kind === "gcloud") {
    return (
      <p style={{ margin: 0, fontSize: "12px", color: "var(--text-muted)" }}>
        GCP ターゲットは Project / Region がチーム共通のため、通常は個人オーバーライド不要です（認証アカウントは各マシンの{" "}
        <code className="mono">gcloud auth</code> を使用します）。
      </p>
    );
  }

  return (
    <>
      {kind === "ssh" && (
        <>
          <div className="field-grid">
            <div className="field">
              <label htmlFor={`${idPrefix}-ov-ssh-alias`}>
                SSH Alias 上書き（自分の <code className="mono">~/.ssh/config</code>）
              </label>
              <input
                id={`${idPrefix}-ov-ssh-alias`}
                type="text"
                className="mono"
                value={value.ssh_alias ?? ""}
                onChange={(e) =>
                  onChange({ ...value, ssh_alias: e.target.value })
                }
                placeholder={
                  sharedAccess.ssh_alias
                    ? `共有値: ${sharedAccess.ssh_alias}`
                    : "空欄 = 共有設定を使用"
                }
              />
            </div>
            <div className="field">
              <label htmlFor={`${idPrefix}-ov-ssh-user`}>User 上書き（任意）</label>
              <input
                id={`${idPrefix}-ov-ssh-user`}
                type="text"
                className="mono"
                value={value.user ?? ""}
                onChange={(e) => onChange({ ...value, user: e.target.value })}
                placeholder={
                  sharedAccess.user
                    ? `共有値: ${sharedAccess.user}`
                    : "空欄 = ~/.ssh/config または共有設定"
                }
              />
            </div>
            <div className="field">
              <label htmlFor={`${idPrefix}-ov-ssh-host`}>
                HostName 上書き（任意）
              </label>
              <input
                id={`${idPrefix}-ov-ssh-host`}
                type="text"
                className="mono"
                value={value.hostname ?? ""}
                onChange={(e) =>
                  onChange({ ...value, hostname: e.target.value })
                }
                placeholder={
                  sharedAccess.hostname
                    ? `共有値: ${sharedAccess.hostname}`
                    : "空欄 = 共有設定を使用"
                }
              />
            </div>
            <div className="field">
              <label htmlFor={`${idPrefix}-ov-ssh-jump`}>
                ProxyJump 上書き（任意）
              </label>
              <input
                id={`${idPrefix}-ov-ssh-jump`}
                type="text"
                className="mono"
                value={value.proxy_jump ?? ""}
                onChange={(e) =>
                  onChange({ ...value, proxy_jump: e.target.value })
                }
                placeholder={
                  sharedAccess.proxy_jump
                    ? `共有値: ${sharedAccess.proxy_jump}`
                    : "空欄 = 共有設定を使用"
                }
              />
            </div>
          </div>
          {sshHosts && sshHosts.length > 0 && (
            <div className="discovery-chips">
              {sshHosts.slice(0, 10).map((h) => (
                <button
                  key={h.alias}
                  type="button"
                  className="discovery-chip mono"
                  onClick={() =>
                    onChange({
                      ...value,
                      ssh_alias: h.alias,
                    })
                  }
                >
                  {h.alias}
                </button>
              ))}
            </div>
          )}
        </>
      )}

      {kind === "k8s" && (
        <>
          <div className="field-grid">
            <div className="field full">
              <label htmlFor={`${idPrefix}-ov-k8s-ctx`}>
                Kube Context 上書き（自分の <code className="mono">~/.kube/config</code> 名）
              </label>
              <input
                id={`${idPrefix}-ov-k8s-ctx`}
                type="text"
                className="mono"
                value={value.kube_context ?? ""}
                onChange={(e) =>
                  onChange({ ...value, kube_context: e.target.value })
                }
                placeholder={
                  sharedAccess.kube_context
                    ? `共有値: ${sharedAccess.kube_context}`
                    : "空欄 = 共有設定を使用"
                }
              />
            </div>
          </div>
          {kubeContexts && kubeContexts.length > 0 && (
            <div className="discovery-chips">
              {kubeContexts.map((ctx) => (
                <button
                  key={ctx.name}
                  type="button"
                  className="discovery-chip mono"
                  onClick={() =>
                    onChange({ ...value, kube_context: ctx.name })
                  }
                >
                  {ctx.is_current ? "★ " : ""}
                  {ctx.name}
                </button>
              ))}
            </div>
          )}
        </>
      )}

      {kind === "aws" && (
        <div className="field-grid">
          <div className="field full">
            <label htmlFor={`${idPrefix}-ov-aws-profile`}>
              AWS Profile 上書き（自分の <code className="mono">~/.aws/config</code> プロファイル名）
            </label>
            <input
              id={`${idPrefix}-ov-aws-profile`}
              type="text"
              className="mono"
              value={value.aws_profile ?? ""}
              onChange={(e) =>
                onChange({ ...value, aws_profile: e.target.value })
              }
              placeholder={
                sharedAccess.aws_profile
                  ? `共有値: ${sharedAccess.aws_profile}`
                  : "例: my-sso-prod（空欄 = 共有設定を使用）"
              }
            />
          </div>
        </div>
      )}

      {(kind === "cloudflare" || kind === "local") && (
        <div className="field-grid">
          <div className="field full">
            <label htmlFor={`${idPrefix}-ov-cwd`}>
              作業ディレクトリ上書き（このマシン上のチェックアウト先パス）
            </label>
            <input
              id={`${idPrefix}-ov-cwd`}
              type="text"
              className="mono"
              value={value.working_dir ?? ""}
              onChange={(e) =>
                onChange({ ...value, working_dir: e.target.value })
              }
              placeholder={
                sharedAccess.working_dir
                  ? `共有値: ${sharedAccess.working_dir}`
                  : "例: ~/src/my-worker（空欄 = 共有設定を使用）"
              }
            />
          </div>
        </div>
      )}

      {kind === "cli" && (
        <div className="field-grid">
          <div className="field">
            <label htmlFor={`${idPrefix}-ov-cli-bin`}>
              CLI バイナリ / パス上書き（任意）
            </label>
            <input
              id={`${idPrefix}-ov-cli-bin`}
              type="text"
              className="mono"
              value={value.cli_binary ?? ""}
              onChange={(e) =>
                onChange({ ...value, cli_binary: e.target.value })
              }
              placeholder={
                sharedAccess.cli_binary
                  ? `共有値: ${sharedAccess.cli_binary}`
                  : "空欄 = 共有設定を使用"
              }
            />
          </div>
          <div className="field">
            <label htmlFor={`${idPrefix}-ov-cli-cwd`}>
              作業ディレクトリ上書き（任意）
            </label>
            <input
              id={`${idPrefix}-ov-cli-cwd`}
              type="text"
              className="mono"
              value={value.working_dir ?? ""}
              onChange={(e) =>
                onChange({ ...value, working_dir: e.target.value })
              }
              placeholder={
                sharedAccess.working_dir
                  ? `共有値: ${sharedAccess.working_dir}`
                  : "空欄 = 共有設定を使用"
              }
            />
          </div>
        </div>
      )}
    </>
  );
}
