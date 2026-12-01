//! Small app state that is not a user setting: `%APPDATA%\DynamicNotch\state.json`.
//!
//! Kept out of config.toml so the user's file stays about preferences.

use serde::{Deserialize, Serialize};

use crate::util::app_dir;

/// Bump when the setup wizard gains steps worth showing to existing users.
pub const SETUP_VERSION: u32 = 1;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct State {
    /// Version of the setup wizard the user finished or skipped (0 = never).
    pub setup_version: u32,
    /// The user skipped setup instead of finishing it.
    pub setup_skipped: bool,
}

fn path() -> std::path::PathBuf {
    app_dir().join("state.json")
}

pub fn load() -> State {
    std::fs::read(path()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

pub fn save(s: &State) {
    if let Ok(b) = serde_json::to_vec_pretty(s) {
        let _ = std::fs::write(path(), b);
    }
}

/// Record that setup was finished (or skipped) so it is not offered again.
pub fn mark_setup_done(skipped: bool) {
    let mut s = load();
    s.setup_version = SETUP_VERSION;
    s.setup_skipped = skipped;
    save(&s);
}
