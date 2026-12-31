//! Periodic update check for `cangjie-analyzer` and the stop/replace/approve flow.

use std::time::{Duration, Instant};

use openidea_plugin::{Error, Event, LogLevel, NotificationAction, NotificationLevel, host};

use crate::installer;

const TIMER_ID: &str = "cangjie-analyzer-update";
const INITIAL_TIMER_ID: &str = "cangjie-analyzer-update-initial";
const INTERVAL_MS: u32 = 30 * 60 * 1000;
const INITIAL_DELAY_MS: u32 = 10 * 1000;
const UPDATE_COMMAND: &str = "hyjprprr.cangjie.update-analyzer";
const NOTIFIED_KEY: &str = "analyzer.update.notified";
const ANALYZER_SERVER: &str = "cangjie-analyzer";
/// Releases before `cangjie/version` existed report this version.
const LEGACY_VERSION: &str = "0.0.1";

pub fn arm_timer() {
    if let Err(e) = host::schedule(INITIAL_TIMER_ID, INITIAL_DELAY_MS) {
        host::log(LogLevel::Warn, &format!("cangjie analyzer update timer failed: {e}"));
    }
    arm_periodic();
}

fn arm_periodic() {
    if let Err(e) = host::schedule(TIMER_ID, INTERVAL_MS) {
        host::log(LogLevel::Warn, &format!("cangjie analyzer update timer failed: {e}"));
    }
}

/// Called for every event batch; handles timer ticks and re-arms the next one.
pub fn handle_events(events: &[Event]) {
    let fired = events.iter().any(|e| {
        matches!(e, Event::Timer(id) if id == TIMER_ID || id == INITIAL_TIMER_ID)
    });
    if !fired {
        return;
    }
    check_for_update();
    arm_periodic();
}

pub fn is_update_command(id: &str) -> bool {
    id == UPDATE_COMMAND
}

pub fn run_update_command() -> Result<Option<String>, Error> {
    host::log(LogLevel::Info, "cangjie analyzer update command started");
    match update_latest() {
        Ok(msg) => {
            host::log(LogLevel::Info, &format!("cangjie analyzer updated: {msg}"));
            let _ = host::open_permissions();
            host::notify_with_actions(
                NotificationLevel::Info,
                "Cangjie Analyzer updated",
                &format!("{msg} Approve `process:cangjie-analyzer` in the permissions page that just opened to activate the new version."),
                &[
                    NotificationAction::new("Approve Analyzer", installer::APPROVE_COMMAND),
                    NotificationAction::new("Release Page", installer::RELEASE_PAGE_COMMAND),
                ],
            )
            .ok();
            Ok(Some(msg))
        }
        Err(msg) => {
            host::notify_with_actions(
                NotificationLevel::Error,
                "Cangjie Analyzer update failed",
                &msg,
                &[NotificationAction::new("Release Page", installer::RELEASE_PAGE_COMMAND)],
            )
            .ok();
            host::log(LogLevel::Warn, &format!("cangjie analyzer update failed: {msg}"));
            Err(Error::Failed(msg))
        }
    }
}

/// Fetches the latest release and prompts when a running analyzer is older.
/// Network errors are logged and otherwise ignored.
pub fn check_for_update() {
    // A task extends the call budget beyond the default 5 s, so a slow GitHub
    // request is logged instead of timing out and crashing the plugin.
    let task = host::begin_task("Checking Cangjie Analyzer updates", true);
    let Some(current) = running_analyzer_version() else { return };
    let latest = match installer::fetch_latest_tag(Some(&task)) {
        Ok(tag) => tag,
        Err(e) => {
            host::log(LogLevel::Warn, &format!("cangjie analyzer update check failed: {e}"));
            return;
        }
    };
    if !is_newer(&latest, &current) {
        return;
    }
    if let Ok(Some(prev)) = host::storage::get(NOTIFIED_KEY) {
        if prev == latest {
            return;
        }
    }
    let _ = host::storage::set(NOTIFIED_KEY, &latest);
    let body = format!(
        "cangjie-analyzer {latest} is available (installed {current}). Update it now? The running analyzer will be stopped and replaced; approve it again in the permissions page afterwards."
    );
    if let Err(e) = host::notify_with_actions(
        NotificationLevel::Info,
        "Cangjie Analyzer update available",
        &body,
        &[
            NotificationAction::new("Update", UPDATE_COMMAND),
            NotificationAction::new("Release Page", installer::RELEASE_PAGE_COMMAND),
        ],
    ) {
        host::log(LogLevel::Warn, &format!("cangjie analyzer update prompt failed: {e}"));
    }
}

/// Version reported by a running `cangjie-analyzer` for any open project.
fn running_analyzer_version() -> Option<String> {
    let projects = match host::projects() {
        Ok(projects) => projects,
        Err(e) => {
            host::log(LogLevel::Debug, &format!("cangjie analyzer update check skipped: {e}"));
            return None;
        }
    };
    let mut legacy_running = false;
    for project in projects {
        match project.language_server_request(ANALYZER_SERVER, "cangjie/version", None) {
            Ok(raw) => {
                if let Ok(version) = serde_json::from_str::<String>(&raw) {
                    return Some(version);
                }
                let version = raw.trim().trim_matches('"');
                if !version.is_empty() {
                    return Some(version.into());
                }
            }
            Err(Error::NotFound(_)) => {}
            Err(Error::Denied(cap)) => {
                host::log(LogLevel::Warn, &format!("cangjie analyzer update check skipped: denied {cap}"));
                return None;
            }
            Err(Error::Failed(msg)) if is_method_not_found(&msg) => legacy_running = true,
            Err(e) => host::log(LogLevel::Debug, &format!("cangjie analyzer version query failed: {e}")),
        }
    }
    legacy_running.then(|| LEGACY_VERSION.to_owned())
}

fn is_method_not_found(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("method not found") || lower.contains("-32601")
}

/// Asks each running analyzer to exit, so its executable is no longer locked.
/// Returns true when an old analyzer without `cangjie/stop` is still running.
fn stop_running_analyzers() -> bool {
    let projects = match host::projects() {
        Ok(projects) => projects,
        Err(e) => {
            host::log(LogLevel::Warn, &format!("cangjie analyzer stop skipped: {e}"));
            return false;
        }
    };
    let mut legacy = false;
    for project in projects {
        match project.language_server_request(ANALYZER_SERVER, "cangjie/stop", None) {
            Ok(_) => host::log(LogLevel::Info, "cangjie analyzer stop requested"),
            Err(Error::NotFound(_)) => {}
            Err(Error::Failed(msg)) if is_method_not_found(&msg) => {
                legacy = true;
                host::log(LogLevel::Warn, "cangjie analyzer does not support cangjie/stop; replacing directly");
            }
            Err(e) => host::log(LogLevel::Warn, &format!("cangjie analyzer stop failed: {e}")),
        }
    }
    legacy
}

fn update_latest() -> Result<String, String> {
    let dir = host::fs::plugin_dir().map_err(|e| format!("plugin directory unavailable: {e}"))?;
    let os = installer::host_os_from_path(&dir);
    let task = host::begin_task("Updating Cangjie Analyzer", true);
    host::log(LogLevel::Info, "cangjie analyzer update: fetching and downloading latest release");
    let (tag, suffix, exe) = installer::prepare_latest(os, &task)?;
    host::log(LogLevel::Info, &format!("cangjie analyzer update: downloaded {tag:?} ({suffix})"));
    let target = installer::install_path(os);
    task.report(75, Some(100), Some("Stopping analyzer…"));
    let legacy = stop_running_analyzers();
    host::log(LogLevel::Info, &format!("cangjie analyzer update: stopped (legacy={legacy})"));
    task.report(80, Some(100), Some("Replacing analyzer…"));
    write_when_unlocked(&target, &exe, &task).map_err(|e| {
        if legacy {
            format!("{e}. The running analyzer predates remote stop; stop cangjie-analyzer in the language server status menu (or close the project) and run Cangjie: Update Analyzer again.")
        } else {
            e
        }
    })?;
    task.report(100, Some(100), Some("Done"));
    let version = tag.as_deref().unwrap_or("latest");
    Ok(format!("Installed cangjie-analyzer {version} ({suffix}) at {target}."))
}

/// The stopped analyzer may hold its executable for a brief moment; retry the
/// atomic write until the process exits (or fail after a few seconds).
fn write_when_unlocked(target: &str, exe: &[u8], task: &host::Task) -> Result<(), String> {
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match host::fs::write_bytes(target, exe) {
            Ok(()) => return Ok(()),
            Err(e) => {
                if Instant::now() >= deadline {
                    return Err(format!("cannot write {target}: {e}"));
                }
                task.report(85, Some(100), Some("Waiting for analyzer to exit…"));
                let pause = Instant::now() + Duration::from_millis(20);
                while Instant::now() < pause {
                    std::hint::spin_loop();
                }
            }
        }
    }
}

pub fn parse_version(raw: &str) -> Option<Vec<u64>> {
    let trimmed = raw.trim().trim_start_matches(['v', 'V']);
    let core = trimmed.split(['-', '+']).next()?;
    if core.is_empty() {
        return None;
    }
    let mut parts = Vec::new();
    for segment in core.split('.') {
        let digits: String = segment.chars().take_while(|c| c.is_ascii_digit()).collect();
        if digits.is_empty() {
            return None;
        }
        parts.push(digits.parse().ok()?);
    }
    Some(parts)
}

/// True when `latest` is a strictly newer release version than `current`.
pub fn is_newer(latest: &str, current: &str) -> bool {
    let (Some(latest), Some(current)) = (parse_version(latest), parse_version(current)) else {
        return false;
    };
    let len = latest.len().max(current.len());
    for i in 0..len {
        let l = latest.get(i).copied().unwrap_or(0);
        let c = current.get(i).copied().unwrap_or(0);
        if l != c {
            return l > c;
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compares_release_tags() {
        assert!(is_newer("v0.0.3", "0.0.2"));
        assert!(is_newer("v0.1.0", "v0.0.9"));
        assert!(is_newer("0.0.10", "0.0.9"));
        assert!(!is_newer("v0.0.2", "0.0.2"));
        assert!(!is_newer("v0.0.1", "0.0.2"));
        assert!(!is_newer("not-a-tag", "0.0.2"));
    }

    #[test]
    fn parses_versions() {
        assert_eq!(parse_version("v0.0.2"), Some(vec![0, 0, 2]));
        assert_eq!(parse_version("1.2.3-beta.1"), Some(vec![1, 2, 3]));
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("v"), None);
    }
}
