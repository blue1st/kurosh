use crate::config::WebFetchConfig;
use crate::ssh_exec::truncate_for_llm;
use reqwest::{Client, Url};
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WebFetchResult {
    pub url: String,
    pub final_url: String,
    pub title: Option<String>,
    pub content_type: String,
    pub status_code: u16,
    pub content: String,
    pub truncated: bool,
    pub duration_ms: u64,
}

const MAX_RESPONSE_BYTES: usize = 2 * 1024 * 1024; // 2 MB cap

fn is_forbidden_ip(ip: IpAddr, block_private: bool) -> bool {
    match ip {
        IpAddr::V4(v4) => {
            // Always block cloud metadata & link-local 169.254.0.0/16
            if v4.is_link_local() || v4.is_unspecified() || v4.is_broadcast() {
                return true;
            }
            if block_private && (v4.is_loopback() || v4.is_private()) {
                return true;
            }
            false
        }
        IpAddr::V6(v6) => {
            let segs = v6.segments();
            let is_link_local = (segs[0] & 0xffc0) == 0xfe80;
            let is_unique_local = (segs[0] & 0xfe00) == 0xfc00;
            if v6.is_unspecified() || is_link_local {
                return true;
            }
            if block_private && (v6.is_loopback() || is_unique_local) {
                return true;
            }
            false
        }
    }
}

pub fn validate_url(raw_url: &str, initiated_by_llm: bool) -> Result<Url, String> {
    let trimmed = raw_url.trim();
    let parsed = Url::parse(trimmed).map_err(|e| format!("Invalid URL '{trimmed}': {e}"))?;

    if !matches!(parsed.scheme(), "http" | "https") {
        return Err(format!(
            "Unsupported URL scheme '{}': only http/https are allowed",
            parsed.scheme()
        ));
    }

    let host = parsed
        .host_str()
        .ok_or_else(|| "URL must contain a host".to_string())?
        .to_ascii_lowercase();

    // Always block cloud metadata endpoints
    if host == "metadata.google.internal"
        || host == "metadata"
        || host == "169.254.169.254"
        || host == "fd00:ec2::254"
    {
        return Err(format!("Access to metadata host '{host}' is blocked"));
    }

    if initiated_by_llm && (host == "localhost" || host.ends_with(".local") || host.ends_with(".internal")) {
        return Err(format!(
            "LLM-initiated fetch to local/internal host '{host}' is blocked for safety"
        ));
    }

    if let Ok(ip) = host.parse::<IpAddr>() {
        if is_forbidden_ip(ip, initiated_by_llm) {
            return Err(format!("Access to IP '{ip}' is blocked by safety guard"));
        }
    }

    Ok(parsed)
}

pub async fn fetch_url(
    raw_url: &str,
    cfg: &WebFetchConfig,
    initiated_by_llm: bool,
) -> Result<WebFetchResult, String> {
    if !cfg.enabled {
        return Err("Web 情報取得は設定で無効になっています。".to_string());
    }

    let parsed = validate_url(raw_url, initiated_by_llm)?;

    // Resolve DNS and check resolved IPs before sending request (prevents DNS rebinding/SSRF to metadata or private nets)
    if let Some(host) = parsed.host_str() {
        let port = parsed.port_or_known_default().unwrap_or(80);
        if let Ok(addrs) = tokio::net::lookup_host((host, port)).await {
            for addr in addrs {
                if is_forbidden_ip(addr.ip(), initiated_by_llm) {
                    return Err(format!(
                        "Resolved IP {} for '{}' is blocked by safety guard",
                        addr.ip(),
                        host
                    ));
                }
            }
        }
    }

    let start = Instant::now();
    let client = Client::builder()
        .timeout(Duration::from_secs(cfg.timeout_secs.max(3)))
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent(concat!(
            "Kurosh/",
            env!("CARGO_PKG_VERSION"),
            " (Local SRE Assistant; +https://github.com/blue1st/kurosh)"
        ))
        .build()
        .map_err(|e| format!("Failed to initialize HTTP client: {e}"))?;

    let resp = client
        .get(parsed.clone())
        .header(
            reqwest::header::ACCEPT,
            "text/markdown, text/html, text/plain, application/json;q=0.9, */*;q=0.5",
        )
        .send()
        .await
        .map_err(|e| format!("Web ページ取得に失敗しました ({raw_url}): {e}"))?;

    let status_code = resp.status().as_u16();
    let final_url = resp.url().to_string();
    // Validate redirect destination as well
    validate_url(&final_url, initiated_by_llm)?;

    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("text/plain")
        .to_string();

    if !resp.status().is_success() {
        return Err(format!("HTTP {status_code} while fetching {final_url}"));
    }

    let bytes = resp
        .bytes()
        .await
        .map_err(|e| format!("Failed to read response body: {e}"))?;

    let capped = if bytes.len() > MAX_RESPONSE_BYTES {
        &bytes[..MAX_RESPONSE_BYTES]
    } else {
        &bytes[..]
    };

    let raw_text = String::from_utf8_lossy(capped).to_string();
    let ct_lower = content_type.to_ascii_lowercase();

    let (title, readable) = if ct_lower.contains("text/html") || ct_lower.contains("application/xhtml")
    {
        html_to_readable_text(&raw_text)
    } else {
        (None, raw_text)
    };

    let (content, truncated) = truncate_for_llm(&readable, cfg.max_chars.max(1000));
    let duration_ms = start.elapsed().as_millis() as u64;

    Ok(WebFetchResult {
        url: raw_url.trim().to_string(),
        final_url,
        title,
        content_type,
        status_code,
        content,
        truncated,
        duration_ms,
    })
}

pub fn html_to_readable_text(html: &str) -> (Option<String>, String) {
    let title = extract_tag_inner(html, "title").map(|t| collapse_inline_whitespace(&decode_entities(&t)));

    // Prefer <main> or <article> body if substantial, otherwise use full HTML
    let source = extract_tag_inner(html, "main")
        .filter(|s| s.len() > 200)
        .or_else(|| extract_tag_inner(html, "article").filter(|s| s.len() > 200))
        .unwrap_or_else(|| html.to_string());

    let mut out = String::with_capacity(source.len() / 2);
    let bytes = source.as_bytes();
    let len = bytes.len();
    let mut i = 0;

    while i < len {
        if bytes[i] == b'<' {
            // HTML comment <!-- ... -->
            if source[i..].starts_with("<!--") {
                if let Some(end) = source[i + 4..].find("-->") {
                    i += 4 + end + 3;
                    continue;
                } else {
                    break;
                }
            }

            // Find end of tag
            let Some(rel_end) = source[i..].find('>') else {
                break;
            };
            let tag_raw = &source[i + 1..i + rel_end];
            let tag_trim = tag_raw.trim();
            let is_closing = tag_trim.starts_with('/');
            let tag_name = tag_trim
                .trim_start_matches('/')
                .split(|c: char| c.is_whitespace() || c == '/')
                .next()
                .unwrap_or("")
                .to_ascii_lowercase();

            // Skip entire ignored blocks
            if !is_closing
                && matches!(
                    tag_name.as_str(),
                    "script" | "style" | "noscript" | "svg" | "template" | "iframe"
                )
            {
                let close_pat = format!("</{tag_name}");
                let rest_lower = source[i + rel_end + 1..].to_ascii_lowercase();
                if let Some(close_pos) = rest_lower.find(&close_pat) {
                    let after_close = i + rel_end + 1 + close_pos;
                    if let Some(gt) = source[after_close..].find('>') {
                        i = after_close + gt + 1;
                        continue;
                    }
                }
                i += rel_end + 1;
                continue;
            }

            // Preserve clean structural breaks
            if matches!(
                tag_name.as_str(),
                "p" | "div"
                    | "section"
                    | "article"
                    | "header"
                    | "footer"
                    | "br"
                    | "hr"
                    | "li"
                    | "tr"
                    | "pre"
                    | "blockquote"
                    | "h1"
                    | "h2"
                    | "h3"
                    | "h4"
                    | "h5"
                    | "h6"
            ) {
                if !is_closing && matches!(tag_name.as_str(), "h1" | "h2" | "h3" | "h4") {
                    out.push_str("\n\n## ");
                } else if !is_closing && tag_name == "li" {
                    out.push_str("\n- ");
                } else if tag_name == "pre" {
                    out.push_str("\n```\n");
                } else {
                    out.push('\n');
                }
            }

            i += rel_end + 1;
        } else {
            let next_lt = source[i..].find('<').map(|p| i + p).unwrap_or(len);
            let chunk = &source[i..next_lt];
            out.push_str(&decode_entities(chunk));
            i = next_lt;
        }
    }

    // Normalize whitespace & blank lines
    let mut cleaned_lines = Vec::new();
    let mut empty_streak = 0;
    let mut in_fence = false;

    for line in out.lines() {
        let trimmed = line.trim();
        if trimmed == "```" {
            in_fence = !in_fence;
            cleaned_lines.push("```".to_string());
            empty_streak = 0;
            continue;
        }
        if in_fence {
            cleaned_lines.push(line.trim_end().to_string());
            empty_streak = 0;
            continue;
        }
        if trimmed.is_empty() {
            empty_streak += 1;
            if empty_streak <= 1 && !cleaned_lines.is_empty() {
                cleaned_lines.push(String::new());
            }
        } else {
            empty_streak = 0;
            cleaned_lines.push(collapse_inline_whitespace(trimmed));
        }
    }

    (title, cleaned_lines.join("\n").trim().to_string())
}

fn extract_tag_inner(html: &str, tag: &str) -> Option<String> {
    let lower = html.to_ascii_lowercase();
    let open_pat = format!("<{tag}");
    let close_pat = format!("</{tag}>");
    let start_pos = lower.find(&open_pat)?;
    let after_tag_open = lower[start_pos..].find('>')? + start_pos + 1;
    let end_pos = lower[after_tag_open..].find(&close_pat)? + after_tag_open;
    Some(html[after_tag_open..end_pos].to_string())
}

fn collapse_inline_whitespace(s: &str) -> String {
    let mut res = String::with_capacity(s.len());
    let mut last_ws = false;
    for c in s.chars() {
        if c.is_whitespace() {
            if !last_ws {
                res.push(' ');
                last_ws = true;
            }
        } else {
            res.push(c);
            last_ws = false;
        }
    }
    res.trim().to_string()
}

fn decode_entities(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0;

    while i < len {
        if chars[i] == '&' {
            let mut semi = None;
            for j in (i + 1)..(i + 12).min(len) {
                if chars[j] == ';' {
                    semi = Some(j);
                    break;
                }
                if chars[j].is_whitespace() {
                    break;
                }
            }
            if let Some(end) = semi {
                let ent: String = chars[i + 1..end].iter().collect();
                let decoded = match ent.as_str() {
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" | "#39" | "#x27" => Some('\''),
                    "nbsp" => Some(' '),
                    _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                        u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                    }
                    _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                    _ => None,
                };
                if let Some(ch) = decoded {
                    out.push(ch);
                    i = end + 1;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_readable_text_and_strips_scripts() {
        let html = r#"<!doctype html>
<html>
<head>
  <title>Nginx Tuning &amp; Guide</title>
  <style>body { color: red; }</style>
</head>
<body>
  <main>
    <h1>Worker Connections</h1>
    <p>Set <code>worker_connections 1024;</code> in nginx.conf.</p>
    <pre>nginx -t &amp;&amp; systemctl reload nginx</pre>
    <script>alert("xss");</script>
  </main>
</body>
</html>"#;

        let (title, body) = html_to_readable_text(html);
        assert_eq!(title.as_deref(), Some("Nginx Tuning & Guide"));
        assert!(body.contains("Worker Connections"));
        assert!(body.contains("worker_connections 1024;"));
        assert!(body.contains("nginx -t && systemctl reload nginx"));
        assert!(!body.contains("alert("));
        assert!(!body.contains("color: red"));
    }

    #[test]
    fn blocks_metadata_and_llm_private_ssrf() {
        assert!(validate_url("http://169.254.169.254/latest/meta-data/", false).is_err());
        assert!(validate_url("http://metadata.google.internal/computeMetadata/v1/", false).is_err());
        assert!(validate_url("file:///etc/passwd", false).is_err());

        // LLM-initiated fetch blocks localhost / private IPs
        assert!(validate_url("http://127.0.0.1:8080/admin", true).is_err());
        assert!(validate_url("http://localhost:3000", true).is_err());
        assert!(validate_url("http://192.168.1.10/wiki", true).is_err());

        // Public HTTPS docs are allowed
        assert!(validate_url("https://cloud.google.com/run/docs/configuring/min-instances", true).is_ok());
    }
}
