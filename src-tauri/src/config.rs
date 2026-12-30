use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WorkspaceConfig {
    /// Optional path to a shared (typically Git-managed) directory containing
    /// `targets/` and `playbooks/` (e.g. `~/src/team-ops`).
    /// When omitted or empty, defaults to `~/.kurosh` (single-directory local mode).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KuroshConfig {
    #[serde(default)]
    pub llm: LlmConfig,
    #[serde(default)]
    pub ssh: SshConfig,
    #[serde(default)]
    pub safety: SafetyConfig,
    #[serde(default)]
    pub web: WebFetchConfig,
    #[serde(default)]
    pub privacy: PrivacyConfig,
    #[serde(default)]
    pub updates: UpdateConfig,
    #[serde(default)]
    pub workspace: WorkspaceConfig,
    /// Defaults to `true` when deserializing existing configs created before onboarding existed.
    /// Fresh installations initialized via `KuroshConfig::default()` start with `false`.
    #[serde(default = "default_true")]
    pub onboarding_completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateConfig {
    #[serde(default = "default_true")]
    pub auto_check: bool,
    #[serde(default = "default_update_interval_hours")]
    pub check_interval_hours: u64,
}

fn default_update_interval_hours() -> u64 {
    24
}

impl Default for UpdateConfig {
    fn default() -> Self {
        Self {
            auto_check: true,
            check_interval_hours: default_update_interval_hours(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PrivacyConfig {
    #[serde(default = "default_true")]
    pub mask_secrets: bool,
    #[serde(default = "default_true")]
    pub compact_logs: bool,
    #[serde(default)]
    pub mask_emails: bool,
}

fn default_true() -> bool {
    true
}

impl Default for PrivacyConfig {
    fn default() -> Self {
        Self {
            mask_secrets: true,
            compact_logs: true,
            mask_emails: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebFetchConfig {
    #[serde(default = "default_web_enabled")]
    pub enabled: bool,
    #[serde(default = "default_web_timeout_secs")]
    pub timeout_secs: u64,
    #[serde(default = "default_web_max_chars")]
    pub max_chars: usize,
}

fn default_web_enabled() -> bool {
    true
}

fn default_web_timeout_secs() -> u64 {
    15
}

fn default_web_max_chars() -> usize {
    8000
}

impl Default for WebFetchConfig {
    fn default() -> Self {
        Self {
            enabled: default_web_enabled(),
            timeout_secs: default_web_timeout_secs(),
            max_chars: default_web_max_chars(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum LlmProvider {
    #[default]
    Openai,
    Gemini,
    Anthropic,
    Openrouter,
    Groq,
    Deepseek,
    Ollama,
    Lmstudio,
    Custom,
}

impl LlmProvider {
    pub fn default_base_url(self) -> &'static str {
        match self {
            LlmProvider::Openai | LlmProvider::Custom => "https://api.openai.com/v1",
            LlmProvider::Gemini => "https://generativelanguage.googleapis.com/v1beta",
            LlmProvider::Anthropic => "https://api.anthropic.com/v1",
            LlmProvider::Openrouter => "https://openrouter.ai/api/v1",
            LlmProvider::Groq => "https://api.groq.com/openai/v1",
            LlmProvider::Deepseek => "https://api.deepseek.com/v1",
            LlmProvider::Ollama => "http://localhost:11434/v1",
            LlmProvider::Lmstudio => "http://localhost:1234/v1",
        }
    }

    pub fn env_var_names(self) -> &'static [&'static str] {
        match self {
            LlmProvider::Openai | LlmProvider::Custom => &["OPENAI_API_KEY"],
            LlmProvider::Gemini => &["GEMINI_API_KEY", "GOOGLE_API_KEY"],
            LlmProvider::Anthropic => &["ANTHROPIC_API_KEY"],
            LlmProvider::Openrouter => &["OPENROUTER_API_KEY"],
            LlmProvider::Groq => &["GROQ_API_KEY"],
            LlmProvider::Deepseek => &["DEEPSEEK_API_KEY"],
            LlmProvider::Ollama | LlmProvider::Lmstudio => &[],
        }
    }

    pub fn resolve_env_api_key(self) -> String {
        for var in self.env_var_names() {
            if let Ok(val) = std::env::var(var) {
                let trimmed = val.trim();
                if !trimmed.is_empty() {
                    return trimmed.to_string();
                }
            }
        }
        String::new()
    }

    pub fn infer_from_base_url(base_url: &str) -> Self {
        let u = base_url.trim().to_ascii_lowercase();
        if u.is_empty() || u.contains("api.openai.com") {
            return LlmProvider::Openai;
        }
        if u.contains("generativelanguage.googleapis.com") {
            return LlmProvider::Gemini;
        }
        if u.contains("api.anthropic.com") {
            return LlmProvider::Anthropic;
        }
        if u.contains("openrouter.ai") {
            return LlmProvider::Openrouter;
        }
        if u.contains("api.groq.com") {
            return LlmProvider::Groq;
        }
        if u.contains("api.deepseek.com") {
            return LlmProvider::Deepseek;
        }
        if u.contains("localhost:11434") || u.contains("127.0.0.1:11434") {
            return LlmProvider::Ollama;
        }
        if u.contains("localhost:1234") || u.contains("127.0.0.1:1234") {
            return LlmProvider::Lmstudio;
        }
        LlmProvider::Custom
    }
}

pub fn detected_env_api_keys() -> Vec<String> {
    const KNOWN_ENV_VARS: &[&str] = &[
        "GEMINI_API_KEY",
        "GOOGLE_API_KEY",
        "OPENAI_API_KEY",
        "ANTHROPIC_API_KEY",
        "OPENROUTER_API_KEY",
        "GROQ_API_KEY",
        "DEEPSEEK_API_KEY",
    ];
    KNOWN_ENV_VARS
        .iter()
        .filter(|var| {
            std::env::var(var)
                .map(|v| !v.trim().is_empty())
                .unwrap_or(false)
        })
        .map(|s| (*s).to_string())
        .collect()
}

#[derive(Debug, Clone, Deserialize)]
struct RawLlmConfig {
    #[serde(default)]
    provider: Option<LlmProvider>,
    #[serde(default = "default_base_url")]
    base_url: String,
    #[serde(default)]
    api_key: String,
    #[serde(default = "default_model")]
    model: String,
    #[serde(default = "default_temperature")]
    temperature: f32,
    #[serde(default = "default_max_steps")]
    max_steps: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(from = "RawLlmConfig")]
pub struct LlmConfig {
    #[serde(default)]
    pub provider: LlmProvider,
    #[serde(default = "default_base_url")]
    pub base_url: String,
    #[serde(default)]
    pub api_key: String,
    #[serde(default = "default_model")]
    pub model: String,
    #[serde(default = "default_temperature")]
    pub temperature: f32,
    #[serde(default = "default_max_steps")]
    pub max_steps: usize,
}

impl From<RawLlmConfig> for LlmConfig {
    fn from(raw: RawLlmConfig) -> Self {
        let provider = raw
            .provider
            .unwrap_or_else(|| LlmProvider::infer_from_base_url(&raw.base_url));
        Self {
            provider,
            base_url: raw.base_url,
            api_key: raw.api_key,
            model: raw.model,
            temperature: raw.temperature,
            max_steps: raw.max_steps,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SshConfig {
    #[serde(default = "default_timeout_secs")]
    pub timeout_secs: u64,
    #[serde(default = "default_connect_timeout_secs")]
    pub connect_timeout_secs: u64,
    #[serde(default = "default_max_output_chars")]
    pub max_output_chars: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SafetyConfig {
    #[serde(default = "default_readonly_whitelist")]
    pub readonly_whitelist: Vec<String>,
    #[serde(default)]
    pub allow_sudo_readonly: bool,
    #[serde(default = "default_true")]
    pub auto_snapshot_on_write: bool,
}

fn default_base_url() -> String {
    "https://api.openai.com/v1".to_string()
}

fn default_model() -> String {
    "gpt-4o-mini".to_string()
}

fn default_temperature() -> f32 {
    0.1
}

fn default_max_steps() -> usize {
    6
}

fn default_timeout_secs() -> u64 {
    20
}

fn default_connect_timeout_secs() -> u64 {
    10
}

fn default_max_output_chars() -> usize {
    12000
}

pub fn default_readonly_whitelist() -> Vec<String> {
    vec![
        "ls",
        "ll",
        "cat",
        "head",
        "tail",
        "grep",
        "egrep",
        "fgrep",
        "rg",
        "find",
        "wc",
        "stat",
        "file",
        "which",
        "readlink",
        "realpath",
        "df",
        "du",
        "free",
        "uptime",
        "uname",
        "hostname",
        "whoami",
        "id",
        "date",
        "ps",
        "top -b",
        "vmstat",
        "iostat",
        "lsblk",
        "lscpu",
        "ss",
        "netstat",
        "ip addr",
        "ip route",
        "ip link",
        "ip a",
        "ip r",
        "dig",
        "nslookup",
        "host",
        "systemctl status",
        "systemctl is-active",
        "systemctl is-enabled",
        "systemctl list-units",
        "systemctl list-unit-files",
        "systemctl list-timers",
        "systemctl show",
        "systemctl cat",
        "journalctl",
        "dmesg",
        "last",
        "who",
        "w",
        "nginx -t",
        "nginx -T",
        "nginx -v",
        "nginx -V",
        "apachectl -t",
        "apache2ctl -t",
        "httpd -t",
        "docker ps",
        "docker logs",
        "docker inspect",
        "docker images",
        "docker info",
        "docker version",
        "docker stats --no-stream",
        "docker compose ps",
        "docker compose logs",
        "crontab -l",
        "sort",
        "uniq",
        "cut",
        "tr",
        "awk",
        "sed -n",
        "jq",
        "curl -I",
        "curl -sI",
        "curl -s",
        "git status",
        "git log",
        "git diff",
        "git rev-parse",
        "brew list",
        "brew outdated",
        "brew info",
        "brew services list",
        "brew --version",
        "launchctl list",
        "sw_vers",
        "pmset -g",
        "diskutil list",
        "diskutil info",
        "sysctl",
        "lsof",
        "top -l 1",
    ]
    .into_iter()
    .map(String::from)
    .collect()
}

impl Default for LlmConfig {
    fn default() -> Self {
        Self {
            provider: LlmProvider::default(),
            base_url: default_base_url(),
            api_key: String::new(),
            model: default_model(),
            temperature: default_temperature(),
            max_steps: default_max_steps(),
        }
    }
}

impl Default for SshConfig {
    fn default() -> Self {
        Self {
            timeout_secs: default_timeout_secs(),
            connect_timeout_secs: default_connect_timeout_secs(),
            max_output_chars: default_max_output_chars(),
        }
    }
}

impl Default for SafetyConfig {
    fn default() -> Self {
        Self {
            readonly_whitelist: default_readonly_whitelist(),
            allow_sudo_readonly: false,
            auto_snapshot_on_write: true,
        }
    }
}

impl Default for KuroshConfig {
    fn default() -> Self {
        Self {
            llm: LlmConfig::default(),
            ssh: SshConfig::default(),
            safety: SafetyConfig::default(),
            web: WebFetchConfig::default(),
            privacy: PrivacyConfig::default(),
            updates: UpdateConfig::default(),
            workspace: WorkspaceConfig::default(),
            onboarding_completed: false,
        }
    }
}

pub fn expand_user_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if trimmed == "~" {
        if let Some(home) = dirs::home_dir() {
            return home;
        }
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(trimmed)
}

pub fn kurosh_dir() -> Result<PathBuf, String> {
    if let Ok(custom) = std::env::var("KUROSH_HOME") {
        if !custom.trim().is_empty() {
            return Ok(expand_user_path(&custom));
        }
    }
    let home = dirs::home_dir().ok_or_else(|| "Could not resolve home directory".to_string())?;
    Ok(home.join(".kurosh"))
}

pub fn configured_workspace_path() -> Option<String> {
    if let Ok(env_ws) = std::env::var("KUROSH_WORKSPACE") {
        let trimmed = env_ws.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_string());
        }
    }
    let path = config_path().ok()?;
    let raw = fs::read_to_string(&path).ok()?;
    let cfg: KuroshConfig = serde_yaml::from_str(&raw).ok()?;
    cfg.workspace
        .path
        .map(|p| p.trim().to_string())
        .filter(|p| !p.is_empty())
}

pub fn workspace_dir() -> Result<PathBuf, String> {
    if let Some(custom) = configured_workspace_path() {
        return Ok(expand_user_path(&custom));
    }
    kurosh_dir()
}

pub fn is_shared_workspace() -> Result<bool, String> {
    let home = kurosh_dir()?;
    let ws = workspace_dir()?;
    if home == ws {
        return Ok(false);
    }
    let canon_home = fs::canonicalize(&home).unwrap_or(home);
    let canon_ws = fs::canonicalize(&ws).unwrap_or(ws);
    Ok(canon_home != canon_ws)
}

pub fn hosts_dir() -> Result<PathBuf, String> {
    Ok(kurosh_dir()?.join("hosts"))
}

pub fn local_targets_dir() -> Result<PathBuf, String> {
    Ok(kurosh_dir()?.join("targets"))
}

pub fn targets_dir() -> Result<PathBuf, String> {
    Ok(workspace_dir()?.join("targets"))
}

pub fn sessions_dir() -> Result<PathBuf, String> {
    Ok(kurosh_dir()?.join("sessions"))
}

pub fn reports_dir() -> Result<PathBuf, String> {
    Ok(kurosh_dir()?.join("reports"))
}

pub fn playbooks_dir() -> Result<PathBuf, String> {
    Ok(workspace_dir()?.join("playbooks"))
}

pub fn local_overrides_path() -> Result<PathBuf, String> {
    Ok(kurosh_dir()?.join("local-overrides.yaml"))
}

pub fn config_path() -> Result<PathBuf, String> {
    Ok(kurosh_dir()?.join("config.yaml"))
}

pub fn ensure_initialized() -> Result<PathBuf, String> {
    let base = kurosh_dir()?;
    fs::create_dir_all(base.join("targets"))
        .map_err(|e| format!("Failed to create targets directory: {e}"))?;
    fs::create_dir_all(base.join("hosts"))
        .map_err(|e| format!("Failed to create hosts directory: {e}"))?;
    fs::create_dir_all(base.join("sessions"))
        .map_err(|e| format!("Failed to create sessions directory: {e}"))?;
    fs::create_dir_all(base.join("reports"))
        .map_err(|e| format!("Failed to create reports directory: {e}"))?;
    fs::create_dir_all(base.join("playbooks"))
        .map_err(|e| format!("Failed to create playbooks directory: {e}"))?;

    let cfg_path = base.join("config.yaml");
    if !cfg_path.exists() {
        let default_cfg = KuroshConfig::default();
        save_config(&default_cfg)?;
    }
    Ok(base)
}

pub fn load_config() -> Result<KuroshConfig, String> {
    ensure_initialized()?;
    let path = config_path()?;
    let content =
        fs::read_to_string(&path).map_err(|e| format!("Failed to read {}: {e}", path.display()))?;
    let cfg: KuroshConfig = serde_yaml::from_str(&content)
        .map_err(|e| format!("Failed to parse {}: {e}", path.display()))?;
    Ok(cfg)
}

pub fn save_config(cfg: &KuroshConfig) -> Result<(), String> {
    let base = kurosh_dir()?;
    fs::create_dir_all(&base).map_err(|e| format!("Failed to create {}: {e}", base.display()))?;
    let path = base.join("config.yaml");
    let yaml =
        serde_yaml::to_string(cfg).map_err(|e| format!("Failed to serialize config: {e}"))?;
    fs::write(&path, yaml).map_err(|e| format!("Failed to write {}: {e}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboarding_defaults_false_for_fresh_config_and_true_for_legacy_yaml() {
        let fresh = KuroshConfig::default();
        assert!(!fresh.onboarding_completed);

        let serialized = serde_yaml::to_string(&fresh).unwrap();
        let roundtrip: KuroshConfig = serde_yaml::from_str(&serialized).unwrap();
        assert!(!roundtrip.onboarding_completed);

        let legacy_yaml = "llm:\n  model: gpt-4o-mini\n";
        let legacy: KuroshConfig = serde_yaml::from_str(legacy_yaml).unwrap();
        assert!(legacy.onboarding_completed);
    }

    #[test]
    fn infers_provider_from_base_url_when_missing_in_yaml() {
        let custom_yaml = "llm:\n  base_url: http://inkling.local/v1\n  model: inkling-2-mini\n";
        let custom_cfg: KuroshConfig = serde_yaml::from_str(custom_yaml).unwrap();
        assert_eq!(custom_cfg.llm.provider, LlmProvider::Custom);

        let ollama_yaml = "llm:\n  base_url: http://localhost:11434/v1\n";
        let ollama_cfg: KuroshConfig = serde_yaml::from_str(ollama_yaml).unwrap();
        assert_eq!(ollama_cfg.llm.provider, LlmProvider::Ollama);

        let lmstudio_yaml = "llm:\n  base_url: http://127.0.0.1:1234/v1\n";
        let lmstudio_cfg: KuroshConfig = serde_yaml::from_str(lmstudio_yaml).unwrap();
        assert_eq!(lmstudio_cfg.llm.provider, LlmProvider::Lmstudio);

        let explicit_yaml =
            "llm:\n  provider: openai\n  base_url: http://inkling.local/v1\n";
        let explicit_cfg: KuroshConfig = serde_yaml::from_str(explicit_yaml).unwrap();
        assert_eq!(explicit_cfg.llm.provider, LlmProvider::Openai);
    }
}
