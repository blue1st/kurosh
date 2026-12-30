export type RiskLevel = "read_only" | "write";
export type TargetKind =
  | "ssh"
  | "local"
  | "k8s"
  | "gcloud"
  | "aws"
  | "cloudflare"
  | "cli";

export type LlmProvider =
  | "openai"
  | "gemini"
  | "anthropic"
  | "openrouter"
  | "groq"
  | "deepseek"
  | "ollama"
  | "lmstudio"
  | "custom";

export interface AppInfo {
  app_version?: string;
  kurosh_dir: string;
  config_path: string;
  has_env_openai_key: boolean;
  detected_env_keys?: string[];
}

export interface UpdateConfig {
  auto_check: boolean;
  check_interval_hours: number;
}

export interface UpdateCheckResult {
  current_version: string;
  latest_version: string | null;
  latest_tag: string | null;
  release_name: string | null;
  release_notes: string | null;
  release_url: string;
  published_at: string | null;
  update_available: boolean;
  dismissed: boolean;
  from_cache: boolean;
  last_checked_at: string | null;
}

export interface CliToolStatus {
  name: string;
  available: boolean;
  path: string | null;
}

export interface EnvironmentReadiness {
  platform: string;
  os_version: string | null;
  ssh_config_exists: boolean;
  ssh_host_count: number;
  ssh_agent_running: boolean;
  cli_tools: CliToolStatus[];
  app_bundle_path: string | null;
  has_quarantine_xattr: boolean;
}

export type MacosPrivacyPane =
  | "local_network"
  | "automation"
  | "full_disk_access"
  | "security";

export interface LlmConfig {
  provider?: LlmProvider;
  base_url: string;
  api_key: string;
  model: string;
  temperature: number;
  max_steps: number;
}

export interface SshConfig {
  timeout_secs: number;
  connect_timeout_secs: number;
  max_output_chars: number;
}

export interface SafetyConfig {
  readonly_whitelist: string[];
  allow_sudo_readonly: boolean;
  auto_snapshot_on_write?: boolean;
}

export interface WebFetchConfig {
  enabled: boolean;
  timeout_secs: number;
  max_chars: number;
}

export interface PrivacyConfig {
  mask_secrets: boolean;
  compact_logs: boolean;
  mask_emails: boolean;
}

export interface WorkspaceConfig {
  path?: string | null;
}

export interface WorkspaceStatus {
  configured_path: string | null;
  resolved_path: string;
  is_shared_workspace: boolean;
  workspace_name: string | null;
  exists: boolean;
  is_git_repo: boolean;
  git_branch: string | null;
  git_dirty_count: number;
  git_dirty_files: string[];
  targets_dir: string;
  playbooks_dir: string;
  overrides_path: string;
  manifest_path: string;
  extra_readonly_count: number;
}

export interface KuroshConfig {
  llm: LlmConfig;
  ssh: SshConfig;
  safety: SafetyConfig;
  web: WebFetchConfig;
  privacy?: PrivacyConfig;
  updates?: UpdateConfig;
  workspace?: WorkspaceConfig;
  onboarding_completed?: boolean;
}

export interface TargetAccess {
  ssh_alias?: string | null;
  hostname?: string | null;
  user?: string | null;
  port?: number | null;
  proxy_jump?: string | null;

  kube_context?: string | null;
  namespace?: string | null;
  workload?: string | null;
  container?: string | null;

  // Local / Cloudflare / Generic CLI
  working_dir?: string | null;
  cli_binary?: string | null;

  // GCP (`gcloud`)
  gcp_project?: string | null;
  gcp_region?: string | null;
  service_name?: string | null;

  // AWS (`aws`)
  aws_profile?: string | null;
  aws_region?: string | null;

  // Cloudflare (`wrangler`)
  cf_account_id?: string | null;

  // Legacy optional fields
  composer_env?: string | null;
  pubsub_topic?: string | null;
  pubsub_subscription?: string | null;
  dataflow_job_prefix?: string | null;
}

export interface ReferenceDir {
  id: string;
  path: string;
  label?: string | null;
}

export interface ResolvedReferenceDir {
  id: string;
  path: string;
  resolved_path: string;
  label?: string | null;
  scope: "target" | "session" | string;
  exists: boolean;
  is_git_repo: boolean;
  git_branch?: string | null;
  git_dirty: boolean;
}

export interface LocalTargetOverride {
  ssh_alias?: string | null;
  hostname?: string | null;
  user?: string | null;
  port?: number | null;
  proxy_jump?: string | null;
  kube_context?: string | null;
  aws_profile?: string | null;
  working_dir?: string | null;
  cli_binary?: string | null;
  reference_dirs?: ReferenceDir[];
}

export interface PlaybookRecord {
  id: string;
  title: string;
  drivers: string[];
  description: string;
  readonly_prefixes: string[];
  content: string;
  path: string;
  builtin: boolean;
  customized?: boolean;
}

export interface SavePlaybookInput {
  id: string;
  title: string;
  drivers: string[];
  description: string;
  readonly_prefixes: string[];
  content: string;
}

export interface TargetRecord {
  id: string;
  kind: TargetKind;
  display_name: string;
  env: string | null;
  role: string | null;
  services: string[];
  tags: string[];
  related: string[];
  playbooks: string[];
  /** Effective access (shared_access + local_override + ~/.ssh/config fallback) */
  access: TargetAccess;
  /** Raw team-shared access stored in the .md frontmatter */
  shared_access: TargetAccess;
  /** Personal machine-local overrides stored in ~/.kurosh/local-overrides.yaml */
  local_override?: LocalTargetOverride | null;
  has_local_override?: boolean;
  /** Target-level local read-only reference directories (persisted locally per machine) */
  reference_dirs?: ReferenceDir[];
  /** Optional relative subfolder under targets/ (e.g. "prod") */
  group?: string | null;
  relative_path?: string | null;
  /** True when stored locally under ~/.kurosh/targets even if a shared workspace is active */
  is_local_only?: boolean;
  lore_markdown: string;
  path: string;
  exists: boolean;
  in_ssh_config: boolean;
}

export interface SaveTargetInput {
  id: string;
  kind: TargetKind;
  display_name: string | null;
  env: string | null;
  role: string | null;
  services: string[];
  tags: string[];
  related: string[];
  playbooks: string[];
  access: TargetAccess;
  group?: string | null;
  lore_markdown: string;
}

export interface HostSummary {
  alias: string;
  hostname: string | null;
  user: string | null;
  port: number | null;
  proxy_jump: string | null;
  in_ssh_config: boolean;
  has_context: boolean;
  context_path: string;
  role_preview: string | null;
}

export interface KubeContextInfo {
  name: string;
  cluster: string | null;
  namespace: string | null;
  user: string | null;
  is_current: boolean;
}

export interface CloudRunServiceInfo {
  name: string;
  region: string;
  project: string;
  url: string | null;
  latest_revision: string | null;
}

export interface ChatMessage {
  role: "user" | "assistant" | "system";
  content: string;
}

export interface SafetyAssessment {
  effective_risk: RiskLevel;
  llm_risk: RiskLevel;
  escalated: boolean;
  reason: string;
}

export interface BlastRadius {
  downtime?: string | null;
  scope?: string | null;
  reversible?: boolean | null;
}

export interface PlannedCommand {
  command: string;
  purpose: string;
  risk_level: RiskLevel;
  impact: string | null;
  rollback_hint: string | null;
  blast_radius?: BlastRadius | null;
  safety: SafetyAssessment;
}

export interface PlannedWebFetch {
  url: string;
  purpose: string;
}

export type LocalRefAction = "list" | "search" | "read" | "git_log" | string;

export interface PlannedLocalRefRead {
  source_id: string;
  action: LocalRefAction;
  path?: string | null;
  query?: string | null;
  start_line?: number | null;
  end_line?: number | null;
  limit?: number | null;
  purpose: string;
}

export interface LocalRefReadResult {
  source_id: string;
  source_label?: string | null;
  source_scope: "target" | "session" | string;
  action: LocalRefAction;
  path?: string | null;
  query?: string | null;
  summary: string;
  content: string;
  truncated: boolean;
  masked_secrets: number;
  duration_ms: number;
  git_branch?: string | null;
  git_dirty: boolean;
}

export type PlanStepStatus =
  | "pending"
  | "in_progress"
  | "done"
  | "blocked"
  | "skipped";

export interface PlanStep {
  title: string;
  status: PlanStepStatus;
  detail?: string | null;
}

export interface AgentPlan {
  thought: string;
  status: "need_commands" | "done" | string;
  summary: string;
  risk_level: RiskLevel;
  commands: PlannedCommand[];
  web_fetches?: PlannedWebFetch[];
  local_refs?: PlannedLocalRefRead[];
  plan_steps?: PlanStep[];
  rollback_hint: string | null;
  raw_response: string;
}

export interface WebFetchResult {
  url: string;
  final_url: string;
  title: string | null;
  content_type: string;
  status_code: number;
  content: string;
  truncated: boolean;
  duration_ms: number;
}

export interface FilterStats {
  masked_secrets: number;
  deduplicated_lines: number;
  collapsed_trace_lines: number;
}

export interface SnapshotChange {
  key: string;
  before: string;
  after: string;
  severity: "info" | "warn" | "danger" | string;
}

export interface SnapshotDiff {
  captured: boolean;
  summary: string;
  has_regression: boolean;
  changes: SnapshotChange[];
  pre_raw: string;
  post_raw: string;
}

export interface DiffLine {
  kind: "same" | "add" | "del" | string;
  text: string;
}

export interface RunbookProposal {
  has_changes: boolean;
  rationale: string;
  highlights: string[];
  current_markdown: string;
  proposed_markdown: string;
  diff: DiffLine[];
}

export type ReportStyle = "standard" | "incident" | "brief";

export interface SessionReport {
  suggested_filename: string;
  default_path: string;
  markdown: string;
  source_command_count: number;
  source_event_count: number;
}

export interface SshExecutionResult {
  command: string;
  stdout: string;
  stderr: string;
  exit_code: number | null;
  timed_out: boolean;
  duration_ms: number;
  llm_output: string;
  truncated: boolean;
  filter_stats?: FilterStats | null;
  snapshot_diff?: SnapshotDiff | null;
}

export interface ConnectionTestResult {
  ok: boolean;
  message: string;
  duration_ms: number;
}

export interface LlmTestResult {
  ok: boolean;
  message: string;
  reply_preview: string | null;
  duration_ms: number;
  endpoint: string;
}

export interface SessionSummary {
  session_id: string;
  target_id: string;
  title: string;
  created_at: string;
  updated_at: string;
  entry_count: number;
  command_count: number;
  bytes: number;
  path: string;
  archived: boolean;
  archived_at?: string | null;
}

export interface SessionLogEntry {
  timestamp: string;
  target_id: string;
  session_id: string;
  kind: string;
  payload: Record<string, unknown>;
}

export type ApprovalMode = "auto_readonly" | "approved" | "edited_and_approved";

export type CommandCardState =
  | "running"
  | "pending_approval"
  | "completed"
  | "skipped"
  | "error";

export interface CommandTimelineItem {
  id: string;
  kind: "command";
  planned: PlannedCommand;
  executedCommand: string;
  state: CommandCardState;
  approvalMode?: ApprovalMode;
  result?: SshExecutionResult;
  errorMessage?: string;
}

export interface UserTimelineItem {
  id: string;
  kind: "user";
  text: string;
  timestamp: string;
}

export interface AssistantTimelineItem {
  id: string;
  kind: "assistant";
  thought: string;
  summary: string;
  riskLevel: RiskLevel;
  rollbackHint: string | null;
  isFinal: boolean;
  timestamp: string;
}

export interface SystemNoticeItem {
  id: string;
  kind: "notice";
  tone: "info" | "error" | "warn";
  text: string;
  timestamp: string;
  action?: "continue_steps";
}

export interface HumanCommandTimelineItem {
  id: string;
  kind: "human_command";
  requestedCommand: string;
  executedCommand: string;
  state: "running" | "completed" | "error";
  shareWithAi: boolean;
  result?: SshExecutionResult;
  errorMessage?: string;
  timestamp: string;
}

export interface WebFetchTimelineItem {
  id: string;
  kind: "web_fetch";
  url: string;
  purpose: string;
  initiatedByLlm: boolean;
  state: "fetching" | "completed" | "error";
  result?: WebFetchResult;
  errorMessage?: string;
  timestamp: string;
}

export interface LocalRefTimelineItem {
  id: string;
  kind: "local_ref";
  request: PlannedLocalRefRead;
  state: "reading" | "completed" | "error";
  result?: LocalRefReadResult;
  errorMessage?: string;
  timestamp: string;
}

export type TimelineItem =
  | UserTimelineItem
  | AssistantTimelineItem
  | CommandTimelineItem
  | HumanCommandTimelineItem
  | WebFetchTimelineItem
  | LocalRefTimelineItem
  | SystemNoticeItem;

export type SessionRunStatus =
  | "idle"
  | "running"
  | "waiting_approval"
  | "paused_max_steps";

export type ApprovalDecision =
  | { action: "approve"; command: string; edited: boolean; sudoPassword?: string }
  | { action: "skip" };

export interface SessionRuntimeState {
  loaded: boolean;
  timeline: TimelineItem[];
  history: ChatMessage[];
  planSteps: PlanStep[];
  runStatus: SessionRunStatus;
  statusLabel: string | null;
  pendingApprovalId: string | null;
  runningHuman: boolean;
  hasUnread: boolean;
}
