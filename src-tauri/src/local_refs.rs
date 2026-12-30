use crate::config::{expand_user_path, PrivacyConfig};
use crate::log_filter::redact_secrets;
use crate::ssh_exec::truncate_for_llm;
use regex::RegexBuilder;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::process::Command;
use std::time::Instant;

pub const DEFAULT_REF_MAX_CHARS: usize = 10_000;
const MAX_LIST_ENTRIES: usize = 200;
const MAX_LIST_DEPTH: usize = 4;
const MAX_SEARCH_MATCHES: usize = 100;
const DEFAULT_SEARCH_MATCHES: usize = 50;
const MAX_SEARCH_FILES: usize = 5_000;
const MAX_SEARCH_FILE_BYTES: u64 = 1024 * 1024; // 1 MB
const MAX_READ_FILE_BYTES: u64 = 2 * 1024 * 1024; // 2 MB
const MAX_READ_LINES: usize = 400;
const DEFAULT_READ_LINES: usize = 200;
const MAX_GIT_LOG_LIMIT: usize = 25;
const DEFAULT_GIT_LOG_LIMIT: usize = 10;

/// User-configured reference directory entry (persisted per-target in local-overrides.yaml
/// or per-session in the session JSONL log).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReferenceDir {
    pub id: String,
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}

/// Runtime-resolved reference directory metadata (with existence & Git info).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResolvedReferenceDir {
    pub id: String,
    pub path: String,
    pub resolved_path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// "target" | "session"
    pub scope: String,
    pub exists: bool,
    pub is_git_repo: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_branch: Option<String>,
    pub git_dirty: bool,
}

/// LLM-planned read-only local reference read request.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlannedLocalRefRead {
    pub source_id: String,
    /// "list" | "search" | "read" | "git_log"
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start_line: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub end_line: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
    #[serde(default)]
    pub purpose: String,
}

/// Result returned to the frontend & injected into LLM history as `<local_reference_content>`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LocalRefReadResult {
    pub source_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_label: Option<String>,
    pub source_scope: String,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub query: Option<String>,
    pub summary: String,
    pub content: String,
    pub truncated: bool,
    pub masked_secrets: usize,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub git_branch: Option<String>,
    pub git_dirty: bool,
}

const IGNORED_DIRS: &[&str] = &[
    ".git",
    "node_modules",
    "target",
    "dist",
    "build",
    ".next",
    ".nuxt",
    ".venv",
    "venv",
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".terraform",
    ".idea",
    ".DS_Store",
];

fn sanitize_slug(raw: &str) -> String {
    let mut out = String::new();
    let mut prev_dash = false;
    for c in raw.trim().chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c.to_ascii_lowercase());
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_matches('-').to_string();
    if trimmed.is_empty() {
        "ref".to_string()
    } else if trimmed.len() > 40 {
        trimmed[..40].trim_end_matches('-').to_string()
    } else {
        trimmed
    }
}

pub fn shorten_home_path(path: &Path) -> String {
    let s = path.to_string_lossy().to_string();
    let trimmed = s.trim_end_matches('/');
    if let Some(home) = dirs::home_dir() {
        let home_str = home.to_string_lossy();
        if let Some(rest) = trimmed.strip_prefix(home_str.as_ref()) {
            if rest.is_empty() {
                return "~".to_string();
            }
            if rest.starts_with('/') {
                return format!("~{rest}");
            }
        }
    }
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Normalize a list of ReferenceDir entries: trim paths, drop empty entries, deduplicate paths
/// and ensure unique stable IDs.
pub fn normalize_reference_dirs(raw: Vec<ReferenceDir>) -> Vec<ReferenceDir> {
    let mut out = Vec::new();
    let mut used_ids = BTreeSet::new();
    let mut seen_paths = BTreeSet::new();

    for item in raw {
        let path_trimmed = item.path.trim().trim_end_matches('/').to_string();
        let path_clean = if path_trimmed.is_empty() && item.path.trim() == "/" {
            "/".to_string()
        } else {
            path_trimmed
        };
        if path_clean.is_empty() {
            continue;
        }

        let resolved_key = expand_user_path(&path_clean)
            .to_string_lossy()
            .to_string();
        if !seen_paths.insert(resolved_key) {
            continue;
        }

        let base_id = if !item.id.trim().is_empty() {
            sanitize_slug(&item.id)
        } else {
            let folder_name = expand_user_path(&path_clean)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("ref")
                .to_string();
            sanitize_slug(&folder_name)
        };

        let mut unique_id = base_id.clone();
        let mut suffix = 2usize;
        while !used_ids.insert(unique_id.clone()) {
            unique_id = format!("{base_id}-{suffix}");
            suffix += 1;
        }

        let label = item
            .label
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty());

        out.push(ReferenceDir {
            id: unique_id,
            path: path_clean,
            label,
        });
    }
    out
}

fn inspect_git_brief(dir: &Path) -> (bool, Option<String>, bool) {
    if !dir.is_dir() {
        return (false, None, false);
    }

    let is_repo = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--is-inside-work-tree"])
        .output()
        .ok()
        .is_some_and(|o| o.status.success() && String::from_utf8_lossy(&o.stdout).trim() == "true");

    if !is_repo {
        return (false, None, false);
    }

    let branch = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "--abbrev-ref", "HEAD"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .filter(|s| !s.is_empty());

    let dirty = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["status", "--porcelain", "--untracked-files=no"])
        .output()
        .ok()
        .filter(|o| o.status.success())
        .is_some_and(|o| !String::from_utf8_lossy(&o.stdout).trim().is_empty());

    (true, branch, dirty)
}

/// Resolve target-level and session-level reference directories into a single ordered list
/// with unique IDs (target dirs first, then session dirs).
pub fn resolve_reference_dirs(
    target_dirs: &[ReferenceDir],
    session_dirs: &[ReferenceDir],
) -> Vec<ResolvedReferenceDir> {
    let mut out = Vec::new();
    let mut used_ids = BTreeSet::new();
    let mut seen_paths = BTreeSet::new();

    let combined = target_dirs
        .iter()
        .map(|d| (d, "target"))
        .chain(session_dirs.iter().map(|d| (d, "session")));

    for (entry, scope) in combined {
        let trimmed = entry.path.trim();
        if trimmed.is_empty() {
            continue;
        }
        let expanded = expand_user_path(trimmed);
        let resolved_str = expanded.to_string_lossy().to_string();
        if !seen_paths.insert(resolved_str.clone()) {
            continue;
        }

        let base_id = if !entry.id.trim().is_empty() {
            sanitize_slug(&entry.id)
        } else {
            let name = expanded
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("ref");
            sanitize_slug(name)
        };
        let mut unique_id = base_id.clone();
        let mut suffix = 2usize;
        while !used_ids.insert(unique_id.clone()) {
            unique_id = format!("{base_id}-{suffix}");
            suffix += 1;
        }

        let exists = expanded.is_dir();
        let (is_git_repo, git_branch, git_dirty) = if exists {
            inspect_git_brief(&expanded)
        } else {
            (false, None, false)
        };

        out.push(ResolvedReferenceDir {
            id: unique_id,
            path: entry.path.clone(),
            resolved_path: resolved_str,
            label: entry.label.clone(),
            scope: scope.to_string(),
            exists,
            is_git_repo,
            git_branch,
            git_dirty,
        });
    }

    out
}

/// Check if a file should be excluded from LLM access due to containing secrets/credentials.
pub fn is_sensitive_path(path: &Path) -> bool {
    let Some(name_raw) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    let name = name_raw.to_ascii_lowercase();

    // Allow benign template/example env files
    if name == ".env.example"
        || name == ".env.sample"
        || name == ".env.template"
        || name.ends_with(".env.example")
        || name.ends_with(".env.sample")
    {
        return false;
    }

    if name == ".env" || name.starts_with(".env.") || name.ends_with(".env") {
        return true;
    }

    if matches!(
        name.as_str(),
        "id_rsa"
            | "id_ed25519"
            | "id_ecdsa"
            | "id_dsa"
            | ".netrc"
            | ".npmrc"
            | ".pypirc"
            | ".htpasswd"
            | "credentials"
            | "credentials.json"
            | "secrets.yaml"
            | "secrets.yml"
            | "secrets.json"
            | "terraform.tfstate"
            | "terraform.tfstate.backup"
    ) {
        return true;
    }

    if name.starts_with("service-account") && name.ends_with(".json") {
        return true;
    }

    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        let ext_l = ext.to_ascii_lowercase();
        if matches!(
            ext_l.as_str(),
            "pem" | "key" | "p12" | "pfx" | "jks" | "keystore" | "kdbx" | "tfstate"
        ) {
            return true;
        }
    }

    false
}

fn is_ignored_dir_name(name: &str) -> bool {
    IGNORED_DIRS.contains(&name)
}

fn is_probably_binary(bytes: &[u8]) -> bool {
    let sample_len = bytes.len().min(1024);
    bytes[..sample_len].contains(&0)
}

/// Safely resolve a relative path inside `canon_root`, rejecting absolute paths,
/// parent traversal (`..`), and symlinks escaping `canon_root`.
fn resolve_confined_path(canon_root: &Path, rel_opt: Option<&str>) -> Result<PathBuf, String> {
    let Some(raw) = rel_opt.map(str::trim).filter(|s| !s.is_empty() && *s != ".") else {
        return Ok(canon_root.to_path_buf());
    };

    let rel = Path::new(raw);
    if rel.is_absolute() || raw.starts_with('~') {
        return Err(format!(
            "絶対パス '{raw}' は使用できません。参照ディレクトリからの相対パスを指定してください。"
        ));
    }

    for comp in rel.components() {
        match comp {
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!(
                    "不正なパス '{raw}' が安全ガードによりブロックされました。"
                ));
            }
            Component::CurDir | Component::Normal(_) => {}
        }
    }

    let joined = canon_root.join(rel);
    if !joined.exists() {
        return Err(format!("指定されたパスが見つかりません: {raw}"));
    }

    let canon_target = fs::canonicalize(&joined)
        .map_err(|e| format!("パスの解決に失敗しました ({raw}): {e}"))?;

    if !canon_target.starts_with(canon_root) {
        return Err(format!(
            "参照ディレクトリ外へのシンボリックリンクアクセスがブロックされました: {raw}"
        ));
    }

    Ok(canon_target)
}

fn rel_display(canon_root: &Path, target: &Path) -> String {
    target
        .strip_prefix(canon_root)
        .unwrap_or(target)
        .to_string_lossy()
        .replace('\\', "/")
}

fn walk_list(
    canon_root: &Path,
    dir: &Path,
    depth: usize,
    max_depth: usize,
    limit: usize,
    entries: &mut Vec<String>,
    truncated: &mut bool,
) {
    if entries.len() >= limit {
        *truncated = true;
        return;
    }
    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };

    let mut children: Vec<(String, PathBuf, bool)> = Vec::new();
    for item in read_dir.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        let path = item.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            // Only follow symlinks that remain inside canon_root
            let Ok(canon) = fs::canonicalize(&path) else {
                continue;
            };
            if !canon.starts_with(canon_root) {
                continue;
            }
            let is_dir = canon.is_dir();
            if is_dir && is_ignored_dir_name(&name) {
                continue;
            }
            if !is_dir && is_sensitive_path(&canon) {
                continue;
            }
            children.push((name, canon, is_dir));
            continue;
        }

        let is_dir = meta.is_dir();
        if is_dir && is_ignored_dir_name(&name) {
            continue;
        }
        if !is_dir && is_sensitive_path(&path) {
            continue;
        }
        children.push((name, path, is_dir));
    }

    // Directories first, then alphabetical
    children.sort_by(|a, b| b.2.cmp(&a.2).then_with(|| a.0.cmp(&b.0)));

    for (_, child_path, is_dir) in children {
        if entries.len() >= limit {
            *truncated = true;
            return;
        }
        let rel = rel_display(canon_root, &child_path);
        if is_dir {
            entries.push(format!("{rel}/"));
            if depth + 1 < max_depth {
                walk_list(
                    canon_root,
                    &child_path,
                    depth + 1,
                    max_depth,
                    limit,
                    entries,
                    truncated,
                );
            }
        } else {
            entries.push(rel);
        }
    }
}

fn walk_search(
    canon_root: &Path,
    dir: &Path,
    re: &regex::Regex,
    limit: usize,
    files_scanned: &mut usize,
    matches: &mut Vec<String>,
    truncated: &mut bool,
) {
    if matches.len() >= limit || *files_scanned >= MAX_SEARCH_FILES {
        *truncated = true;
        return;
    }

    let Ok(read_dir) = fs::read_dir(dir) else {
        return;
    };

    let mut children: Vec<(String, PathBuf, bool)> = Vec::new();
    for item in read_dir.flatten() {
        let name = item.file_name().to_string_lossy().to_string();
        let path = item.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let is_dir = meta.is_dir();
        if is_dir && is_ignored_dir_name(&name) {
            continue;
        }
        if !is_dir && (is_sensitive_path(&path) || meta.len() > MAX_SEARCH_FILE_BYTES) {
            continue;
        }
        children.push((name, path, is_dir));
    }
    children.sort_by(|a, b| a.0.cmp(&b.0));

    for (_, child_path, is_dir) in children {
        if matches.len() >= limit || *files_scanned >= MAX_SEARCH_FILES {
            *truncated = true;
            return;
        }
        if is_dir {
            walk_search(
                canon_root,
                &child_path,
                re,
                limit,
                files_scanned,
                matches,
                truncated,
            );
        } else {
            *files_scanned += 1;
            let Ok(bytes) = fs::read(&child_path) else {
                continue;
            };
            if is_probably_binary(&bytes) {
                continue;
            }
            let text = String::from_utf8_lossy(&bytes);
            let rel = rel_display(canon_root, &child_path);
            for (idx, line) in text.lines().enumerate() {
                if re.is_match(line) {
                    let trimmed: String = line.chars().take(240).collect();
                    matches.push(format!("{rel}:{}: {trimmed}", idx + 1));
                    if matches.len() >= limit {
                        *truncated = true;
                        return;
                    }
                }
            }
        }
    }
}

/// Execute a strictly read-only reference operation against one of the allowed `ResolvedReferenceDir`s.
pub fn execute_reference_read(
    allowed_dirs: &[ResolvedReferenceDir],
    req: &PlannedLocalRefRead,
    privacy: &PrivacyConfig,
) -> Result<LocalRefReadResult, String> {
    let start = Instant::now();
    let src_id = req.source_id.trim();
    let source = allowed_dirs
        .iter()
        .find(|d| d.id == src_id)
        .ok_or_else(|| {
            format!(
                "参照ソース '{}' はこのターゲット／セッションに登録されていません。",
                src_id
            )
        })?;

    if !source.exists {
        return Err(format!(
            "参照ディレクトリ '{}' ({}) が存在しません。",
            source.id, source.path
        ));
    }

    let canon_root = fs::canonicalize(&source.resolved_path)
        .map_err(|e| format!("参照ディレクトリの解決に失敗しました ({}): {e}", source.path))?;

    let action = req.action.trim().to_ascii_lowercase();
    let (summary, raw_content, action_truncated) = match action.as_str() {
        "list" => {
            let target_dir = resolve_confined_path(&canon_root, req.path.as_deref())?;
            if !target_dir.is_dir() {
                return Err(format!(
                    "'{}' はディレクトリではありません。ファイルを読むには action=\"read\" を使用してください。",
                    req.path.as_deref().unwrap_or(".")
                ));
            }
            let limit = req.limit.unwrap_or(100).clamp(1, MAX_LIST_ENTRIES);
            let mut entries = Vec::new();
            let mut trunc = false;
            walk_list(
                &canon_root,
                &target_dir,
                0,
                MAX_LIST_DEPTH,
                limit,
                &mut entries,
                &mut trunc,
            );
            let rel_hdr = req
                .path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or(".");
            let summary = format!("{rel_hdr} ({} items)", entries.len());
            let body = if entries.is_empty() {
                "(empty directory)".to_string()
            } else {
                let mut out = entries.join("\n");
                if trunc {
                    out.push_str(&format!("\n... (truncated at {limit} entries)"));
                }
                out
            };
            (summary, body, trunc)
        }
        "search" => {
            let query = req
                .query
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "action=\"search\" には query の指定が必要です。".to_string())?;
            let target_path = resolve_confined_path(&canon_root, req.path.as_deref())?;
            let limit = req
                .limit
                .unwrap_or(DEFAULT_SEARCH_MATCHES)
                .clamp(1, MAX_SEARCH_MATCHES);

            // Compile case-insensitive regex; fall back to escaped literal if invalid regex syntax
            let re = RegexBuilder::new(query)
                .case_insensitive(true)
                .size_limit(1 << 20)
                .build()
                .or_else(|_| {
                    RegexBuilder::new(&regex::escape(query))
                        .case_insensitive(true)
                        .build()
                })
                .map_err(|e| format!("検索パターンのコンパイルに失敗しました: {e}"))?;

            let mut files_scanned = 0usize;
            let mut matches = Vec::new();
            let mut trunc = false;

            if target_path.is_file() {
                if is_sensitive_path(&target_path) {
                    return Err("機密ファイルへの検索は安全ガードによりブロックされました。".to_string());
                }
                if let Ok(bytes) = fs::read(&target_path) {
                    if !is_probably_binary(&bytes) {
                        let text = String::from_utf8_lossy(&bytes);
                        let rel = rel_display(&canon_root, &target_path);
                        for (idx, line) in text.lines().enumerate() {
                            if re.is_match(line) {
                                let trimmed: String = line.chars().take(240).collect();
                                matches.push(format!("{rel}:{}: {trimmed}", idx + 1));
                                if matches.len() >= limit {
                                    trunc = true;
                                    break;
                                }
                            }
                        }
                    }
                }
            } else {
                walk_search(
                    &canon_root,
                    &target_path,
                    &re,
                    limit,
                    &mut files_scanned,
                    &mut matches,
                    &mut trunc,
                );
            }

            let summary = format!("search \"{query}\" ({} matches)", matches.len());
            let body = if matches.is_empty() {
                format!("No matches found for \"{query}\".")
            } else {
                let mut out = matches.join("\n");
                if trunc {
                    out.push_str(&format!("\n... (truncated at {limit} matches)"));
                }
                out
            };
            (summary, body, trunc)
        }
        "read" => {
            let rel_path = req
                .path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| "action=\"read\" には path の指定が必要です。".to_string())?;
            let target_file = resolve_confined_path(&canon_root, Some(rel_path))?;
            if !target_file.is_file() {
                return Err(format!("'{rel_path}' はファイルではありません。"));
            }
            if is_sensitive_path(&target_file) {
                return Err(format!(
                    "機密ファイル '{rel_path}' の読み取りは安全ガードによりブロックされました。"
                ));
            }
            let meta = fs::metadata(&target_file)
                .map_err(|e| format!("ファイル情報の取得に失敗しました: {e}"))?;
            if meta.len() > MAX_READ_FILE_BYTES {
                return Err(format!(
                    "ファイルサイズが大きすぎます ({:.1} MB > 2.0 MB): {rel_path}",
                    meta.len() as f64 / (1024.0 * 1024.0)
                ));
            }
            let bytes = fs::read(&target_file)
                .map_err(|e| format!("ファイルの読み取りに失敗しました: {e}"))?;
            if is_probably_binary(&bytes) {
                return Err(format!("バイナリファイルは読み取れません: {rel_path}"));
            }

            let text = String::from_utf8_lossy(&bytes);
            let lines: Vec<&str> = text.lines().collect();
            let total_lines = lines.len();
            let start_line = req.start_line.unwrap_or(1).max(1);
            let requested_end = req
                .end_line
                .unwrap_or(start_line + DEFAULT_READ_LINES - 1)
                .max(start_line);
            let capped_end = requested_end.min(start_line + MAX_READ_LINES - 1);
            let actual_end = capped_end.min(total_lines);

            let mut numbered = Vec::new();
            if start_line <= total_lines {
                for (i, line) in lines[(start_line - 1)..actual_end].iter().enumerate() {
                    numbered.push(format!("{:>4} | {}", start_line + i, line));
                }
            }
            let trunc = actual_end < total_lines;
            let rel_clean = rel_display(&canon_root, &target_file);
            let summary = if total_lines == 0 {
                format!("{rel_clean} (empty)")
            } else {
                format!("{rel_clean} (L{start_line}-L{actual_end} / {total_lines} lines)")
            };
            let body = if numbered.is_empty() {
                format!("(no lines in range L{start_line}-L{capped_end}; total {total_lines} lines)")
            } else {
                numbered.join("\n")
            };
            (summary, body, trunc)
        }
        "git_log" => {
            if !source.is_git_repo {
                return Err(format!(
                    "参照ディレクトリ '{}' は Git リポジトリではありません。",
                    source.id
                ));
            }
            let limit = req
                .limit
                .unwrap_or(DEFAULT_GIT_LOG_LIMIT)
                .clamp(1, MAX_GIT_LOG_LIMIT);
            let rel_target = if let Some(p) = req.path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
                let resolved = resolve_confined_path(&canon_root, Some(p))?;
                Some(rel_display(&canon_root, &resolved))
            } else {
                None
            };

            let mut cmd = Command::new("git");
            cmd.arg("-C").arg(&canon_root).args([
                "log",
                &format!("-n{limit}"),
                "--date=short",
                "--stat",
                "--pretty=format:%h %ad %an | %s",
            ]);
            if let Some(ref rel) = rel_target {
                cmd.arg("--").arg(rel);
            }

            let out = cmd
                .output()
                .map_err(|e| format!("git log の実行に失敗しました: {e}"))?;
            if !out.status.success() {
                let stderr = String::from_utf8_lossy(&out.stderr).trim().to_string();
                return Err(format!("git log エラー: {stderr}"));
            }
            let stdout = String::from_utf8_lossy(&out.stdout).trim().to_string();
            let header = format!(
                "Branch: {}{}",
                source.git_branch.as_deref().unwrap_or("(detached)"),
                if source.git_dirty {
                    " (dirty: uncommitted changes exist)"
                } else {
                    ""
                }
            );
            let body = if stdout.is_empty() {
                format!("{header}\n(no commits found)")
            } else {
                format!("{header}\n\n{stdout}")
            };
            let summary = match rel_target {
                Some(r) => format!("git log {r} (last {limit})"),
                None => format!("git log (last {limit})"),
            };
            (summary, body, false)
        }
        other => {
            return Err(format!(
                "未対応の参照アクション '{other}' です。list / search / read / git_log のいずれかを指定してください。"
            ));
        }
    };

    // Always redact secrets (without collapsing code lines via log compaction!)
    let (sanitized, masked_secrets) = if privacy.mask_secrets {
        redact_secrets(&raw_content, privacy.mask_emails)
    } else {
        (raw_content, 0)
    };

    let (content, char_truncated) = truncate_for_llm(&sanitized, DEFAULT_REF_MAX_CHARS);
    let duration_ms = start.elapsed().as_millis() as u64;

    Ok(LocalRefReadResult {
        source_id: source.id.clone(),
        source_label: source.label.clone(),
        source_scope: source.scope.clone(),
        action,
        path: req.path.clone(),
        query: req.query.clone(),
        summary,
        content,
        truncated: action_truncated || char_truncated,
        masked_secrets,
        duration_ms,
        git_branch: source.git_branch.clone(),
        git_dirty: source.git_dirty,
    })
}

/// Open a native macOS folder picker dialog for choosing a local reference directory.
pub fn pick_reference_directory(prompt: Option<&str>) -> Result<Option<String>, String> {
    #[cfg(target_os = "macos")]
    {
        let label = prompt
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("参照資料ディレクトリ（Git リポジトリやドキュメントフォルダ）を選択");
        let escaped = label.replace('\\', "\\\\").replace('"', "\\\"");
        let script = format!("POSIX path of (choose folder with prompt \"{escaped}\")");
        let output = Command::new("osascript")
            .args(["-e", &script])
            .output()
            .map_err(|e| format!("フォルダ選択ダイアログを起動できませんでした: {e}"))?;

        if !output.status.success() {
            return Ok(None);
        }

        let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if raw.is_empty() {
            return Ok(None);
        }
        Ok(Some(shorten_home_path(Path::new(&raw))))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = prompt;
        Err("フォルダ選択ダイアログは macOS ビルドでのみ利用できます。パスを直接入力してください。".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup_temp_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "kurosh_local_refs_{}_{}",
            name,
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("dags")).unwrap();
        fs::create_dir_all(dir.join("node_modules/pkg")).unwrap();
        fs::write(
            dir.join("dags/daily_sales.py"),
            "from airflow import DAG\nDAG_ID = 'daily_sales_v2'\nAPI_KEY = 'sk-proj-1234567890abcdefghij1234'\n",
        )
        .unwrap();
        fs::write(dir.join(".env"), "SECRET_KEY=supersecretvalue123\n").unwrap();
        fs::write(dir.join(".env.example"), "SECRET_KEY=change-me\n").unwrap();
        fs::write(dir.join("node_modules/pkg/index.js"), "console.log('daily_sales_v2');\n")
            .unwrap();
        dir
    }

    #[test]
    fn list_search_read_and_safety_guards() {
        let dir = setup_temp_dir("basic");
        let resolved = resolve_reference_dirs(
            &[ReferenceDir {
                id: "dags".to_string(),
                path: dir.to_string_lossy().to_string(),
                label: Some("Composer DAGs".to_string()),
            }],
            &[],
        );
        assert_eq!(resolved.len(), 1);
        assert!(resolved[0].exists);

        let privacy = PrivacyConfig::default();

        // 1. list skips .env and node_modules, includes dags/daily_sales.py and .env.example
        let list_res = execute_reference_read(
            &resolved,
            &PlannedLocalRefRead {
                source_id: "dags".to_string(),
                action: "list".to_string(),
                path: None,
                query: None,
                start_line: None,
                end_line: None,
                limit: None,
                purpose: "list files".to_string(),
            },
            &privacy,
        )
        .unwrap();
        assert!(list_res.content.contains("dags/daily_sales.py"));
        assert!(list_res.content.contains(".env.example"));
        assert!(!list_res.content.contains("node_modules"));
        assert!(!list_res.content.lines().any(|l| l == ".env"));

        // 2. search finds daily_sales_v2 in dags/ only (ignores node_modules)
        let search_res = execute_reference_read(
            &resolved,
            &PlannedLocalRefRead {
                source_id: "dags".to_string(),
                action: "search".to_string(),
                path: None,
                query: Some("daily_sales_v2".to_string()),
                start_line: None,
                end_line: None,
                limit: None,
                purpose: "find dag".to_string(),
            },
            &privacy,
        )
        .unwrap();
        assert!(search_res.content.contains("dags/daily_sales.py:2:"));
        assert!(!search_res.content.contains("node_modules"));

        // 3. read returns numbered lines & masks secrets
        let read_res = execute_reference_read(
            &resolved,
            &PlannedLocalRefRead {
                source_id: "dags".to_string(),
                action: "read".to_string(),
                path: Some("dags/daily_sales.py".to_string()),
                query: None,
                start_line: Some(1),
                end_line: Some(10),
                limit: None,
                purpose: "inspect dag".to_string(),
            },
            &privacy,
        )
        .unwrap();
        assert!(read_res.content.contains("   2 | DAG_ID = 'daily_sales_v2'"));
        assert!(!read_res.content.contains("sk-proj-1234567890"));
        assert!(read_res.masked_secrets >= 1);

        // 4. blocks .env read
        let env_err = execute_reference_read(
            &resolved,
            &PlannedLocalRefRead {
                source_id: "dags".to_string(),
                action: "read".to_string(),
                path: Some(".env".to_string()),
                query: None,
                start_line: None,
                end_line: None,
                limit: None,
                purpose: "try env".to_string(),
            },
            &privacy,
        );
        assert!(env_err.is_err());

        // 5. blocks path traversal
        let trav_err = execute_reference_read(
            &resolved,
            &PlannedLocalRefRead {
                source_id: "dags".to_string(),
                action: "read".to_string(),
                path: Some("../../etc/hosts".to_string()),
                query: None,
                start_line: None,
                end_line: None,
                limit: None,
                purpose: "try traversal".to_string(),
            },
            &privacy,
        );
        assert!(trav_err.is_err());

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn normalizes_and_deduplicates_reference_dirs() {
        let normalized = normalize_reference_dirs(vec![
            ReferenceDir {
                id: "".to_string(),
                path: "~/src/my-dags/".to_string(),
                label: Some("  DAGs  ".to_string()),
            },
            ReferenceDir {
                id: "dup".to_string(),
                path: "~/src/my-dags".to_string(),
                label: None,
            },
            ReferenceDir {
                id: "my-dags".to_string(),
                path: "~/src/other/my-dags".to_string(),
                label: None,
            },
        ]);
        assert_eq!(normalized.len(), 2);
        assert_eq!(normalized[0].id, "my-dags");
        assert_eq!(normalized[0].label.as_deref(), Some("DAGs"));
        assert_eq!(normalized[1].id, "my-dags-2");
    }
}
