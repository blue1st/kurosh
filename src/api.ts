import { invoke } from "@tauri-apps/api/core";
import type {
  AgentPlan,
  AppInfo,
  ApprovalMode,
  ChatMessage,
  CloudRunServiceInfo,
  ConnectionTestResult,
  EnvironmentReadiness,
  HostSummary,
  KubeContextInfo,
  KuroshConfig,
  LlmProvider,
  LlmTestResult,
  LocalRefReadResult,
  LocalTargetOverride,
  MacosPrivacyPane,
  PlannedLocalRefRead,
  PlaybookRecord,
  ReferenceDir,
  ReportStyle,
  ResolvedReferenceDir,
  RiskLevel,
  RunbookProposal,
  SafetyAssessment,
  SavePlaybookInput,
  SaveTargetInput,
  SessionLogEntry,
  SessionReport,
  SessionSummary,
  SshExecutionResult,
  TargetRecord,
  UpdateCheckResult,
  WebFetchResult,
  WorkspaceStatus,
} from "./types";

export const api = {
  getAppInfo: () => invoke<AppInfo>("get_app_info"),
  checkForUpdates: (force = false) =>
    invoke<UpdateCheckResult>("check_for_updates", { force }),
  dismissUpdateVersion: (version: string) =>
    invoke<void>("dismiss_update_version", { version }),
  checkEnvironmentReadiness: () =>
    invoke<EnvironmentReadiness>("check_environment_readiness"),
  openMacosPrivacyPane: (pane: MacosPrivacyPane) =>
    invoke<void>("open_macos_privacy_pane", { pane }),
  getConfig: () => invoke<KuroshConfig>("get_config"),
  updateConfig: (newConfig: KuroshConfig) =>
    invoke<KuroshConfig>("update_config", { newConfig }),
  getWorkspaceStatus: () => invoke<WorkspaceStatus>("get_workspace_status"),
  inspectWorkspacePath: (path?: string | null) =>
    invoke<WorkspaceStatus>("inspect_workspace_path", { path: path ?? null }),
  initWorkspaceDirectory: (path: string, name?: string) =>
    invoke<WorkspaceStatus>("init_workspace_directory", {
      path,
      name: name ?? null,
    }),
  pickWorkspaceDirectory: () =>
    invoke<string | null>("pick_workspace_directory"),
  fetchLlmModels: (provider: LlmProvider, baseUrl: string, apiKey: string) =>
    invoke<string[]>("fetch_llm_models", { provider, baseUrl, apiKey }),
  testLlmConnection: (
    provider: LlmProvider,
    baseUrl: string,
    apiKey: string,
    model: string
  ) =>
    invoke<LlmTestResult>("test_llm_connection", {
      provider,
      baseUrl,
      apiKey,
      model,
    }),

  listTargets: () => invoke<TargetRecord[]>("list_targets"),
  getTarget: (targetId: string) => invoke<TargetRecord>("get_target", { targetId }),
  saveTarget: (input: SaveTargetInput) => invoke<TargetRecord>("save_target", { input }),
  saveTargetOverride: (targetId: string, overrideInput: LocalTargetOverride) =>
    invoke<TargetRecord>("save_target_override", { targetId, overrideInput }),
  deleteTargetOverride: (targetId: string) =>
    invoke<TargetRecord>("delete_target_override", { targetId }),
  pickReferenceDirectory: (prompt?: string) =>
    invoke<string | null>("pick_reference_directory", {
      prompt: prompt ?? null,
    }),
  saveTargetReferenceDirs: (targetId: string, referenceDirs: ReferenceDir[]) =>
    invoke<TargetRecord>("save_target_reference_dirs", {
      targetId,
      referenceDirs,
    }),
  getSessionReferenceDirs: (targetId: string, sessionId: string) =>
    invoke<ResolvedReferenceDir[]>("get_session_reference_dirs", {
      targetId,
      sessionId,
    }),
  setSessionReferenceDirs: (
    targetId: string,
    sessionId: string,
    referenceDirs: ReferenceDir[]
  ) =>
    invoke<ResolvedReferenceDir[]>("set_session_reference_dirs", {
      targetId,
      sessionId,
      referenceDirs,
    }),
  deleteTarget: (targetId: string) => invoke<void>("delete_target", { targetId }),

  listPlaybooks: () => invoke<PlaybookRecord[]>("list_playbooks"),
  savePlaybook: (input: SavePlaybookInput) =>
    invoke<PlaybookRecord>("save_playbook", { input }),
  deletePlaybook: (playbookId: string) =>
    invoke<void>("delete_playbook", { playbookId }),

  discoverSshHosts: () => invoke<HostSummary[]>("discover_ssh_hosts"),
  discoverKubeContexts: () => invoke<KubeContextInfo[]>("discover_kube_contexts"),
  discoverCloudrunServices: (project?: string, region?: string) =>
    invoke<CloudRunServiceInfo[]>("discover_cloudrun_services", {
      project: project || null,
      region: region || null,
    }),

  testTargetConnection: (targetId: string) =>
    invoke<ConnectionTestResult>("test_target_connection", { targetId }),
  checkCommandSafety: (targetId: string, command: string, llmRisk: RiskLevel) =>
    invoke<SafetyAssessment>("check_command_safety", { targetId, command, llmRisk }),

  createSession: (targetId: string, title?: string) =>
    invoke<SessionSummary>("create_session", {
      targetId,
      title: title ?? null,
    }),
  listSessions: (targetId?: string) =>
    invoke<SessionSummary[]>("list_sessions", { targetId: targetId ?? null }),
  readSessionEntries: (targetId: string, sessionId: string) =>
    invoke<SessionLogEntry[]>("read_session_entries", { targetId, sessionId }),
  renameSession: (targetId: string, sessionId: string, title: string) =>
    invoke<SessionSummary>("rename_session", { targetId, sessionId, title }),
  archiveSession: (targetId: string, sessionId: string) =>
    invoke<SessionSummary>("archive_session", { targetId, sessionId }),
  unarchiveSession: (targetId: string, sessionId: string) =>
    invoke<SessionSummary>("unarchive_session", { targetId, sessionId }),
  deleteSession: (targetId: string, sessionId: string) =>
    invoke<void>("delete_session", { targetId, sessionId }),

  logUserPrompt: (targetId: string, sessionId: string, prompt: string) =>
    invoke<void>("log_user_prompt", { targetId, sessionId, prompt }),
  planNextStep: (targetId: string, sessionId: string, history: ChatMessage[]) =>
    invoke<AgentPlan>("plan_next_step", { targetId, sessionId, history }),
  executeTargetCommand: (params: {
    targetId: string;
    sessionId: string;
    command: string;
    approvalMode: ApprovalMode;
    originalCommand?: string;
    purpose?: string;
    impact?: string | null;
    rollbackHint?: string | null;
    sudoPassword?: string;
  }) =>
    invoke<SshExecutionResult>("execute_target_command", {
      targetId: params.targetId,
      sessionId: params.sessionId,
      command: params.command,
      approvalMode: params.approvalMode,
      originalCommand: params.originalCommand ?? null,
      purpose: params.purpose ?? null,
      impact: params.impact ?? null,
      rollbackHint: params.rollbackHint ?? null,
      sudoPassword: params.sudoPassword || null,
    }),
  executeHumanCommand: (params: {
    targetId: string;
    sessionId: string;
    command: string;
    shareWithAi: boolean;
    sudoPassword?: string;
  }) =>
    invoke<SshExecutionResult>("execute_human_command", {
      targetId: params.targetId,
      sessionId: params.sessionId,
      command: params.command,
      shareWithAi: params.shareWithAi,
      sudoPassword: params.sudoPassword || null,
    }),
  fetchWebPage: (params: {
    targetId: string;
    sessionId: string;
    url: string;
    purpose?: string;
    initiatedByLlm: boolean;
  }) =>
    invoke<WebFetchResult>("fetch_web_page", {
      targetId: params.targetId,
      sessionId: params.sessionId,
      url: params.url,
      purpose: params.purpose ?? null,
      initiatedByLlm: params.initiatedByLlm,
    }),
  readLocalReference: (params: {
    targetId: string;
    sessionId: string;
    request: PlannedLocalRefRead;
  }) =>
    invoke<LocalRefReadResult>("read_local_reference", {
      targetId: params.targetId,
      sessionId: params.sessionId,
      request: params.request,
    }),
  proposeRunbookUpdate: (targetId: string, sessionId: string) =>
    invoke<RunbookProposal>("propose_runbook_update", { targetId, sessionId }),
  applyRunbookUpdate: (targetId: string, loreMarkdown: string) =>
    invoke<TargetRecord>("apply_runbook_update", { targetId, loreMarkdown }),
  generateSessionReport: (params: {
    targetId: string;
    sessionId: string;
    style: ReportStyle;
    extraInstruction?: string;
  }) =>
    invoke<SessionReport>("generate_session_report", {
      targetId: params.targetId,
      sessionId: params.sessionId,
      style: params.style,
      extraInstruction: params.extraInstruction?.trim() || null,
    }),
  saveSessionReport: (path: string, markdown: string) =>
    invoke<string>("save_session_report", { path, markdown }),
  openInLocalTerminal: (targetId: string, command: string) =>
    invoke<string>("open_in_local_terminal", { targetId, command }),
  revealInFileManager: (path: string) =>
    invoke<void>("reveal_in_file_manager", { path }),
  recordSkippedCommand: (params: {
    targetId: string;
    sessionId: string;
    command: string;
    purpose?: string;
    impact?: string | null;
    rollbackHint?: string | null;
  }) =>
    invoke<void>("record_skipped_command", {
      targetId: params.targetId,
      sessionId: params.sessionId,
      command: params.command,
      purpose: params.purpose ?? null,
      impact: params.impact ?? null,
      rollbackHint: params.rollbackHint ?? null,
    }),
};
