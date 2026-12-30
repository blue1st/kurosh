mod config;
mod discovery;
mod executor;
mod hosts;
mod llm;
mod local_refs;
mod log_filter;
mod onboarding;
mod overrides;
mod playbooks;
mod report;
mod runbook;
mod safety;
mod session;
mod snapshot;
mod ssh_config;
mod ssh_exec;
mod targets;
mod updater;
mod web_fetch;
mod workspace;

use config::{KuroshConfig, LlmProvider};
use discovery::{CloudRunServiceInfo, KubeContextInfo};
use llm::{AgentPlan, ChatMessage, LlmTestResult};
use local_refs::{LocalRefReadResult, PlannedLocalRefRead, ReferenceDir, ResolvedReferenceDir};
use onboarding::EnvironmentReadiness;
use overrides::LocalTargetOverride;
use playbooks::{PlaybookRecord, SavePlaybookInput};
use report::SessionReport;
use runbook::RunbookProposal;
use safety::{assess_target_command, RiskLevel, SafetyAssessment};
use serde::Serialize;
use serde_json::json;
use session::{SessionLogEntry, SessionSummary};
use ssh_config::HostSummary;
use ssh_exec::{ConnectionTestResult, SshExecutionResult};
use targets::{SaveTargetInput, TargetRecord};
use updater::UpdateCheckResult;
use web_fetch::WebFetchResult;
use workspace::WorkspaceStatus;

#[derive(Debug, Serialize)]
struct AppInfo {
    app_version: String,
    kurosh_dir: String,
    config_path: String,
    has_env_openai_key: bool,
    detected_env_keys: Vec<String>,
}

#[tauri::command]
fn get_app_info() -> Result<AppInfo, String> {
    let dir = config::ensure_initialized()?;
    let cfg_path = config::config_path()?;
    let detected_env_keys = config::detected_env_api_keys();
    let has_env_openai_key = detected_env_keys.iter().any(|k| k == "OPENAI_API_KEY");
    Ok(AppInfo {
        app_version: updater::CURRENT_VERSION.to_string(),
        kurosh_dir: dir.to_string_lossy().to_string(),
        config_path: cfg_path.to_string_lossy().to_string(),
        has_env_openai_key,
        detected_env_keys,
    })
}

#[tauri::command]
async fn check_for_updates(force: Option<bool>) -> Result<UpdateCheckResult, String> {
    updater::check_for_updates(force.unwrap_or(false)).await
}

#[tauri::command]
fn dismiss_update_version(version: String) -> Result<(), String> {
    updater::dismiss_version(&version)
}

#[tauri::command]
fn check_environment_readiness() -> EnvironmentReadiness {
    onboarding::check_environment_readiness()
}

#[tauri::command]
fn open_macos_privacy_pane(pane: String) -> Result<(), String> {
    onboarding::open_macos_privacy_pane(&pane)
}

#[tauri::command]
fn get_config() -> Result<KuroshConfig, String> {
    config::load_config()
}

#[tauri::command]
fn update_config(new_config: KuroshConfig) -> Result<KuroshConfig, String> {
    config::save_config(&new_config)?;
    Ok(new_config)
}

#[tauri::command]
async fn fetch_llm_models(
    provider: Option<LlmProvider>,
    base_url: String,
    api_key: String,
) -> Result<Vec<String>, String> {
    llm::fetch_models(provider.unwrap_or_default(), &base_url, &api_key).await
}

#[tauri::command]
async fn test_llm_connection(
    provider: Option<LlmProvider>,
    base_url: String,
    api_key: String,
    model: String,
) -> Result<LlmTestResult, String> {
    llm::test_connection(provider.unwrap_or_default(), &base_url, &api_key, &model).await
}

#[tauri::command]
fn list_targets() -> Result<Vec<TargetRecord>, String> {
    targets::list_targets()
}

#[tauri::command]
fn get_target(target_id: String) -> Result<TargetRecord, String> {
    targets::get_target(&target_id)
}

#[tauri::command]
fn save_target(input: SaveTargetInput) -> Result<TargetRecord, String> {
    targets::save_target(input)
}

#[tauri::command]
fn get_workspace_status() -> Result<WorkspaceStatus, String> {
    workspace::get_workspace_status()
}

#[tauri::command]
fn inspect_workspace_path(path: Option<String>) -> Result<WorkspaceStatus, String> {
    workspace::inspect_workspace_path(path.as_deref())
}

#[tauri::command]
fn init_workspace_directory(
    path: String,
    name: Option<String>,
) -> Result<WorkspaceStatus, String> {
    workspace::init_workspace_directory(&path, name.as_deref())
}

#[tauri::command]
fn pick_workspace_directory() -> Result<Option<String>, String> {
    workspace::pick_workspace_directory()
}

#[tauri::command]
fn save_target_override(
    target_id: String,
    override_input: LocalTargetOverride,
) -> Result<TargetRecord, String> {
    overrides::save_target_override(&target_id, override_input)?;
    targets::get_target(&target_id)
}

#[tauri::command]
fn delete_target_override(target_id: String) -> Result<TargetRecord, String> {
    overrides::delete_target_override(&target_id)?;
    targets::get_target(&target_id)
}

#[tauri::command]
fn pick_reference_directory(prompt: Option<String>) -> Result<Option<String>, String> {
    local_refs::pick_reference_directory(prompt.as_deref())
}

#[tauri::command]
fn save_target_reference_dirs(
    target_id: String,
    reference_dirs: Vec<ReferenceDir>,
) -> Result<TargetRecord, String> {
    overrides::save_target_reference_dirs(&target_id, reference_dirs)?;
    targets::get_target(&target_id)
}

#[tauri::command]
fn get_session_reference_dirs(
    target_id: String,
    session_id: String,
) -> Result<Vec<ResolvedReferenceDir>, String> {
    let target = targets::get_target(&target_id)?;
    let session_dirs = session::get_session_reference_dirs(&target_id, &session_id)?;
    Ok(local_refs::resolve_reference_dirs(
        &target.reference_dirs,
        &session_dirs,
    ))
}

#[tauri::command]
fn set_session_reference_dirs(
    target_id: String,
    session_id: String,
    reference_dirs: Vec<ReferenceDir>,
) -> Result<Vec<ResolvedReferenceDir>, String> {
    ensure_session_active(&target_id, &session_id)?;
    let target = targets::get_target(&target_id)?;
    let saved = session::set_session_reference_dirs(&target_id, &session_id, reference_dirs)?;
    Ok(local_refs::resolve_reference_dirs(
        &target.reference_dirs,
        &saved,
    ))
}

#[tauri::command]
fn delete_target(target_id: String) -> Result<(), String> {
    targets::delete_target(&target_id)
}

#[tauri::command]
fn list_playbooks() -> Result<Vec<PlaybookRecord>, String> {
    playbooks::list_playbooks()
}

#[tauri::command]
fn save_playbook(input: SavePlaybookInput) -> Result<PlaybookRecord, String> {
    playbooks::save_playbook(input)
}

#[tauri::command]
fn delete_playbook(playbook_id: String) -> Result<(), String> {
    playbooks::delete_playbook(&playbook_id)
}

#[tauri::command]
fn discover_ssh_hosts() -> Result<Vec<HostSummary>, String> {
    ssh_config::list_hosts()
}

#[tauri::command]
fn discover_kube_contexts() -> Vec<KubeContextInfo> {
    discovery::discover_kube_contexts()
}

#[tauri::command]
async fn discover_cloudrun_services(
    project: Option<String>,
    region: Option<String>,
) -> Result<Vec<CloudRunServiceInfo>, String> {
    discovery::discover_cloudrun_services(project, region).await
}

#[tauri::command]
async fn test_target_connection(target_id: String) -> Result<ConnectionTestResult, String> {
    let cfg = config::load_config()?;
    let target = targets::get_target(&target_id)?;
    executor::test_target_connection(&target, &cfg.ssh).await
}

#[tauri::command]
fn check_command_safety(
    target_id: String,
    command: String,
    llm_risk: RiskLevel,
) -> Result<SafetyAssessment, String> {
    let cfg = config::load_config()?;
    let target = targets::get_target(&target_id)?;
    let eff_safety = workspace::effective_safety_config(&cfg.safety);
    Ok(assess_target_command(&target, &command, llm_risk, &eff_safety))
}

#[tauri::command]
fn create_session(target_id: String, title: Option<String>) -> Result<SessionSummary, String> {
    session::create_session(&target_id, title.as_deref())
}

#[tauri::command]
fn list_sessions(target_id: Option<String>) -> Result<Vec<SessionSummary>, String> {
    session::list_sessions(target_id.as_deref())
}

#[tauri::command]
fn read_session_entries(
    target_id: String,
    session_id: String,
) -> Result<Vec<SessionLogEntry>, String> {
    session::read_session_entries(&target_id, &session_id)
}

#[tauri::command]
fn rename_session(
    target_id: String,
    session_id: String,
    title: String,
) -> Result<SessionSummary, String> {
    session::rename_session(&target_id, &session_id, &title)
}

#[tauri::command]
fn archive_session(target_id: String, session_id: String) -> Result<SessionSummary, String> {
    session::archive_session(&target_id, &session_id)
}

#[tauri::command]
fn unarchive_session(target_id: String, session_id: String) -> Result<SessionSummary, String> {
    session::unarchive_session(&target_id, &session_id)
}

#[tauri::command]
fn delete_session(target_id: String, session_id: String) -> Result<(), String> {
    session::delete_session(&target_id, &session_id)
}

fn ensure_session_active(target_id: &str, session_id: &str) -> Result<(), String> {
    if session::is_session_archived(target_id, session_id)? {
        return Err("このセッションはアーカイブ済み（切断済み・読み取り専用）のため操作できません。".to_string());
    }
    Ok(())
}

#[tauri::command]
fn log_user_prompt(
    target_id: String,
    session_id: String,
    prompt: String,
) -> Result<(), String> {
    ensure_session_active(&target_id, &session_id)?;
    session::append_log(&target_id, &session_id, "user_prompt", json!({ "prompt": prompt }))
}

#[tauri::command]
async fn plan_next_step(
    target_id: String,
    session_id: String,
    history: Vec<ChatMessage>,
) -> Result<AgentPlan, String> {
    ensure_session_active(&target_id, &session_id)?;
    let cfg = config::load_config()?;
    let target = targets::get_target(&target_id)?;
    let session_dirs = session::get_session_reference_dirs(&target_id, &session_id).unwrap_or_default();
    let active_refs = local_refs::resolve_reference_dirs(&target.reference_dirs, &session_dirs);

    let result = llm::request_plan(&target, &active_refs, history, &cfg).await;
    match &result {
        Ok(plan) => {
            let _ = session::append_log(
                &target_id,
                &session_id,
                "llm_plan",
                json!({
                    "thought": plan.thought,
                    "status": plan.status,
                    "summary": plan.summary,
                    "risk_level": plan.risk_level,
                    "commands": plan.commands,
                    "web_fetches": plan.web_fetches,
                    "local_refs": plan.local_refs,
                    "plan_steps": plan.plan_steps,
                    "rollback_hint": plan.rollback_hint,
                    "raw_response": plan.raw_response,
                }),
            );
        }
        Err(err) => {
            let _ = session::append_log(
                &target_id,
                &session_id,
                "error",
                json!({ "stage": "llm_plan", "error": err }),
            );
        }
    }
    result
}

#[tauri::command]
async fn execute_target_command(
    target_id: String,
    session_id: String,
    command: String,
    approval_mode: String, // "auto_readonly" | "approved" | "edited_and_approved"
    original_command: Option<String>,
    purpose: Option<String>,
    impact: Option<String>,
    rollback_hint: Option<String>,
    sudo_password: Option<String>,
) -> Result<SshExecutionResult, String> {
    ensure_session_active(&target_id, &session_id)?;
    let cfg = config::load_config()?;
    let target = targets::get_target(&target_id)?;

    // Defense-in-depth: never allow auto_readonly execution unless Rust safety guard verifies ReadOnly
    let eff_safety = workspace::effective_safety_config(&cfg.safety);
    let safety = assess_target_command(&target, &command, RiskLevel::ReadOnly, &eff_safety);
    if approval_mode == "auto_readonly" && safety.effective_risk != RiskLevel::ReadOnly {
        return Err(format!(
            "Safety guard blocked auto-execution: {}",
            safety.reason
        ));
    }

    let pre_snap = if approval_mode != "auto_readonly" && cfg.safety.auto_snapshot_on_write {
        snapshot::capture_snapshot(&target, &cfg.ssh).await
    } else {
        None
    };

    // sudo_password is used strictly in-memory for one-time stdin piping and never logged
    let used_sudo_password = sudo_password.as_deref().is_some_and(|p| !p.is_empty());
    let mut exec_result = executor::execute_for_target_with_sudo(
        &target,
        &command,
        &cfg.ssh,
        sudo_password.as_deref(),
    )
    .await?;
    drop(sudo_password);

    // Apply infrastructure log prefilter + secret redaction for LLM context
    let filtered = log_filter::filter_for_llm(&exec_result.llm_output, &cfg.privacy);
    let (clean_llm_out, truncated) =
        ssh_exec::truncate_for_llm(&filtered.text, cfg.ssh.max_output_chars);
    exec_result.llm_output = clean_llm_out;
    exec_result.truncated = exec_result.truncated || truncated;
    exec_result.filter_stats = Some(filtered.stats.clone());

    // Capture Postflight snapshot and compute measured diff on Write commands
    if let Some(pre) = pre_snap {
        tokio::time::sleep(std::time::Duration::from_millis(1200)).await;
        if let Some(post) = snapshot::capture_snapshot(&target, &cfg.ssh).await {
            let diff = snapshot::diff_snapshots(&pre, &post);
            exec_result.llm_output.push_str("\n\n");
            exec_result.llm_output.push_str(&snapshot::format_diff_for_llm(&diff));
            exec_result.snapshot_diff = Some(diff);
        }
    }

    let _ = session::append_log(
        &target_id,
        &session_id,
        "command_executed",
        json!({
            "command": exec_result.command,
            "requested_command": command,
            "original_command": original_command,
            "purpose": purpose,
            "impact": impact,
            "rollback_hint": rollback_hint,
            "approval_mode": approval_mode,
            "used_sudo_password": used_sudo_password,
            "effective_risk": safety.effective_risk,
            "escalated": safety.escalated,
            "safety_reason": safety.reason,
            "exit_code": exec_result.exit_code,
            "timed_out": exec_result.timed_out,
            "duration_ms": exec_result.duration_ms,
            "stdout": exec_result.stdout,
            "stderr": exec_result.stderr,
            "llm_output": exec_result.llm_output,
            "truncated": exec_result.truncated,
            "filter_stats": exec_result.filter_stats,
            "snapshot_diff": exec_result.snapshot_diff,
        }),
    );

    Ok(exec_result)
}

#[tauri::command]
async fn execute_human_command(
    target_id: String,
    session_id: String,
    command: String,
    share_with_ai: bool,
    sudo_password: Option<String>,
) -> Result<SshExecutionResult, String> {
    ensure_session_active(&target_id, &session_id)?;
    let trimmed = command.trim();
    if trimmed.is_empty() {
        return Err("コマンドが空です。".to_string());
    }

    let cfg = config::load_config()?;
    let target = targets::get_target(&target_id)?;
    let eff_safety = workspace::effective_safety_config(&cfg.safety);
    let safety = assess_target_command(&target, trimmed, RiskLevel::ReadOnly, &eff_safety);

    // sudo_password is used strictly in-memory for one-time stdin piping and never logged
    let used_sudo_password = sudo_password.as_deref().is_some_and(|p| !p.is_empty());
    let mut exec_result = executor::execute_for_target_with_sudo(
        &target,
        trimmed,
        &cfg.ssh,
        sudo_password.as_deref(),
    )
    .await?;
    drop(sudo_password);

    let filtered = log_filter::filter_for_llm(&exec_result.llm_output, &cfg.privacy);
    let (clean_llm_out, truncated) =
        ssh_exec::truncate_for_llm(&filtered.text, cfg.ssh.max_output_chars);
    exec_result.llm_output = clean_llm_out;
    exec_result.truncated = exec_result.truncated || truncated;
    exec_result.filter_stats = Some(filtered.stats.clone());

    let _ = session::append_log(
        &target_id,
        &session_id,
        "human_command_executed",
        json!({
            "command": exec_result.command,
            "requested_command": trimmed,
            "actor": "human",
            "share_with_ai": share_with_ai,
            "used_sudo_password": used_sudo_password,
            "effective_risk": safety.effective_risk,
            "safety_reason": safety.reason,
            "exit_code": exec_result.exit_code,
            "timed_out": exec_result.timed_out,
            "duration_ms": exec_result.duration_ms,
            "stdout": exec_result.stdout,
            "stderr": exec_result.stderr,
            "llm_output": exec_result.llm_output,
            "truncated": exec_result.truncated,
            "filter_stats": exec_result.filter_stats,
        }),
    );

    Ok(exec_result)
}

#[tauri::command]
async fn fetch_web_page(
    target_id: String,
    session_id: String,
    url: String,
    purpose: Option<String>,
    initiated_by_llm: bool,
) -> Result<WebFetchResult, String> {
    let cfg = config::load_config()?;
    let res = web_fetch::fetch_url(&url, &cfg.web, initiated_by_llm).await?;

    let _ = session::append_log(
        &target_id,
        &session_id,
        "web_fetched",
        json!({
            "url": res.url,
            "final_url": res.final_url,
            "title": res.title,
            "content_type": res.content_type,
            "status_code": res.status_code,
            "purpose": purpose,
            "initiated_by_llm": initiated_by_llm,
            "duration_ms": res.duration_ms,
            "truncated": res.truncated,
            "content": res.content,
        }),
    );

    Ok(res)
}

#[tauri::command]
async fn read_local_reference(
    target_id: String,
    session_id: String,
    request: PlannedLocalRefRead,
) -> Result<LocalRefReadResult, String> {
    ensure_session_active(&target_id, &session_id)?;
    let cfg = config::load_config()?;
    let target = targets::get_target(&target_id)?;
    let session_dirs = session::get_session_reference_dirs(&target_id, &session_id)?;
    let active_refs = local_refs::resolve_reference_dirs(&target.reference_dirs, &session_dirs);

    let req_clone = request.clone();
    let privacy = cfg.privacy.clone();
    let res = tokio::task::spawn_blocking(move || {
        local_refs::execute_reference_read(&active_refs, &req_clone, &privacy)
    })
    .await
    .map_err(|e| format!("ローカル資料読み取りタスクが失敗しました: {e}"))??;

    let _ = session::append_log(
        &target_id,
        &session_id,
        "local_ref_read",
        json!({
            "source_id": res.source_id,
            "source_label": res.source_label,
            "source_scope": res.source_scope,
            "action": res.action,
            "path": res.path,
            "query": res.query,
            "purpose": request.purpose,
            "summary": res.summary,
            "content": res.content,
            "truncated": res.truncated,
            "masked_secrets": res.masked_secrets,
            "duration_ms": res.duration_ms,
            "git_branch": res.git_branch,
            "git_dirty": res.git_dirty,
        }),
    );

    Ok(res)
}

#[tauri::command]
async fn propose_runbook_update(
    target_id: String,
    session_id: String,
) -> Result<RunbookProposal, String> {
    let cfg = config::load_config()?;
    let target = targets::get_target(&target_id)?;
    let entries = session::read_session_entries(&target_id, &session_id)?;
    runbook::propose_update(&target, &entries, &cfg).await
}

#[tauri::command]
fn apply_runbook_update(
    target_id: String,
    lore_markdown: String,
) -> Result<TargetRecord, String> {
    let existing = targets::get_target(&target_id)?;
    targets::save_target(SaveTargetInput {
        id: existing.id,
        kind: existing.kind,
        display_name: Some(existing.display_name),
        env: existing.env,
        role: existing.role,
        services: existing.services,
        tags: existing.tags,
        related: existing.related,
        playbooks: existing.playbooks,
        access: existing.shared_access,
        group: existing.group,
        lore_markdown,
    })
}

#[tauri::command]
async fn generate_session_report(
    target_id: String,
    session_id: String,
    style: String,
    extra_instruction: Option<String>,
) -> Result<SessionReport, String> {
    let cfg = config::load_config()?;
    let target = targets::get_target(&target_id)?;
    let entries = session::read_session_entries(&target_id, &session_id)?;
    report::generate_report(
        &target,
        &session_id,
        &entries,
        &style,
        extra_instruction.as_deref(),
        &cfg,
    )
    .await
}

#[tauri::command]
fn save_session_report(path: String, markdown: String) -> Result<String, String> {
    report::save_report_file(&path, &markdown)
}

#[tauri::command]
fn open_in_local_terminal(target_id: String, command: String) -> Result<String, String> {
    let target = targets::get_target(&target_id)?;
    executor::open_in_local_terminal(&target, &command)
}

#[tauri::command]
fn reveal_in_file_manager(path: String) -> Result<(), String> {
    #[cfg(target_os = "macos")]
    {
        std::process::Command::new("open")
            .arg("-R")
            .arg(&path)
            .spawn()
            .map_err(|e| format!("Finder で開けませんでした: {e}"))?;
        return Ok(());
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        Err("Reveal in file manager is only supported on macOS in this build".to_string())
    }
}

#[tauri::command]
fn record_skipped_command(
    target_id: String,
    session_id: String,
    command: String,
    purpose: Option<String>,
    impact: Option<String>,
    rollback_hint: Option<String>,
) -> Result<(), String> {
    session::append_log(
        &target_id,
        &session_id,
        "command_skipped",
        json!({
            "command": command,
            "purpose": purpose,
            "impact": impact,
            "rollback_hint": rollback_hint,
        }),
    )
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let _ = config::ensure_initialized();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .invoke_handler(tauri::generate_handler![
            get_app_info,
            check_for_updates,
            dismiss_update_version,
            check_environment_readiness,
            open_macos_privacy_pane,
            get_config,
            update_config,
            get_workspace_status,
            inspect_workspace_path,
            init_workspace_directory,
            pick_workspace_directory,
            fetch_llm_models,
            test_llm_connection,
            list_targets,
            get_target,
            save_target,
            save_target_override,
            delete_target_override,
            pick_reference_directory,
            save_target_reference_dirs,
            get_session_reference_dirs,
            set_session_reference_dirs,
            delete_target,
            list_playbooks,
            save_playbook,
            delete_playbook,
            discover_ssh_hosts,
            discover_kube_contexts,
            discover_cloudrun_services,
            test_target_connection,
            check_command_safety,
            create_session,
            list_sessions,
            read_session_entries,
            rename_session,
            archive_session,
            unarchive_session,
            delete_session,
            log_user_prompt,
            plan_next_step,
            execute_target_command,
            execute_human_command,
            fetch_web_page,
            read_local_reference,
            propose_runbook_update,
            apply_runbook_update,
            generate_session_report,
            save_session_report,
            open_in_local_terminal,
            reveal_in_file_manager,
            record_skipped_command,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
