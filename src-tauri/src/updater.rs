use crate::config::{self, KuroshConfig};
use chrono::{DateTime, Duration as ChronoDuration, Utc};
use reqwest::Client;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

pub const LATEST_RELEASE_API_URL: &str =
    "https://api.github.com/repos/blue1st/kurosh/releases/latest";
pub const RELEASES_PAGE_URL: &str = "https://github.com/blue1st/kurosh/releases";
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct UpdateState {
    #[serde(default)]
    last_checked_at: Option<String>,
    #[serde(default)]
    latest_version: Option<String>,
    #[serde(default)]
    latest_tag: Option<String>,
    #[serde(default)]
    release_name: Option<String>,
    #[serde(default)]
    release_notes: Option<String>,
    #[serde(default)]
    release_url: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    dismissed_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub latest_tag: Option<String>,
    pub release_name: Option<String>,
    pub release_notes: Option<String>,
    pub release_url: String,
    pub published_at: Option<String>,
    pub update_available: bool,
    pub dismissed: bool,
    pub from_cache: bool,
    pub last_checked_at: Option<String>,
}

#[derive(Debug, Deserialize)]
struct GitHubRelease {
    tag_name: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    body: Option<String>,
    #[serde(default)]
    html_url: Option<String>,
    #[serde(default)]
    published_at: Option<String>,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

fn state_path() -> Result<PathBuf, String> {
    Ok(config::kurosh_dir()?.join("update-state.json"))
}

fn load_state() -> UpdateState {
    let Ok(path) = state_path() else {
        return UpdateState::default();
    };
    let Ok(content) = fs::read_to_string(&path) else {
        return UpdateState::default();
    };
    serde_json::from_str(&content).unwrap_or_default()
}

fn save_state(state: &UpdateState) -> Result<(), String> {
    let base = config::ensure_initialized()?;
    let path = base.join("update-state.json");
    let json = serde_json::to_string_pretty(state)
        .map_err(|e| format!("アップデート状態のシリアライズに失敗しました: {e}"))?;
    fs::write(&path, json).map_err(|e| format!("アップデート状態の保存に失敗しました: {e}"))?;
    Ok(())
}

pub fn normalize_version(raw: &str) -> String {
    raw.trim()
        .trim_start_matches(['v', 'V'])
        .trim()
        .to_string()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ParsedVersion {
    major: u64,
    minor: u64,
    patch: u64,
    prerelease: Option<String>,
}

fn parse_version(raw: &str) -> Option<ParsedVersion> {
    let clean = normalize_version(raw);
    if clean.is_empty() {
        return None;
    }
    let without_build = clean.split('+').next().unwrap_or(&clean);
    let (core, pre) = match without_build.split_once('-') {
        Some((c, p)) => (c, Some(p.to_string())),
        None => (without_build, None),
    };
    let mut parts = core.split('.');
    let major = parts.next()?.parse::<u64>().ok()?;
    let minor = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    let patch = parts.next().unwrap_or("0").parse::<u64>().ok()?;
    Some(ParsedVersion {
        major,
        minor,
        patch,
        prerelease: pre.filter(|p| !p.is_empty()),
    })
}

fn compare_prerelease(a: &str, b: &str) -> std::cmp::Ordering {
    for (pa, pb) in a.split('.').zip(b.split('.')) {
        let ord = match (pa.parse::<u64>(), pb.parse::<u64>()) {
            (Ok(na), Ok(nb)) => na.cmp(&nb),
            (Ok(_), Err(_)) => std::cmp::Ordering::Less,
            (Err(_), Ok(_)) => std::cmp::Ordering::Greater,
            (Err(_), Err(_)) => pa.cmp(pb),
        };
        if ord != std::cmp::Ordering::Equal {
            return ord;
        }
    }
    a.split('.').count().cmp(&b.split('.').count())
}

pub fn is_newer_version(current: &str, latest: &str) -> bool {
    let (Some(cur), Some(lat)) = (parse_version(current), parse_version(latest)) else {
        return false;
    };
    let core_ord = (lat.major, lat.minor, lat.patch).cmp(&(cur.major, cur.minor, cur.patch));
    if core_ord != std::cmp::Ordering::Equal {
        return core_ord == std::cmp::Ordering::Greater;
    }
    match (&cur.prerelease, &lat.prerelease) {
        // Stable release is newer than prerelease of same core version
        (Some(_), None) => true,
        (None, Some(_)) => false,
        (None, None) => false,
        (Some(cur_pre), Some(lat_pre)) => {
            compare_prerelease(lat_pre, cur_pre) == std::cmp::Ordering::Greater
        }
    }
}

fn is_cache_fresh(last_checked_at: Option<&str>, interval_hours: u64, now: DateTime<Utc>) -> bool {
    let Some(ts) = last_checked_at else {
        return false;
    };
    let Ok(parsed) = DateTime::parse_from_rfc3339(ts) else {
        return false;
    };
    let elapsed = now.signed_duration_since(parsed.with_timezone(&Utc));
    elapsed >= ChronoDuration::zero() && elapsed < ChronoDuration::hours(interval_hours.max(1) as i64)
}

fn summarize_release_notes(body: Option<&str>) -> Option<String> {
    let text = body?.trim();
    if text.is_empty() {
        return None;
    }
    let truncated: String = text.chars().take(600).collect();
    if text.chars().count() > 600 {
        Some(format!("{truncated}..."))
    } else {
        Some(truncated)
    }
}

fn build_result(
    state: &UpdateState,
    current_version: &str,
    from_cache: bool,
    suppress_when_disabled: bool,
) -> UpdateCheckResult {
    let update_available = if suppress_when_disabled {
        false
    } else {
        state
            .latest_version
            .as_deref()
            .is_some_and(|latest| is_newer_version(current_version, latest))
    };

    let dismissed = match (
        state.latest_version.as_deref(),
        state.dismissed_version.as_deref(),
    ) {
        (Some(latest), Some(dismissed)) => {
            normalize_version(latest) == normalize_version(dismissed)
        }
        _ => false,
    };

    UpdateCheckResult {
        current_version: current_version.to_string(),
        latest_version: state.latest_version.clone(),
        latest_tag: state.latest_tag.clone(),
        release_name: state.release_name.clone(),
        release_notes: state.release_notes.clone(),
        release_url: state
            .release_url
            .clone()
            .unwrap_or_else(|| RELEASES_PAGE_URL.to_string()),
        published_at: state.published_at.clone(),
        update_available,
        dismissed,
        from_cache,
        last_checked_at: state.last_checked_at.clone(),
    }
}

pub async fn check_for_updates(force: bool) -> Result<UpdateCheckResult, String> {
    let cfg = config::load_config().unwrap_or_else(|_| KuroshConfig::default());
    let mut state = load_state();
    let now = Utc::now();

    if !force && !cfg.updates.auto_check {
        return Ok(build_result(&state, CURRENT_VERSION, true, true));
    }

    if !force && is_cache_fresh(state.last_checked_at.as_deref(), cfg.updates.check_interval_hours, now) {
        return Ok(build_result(&state, CURRENT_VERSION, true, false));
    }

    let client = Client::builder()
        .timeout(Duration::from_secs(10))
        .user_agent(format!("Kurosh/{CURRENT_VERSION}"))
        .build()
        .map_err(|e| format!("アップデート確認用 HTTP クライアント初期化失敗: {e}"))?;

    let resp = client
        .get(LATEST_RELEASE_API_URL)
        .header("Accept", "application/vnd.github+json")
        .header("X-GitHub-Api-Version", "2022-11-28")
        .send()
        .await
        .map_err(|e| format!("GitHub リリース情報の取得に失敗しました: {e}"))?;

    let status = resp.status();
    if status == reqwest::StatusCode::NOT_FOUND {
        state.last_checked_at = Some(now.to_rfc3339());
        let _ = save_state(&state);
        return Ok(build_result(&state, CURRENT_VERSION, false, false));
    }
    if !status.is_success() {
        let body = resp.text().await.unwrap_or_default();
        let snippet: String = body.chars().take(200).collect();
        return Err(format!("GitHub Releases API returned HTTP {status}: {snippet}"));
    }

    let release: GitHubRelease = resp
        .json()
        .await
        .map_err(|e| format!("GitHub リリース情報の解析に失敗しました: {e}"))?;

    state.last_checked_at = Some(now.to_rfc3339());

    if !release.draft && !release.prerelease {
        let normalized = normalize_version(&release.tag_name);
        if !normalized.is_empty() {
            state.latest_version = Some(normalized);
            state.latest_tag = Some(release.tag_name.trim().to_string());
            state.release_name = release
                .name
                .map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty());
            state.release_notes = summarize_release_notes(release.body.as_deref());
            state.release_url = release
                .html_url
                .map(|s| s.trim().to_string())
                .filter(|s| s.starts_with("https://"))
                .or_else(|| Some(RELEASES_PAGE_URL.to_string()));
            state.published_at = release.published_at;
        }
    }

    let _ = save_state(&state);
    Ok(build_result(&state, CURRENT_VERSION, false, false))
}

pub fn dismiss_version(version: &str) -> Result<(), String> {
    let normalized = normalize_version(version);
    if normalized.is_empty() {
        return Err("バージョンが空です。".to_string());
    }
    let mut state = load_state();
    state.dismissed_version = Some(normalized);
    save_state(&state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_semver_versions() {
        assert!(is_newer_version("0.1.1", "0.1.2"));
        assert!(is_newer_version("0.1.2", "v0.1.10"));
        assert!(is_newer_version("0.1.9", "0.2.0"));
        assert!(is_newer_version("0.9.9", "1.0.0"));
        assert!(!is_newer_version("0.1.2", "v0.1.2"));
        assert!(!is_newer_version("0.1.3", "0.1.2"));
        assert!(is_newer_version("0.1.2-rc.1", "0.1.2"));
        assert!(!is_newer_version("0.1.2", "0.1.2-rc.1"));
        assert!(is_newer_version("0.1.2-rc.1", "0.1.2-rc.2"));
    }

    #[test]
    fn checks_cache_freshness() {
        let now = DateTime::parse_from_rfc3339("2026-12-30T12:00:00Z")
            .unwrap()
            .with_timezone(&Utc);
        assert!(is_cache_fresh(Some("2026-12-30T00:00:01Z"), 24, now));
        assert!(!is_cache_fresh(Some("2026-12-29T11:59:59Z"), 24, now));
        assert!(!is_cache_fresh(None, 24, now));
        assert!(!is_cache_fresh(Some("invalid"), 24, now));
    }

    #[test]
    fn tracks_dismissed_version() {
        let state = UpdateState {
            latest_version: Some("0.2.0".to_string()),
            dismissed_version: Some("v0.2.0".to_string()),
            ..Default::default()
        };
        let res = build_result(&state, "0.1.2", true, false);
        assert!(res.update_available);
        assert!(res.dismissed);

        let next_state = UpdateState {
            latest_version: Some("0.2.1".to_string()),
            dismissed_version: Some("0.2.0".to_string()),
            ..Default::default()
        };
        let next_res = build_result(&next_state, "0.1.2", true, false);
        assert!(next_res.update_available);
        assert!(!next_res.dismissed);
    }
}
