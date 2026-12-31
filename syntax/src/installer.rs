//! Startup detection and GitHub-release installer for `cangjie-analyzer`.
//!
//! OpenIDEA only shows its native "Install" button for servers in the IDE's
//! compiled-in tool registry. This plugin therefore detects the analyzer on
//! startup, prompts with an Install action when it is missing, and downloads
//! the matching single-binary `.gz` release into `~/.cargo/bin` (a directory
//! already on PATH).

use flate2::read::GzDecoder;
use openidea_plugin::{
    FileKind, HttpRequest, LogLevel, NotificationAction, NotificationLevel,
    host,
};
use sha2::{Digest, Sha256};
use std::io::Read;

const REPO: &str = "hyjprprr/cangjie-analyzer";
pub(crate) const RELEASES_URL: &str = "https://github.com/hyjprprr/cangjie-analyzer/releases/latest";
pub(crate) const API_URL: &str = "https://api.github.com/repos/hyjprprr/cangjie-analyzer/releases/latest";
const INSTALL_COMMAND: &str = "hyjprprr.cangjie.install-analyzer";
pub(crate) const RELEASE_PAGE_COMMAND: &str = "hyjprprr.cangjie.open-release-page";
pub(crate) const APPROVE_COMMAND: &str = "hyjprprr.cangjie.open-analyzer-permissions";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HostOs {
    Windows,
    Mac,
    Linux,
}

/// The wasm component has no host platform API; the plugin's own data directory
/// reveals the OS (Windows drive/backslash, macOS `/Users/`, Linux otherwise).
pub fn host_os_from_path(path: &str) -> HostOs {
    if path.contains('\\') || path.as_bytes().get(1) == Some(&b':') {
        HostOs::Windows
    } else if path.starts_with("/Users/") {
        HostOs::Mac
    } else {
        HostOs::Linux
    }
}

/// Candidate asset suffixes, most likely first. The executable header is
/// checked after decompression, so a wrong first guess falls through safely.
pub fn asset_candidates(os: HostOs) -> &'static [&'static str] {
    match os {
        HostOs::Windows => &["windows-x86_64", "windows-aarch64"],
        HostOs::Mac => &["macos-aarch64", "macos-x86_64"],
        HostOs::Linux => &["linux-x86_64", "linux-aarch64"],
    }
}

pub fn exe_name(os: HostOs) -> &'static str {
    match os {
        HostOs::Windows => "cangjie-analyzer.exe",
        HostOs::Mac | HostOs::Linux => "cangjie-analyzer",
    }
}

pub fn install_path(os: HostOs) -> String {
    format!("~/.cargo/bin/{}", exe_name(os))
}

/// Paths checked for an existing analyzer before prompting.
pub fn detect_paths(os: HostOs) -> Vec<String> {
    let mut paths = vec![install_path(os)];
    if let Ok(entries) = host::fs::read_dir("~/.cangjie-sdk") {
        for entry in entries {
            if entry.kind != FileKind::Directory {
                continue;
            }
            paths.push(format!(
                "~/.cangjie-sdk/{}/cangjie/build-tools/tools/bin/{}",
                entry.name,
                exe_name(os)
            ));
        }
    }
    paths
}

pub fn analyzer_detected(os: HostOs) -> bool {
    detect_paths(os).iter().any(|p| matches!(host::fs::stat(p), Ok(s) if s.kind == FileKind::File))
}

/// Called from `activate` on `on-startup-finished` (every IDE launch), so a
/// missing analyzer is reported again on each open until it is installed.
pub fn prompt_if_missing() {
    let Ok(dir) = host::fs::plugin_dir() else { return };
    let os = host_os_from_path(&dir);
    if analyzer_detected(os) {
        return;
    }
    let body = format!(
        "Cangjie code insight needs cangjie-analyzer. Download the latest release from GitHub into {}?",
        install_path(os)
    );
    if let Err(e) = host::notify_with_actions(
        NotificationLevel::Warning,
        "Cangjie Analyzer is not installed",
        &body,
        &[
            NotificationAction::new("Install", INSTALL_COMMAND),
            NotificationAction::new("Release Page", RELEASE_PAGE_COMMAND),
        ],
    ) {
        host::log(LogLevel::Warn, &format!("cangjie install prompt failed: {e}"));
    }
}

pub fn is_install_command(id: &str) -> bool {
    id == INSTALL_COMMAND || id == RELEASE_PAGE_COMMAND || id == APPROVE_COMMAND
}

pub fn run_install_command(id: &str) -> Result<Option<String>, openidea_plugin::Error> {
    if id == RELEASE_PAGE_COMMAND {
        host::open_url(RELEASES_URL)?;
        return Ok(None);
    }
    if id == APPROVE_COMMAND {
        host::open_permissions()?;
        return Ok(None);
    }
    if id != INSTALL_COMMAND {
        return Err(openidea_plugin::Error::NotFound(id.into()));
    }
    match install_latest() {
        Ok(msg) => {
            // The IDE pins an approved binary only when the user selects it;
            // jump straight to this plugin's permissions so the download can
            // actually take over as the active Cangjie language server.
            let _ = host::open_permissions();
            host::notify_with_actions(
                NotificationLevel::Info,
                "Cangjie Analyzer installed",
                &msg,
                &[
                    NotificationAction::new("Approve Analyzer", APPROVE_COMMAND),
                    NotificationAction::new("Release Page", RELEASE_PAGE_COMMAND),
                ],
            )
            .ok();
            Ok(Some(msg))
        }
        Err(msg) => {
            host::notify_with_actions(
                NotificationLevel::Error,
                "Cangjie Analyzer installation failed",
                &msg,
                &[NotificationAction::new("Release Page", RELEASE_PAGE_COMMAND)],
            )
            .ok();
            host::log(LogLevel::Warn, &format!("cangjie analyzer install failed: {msg}"));
            Err(openidea_plugin::Error::Failed(msg))
        }
    }
}

fn get_bytes(url: &str, accept: &str, task: Option<&host::Task>) -> Result<Vec<u8>, String> {
    if let Some(task) = task {
        task.report(0, None, Some(&format!("Fetching {url}")));
    }
    let req = HttpRequest::get(url)
        .header("Accept", accept)
        .header("User-Agent", "openidea-cangjie-plugin");
    let resp = host::fetch(&req).map_err(|e| format!("request failed ({url}): {e}"))?;
    if resp.status != 200 {
        return Err(format!("{url} returned HTTP {}", resp.status));
    }
    Ok(resp.body)
}

struct Release {
    metadata: String,
    names: Vec<String>,
    tag: Option<String>,
}

fn fetch_release(task: Option<&host::Task>) -> Result<Release, String> {
    match get_bytes(API_URL, "application/vnd.github+json", task) {
        Ok(body) => {
            let json = String::from_utf8_lossy(&body).into_owned();
            let names = match parse_release_assets(&json) {
                Ok(names) => names,
                Err(_) => extract_asset_names_from_html(&json),
            };
            let tag = parse_release_tag(&json);
            Ok(Release { metadata: json, names, tag })
        }
        Err(api_err) => {
            // Anonymous GitHub API is rate-limited; the releases page HTML still
            // lists the downloadable assets via the expanded_assets endpoint.
            let html = get_bytes(RELEASES_URL, "text/html", task).map_err(|e| format!("{api_err}; {e}"))?;
            let page = String::from_utf8_lossy(&html);
            let tag = latest_release_tag(&page).ok_or_else(|| format!("no published release at {RELEASES_URL}"))?;
            let expanded = get_bytes(
                &format!("https://github.com/{REPO}/releases/expanded_assets/{tag}"),
                "text/html",
                task,
            )?;
            let list = String::from_utf8_lossy(&expanded).into_owned();
            let names = extract_asset_names_from_html(&list);
            Ok(Release { metadata: list, names, tag: Some(tag) })
        }
    }
}

fn parse_release_tag(json: &str) -> Option<String> {
    serde_json::from_str::<serde_json::Value>(json)
        .ok()
        .and_then(|v| v.get("tag_name").and_then(|t| t.as_str()).map(str::to_owned))
}

/// Latest published release tag, or the fetch/parse error (for the periodic update check).
pub(crate) fn fetch_latest_tag(task: Option<&host::Task>) -> Result<String, String> {
    fetch_release(task)?.tag.ok_or_else(|| format!("no release tag at {RELEASES_URL}"))
}

/// Download and verify the newest analyzer for `os` without touching the installed copy.
pub(crate) fn prepare_latest(os: HostOs, task: &host::Task) -> Result<(Option<String>, String, Vec<u8>), String> {
    let release = fetch_release(Some(task))?;
    let tag = release.tag.clone();
    for suffix in asset_candidates(os) {
        let asset = format!("cangjie-analyzer-{suffix}.gz");
        if !release.names.iter().any(|n| n == &asset) {
            continue;
        }
        task.report(20, Some(100), Some(&format!("Downloading {asset}")));
        // Prefer the API asset endpoint (redirects straight to the CDN); the
        // github.com/releases/download route can hang behind some proxies.
        let gz = get_bytes(&asset_url(&release.metadata, &asset), "application/octet-stream", Some(task))?;
        let expected = get_bytes(
            &asset_url(&release.metadata, &format!("{asset}.sha256")),
            "application/octet-stream",
            Some(task),
        )?;
        let expected = String::from_utf8_lossy(&expected);
        let expected = expected.split_whitespace().next().unwrap_or("");
        if !verify_sha256(&gz, expected) {
            return Err(format!("checksum mismatch for {asset}"));
        }
        task.report(70, Some(100), Some("Extracting…"));
        let exe = gunzip(&gz).map_err(|e| format!("cannot decompress {asset}: {e}"))?;
        if !valid_executable(&exe, suffix) {
            host::log(LogLevel::Warn, &format!("{asset} does not match {suffix} executable header"));
            continue;
        }
        return Ok((tag, suffix.to_string(), exe));
    }
    Err(format!("no compatible release asset found at {RELEASES_URL}"))
}

/// The API asset URL streams the binary after a redirect straight to the CDN;
/// HTML fallback uses the public `releases/latest/download/<name>` route.
pub fn asset_url(metadata: &str, name: &str) -> String {
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(metadata) {
        let id = v
            .get("assets")
            .and_then(|a| a.as_array())
            .and_then(|assets| assets.iter().find(|a| a.get("name").and_then(|n| n.as_str()) == Some(name)))
            .and_then(|a| a.get("id"))
            .and_then(|id| id.as_u64());
        if let Some(id) = id {
            return format!("https://api.github.com/repos/{REPO}/releases/assets/{id}");
        }
    }
    format!("{RELEASES_URL}/download/{name}")
}

fn install_latest() -> Result<String, String> {
    let dir = host::fs::plugin_dir().map_err(|e| format!("plugin directory unavailable: {e}"))?;
    let os = host_os_from_path(&dir);
    let task = host::begin_task("Installing Cangjie Analyzer", true);
    let (_, suffix, exe) = prepare_latest(os, &task)?;
    let target = install_path(os);
    task.report(85, Some(100), Some("Installing…"));
    host::fs::write_bytes(&target, &exe).map_err(|e| format!("cannot write {target}: {e}"))?;
    task.report(100, Some(100), Some("Done"));
    Ok(format!(
        "Installed cangjie-analyzer ({suffix}) at {target}. Approve `process:cangjie-analyzer` in the permissions page that just opened to activate it as the Cangjie language server."
    ))
}

/// Tag of the release shown by GitHub's `releases/latest` page. The page carries
/// route templates such as `/releases/tag/*name` before the real tag link, so
/// candidates with template characters are skipped.
pub fn latest_release_tag(page: &str) -> Option<String> {
    let needle = "/releases/tag/";
    let mut rest = page;
    while let Some(i) = rest.find(needle) {
        let after = &rest[i + needle.len()..];
        let end = after
            .find(|c: char| c.is_whitespace() || matches!(c, '"' | '\'' | '<' | '>' | '?' | '#' | '&' | '\\' | ',' | ')'))
            .unwrap_or(after.len());
        let tag = &after[..end];
        if !tag.is_empty() && !tag.contains(['*', '{', '}', '$', ':']) {
            return Some(tag.to_owned());
        }
        rest = &after[end..];
    }
    None
}

/// Asset names from the GitHub releases API JSON (`assets[].name`).
pub fn parse_release_assets(json: &str) -> Result<Vec<String>, String> {
    let v: serde_json::Value = serde_json::from_str(json).map_err(|e| e.to_string())?;
    let assets = v.get("assets").and_then(|a| a.as_array()).ok_or("missing assets")?;
    Ok(assets
        .iter()
        .filter_map(|a| a.get("name").and_then(|n| n.as_str()).map(str::to_owned))
        .collect())
}

/// Asset names from GitHub's `releases/expanded_assets/<tag>` HTML.
pub fn extract_asset_names_from_html(html: &str) -> Vec<String> {
    let prefix = "/releases/download/";
    let mut out = Vec::new();
    let mut rest = html;
    while let Some(i) = rest.find(prefix) {
        let tail = &rest[i + prefix.len()..];
        let Some(end) = tail.find('"') else { break };
        let path = &tail[..end];
        let name = path.rsplit('/').next().unwrap_or("");
        if !name.is_empty() {
            out.push(name.to_string());
        }
        rest = &tail[end..];
    }
    out
}

pub fn verify_sha256(bytes: &[u8], expected_hex: &str) -> bool {
    let actual = format!("{:x}", Sha256::digest(bytes));
    actual.eq_ignore_ascii_case(expected_hex.trim())
}

pub fn gunzip(bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    GzDecoder::new(bytes).read_to_end(&mut out).map_err(|e| e.to_string())?;
    Ok(out)
}

/// Guards against installing a mislabelled or corrupted archive.
pub fn valid_executable(bytes: &[u8], suffix: &str) -> bool {
    match suffix {
        "windows-x86_64" | "windows-aarch64" => {
            let Some(pe) = pe_offset(bytes) else { return false };
            let machine = u16::from_le_bytes([bytes[pe + 4], bytes[pe + 5]]);
            machine == if suffix == "windows-x86_64" { 0x8664 } else { 0xAA64 }
        }
        "linux-x86_64" | "linux-aarch64" => {
            bytes.len() > 20 && bytes.starts_with(b"\x7fELF") && bytes[4] == 2 && {
                let machine = u16::from_le_bytes([bytes[18], bytes[19]]);
                machine == if suffix == "linux-x86_64" { 0x3E } else { 0xB7 }
            }
        }
        "macos-x86_64" | "macos-aarch64" => {
            bytes.len() > 8 && {
                let magic = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
                let cputype = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
                magic == 0xFEED_FACF
                    && cputype == if suffix == "macos-x86_64" { 0x0100_0007 } else { 0x0100_000C }
            }
        }
        _ => false,
    }
}

fn pe_offset(bytes: &[u8]) -> Option<usize> {
    if bytes.len() < 0x40 || &bytes[..2] != b"MZ" {
        return None;
    }
    let off = u32::from_le_bytes([bytes[0x3C], bytes[0x3D], bytes[0x3E], bytes[0x3F]]) as usize;
    (off + 6 < bytes.len() && &bytes[off..off + 4] == b"PE\0\0").then_some(off)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    #[test]
    fn os_from_plugin_dir() {
        assert_eq!(host_os_from_path(r"C:\Users\me\AppData\Roaming\ai.l0ng.openidea\plugins\.data\hyjprprr.cangjie-language-support\files"), HostOs::Windows);
        assert_eq!(host_os_from_path("/Users/me/Library/Application Support/ai.l0ng.openidea/plugins/.data/reddy.cangjie/files"), HostOs::Mac);
        assert_eq!(host_os_from_path("/home/me/.local/share/ai.l0ng.openidea/plugins/.data/reddy.cangjie/files"), HostOs::Linux);
    }

    #[test]
    fn parses_api_and_html_assets() {
        let json = r#"{"tag_name":"v0.1.0","assets":[{"name":"cangjie-analyzer-windows-x86_64.gz"},{"name":"cangjie-analyzer-windows-x86_64.gz.sha256"}]}"#;
        assert_eq!(
            parse_release_assets(json).unwrap(),
            vec!["cangjie-analyzer-windows-x86_64.gz", "cangjie-analyzer-windows-x86_64.gz.sha256"]
        );
        let html = r#"<a href="/hyjprprr/cangjie-analyzer/releases/download/v0.1.0/cangjie-analyzer-linux-x86_64.gz">x</a>"#;
        assert_eq!(extract_asset_names_from_html(html), vec!["cangjie-analyzer-linux-x86_64.gz"]);
    }

    #[test]
    fn extracts_latest_tag_past_route_templates() {
        let page = r#"<meta name="route-pattern" content="/:user_id/:repository/releases/tag/*name">
            <meta property="og:url" content="/hyjprprr/cangjie-analyzer/releases/tag/v0.0.1" />"#;
        assert_eq!(latest_release_tag(page), Some("v0.0.1".into()));
        assert_eq!(latest_release_tag(r#"<a href="/releases/tag/*name">x</a>"#), None);
        assert_eq!(latest_release_tag("<html></html>"), None);
    }

    #[test]
    fn prefers_api_asset_url() {
        let json = r#"{"assets":[{"id":925102716,"name":"cangjie-analyzer-windows-x86_64.gz"}]}"#;
        assert_eq!(
            asset_url(json, "cangjie-analyzer-windows-x86_64.gz"),
            "https://api.github.com/repos/hyjprprr/cangjie-analyzer/releases/assets/925102716"
        );
        assert_eq!(
            asset_url("<html/>", "cangjie-analyzer-windows-x86_64.gz"),
            "https://github.com/hyjprprr/cangjie-analyzer/releases/latest/download/cangjie-analyzer-windows-x86_64.gz"
        );
    }

    #[test]
    fn checks_executable_headers() {
        let mut pe = vec![0u8; 0x100];
        pe[..2].copy_from_slice(b"MZ");
        pe[0x3C..0x40].copy_from_slice(&0x80u32.to_le_bytes());
        pe[0x80..0x84].copy_from_slice(b"PE\0\0");
        pe[0x84..0x86].copy_from_slice(&0x8664u16.to_le_bytes());
        assert!(valid_executable(&pe, "windows-x86_64"));
        assert!(!valid_executable(&pe, "windows-aarch64"));

        let mut elf = vec![0u8; 32];
        elf[..4].copy_from_slice(b"\x7fELF");
        elf[4] = 2;
        elf[18..20].copy_from_slice(&0xB7u16.to_le_bytes());
        assert!(valid_executable(&elf, "linux-aarch64"));
        assert!(!valid_executable(&elf, "linux-x86_64"));
    }

    #[test]
    fn verifies_sha256_and_gunzip() {
        let data = b"hello cangjie";
        let hash = format!("{:x}", Sha256::digest(data));
        assert!(verify_sha256(data, &hash));
        assert!(!verify_sha256(data, "deadbeef"));
        let mut enc = Vec::new();
        flate2::write::GzEncoder::new(&mut enc, flate2::Compression::default())
            .write_all(data)
            .unwrap();
        assert_eq!(gunzip(&enc).unwrap(), data);
    }
}
