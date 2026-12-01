//! Update check: asks GitHub once a day whether a newer release exists and
//! peeks once per new version. Clicking the peek opens the release page; the
//! notch never downloads or runs anything itself.
//!
//! No polling: the next check is a single `next_tick` deadline (first one
//! shortly after start, then every 24 hours, sooner after a failure). The
//! last check time and the last version shown are kept in `update.json`, so
//! restarts neither re-check early nor peek the same version again.

use std::any::Any;
use std::sync::atomic::AtomicBool;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use super::{Cx, Indicator, Module, ModuleId, Peek, SystemEvent};
use crate::gfx::Icon;
use crate::log;
use crate::sys::http::{self, Timeouts};
use crate::util::{app_dir, palette};

const ID: ModuleId = "updates";
const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// First check after start: gives the network time to come up after an
/// autostart at sign-in.
const FIRST_DELAY: Duration = Duration::from_secs(45);
const INTERVAL: Duration = Duration::from_secs(24 * 3600);
/// Retry after a failed check (offline, rate limit...), without a peek.
const RETRY: Duration = Duration::from_secs(2 * 3600);
/// Release notes can be long; a cut-off body would not parse.
const MAX_BODY: usize = 1024 * 1024;

/// A newer release, shared with the tray menu.
static AVAILABLE: Mutex<Option<Release>> = Mutex::new(None);

#[derive(Clone, Debug, PartialEq)]
pub struct Release {
    pub version: String,
    pub url: String,
}

/// The newer release found by the last check, if any (for the tray menu).
pub fn available() -> Option<Release> {
    AVAILABLE.lock().ok().and_then(|a| a.clone())
}

fn set_available(r: Option<Release>) {
    if let Ok(mut a) = AVAILABLE.lock() {
        *a = r;
    }
}

/// `https://api.github.com/repos/<owner>/<repo>/releases/latest`, from the
/// crate's repository URL so forks check their own releases.
fn api_url() -> Option<String> {
    let repo = env!("CARGO_PKG_REPOSITORY").trim_end_matches('/').trim_end_matches(".git");
    let path = repo.strip_prefix("https://github.com/")?;
    (path.split('/').count() == 2).then(|| format!("https://api.github.com/repos/{path}/releases/latest"))
}

/// `major.minor.patch` plus whether it is a pre-release (`-beta.1`).
/// A leading `v` and build metadata (`+abc`) are ignored; missing parts are 0.
fn parse_version(s: &str) -> Option<(u64, u64, u64, bool)> {
    let s = s.trim();
    let s = s.strip_prefix(['v', 'V']).unwrap_or(s);
    let s = s.split('+').next()?;
    let (core, pre) = match s.split_once('-') {
        Some((c, p)) => (c, !p.is_empty()),
        None => (s, false),
    };
    let mut parts = core.split('.');
    let mut next = |required: bool| -> Option<u64> {
        match parts.next() {
            Some(p) => p.parse().ok(),
            None if required => None,
            None => Some(0),
        }
    };
    let v = (next(true)?, next(false)?, next(false)?, pre);
    parts.next().is_none().then_some(v)
}

/// Whether `latest` is a newer version than `current`.
fn is_newer(latest: &str, current: &str) -> bool {
    match (parse_version(latest), parse_version(current)) {
        (Some((a1, a2, a3, a_pre)), Some((b1, b2, b3, b_pre))) => {
            // at equal numbers the release beats its own pre-releases
            ((a1, a2, a3), !a_pre) > ((b1, b2, b3), !b_pre)
        }
        _ => false,
    }
}

#[derive(Deserialize)]
struct ApiRelease {
    tag_name: String,
    html_url: String,
    #[serde(default)]
    draft: bool,
    #[serde(default)]
    prerelease: bool,
}

/// Parse a `releases/latest` response. `Ok(None)` = nothing usable to offer.
fn parse_release(body: &[u8]) -> Result<Option<Release>, String> {
    let r: ApiRelease = serde_json::from_slice(body).map_err(|e| format!("unexpected answer from GitHub ({e})"))?;
    if r.draft || r.prerelease {
        return Ok(None);
    }
    let version = r.tag_name.trim().trim_start_matches(['v', 'V']).to_string();
    // the URL is handed to the shell: only ever open a GitHub page
    if parse_version(&version).is_none() || !r.html_url.starts_with("https://github.com/") {
        return Ok(None);
    }
    Ok(Some(Release { version, url: r.html_url }))
}

/// Blocking: ask GitHub for the latest release.
fn fetch_latest() -> Result<Option<Release>, String> {
    let url = api_url().ok_or("no GitHub repository to check")?;
    let headers = [
        ("Accept", "application/vnd.github+json".to_string()),
        ("X-GitHub-Api-Version", "2022-11-28".to_string()),
        ("User-Agent", format!("DynamicNotch/{CURRENT}")),
    ];
    let cancel = AtomicBool::new(false);
    let timeouts = Timeouts(10_000, 15_000, 15_000, 20_000);
    let (status, body) = http::fetch("GET", &url, &headers, &[], timeouts, MAX_BODY, &cancel)?;
    match status {
        200 => parse_release(&body),
        // no published release yet
        404 => Ok(None),
        403 | 429 => Err("GitHub rate limit reached, try again later".into()),
        s => Err(format!("GitHub answered with HTTP {s}")),
    }
}

enum UpdMsg {
    Checked(Result<Option<Release>, String>),
}

/// What is remembered across restarts (`%APPDATA%\DynamicNotch\update.json`).
#[derive(Default, Serialize, Deserialize)]
#[serde(default)]
struct Store {
    /// Unix seconds of the last successful check.
    last_check: u64,
    /// Latest release seen at that check.
    latest: Option<String>,
    url: Option<String>,
    /// Last version the user was shown a peek for.
    notified: Option<String>,
}

fn store_path() -> std::path::PathBuf {
    app_dir().join("update.json")
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

pub struct Updates {
    running: bool,
    store: Store,
    checking: bool,
    /// A manual check is running: report "up to date" and errors too.
    manual: bool,
    next_check: Option<Instant>,
    /// The available release still has to be shown in a peek.
    pending_peek: bool,
}

impl Updates {
    pub fn new() -> Self {
        Self {
            running: false,
            store: Store::default(),
            checking: false,
            manual: false,
            next_check: None,
            pending_peek: false,
        }
    }

    fn save(&self) {
        if let Ok(json) = serde_json::to_string_pretty(&self.store) {
            let _ = std::fs::write(store_path(), json);
        }
    }

    fn cached_release(&self) -> Option<Release> {
        let version = self.store.latest.clone()?;
        let url = self.store.url.clone()?;
        is_newer(&version, CURRENT).then_some(Release { version, url })
    }

    /// Time until the next scheduled check, from the wall clock (the
    /// monotonic clock may not count time spent asleep).
    fn wall_clock_due_in(&self) -> Duration {
        let since = unix_now().saturating_sub(self.store.last_check);
        INTERVAL.saturating_sub(Duration::from_secs(since))
    }

    fn check_now(&mut self, cx: &mut Cx) {
        if self.checking {
            return;
        }
        self.checking = true;
        self.next_check = None;
        let bus = cx.bus.clone();
        let spawned = std::thread::Builder::new().name("update-check".into()).spawn(move || {
            bus.to_module(ID, UpdMsg::Checked(fetch_latest()));
        });
        if spawned.is_err() {
            self.checking = false;
            self.next_check = Some(cx.now + RETRY);
        }
    }

    fn show_pending(&mut self, cx: &mut Cx) {
        if !self.pending_peek || !crate::app::peeks_shown() {
            return;
        }
        let Some(r) = available() else {
            self.pending_peek = false;
            return;
        };
        self.pending_peek = false;
        cx.fx.peek(
            Peek::new(
                Icon::Download,
                palette::BLUE,
                "Update available",
                format!("Dynamic Notch {} · click to see what's new", r.version),
            )
            .open(r.url.clone())
            .key("updates")
            .duration_ms(6000),
        );
        if self.store.notified.as_deref() != Some(r.version.as_str()) {
            self.store.notified = Some(r.version);
            self.save();
        }
    }

    fn on_checked(&mut self, result: Result<Option<Release>, String>, cx: &mut Cx) {
        self.checking = false;
        let manual = std::mem::take(&mut self.manual);
        match result {
            Ok(latest) => {
                self.store.last_check = unix_now();
                self.store.latest = latest.as_ref().map(|r| r.version.clone());
                self.store.url = latest.as_ref().map(|r| r.url.clone());
                self.save();
                self.next_check = Some(cx.now + INTERVAL);
                let newer = self.cached_release();
                log!("update check: latest {:?}, running {CURRENT}", self.store.latest);
                set_available(newer.clone());
                match newer {
                    Some(r) if manual || self.store.notified.as_deref() != Some(r.version.as_str()) => {
                        self.pending_peek = true;
                    }
                    Some(_) => {}
                    None if manual => cx.fx.peek(
                        Peek::new(
                            Icon::Check,
                            palette::GREEN,
                            "You're up to date",
                            format!("Dynamic Notch {CURRENT} is the latest version"),
                        )
                        .key("updates"),
                    ),
                    None => {}
                }
            }
            Err(e) => {
                log!("update check failed: {e}");
                self.next_check = Some(cx.now + RETRY);
                if manual {
                    cx.fx.peek(
                        Peek::new(Icon::Info, palette::ORANGE, "Couldn't check for updates", e)
                            .key("updates")
                            .duration_ms(4500),
                    );
                }
            }
        }
        cx.fx.redraw = true;
        self.show_pending(cx);
    }
}

impl Module for Updates {
    fn id(&self) -> ModuleId {
        ID
    }
    fn title(&self) -> &str {
        "Updates"
    }
    fn icon(&self) -> Icon {
        Icon::Download
    }

    fn start(&mut self, cx: &mut Cx) {
        self.running = true;
        self.store =
            std::fs::read_to_string(store_path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let cached = self.cached_release();
        self.pending_peek = cached.as_ref().is_some_and(|r| self.store.notified.as_deref() != Some(&r.version));
        set_available(cached);
        self.next_check = Some(cx.now + FIRST_DELAY.max(self.wall_clock_due_in()));
        self.show_pending(cx);
    }

    fn stop(&mut self) {
        self.running = false;
        // a result still in flight is dropped while stopped; don't wait for it
        self.checking = false;
        self.next_check = None;
        self.pending_peek = false;
        self.manual = false;
        set_available(None);
    }

    fn on_message(&mut self, msg: Box<dyn Any + Send>, cx: &mut Cx) {
        if !self.running {
            return;
        }
        if let Ok(m) = msg.downcast::<UpdMsg>() {
            match *m {
                UpdMsg::Checked(r) => self.on_checked(r, cx),
            }
        }
    }

    fn on_system(&mut self, ev: &SystemEvent, cx: &mut Cx) {
        match ev {
            SystemEvent::PeeksShown(true) => self.show_pending(cx),
            // after sleep the timer may be late; the wall clock knows better
            SystemEvent::Expanded(true)
                if !self.checking
                    && self.wall_clock_due_in().is_zero()
                    && self.next_check.is_some_and(|t| t > cx.now + FIRST_DELAY) =>
            {
                self.next_check = Some(cx.now + FIRST_DELAY);
            }
            SystemEvent::Command { verb, .. } if matches!(verb.as_str(), "update" | "updates" | "check-update") => {
                self.manual = true;
                if !self.checking {
                    self.check_now(cx);
                }
            }
            _ => {}
        }
    }

    fn next_tick(&self) -> Option<Instant> {
        self.next_check
    }

    fn on_tick(&mut self, cx: &mut Cx) {
        if self.next_check.is_some_and(|t| t <= cx.now) {
            // never leave a past deadline armed, or the wake timer would spin
            self.next_check = None;
            self.check_now(cx);
        }
    }

    fn indicators(&self, out: &mut Vec<Indicator>) {
        if let Some(r) = available() {
            out.push(Indicator {
                color: palette::BLUE,
                icon: Some(Icon::Download),
                label: Some(format!("Update {}", r.version)),
                battery: None,
                dot: false,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_numerically() {
        assert!(is_newer("0.10.0", "0.9.9"));
        assert!(is_newer("v0.2.1", "0.2.0"));
        assert!(is_newer("1.0", "0.99.99"));
        assert!(!is_newer("0.2.0", "0.2.0"));
        assert!(!is_newer("v0.2.0", "0.3.0"));
        assert!(is_newer("0.3.0", "0.3.0-beta.1"));
        assert!(!is_newer("0.3.0-beta.1", "0.3.0"));
        assert!(!is_newer("nightly", "0.2.0"));
        assert!(!is_newer("1.2.3.4", "0.2.0"));
        assert_eq!(parse_version("v1.2.3+build.5"), Some((1, 2, 3, false)));
    }

    #[test]
    fn parses_github_release() {
        let body = br#"{
            "url": "https://api.github.com/repos/eigenes/DynamicNotch/releases/460463878",
            "html_url": "https://github.com/eigenes/DynamicNotch/releases/tag/v0.2.0",
            "id": 460463878,
            "tag_name": "v0.2.0",
            "name": "Dynamic Notch 0.2.0",
            "draft": false,
            "prerelease": false,
            "assets": [],
            "body": "Added\n- Installer"
        }"#;
        let r = parse_release(body).unwrap().unwrap();
        assert_eq!(r.version, "0.2.0");
        assert_eq!(r.url, "https://github.com/eigenes/DynamicNotch/releases/tag/v0.2.0");
    }

    #[test]
    fn ignores_unsafe_or_unstable_releases() {
        let pre = br#"{"tag_name":"v9.0.0","html_url":"https://github.com/a/b/releases/tag/v9.0.0","prerelease":true}"#;
        assert_eq!(parse_release(pre).unwrap(), None);
        let other = br#"{"tag_name":"v9.0.0","html_url":"https://evil.example/x"}"#;
        assert_eq!(parse_release(other).unwrap(), None);
        assert!(parse_release(b"<html>").is_err());
    }

    #[test]
    fn api_url_from_repository() {
        let url = api_url().expect("Cargo.toml repository is a GitHub URL");
        assert!(url.starts_with("https://api.github.com/repos/"), "{url}");
        assert!(url.ends_with("/releases/latest"), "{url}");
    }
}
