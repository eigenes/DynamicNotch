//! User configuration: `%APPDATA%\DynamicNotch\config.toml`.
//!
//! Every field has a default, so partial files are fine.  The file is watched
//! and hot-reloaded on save.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::util::app_dir;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
#[derive(Default)]
pub struct Config {
    pub general: General,
    pub appearance: Appearance,
    pub hotkeys: Hotkeys,
    pub modules: Modules,
    pub media: MediaCfg,
    pub timer: TimerCfg,
    pub clipboard: ClipboardCfg,
    pub downloads: DownloadsCfg,
    pub battery: BatteryCfg,
    pub ai: AiCfg,
    pub locks: LocksCfg,
    pub shelf: ShelfCfg,
    pub ports: PortsCfg,
    pub voice: VoiceCfg,
    pub osd: OsdCfg,
    pub bluetooth: BluetoothCfg,
    pub layout: LayoutCfg,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct General {
    /// "primary", "active" (follows the focused window) or a 1-based monitor number.
    pub monitor: String,
    pub expand_on_hover: bool,
    pub hover_delay_ms: u32,
    pub collapse_delay_ms: u32,
    pub hide_in_fullscreen: bool,
    /// "notch" (always visible), "pill" (thin line when idle) or "hidden" (only on activity/hover).
    pub idle_style: String,
    pub start_with_windows: bool,
}

impl Default for General {
    fn default() -> Self {
        Self {
            monitor: "primary".into(),
            expand_on_hover: true,
            hover_delay_ms: 140,
            collapse_delay_ms: 60,
            hide_in_fullscreen: true,
            idle_style: "notch".into(),
            start_with_windows: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Appearance {
    pub notch_width: f32,
    pub notch_height: f32,
    pub expanded_width: f32,
    /// Background opacity when collapsed (1.0 = solid black like a real notch).
    pub collapsed_opacity: f32,
    /// Background opacity when expanded (lower = more glass).
    pub expanded_opacity: f32,
    /// Blur what is behind the expanded notch.
    pub blur: bool,
    pub shadow: bool,
    /// 0 = no overshoot, 1 = very bouncy.
    pub bounce: f32,
    /// Animation speed multiplier (2.0 = twice as fast).
    pub animation_speed: f32,
    /// "auto" (from album art) or "#RRGGBB".
    pub accent: String,
    /// Extra UI scale on top of the monitor DPI.
    pub scale: f32,
}

impl Default for Appearance {
    fn default() -> Self {
        Self {
            notch_width: 188.0,
            notch_height: 32.0,
            expanded_width: 600.0,
            collapsed_opacity: 1.0,
            expanded_opacity: 0.82,
            blur: true,
            shadow: false,
            bounce: 0.3,
            animation_speed: 1.0,
            accent: "auto".into(),
            scale: 1.0,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Hotkeys {
    pub toggle: String,
    pub ai: String,
    pub timer: String,
    pub clipboard: String,
    pub play_pause: String,
    /// Voice dictation: tap to start/stop, or hold to talk and release to finish.
    pub dictate: String,
    /// Type the last dictation again into the focused app.
    pub paste_last: String,
}

impl Default for Hotkeys {
    fn default() -> Self {
        Self {
            toggle: "Ctrl+Alt+N".into(),
            ai: "Ctrl+Alt+Space".into(),
            timer: "Ctrl+Alt+T".into(),
            clipboard: "Ctrl+Alt+V".into(),
            play_pause: String::new(),
            dictate: "Ctrl+Alt+D".into(),
            paste_last: "Ctrl+Alt+Shift+D".into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Modules {
    pub media: bool,
    pub timer: bool,
    pub downloads: bool,
    pub privacy: bool,
    pub clipboard: bool,
    pub battery: bool,
    pub ai: bool,
    pub voice: bool,
    pub shelf: bool,
    pub ports: bool,
    pub locks: bool,
    pub osd: bool,
    pub bluetooth: bool,
    pub stats: bool,
    /// Check GitHub once a day for a newer release.
    pub updates: bool,
}

impl Default for Modules {
    fn default() -> Self {
        Self {
            media: true,
            timer: true,
            downloads: true,
            privacy: true,
            clipboard: true,
            battery: true,
            ai: true,
            voice: true,
            shelf: true,
            ports: true,
            locks: true,
            osd: true,
            bluetooth: true,
            stats: true,
            updates: true,
        }
    }
}

impl Modules {
    pub fn is_enabled(&self, id: &str) -> bool {
        match id {
            "media" => self.media,
            "timer" => self.timer,
            "downloads" => self.downloads,
            "privacy" => self.privacy,
            "clipboard" => self.clipboard,
            "battery" => self.battery,
            "ai" => self.ai,
            "voice" => self.voice,
            "shelf" => self.shelf,
            "ports" => self.ports,
            "locks" => self.locks,
            "osd" => self.osd,
            "bluetooth" => self.bluetooth,
            "stats" => self.stats,
            "updates" => self.updates,
            _ => true,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct MediaCfg {
    pub visualizer: bool,
    /// Bars follow what the speakers play (WASAPI loopback) instead of a
    /// canned animation.
    pub follow_audio: bool,
    /// Show a peek when the track changes.
    pub peek_on_track_change: bool,
    /// Keep the live activity this many seconds after playback pauses.
    pub linger_after_pause_secs: u32,
}

impl Default for MediaCfg {
    fn default() -> Self {
        Self { visualizer: true, follow_audio: true, peek_on_track_change: true, linger_after_pause_secs: 20 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct TimerCfg {
    pub presets_min: Vec<u32>,
    pub sound: bool,
    /// Gain applied to the "done" chime (1.0 = as recorded).
    pub sound_volume: f32,
}

impl Default for TimerCfg {
    fn default() -> Self {
        Self { presets_min: vec![1, 3, 5, 10, 15, 25, 45], sound: true, sound_volume: 1.6 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ClipboardCfg {
    pub history: usize,
    pub flash_on_copy: bool,
}

impl Default for ClipboardCfg {
    fn default() -> Self {
        Self { history: 8, flash_on_copy: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct DownloadsCfg {
    /// Extra folders to watch (the user's Downloads folder is always watched).
    pub folders: Vec<String>,
    pub peek_on_complete: bool,
}

impl Default for DownloadsCfg {
    fn default() -> Self {
        Self { folders: Vec::new(), peek_on_complete: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BatteryCfg {
    pub low_threshold: u8,
    pub peek_on_plug: bool,
}

impl Default for BatteryCfg {
    fn default() -> Self {
        Self { low_threshold: 20, peek_on_plug: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct AiCfg {
    /// "gemini", "openrouter", "anthropic", "openai" or "custom" (any
    /// OpenAI-compatible `endpoint`). Empty = inferred from `endpoint`.
    pub provider: String,
    /// Model id for the endpoint below. The API key is never stored here: it
    /// is saved from Settings (Windows Credential Manager) or read from the
    /// environment or a git-ignored `.env` file, see [`AiCfg::key_var`].
    pub model: String,
    /// OpenAI-compatible chat completions endpoint. Only used by the "custom"
    /// provider; the presets bring their own (see [`AiCfg::endpoint`]).
    pub endpoint: String,
    pub max_tokens: u32,
    pub system_prompt: String,
}

pub const GEMINI_KEY_VAR: &str = "GEMINI_API_KEY";
pub const OPENROUTER_KEY_VAR: &str = "OPENROUTER_API_KEY";
pub const ANTHROPIC_KEY_VAR: &str = "ANTHROPIC_API_KEY";
pub const OPENAI_KEY_VAR: &str = "OPENAI_API_KEY";
/// Key for a custom endpoint (optional: local servers usually need none).
pub const CUSTOM_KEY_VAR: &str = "CUSTOM_AI_API_KEY";
/// Dictation with Groq (the default speech provider).
pub const GROQ_KEY_VAR: &str = "GROQ_API_KEY";
/// Key for a custom speech-to-text server (optional: local servers usually need none).
pub const CUSTOM_STT_KEY_VAR: &str = "CUSTOM_STT_API_KEY";

/// A speech-to-text provider for dictation. All of them speak the OpenAI
/// audio API: `POST <endpoint>/audio/transcriptions` and, for the clean-up
/// pass, `POST <endpoint>/chat/completions`.
pub struct SttProvider {
    /// Stored in `voice.provider`.
    pub id: &'static str,
    /// Key check and model list id (see `setup::keycheck`); distinct from
    /// the Ask AI ids so a shared key does not mix chat and speech models.
    pub service: &'static str,
    pub name: &'static str,
    /// API base URL ("" for custom).
    pub endpoint: &'static str,
    pub key_var: &'static str,
    pub default_model: &'static str,
    pub models: &'static [&'static str],
    /// Default clean-up model ("" = no clean-up until one is chosen).
    pub cleanup_model: &'static str,
    pub cleanup_models: &'static [&'static str],
    pub key_url: &'static str,
    pub blurb: &'static str,
}

pub const STT_PROVIDERS: &[SttProvider] = &[
    SttProvider {
        id: "groq",
        service: "groq",
        name: "Groq",
        endpoint: "https://api.groq.com/openai/v1",
        key_var: GROQ_KEY_VAR,
        default_model: "whisper-large-v3-turbo",
        models: &["whisper-large-v3-turbo", "whisper-large-v3"],
        cleanup_model: "openai/gpt-oss-20b",
        cleanup_models: &["openai/gpt-oss-20b", "openai/gpt-oss-120b"],
        key_url: "https://console.groq.com/keys",
        blurb: "Whisper on Groq: very fast, with a free tier.",
    },
    SttProvider {
        id: "openai",
        service: "stt-openai",
        name: "OpenAI",
        endpoint: "https://api.openai.com/v1",
        key_var: OPENAI_KEY_VAR,
        // OpenAI retires the gpt-4o-*-transcribe models and whisper-1 on 2027-02-26
        default_model: "gpt-transcribe",
        models: &["gpt-transcribe"],
        cleanup_model: "gpt-6-luna",
        cleanup_models: &["gpt-6-luna", "gpt-6.1-terra"],
        key_url: "https://platform.openai.com/api-keys",
        blurb: "OpenAI's transcription models. Pay as you go; shares the Ask AI OpenAI key.",
    },
    SttProvider {
        id: "custom",
        service: "stt-custom",
        name: "Custom",
        endpoint: "",
        key_var: CUSTOM_STT_KEY_VAR,
        default_model: "",
        models: &[],
        cleanup_model: "",
        cleanup_models: &[],
        key_url: "",
        blurb: "Any OpenAI-compatible speech server, e.g. a local Whisper (Speaches, LocalAI) for offline dictation.",
    },
];

pub fn stt_provider(id: &str) -> &'static SttProvider {
    STT_PROVIDERS.iter().find(|p| p.id == id).unwrap_or(&STT_PROVIDERS[0])
}

/// Groq clean-up models that were the choices up to 0.3.0 (so they are in every
/// config.toml written until then) and were shut down on 2026-08-16.
const RETIRED_GROQ_CLEANUP: &[(&str, &str)] =
    &[("llama-3.1-8b-instant", "openai/gpt-oss-20b"), ("llama-3.3-70b-versatile", "openai/gpt-oss-120b")];

/// The speech provider behind a key-check service id ("groq", "stt-openai", ...).
pub fn stt_by_service(service: &str) -> Option<&'static SttProvider> {
    STT_PROVIDERS.iter().find(|p| p.service == service)
}

/// "a Groq", "an OpenAI".
fn a_name(name: &str) -> String {
    let article = if name.starts_with(['A', 'E', 'I', 'O', 'U']) { "an" } else { "a" };
    format!("{article} {name}")
}

/// Which speech provider an API base URL belongs to. Empty means Groq, the
/// default; an unknown URL is a custom server.
pub fn infer_stt_provider(endpoint: &str) -> &'static str {
    let e = endpoint.trim().to_ascii_lowercase();
    if e.is_empty() || e.contains("api.groq.com") {
        "groq"
    } else if e.contains("api.openai.com") {
        "openai"
    } else {
        "custom"
    }
}

/// A built-in Ask AI provider.
pub struct Provider {
    pub id: &'static str,
    pub name: &'static str,
    /// OpenAI-compatible chat completions URL ("" for custom).
    pub endpoint: &'static str,
    pub key_var: &'static str,
    pub default_model: &'static str,
    /// Suggested model ids, best default first. A successful key check can
    /// replace these with the provider's live model list.
    pub models: &'static [&'static str],
    /// Where to get a key.
    pub key_url: &'static str,
    /// One-line description for setup and settings.
    pub blurb: &'static str,
}

pub const PROVIDERS: &[Provider] = &[
    Provider {
        id: "gemini",
        name: "Gemini",
        endpoint: "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions",
        key_var: GEMINI_KEY_VAR,
        default_model: "gemini-3.5-flash-lite",
        models: &["gemini-3.5-flash-lite", "gemini-3.8-flash"],
        key_url: "https://aistudio.google.com/apikey",
        blurb: "Google AI Studio. The free tier is enough for quick questions.",
    },
    Provider {
        id: "openrouter",
        name: "OpenRouter",
        endpoint: "https://openrouter.ai/api/v1/chat/completions",
        key_var: OPENROUTER_KEY_VAR,
        default_model: "google/gemini-3.5-flash-lite",
        models: &["google/gemini-3.5-flash-lite", "anthropic/claude-haiku-5.5", "openai/gpt-5-mini"],
        key_url: "https://openrouter.ai/keys",
        blurb: "Hundreds of models from many vendors behind one key.",
    },
    Provider {
        id: "anthropic",
        name: "Anthropic",
        endpoint: "https://api.anthropic.com/v1/chat/completions",
        key_var: ANTHROPIC_KEY_VAR,
        default_model: "claude-haiku-5-5",
        models: &["claude-haiku-5-5", "claude-sonnet-5-5", "claude-opus-5-5"],
        key_url: "https://platform.claude.com/settings/keys",
        blurb: "Claude models from the Claude Developer Platform. Pay as you go.",
    },
    Provider {
        id: "openai",
        name: "OpenAI",
        endpoint: "https://api.openai.com/v1/chat/completions",
        key_var: OPENAI_KEY_VAR,
        default_model: "gpt-5-mini",
        models: &["gpt-5-mini", "gpt-5"],
        key_url: "https://platform.openai.com/api-keys",
        blurb: "GPT models from the OpenAI platform. Pay as you go.",
    },
    Provider {
        id: "custom",
        name: "Custom",
        endpoint: "",
        key_var: CUSTOM_KEY_VAR,
        default_model: "",
        models: &[],
        key_url: "",
        blurb: "Any OpenAI-compatible endpoint, e.g. Ollama or LM Studio on this PC.",
    },
];

pub fn provider(id: &str) -> &'static Provider {
    PROVIDERS.iter().find(|p| p.id == id).unwrap_or(&PROVIDERS[0])
}

/// Which preset an endpoint URL belongs to ("custom" if none).
pub fn infer_provider(endpoint: &str) -> &'static str {
    let e = endpoint.to_ascii_lowercase();
    if e.contains("openrouter.ai") {
        "openrouter"
    } else if e.contains("generativelanguage.googleapis.com") {
        "gemini"
    } else if e.contains("api.anthropic.com") {
        "anthropic"
    } else if e.contains("api.openai.com") {
        "openai"
    } else {
        "custom"
    }
}

impl AiCfg {
    pub fn provider(&self) -> &'static Provider {
        if self.provider.is_empty() {
            // not sanitized yet (or an old file): go by the endpoint
            provider(infer_provider(&self.endpoint))
        } else {
            provider(&self.provider)
        }
    }

    /// The chat completions URL actually used.
    pub fn endpoint(&self) -> &str {
        let p = self.provider();
        if p.id == "custom" {
            &self.endpoint
        } else {
            p.endpoint
        }
    }

    /// The environment variable / stored secret holding the key for the
    /// selected provider.
    pub fn key_var(&self) -> &'static str {
        self.provider().key_var
    }
}

impl Default for AiCfg {
    fn default() -> Self {
        Self {
            provider: String::new(),
            model: "gemini-3.5-flash-lite".into(),
            endpoint: "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions".into(),
            max_tokens: 4096,
            system_prompt: "You are a quick assistant living in a small desktop notch. \
                Answer concisely: prefer a few short sentences or a compact list. Plain text, no markdown headings."
                .into(),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LocksCfg {
    /// Peek when Caps Lock / Num Lock / Scroll Lock is toggled.
    pub caps: bool,
    pub num: bool,
    pub scroll: bool,
}

impl Default for LocksCfg {
    fn default() -> Self {
        Self { caps: true, num: true, scroll: false }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct ShelfCfg {
    /// Keep parked files across restarts (only the paths are stored).
    pub remember: bool,
}

impl Default for ShelfCfg {
    fn default() -> Self {
        Self { remember: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct PortsCfg {
    /// Peek when a dev server starts listening.
    pub peek_on_start: bool,
    /// Always show these ports, whatever process owns them.
    pub extra_ports: Vec<u16>,
    /// Never show these ports.
    pub ignore_ports: Vec<u16>,
    /// Extra process names that count as dev servers (e.g. "myserver.exe").
    pub extra_processes: Vec<String>,
}

impl Default for PortsCfg {
    fn default() -> Self {
        Self { peek_on_start: true, extra_ports: Vec::new(), ignore_ports: Vec::new(), extra_processes: Vec::new() }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct VoiceCfg {
    /// "groq" (default), "openai" or "custom", see [`STT_PROVIDERS`].
    /// Empty = inferred from `endpoint`.
    pub provider: String,
    /// Speech-to-text model. The API key is never stored here: it is read from
    /// the provider's variable, e.g. GROQ_API_KEY (Settings → Dictation, the
    /// environment or a `.env` file), see [`VoiceCfg::key_var`].
    pub model: String,
    /// The file has no `provider` and its endpoint is not Groq: written for
    /// 0.3.0, which sent GROQ_API_KEY to any endpoint (see [`VoiceCfg::key`]).
    #[serde(skip)]
    pub legacy_key: bool,
    /// OpenAI-compatible API base URL. Only used by the "custom" provider;
    /// the presets bring their own (see [`VoiceCfg::endpoint`]).
    pub endpoint: String,
    /// "" = detect automatically, or an ISO code like "en" / "de".
    pub language: String,
    /// Names and terms the transcription should spell correctly.
    pub vocabulary: Vec<String>,
    /// LLM pass after transcription: "light" (fillers, punctuation),
    /// "medium" (also light rephrasing) or "off".
    pub cleanup: String,
    pub cleanup_model: String,
    /// Paste into the focused app; otherwise the text is only copied.
    pub auto_paste: bool,
    /// Recording stops automatically after this long.
    pub max_seconds: u32,
}

impl Default for VoiceCfg {
    fn default() -> Self {
        Self {
            // empty: an old file without `provider` is placed by its endpoint
            provider: String::new(),
            model: "whisper-large-v3-turbo".into(),
            legacy_key: false,
            endpoint: "https://api.groq.com/openai/v1".into(),
            language: String::new(),
            vocabulary: Vec::new(),
            cleanup: "light".into(),
            cleanup_model: "openai/gpt-oss-20b".into(),
            auto_paste: true,
            max_seconds: 300,
        }
    }
}

impl VoiceCfg {
    pub fn provider(&self) -> &'static SttProvider {
        if self.provider.is_empty() {
            stt_provider(infer_stt_provider(&self.endpoint))
        } else {
            stt_provider(&self.provider)
        }
    }

    /// The API base URL actually used, without a trailing slash.
    pub fn endpoint(&self) -> &str {
        let p = self.provider();
        let e = if p.id == "custom" { self.endpoint.trim() } else { p.endpoint };
        e.trim_end_matches('/')
    }

    pub fn key_var(&self) -> &'static str {
        self.provider().key_var
    }

    /// The key to send: `None` when one is needed but missing. A custom
    /// server may run without one (`Some("")`).
    pub fn key(&self) -> Option<String> {
        self.key_from(crate::sys::dotenv::get)
    }

    fn key_from(&self, get: impl Fn(&str) -> Option<String>) -> Option<String> {
        get(self.key_var())
            .or_else(|| self.legacy_key.then(|| get(GROQ_KEY_VAR)).flatten())
            .or_else(|| (self.provider().id == "custom").then(String::new))
    }

    /// What still has to be set up before dictation can work, as a short
    /// headline: `None` when it is ready.
    pub fn missing(&self) -> Option<String> {
        let p = self.provider();
        if p.id == "custom" {
            if self.endpoint().is_empty() {
                return Some("Dictation needs a speech server address".into());
            }
            if self.model.trim().is_empty() {
                return Some("Dictation needs a speech model".into());
            }
            return None;
        }
        self.key().is_none().then(|| format!("Dictation needs {} API key", a_name(p.name)))
    }

    /// Point at another provider, with its endpoint and default models.
    pub fn switch_provider(&mut self, id: &str) {
        let p = stt_provider(id);
        self.provider = p.id.to_string();
        self.legacy_key = false;
        if p.id != "custom" {
            self.endpoint = p.endpoint.to_string();
        } else if STT_PROVIDERS
            .iter()
            .any(|q| !q.endpoint.is_empty() && self.endpoint.trim_end_matches('/') == q.endpoint)
        {
            // a preset's URL is not "your server": ask for one instead of
            // sending audio there without that provider's key
            self.endpoint.clear();
        }
        self.model = p.default_model.to_string();
        self.cleanup_model = p.cleanup_model.to_string();
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct OsdCfg {
    /// Peek when the output volume or mute state changes.
    pub volume: bool,
    /// Handle the volume keys ourselves so Windows' own flyout stays hidden
    /// (falls back to the Windows flyout while the notch is hidden or open).
    pub replace_system_flyout: bool,
    /// Volume change per key press, in percent.
    pub volume_step: u32,
    /// Peek when the built-in display's brightness changes.
    pub brightness: bool,
}

impl Default for OsdCfg {
    fn default() -> Self {
        Self { volume: true, replace_system_flyout: true, volume_step: 2, brightness: true }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct BluetoothCfg {
    pub peek_on_connect: bool,
    pub peek_on_disconnect: bool,
    /// Warn once when a connected device's battery drops to this percentage.
    pub low_battery: u8,
}

impl Default for BluetoothCfg {
    fn default() -> Self {
        Self { peek_on_connect: true, peek_on_disconnect: true, low_battery: 15 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct LayoutCfg {
    /// Tab order in the open notch (module ids). Modules missing here keep
    /// their built-in order after the listed ones. Empty = built-in order.
    pub tabs: Vec<String>,
    /// Tabs left out of the tab bar. The module keeps running, and hotkeys,
    /// peeks and `dynamic-notch expand <page>` still open its page.
    pub hidden_tabs: Vec<String>,
    /// Large card on the home page: "media" (the clock while nothing plays)
    /// or "clock".
    pub home_large: String,
    /// Small home tiles, top to bottom (module ids, at most 4 are shown).
    /// Empty = every module with a tile, in built-in order. Tiles with
    /// nothing to show are skipped.
    pub home_tiles: Vec<String>,
}

impl Default for LayoutCfg {
    fn default() -> Self {
        Self { tabs: Vec::new(), hidden_tabs: Vec::new(), home_large: "media".into(), home_tiles: Vec::new() }
    }
}

impl LayoutCfg {
    pub fn tab_hidden(&self, id: &str) -> bool {
        self.hidden_tabs.iter().any(|t| t == id)
    }
}

pub fn config_path() -> PathBuf {
    app_dir().join("config.toml")
}

// returned once per load and unpacked right away; boxing would buy nothing
#[allow(clippy::large_enum_variant)]
pub enum LoadResult {
    Ok(Config),
    /// File had errors; defaults (or last good config) should be kept.
    Invalid(String),
}

pub fn load() -> LoadResult {
    let path = config_path();
    match std::fs::read_to_string(&path) {
        Ok(text) => match toml::from_str::<Config>(&text) {
            Ok(mut c) => {
                migrate(&mut c);
                LoadResult::Ok(c.sanitized())
            }
            Err(e) => LoadResult::Invalid(e.message().to_string()),
        },
        Err(_) => {
            let _ = std::fs::write(&path, DEFAULT_TEMPLATE);
            LoadResult::Ok(Config::default())
        }
    }
}

/// Persist what [`migrate_ai`] changed in the user's file.
fn migrate(c: &mut Config) {
    let has_openrouter_key = crate::sys::dotenv::get(OPENROUTER_KEY_VAR).is_some();
    let changed = migrate_ai(&mut c.ai, has_openrouter_key);
    if changed.endpoint {
        set("ai", "endpoint", &c.ai.endpoint);
    }
    if changed.model {
        set("ai", "model", &c.ai.model);
    }
}

#[derive(Debug, Default, PartialEq)]
struct Migrated {
    endpoint: bool,
    model: bool,
}

/// 0.1.0 sent Ask AI through OpenRouter; the default is now the Gemini API.
/// A setup that still works is left alone: an OpenRouter config is only moved
/// to Gemini when there is no OPENROUTER_API_KEY to use it with. Then a
/// `vendor/model` id (OpenRouter style) is reset to the Gemini default too.
fn migrate_ai(ai: &mut AiCfg, has_openrouter_key: bool) -> Migrated {
    let d = AiCfg::default();
    let mut changed = Migrated::default();
    if ai.endpoint.contains("openrouter.ai") && !has_openrouter_key {
        ai.endpoint = d.endpoint.clone();
        changed.endpoint = true;
    }
    // Gemini accepts "models/<id>", but never another vendor prefix
    if ai.endpoint == d.endpoint && ai.model.contains('/') && !ai.model.starts_with("models/") {
        ai.model = d.model;
        changed.model = true;
    }
    changed
}

/// Serializes read-modify-write of config.toml (tray, panel and migration).
static WRITE_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

/// Persist a single `[section] key = value` change, serializing `value` as
/// TOML (strings are quoted and escaped, vectors become inline arrays).
pub fn set<T: Serialize + ?Sized>(section: &str, key: &str, value: &T) {
    match toml_value(value) {
        Some(v) => set_value(section, key, &v),
        None => crate::log!("config: cannot serialize {section}.{key}"),
    }
}

/// `value` as an inline TOML value, e.g. `"C:\\x"` or `[1, 2]`.
pub fn toml_value<T: Serialize + ?Sized>(value: &T) -> Option<String> {
    let v = toml::Value::try_from(value).ok()?;
    Some(v.to_string())
}

/// Persist a single `[section] key = value` change while keeping the user's
/// comments and formatting intact. `value` must already be valid TOML (see
/// [`set`] for plain Rust values).
pub fn set_value(section: &str, key: &str, value: &str) {
    let _guard = WRITE_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let path = config_path();
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| DEFAULT_TEMPLATE.to_string());
    let out = replace_value(&text, section, key, value);
    if out != text {
        let _ = std::fs::write(&path, out);
    }
}

fn replace_value(text: &str, section: &str, key: &str, value: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut in_section = false;
    let mut done = false;
    let mut section_seen = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('[') && t.ends_with(']') {
            if in_section && !done {
                // insert before the blank lines that separate sections
                let mut tail = Vec::new();
                while out.last().is_some_and(|l| l.trim().is_empty()) {
                    tail.extend(out.pop());
                }
                out.push(format!("{key} = {value}"));
                out.extend(tail);
                done = true;
            }
            in_section = &t[1..t.len() - 1] == section;
            section_seen |= in_section;
        } else if in_section && !done {
            let k = t.split('=').next().unwrap_or("").trim();
            if k == key && !t.starts_with('#') {
                out.push(format!("{key} = {value}"));
                done = true;
                continue;
            }
        }
        out.push(line.to_string());
    }
    if !done {
        if !section_seen {
            out.push(String::new());
            out.push(format!("[{section}]"));
        }
        out.push(format!("{key} = {value}"));
    }
    out.join("\n") + "\n"
}

impl Config {
    fn sanitized(mut self) -> Self {
        let a = &mut self.appearance;
        a.notch_width = a.notch_width.clamp(80.0, 600.0);
        a.notch_height = a.notch_height.clamp(18.0, 64.0);
        a.expanded_width = a.expanded_width.clamp(420.0, 1000.0);
        a.collapsed_opacity = a.collapsed_opacity.clamp(0.2, 1.0);
        a.expanded_opacity = a.expanded_opacity.clamp(0.2, 1.0);
        a.bounce = a.bounce.clamp(0.0, 1.0);
        a.animation_speed = a.animation_speed.clamp(0.25, 4.0);
        a.scale = a.scale.clamp(0.5, 2.5);
        self.clipboard.history = self.clipboard.history.clamp(1, 30);
        self.voice.max_seconds = self.voice.max_seconds.clamp(5, 780);
        self.osd.volume_step = self.osd.volume_step.clamp(1, 25);
        self.bluetooth.low_battery = self.bluetooth.low_battery.min(100);
        if !PROVIDERS.iter().any(|p| p.id == self.ai.provider) {
            self.ai.provider = infer_provider(&self.ai.endpoint).to_string();
        }
        let v = &mut self.voice;
        v.provider = v.provider.trim().to_ascii_lowercase();
        if !STT_PROVIDERS.iter().any(|p| p.id == v.provider) {
            let inferred = infer_stt_provider(&v.endpoint);
            v.legacy_key = v.provider.is_empty() && inferred != "groq";
            v.provider = inferred.to_string();
        }
        if v.provider == "groq" {
            if let Some((_, new)) = RETIRED_GROQ_CLEANUP.iter().find(|(old, _)| *old == v.cleanup_model) {
                v.cleanup_model = new.to_string();
            }
        }
        if !matches!(self.layout.home_large.as_str(), "media" | "clock") {
            self.layout.home_large = "media".into();
        }
        self
    }
}

pub const DEFAULT_TEMPLATE: &str = r##"# Dynamic Notch configuration
# Saved changes are applied immediately (hot reload).

[general]
# "primary", "active" (follow the focused window) or a monitor number (1, 2, ...)
monitor = "primary"
expand_on_hover = true
hover_delay_ms = 140
collapse_delay_ms = 60
hide_in_fullscreen = true
# "notch" = always visible, "pill" = slim line when idle, "hidden" = only on activity/hover
idle_style = "notch"
start_with_windows = false

[appearance]
notch_width = 188
notch_height = 32
expanded_width = 600
collapsed_opacity = 1.0
expanded_opacity = 0.82
blur = true
shadow = false
# 0 = no overshoot ... 1 = very bouncy
bounce = 0.3
animation_speed = 1.0
# "auto" picks the accent from album art, or use "#RRGGBB"
accent = "auto"
scale = 1.0

[hotkeys]
# Modifiers: Ctrl, Alt, Shift, Win. Keys: A-Z, 0-9, F1-F24, Space, Enter, Tab, Esc,
# Up/Down/Left/Right, Home, End, PageUp, PageDown, Insert, Delete, `, -, =, [, ], ;, ', ",", ., /
# Leave empty to disable.
toggle = "Ctrl+Alt+N"
ai = "Ctrl+Alt+Space"
timer = "Ctrl+Alt+T"
clipboard = "Ctrl+Alt+V"
play_pause = ""
# Voice dictation: tap to start/stop, or hold to talk and release to finish. Esc cancels.
dictate = "Ctrl+Alt+D"
# Type the last dictation again into the focused app.
paste_last = "Ctrl+Alt+Shift+D"

[modules]
media = true
timer = true
downloads = true
privacy = true
clipboard = true
battery = true
ai = true
voice = true
shelf = true
ports = true
locks = true
osd = true
bluetooth = true
stats = true
# Check GitHub once a day for a newer release (peeks once per new version)
updates = true

[media]
visualizer = true
# Bars follow the music you hear (only while it plays and the notch is closed); false = a canned animation
follow_audio = true
peek_on_track_change = true
linger_after_pause_secs = 20

[timer]
presets_min = [1, 3, 5, 10, 15, 25, 45]
sound = true
# loudness of the "done" chime; 1.0 = system default, capped before it would clip
sound_volume = 1.6

[clipboard]
history = 8
flash_on_copy = true

[downloads]
# Extra folders to watch; your Downloads folder is always watched.
folders = []
peek_on_complete = true

[battery]
low_threshold = 20
peek_on_plug = true

[ai]
# API keys are NOT stored here. Add them in Settings (tray -> Settings...), which keeps
# them encrypted in the Windows Credential Manager. GEMINI_API_KEY=... (or the provider's
# variable) in the environment or a .env file also works and takes priority.
# Get a free Gemini key at https://aistudio.google.com/apikey
# Any Gemini model id. The default is fast and has the most generous free tier;
# "gemini-3.8-flash" is smarter but slower, with far fewer free requests per day.
# OpenRouter still works: set endpoint = "https://openrouter.ai/api/v1/chat/completions",
# an OpenRouter model id, and OPENROUTER_API_KEY in your .env.
# "gemini", "openrouter", "anthropic", "openai" or "custom" (uses endpoint below).
# Easiest to change in Settings, which also stores the key for you.
provider = "gemini"
model = "gemini-3.5-flash-lite"
endpoint = "https://generativelanguage.googleapis.com/v1beta/openai/chat/completions"
max_tokens = 4096
system_prompt = "You are a quick assistant living in a small desktop notch. Answer concisely: prefer a few short sentences or a compact list. Plain text, no markdown headings."

[voice]
# Speech to text: "groq" (default), "openai" or "custom" (any OpenAI-compatible speech server,
# e.g. a local Whisper; uses endpoint below). Easiest to change in Settings -> Dictation, which
# also picks matching models; by hand, change model and cleanup_model too.
# The API key is NOT stored here: add it in Settings -> Dictation, or set GROQ_API_KEY=gsk_...
# (OPENAI_API_KEY, CUSTOM_STT_API_KEY) in the environment or a .env file.
# Get a Groq key at https://console.groq.com/keys
provider = "groq"
model = "whisper-large-v3-turbo"
endpoint = "https://api.groq.com/openai/v1"
# "" = detect the language automatically, or e.g. "en", "de"
language = ""
# Names and terms to spell correctly, e.g. ["Groq", "DynamicNotch"]
vocabulary = []
# Clean-up pass after transcription: "light" (fillers, punctuation), "medium" (also light rephrasing) or "off"
cleanup = "light"
cleanup_model = "openai/gpt-oss-20b"
# Paste into the focused app; when false the text is only copied
auto_paste = true
max_seconds = 300

[locks]
# Peek when a lock key is toggled
caps = true
num = true
scroll = false

[shelf]
# Keep parked files across restarts (only the paths are stored)
remember = true

[ports]
# Peek when a dev server starts listening
peek_on_start = true
# Always show / never show these ports
extra_ports = []
ignore_ports = []
# Extra process names that count as dev servers, e.g. ["myserver.exe"]
extra_processes = []

[osd]
# Volume / brightness peeks
volume = true
# Take over the volume keys so the Windows flyout stays hidden
# (the Windows flyout still shows while the notch is hidden or open)
replace_system_flyout = true
# Percent per volume key press
volume_step = 2
# Built-in display only; Windows may still show its own brightness flyout
brightness = true

[bluetooth]
peek_on_connect = true
peek_on_disconnect = true
# Warn once when a connected device's battery drops to this percentage (0 = off)
low_battery = 15

[layout]
# Tab order in the open notch; modules not listed follow in their usual order.
tabs = []
# Tabs to leave out of the tab bar (hotkeys and peeks still open them).
hidden_tabs = []
# Large home card: "media" (the clock while nothing plays) or "clock"
home_large = "media"
# Small home tiles, top to bottom; empty = automatic. At most 4 are shown.
home_tiles = []
"##;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_parses_to_defaults() {
        let c: Config = toml::from_str(DEFAULT_TEMPLATE).expect("template must parse");
        let d = Config::default();
        assert_eq!(c.general.monitor, d.general.monitor);
        assert_eq!(c.appearance.notch_width, d.appearance.notch_width);
        assert_eq!(c.hotkeys.ai, d.hotkeys.ai);
        assert_eq!(c.ai.model, d.ai.model);
        assert_eq!(c.timer.presets_min, d.timer.presets_min);
        assert_eq!(c.hotkeys.dictate, d.hotkeys.dictate);
        assert_eq!(c.hotkeys.paste_last, d.hotkeys.paste_last);
        assert_eq!(c.voice.model, d.voice.model);
        assert_eq!(c.voice.cleanup, d.voice.cleanup);
        assert_eq!(c.locks.caps, d.locks.caps);
        assert_eq!(c.ports.peek_on_start, d.ports.peek_on_start);
        assert!(c.modules.voice && c.modules.shelf && c.modules.ports && c.modules.locks);
        assert!(c.modules.osd && c.modules.bluetooth && c.modules.stats && c.modules.updates);
        assert_eq!(c.osd.volume_step, d.osd.volume_step);
        assert_eq!(c.osd.replace_system_flyout, d.osd.replace_system_flyout);
        assert_eq!(c.bluetooth.low_battery, d.bluetooth.low_battery);
    }

    fn openrouter_cfg() -> AiCfg {
        AiCfg {
            model: "google/gemini-3.1-flash-lite".into(),
            endpoint: "https://openrouter.ai/api/v1/chat/completions".into(),
            ..AiCfg::default()
        }
    }

    #[test]
    fn openrouter_kept_while_its_key_exists() {
        let mut ai = openrouter_cfg();
        assert_eq!(migrate_ai(&mut ai, true), Migrated::default());
        assert_eq!(ai.endpoint, openrouter_cfg().endpoint);
        assert_eq!(ai.model, openrouter_cfg().model);
        assert_eq!(ai.key_var(), OPENROUTER_KEY_VAR);
    }

    #[test]
    fn openrouter_without_key_moves_to_gemini() {
        let mut ai = openrouter_cfg();
        assert_eq!(migrate_ai(&mut ai, false), Migrated { endpoint: true, model: true });
        assert_eq!(ai.endpoint, AiCfg::default().endpoint);
        assert_eq!(ai.model, AiCfg::default().model);
        assert_eq!(ai.key_var(), GEMINI_KEY_VAR);
    }

    #[test]
    fn gemini_and_custom_configs_untouched() {
        let mut gemini = AiCfg { model: "models/gemini-3.8-flash".into(), ..AiCfg::default() };
        assert_eq!(migrate_ai(&mut gemini, false), Migrated::default());
        assert_eq!(gemini.model, "models/gemini-3.8-flash");

        let mut local = AiCfg {
            endpoint: "http://localhost:11434/v1/chat/completions".into(),
            model: "library/llama".into(),
            ..AiCfg::default()
        };
        assert_eq!(migrate_ai(&mut local, false), Migrated::default());
        assert_eq!(local.model, "library/llama");
    }

    #[test]
    fn set_value_quotes_and_inserts() {
        let text = "[a]\nx = 1\n\n[b]\ny = 2\n";
        let v = toml_value("C:\\Users\\\"me\"").unwrap();
        let out = replace_value(text, "a", "p", &v);
        let c: toml::Table = toml::from_str(&out).unwrap();
        assert_eq!(c["a"]["p"].as_str(), Some("C:\\Users\\\"me\""));
        assert!(out.contains("x = 1\np = "), "inserted at the end of [a]: {out}");
        let out = replace_value(&out, "c", "list", &toml_value(&vec!["m", "t"]).unwrap());
        let c: toml::Table = toml::from_str(&out).unwrap();
        assert_eq!(c["c"]["list"].as_array().map(|a| a.len()), Some(2));
        let out = replace_value(&out, "b", "y", "3");
        assert!(out.contains("y = 3") && !out.contains("y = 2"));
    }

    #[test]
    fn provider_inferred_from_endpoint() {
        let c: Config = toml::from_str("[ai]\nendpoint = \"https://openrouter.ai/api/v1/chat/completions\"\n").unwrap();
        let c = c.sanitized();
        assert_eq!(c.ai.provider, "openrouter");
        assert_eq!(c.ai.key_var(), OPENROUTER_KEY_VAR);
        let d = Config::default().sanitized();
        assert_eq!(d.ai.provider, "gemini");
        assert_eq!(d.ai.endpoint(), PROVIDERS[0].endpoint);
    }

    fn as_toml(c: &Config) -> toml::Table {
        toml::Table::try_from(c).expect("config serializes")
    }

    #[test]
    fn template_matches_defaults_exactly() {
        // compared as loaded: `sanitized` fills in the provider
        let c: Config = toml::from_str(DEFAULT_TEMPLATE).expect("template must parse");
        let (got, want) = (as_toml(&c.sanitized()), as_toml(&Config::default().sanitized()));
        for (section, keys) in &want {
            for (key, v) in keys.as_table().into_iter().flatten() {
                assert_eq!(got[section].get(key), Some(v), "template [{section}] {key} differs from the default");
            }
        }
    }

    /// What the settings window does for every control: write one value back
    /// with `replace_value`. Each write must leave a file that still parses to
    /// the same settings, with the user's comments kept.
    #[test]
    fn settings_writes_round_trip() {
        let defaults = as_toml(&Config::default().sanitized());
        let comments = DEFAULT_TEMPLATE.lines().filter(|l| l.trim_start().starts_with('#')).count();
        for (section, keys) in &defaults {
            for (key, v) in keys.as_table().into_iter().flatten() {
                let out = replace_value(DEFAULT_TEMPLATE, section, key, &v.to_string());
                let c: Config = toml::from_str(&out).unwrap_or_else(|e| panic!("[{section}] {key}: {e}"));
                assert_eq!(as_toml(&c.sanitized()), defaults, "writing [{section}] {key} changed the settings");
                let kept = out.lines().filter(|l| l.trim_start().starts_with('#')).count();
                assert_eq!(kept, comments, "writing [{section}] {key} lost comments");
            }
        }
        // a module switch written from settings is read back
        let out = replace_value(DEFAULT_TEMPLATE, "modules", "updates", "false");
        let c: Config = toml::from_str(&out).unwrap();
        assert!(!c.modules.updates && c.modules.media);
    }

    /// The uninstaller deletes saved keys by name: every key the app can save
    /// must be in installer/dynamic-notch.iss.
    #[test]
    fn uninstaller_knows_every_saved_key() {
        let iss = include_str!("../installer/dynamic-notch.iss");
        let mut vars: Vec<&str> = PROVIDERS.iter().map(|p| p.key_var).collect();
        vars.push(CUSTOM_KEY_VAR);
        vars.extend(STT_PROVIDERS.iter().map(|p| p.key_var));
        for var in vars {
            let target = format!("'DynamicNotch/{var}'");
            assert!(iss.contains(&target), "the uninstaller does not remove {target}; add it to RemoveSavedKeys");
        }
    }

    #[test]
    fn voice_providers() {
        // an old file without `provider` stays on Groq
        let c: Config = toml::from_str("[voice]\nendpoint = \"https://api.groq.com/openai/v1\"\n").unwrap();
        let v = c.sanitized().voice;
        assert_eq!(v.provider, "groq");
        assert_eq!(v.key_var(), GROQ_KEY_VAR);
        // a self-hosted endpoint is a custom server
        let c: Config = toml::from_str("[voice]\nendpoint = \"http://localhost:8000/v1/\"\n").unwrap();
        let v = c.sanitized().voice;
        assert_eq!(v.provider, "custom");
        assert_eq!(v.endpoint(), "http://localhost:8000/v1");
        // switching resets both models to the provider's defaults
        let mut v = VoiceCfg::default();
        v.switch_provider("openai");
        assert_eq!(v.endpoint(), "https://api.openai.com/v1");
        assert_eq!((v.model.as_str(), v.cleanup_model.as_str()), ("gpt-transcribe", "gpt-6-luna"));
        assert_eq!(v.key_var(), OPENAI_KEY_VAR);
        v.switch_provider("groq");
        assert_eq!((v.model.as_str(), v.cleanup_model.as_str()), ("whisper-large-v3-turbo", "openai/gpt-oss-20b"));
        assert_eq!(v.endpoint(), "https://api.groq.com/openai/v1");
        // custom never inherits a preset URL: it asks for a server instead
        v.switch_provider("custom");
        assert_eq!(v.endpoint(), "");
        assert_eq!(v.missing().as_deref(), Some("Dictation needs a speech server address"));
        // a config.toml from before providers gets the key added, and keeps it
        let old = DEFAULT_TEMPLATE.replace("provider = \"groq\"\n", "");
        let out = replace_value(&old, "voice", "provider", "\"custom\"");
        let out = replace_value(&out, "voice", "endpoint", "\"http://localhost:8000/v1\"");
        let c: Config = toml::from_str(&out).unwrap();
        assert_eq!(c.sanitized().voice.provider().id, "custom");
        // the default config names the provider
        let c: Config = toml::from_str(DEFAULT_TEMPLATE).unwrap();
        assert_eq!(c.voice.provider, "groq");
    }

    /// The [voice] section 0.3.0 wrote, with another endpoint filled in.
    fn voice_030(endpoint: &str) -> VoiceCfg {
        let text = format!(
            "[hotkeys]\ndictate = \"Ctrl+Alt+D\"\n\n[media]\nvisualizer = true\n\n[voice]\n\
             model = \"whisper-large-v3-turbo\"\nendpoint = \"{endpoint}\"\nlanguage = \"\"\nvocabulary = []\n\
             cleanup = \"light\"\ncleanup_model = \"llama-3.1-8b-instant\"\nauto_paste = true\nmax_seconds = 300\n"
        );
        toml::from_str::<Config>(&text).unwrap().sanitized().voice
    }

    #[test]
    fn config_from_0_3_0() {
        let groq_only = |v: &str| (v == GROQ_KEY_VAR).then(|| "gsk".to_string());
        // the default file: Groq, its key, and a clean-up model that still exists
        let v = voice_030("https://api.groq.com/openai/v1");
        assert_eq!((v.provider.as_str(), v.model.as_str()), ("groq", "whisper-large-v3-turbo"));
        assert_eq!(v.cleanup_model, "openai/gpt-oss-20b");
        assert!(!v.legacy_key);
        assert_eq!(v.key_from(groq_only).as_deref(), Some("gsk"));
        assert_eq!(v.key_from(|_| None), None);
        // 0.3.0 sent GROQ_API_KEY to whatever endpoint was configured
        for (url, id) in [("http://localhost:8000/v1", "custom"), ("https://api.openai.com/v1", "openai")] {
            let mut v = voice_030(url);
            assert_eq!((v.provider.as_str(), v.endpoint()), (id, url));
            assert_eq!(v.key_from(groq_only).as_deref(), Some("gsk"), "{url}");
            assert_eq!(v.cleanup_model, "llama-3.1-8b-instant", "another server's models are left alone");
            // choosing a provider ends that: a Groq key never goes to someone else's server
            v.switch_provider("custom");
            assert_ne!(v.key_from(groq_only).as_deref(), Some("gsk"));
        }
        let c: Config = toml::from_str("[voice]\nprovider = \"custom\"\nendpoint = \"http://x/v1\"\n").unwrap();
        assert_eq!(c.sanitized().voice.key_from(groq_only).as_deref(), Some(""));
        // an unknown model the user typed is kept
        let c: Config = toml::from_str("[voice]\ncleanup_model = \"my/model\"\n").unwrap();
        assert_eq!(c.sanitized().voice.cleanup_model, "my/model");
    }

    #[test]
    fn partial_config() {
        let c: Config = toml::from_str("[appearance]\nblur = false\n").unwrap();
        assert!(!c.appearance.blur);
        assert_eq!(c.general.monitor, "primary");
    }
}
