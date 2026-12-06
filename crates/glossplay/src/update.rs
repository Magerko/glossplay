//! Tells the user when a newer release of Glossplay is out. The program does not replace
//! itself: Windows has the installer and Linux has `install.sh`, so this only says that a
//! new version exists.

use crate::paths;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const RELEASES: &str = "https://github.com/Magerko/glossplay/releases";
const CHECK_EVERY: Duration = Duration::from_secs(24 * 60 * 60);

/// The newest release found, for the link in Settings.
static AVAILABLE: Mutex<Option<String>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub version: String,
    /// False when the user has already been told about this version.
    pub announce: bool,
}

pub fn available() -> Option<String> {
    AVAILABLE.lock().ok()?.clone()
}

/// Asks GitHub for the latest release at most once a day. Offline or on any unexpected
/// answer it finds nothing and says nothing.
pub fn check() -> Option<Found> {
    let state: Value = std::fs::read_to_string(state_path())
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    let mut checked_at = state["checked_at"].as_u64().unwrap_or(0);
    let mut latest = state["latest"].as_str().unwrap_or("").to_owned();
    let notified = state["notified"].as_str().unwrap_or("");

    if now().saturating_sub(checked_at) >= CHECK_EVERY.as_secs() {
        // A failed request keeps the old time, so the next launch tries again.
        if let Ok(tag) = crate::ytdlp::latest_tag(RELEASES) {
            latest = tag.trim_start_matches('v').to_owned();
            checked_at = now();
        }
    }

    let found = newer(&latest, notified, env!("CARGO_PKG_VERSION"));
    let notified = match &found {
        Some(f) => &f.version,
        None => notified,
    };
    let _ = std::fs::write(
        state_path(),
        json!({ "checked_at": checked_at, "latest": latest, "notified": notified }).to_string(),
    );
    if let (Some(f), Ok(mut slot)) = (&found, AVAILABLE.lock()) {
        *slot = Some(f.version.clone());
    }
    found
}

/// `latest` if it is a higher version than `current`; `notified` is the last one announced.
fn newer(latest: &str, notified: &str, current: &str) -> Option<Found> {
    (parse(latest)? > parse(current)?).then(|| Found {
        version: latest.to_owned(),
        announce: latest != notified,
    })
}

/// `1.2.3` as numbers. A suffix such as `-rc1` or a missing part makes it not a version.
fn parse(version: &str) -> Option<(u64, u64, u64)> {
    let mut parts = version.split('.');
    let mut next = || -> Option<u64> { parts.next()?.parse().ok() };
    let version = (next()?, next()?, next()?);
    parts.next().is_none().then_some(version)
}

fn state_path() -> PathBuf {
    paths::data_dir().join("update.json")
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_by_number_not_by_text() {
        assert_eq!(parse("0.10.0"), Some((0, 10, 0)));
        assert!(parse("0.10.0") > parse("0.9.9"));
        assert!(parse("1.0.0") > parse("0.99.99"));
    }

    #[test]
    fn anything_that_is_not_three_numbers_is_not_a_version() {
        for bad in [
            "",
            "1.2",
            "1.2.3.4",
            "1.2.3-rc1",
            "v1.2.3",
            "latest",
            "1.2.x",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_a_higher_version_is_reported() {
        assert_eq!(newer("0.1.0", "", "0.1.0"), None);
        assert_eq!(newer("0.0.9", "", "0.1.0"), None);
        assert_eq!(newer("", "", "0.1.0"), None);
        assert_eq!(
            newer("0.2.0", "", "0.1.0").map(|f| f.version),
            Some("0.2.0".into())
        );
    }

    #[test]
    fn a_version_is_announced_once() {
        assert!(newer("0.2.0", "", "0.1.0").unwrap().announce);
        assert!(!newer("0.2.0", "0.2.0", "0.1.0").unwrap().announce);
        assert!(newer("0.3.0", "0.2.0", "0.1.0").unwrap().announce);
    }
}
