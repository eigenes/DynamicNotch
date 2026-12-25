//! State shared by the settings pages and the wizard: the working copy of
//! the config, API key entry boxes with live checks, and the microphone test.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use serde::Serialize;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};

use crate::config::{self, Config, LoadResult};
use crate::gfx::ImageData;
use crate::setup::agent_hooks::{Agent, AgentStatus};
use crate::setup::claude_hook::{self, HookStatus};
use crate::setup::keycheck::{self, Check};
use crate::sys::dotenv::{self, KeySource};
use crate::sys::{audio, secrets, stt};
use crate::util::SendHwnd;
use crate::window::{CLASS_NAME, WM_APP_HOTKEYS};

use super::WM_PANEL_WAKE;

/// Pause (or resume) the notch's global shortcuts while one is recorded.
pub fn pause_hotkeys(pause: bool) {
    unsafe {
        if let Ok(h) = FindWindowW(CLASS_NAME, PCWSTR::null()) {
            let _ = PostMessageW(Some(h), WM_APP_HOTKEYS, WPARAM(if pause { 0 } else { 1 }), LPARAM(0));
        }
    }
}

/// A background job whose result the UI thread polls.
struct Job<T> {
    slot: Arc<Mutex<Option<T>>>,
    cancel: Arc<AtomicBool>,
}

impl<T: Send + 'static> Job<T> {
    fn spawn(hwnd: HWND, f: impl FnOnce(&AtomicBool) -> T + Send + 'static) -> Self {
        let slot = Arc::new(Mutex::new(None));
        let cancel = Arc::new(AtomicBool::new(false));
        let (s, c, h) = (slot.clone(), cancel.clone(), SendHwnd::new(hwnd));
        let _ = std::thread::Builder::new().name("panel-job".into()).spawn(move || {
            let r = f(&c);
            if !c.load(Ordering::Relaxed) {
                *s.lock().unwrap_or_else(|e| e.into_inner()) = Some(r);
                unsafe {
                    let _ = PostMessageW(Some(h.hwnd()), WM_PANEL_WAKE, WPARAM(0), LPARAM(0));
                }
            }
        });
        Self { slot, cancel }
    }

    fn take(&self) -> Option<T> {
        self.slot.lock().unwrap_or_else(|e| e.into_inner()).take()
    }
}

impl<T> Drop for Job<T> {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

/// Entry box for one API key (one per environment variable name).
#[derive(Default)]
pub struct KeyBox {
    pub input: String,
    pub show: bool,
    job: Option<Job<Check>>,
    /// The key the running check is for (saved when it passes).
    testing: Option<String>,
    /// What the running check is for: one key (OPENAI_API_KEY) serves both
    /// Ask AI and dictation, whose model lists must not mix.
    service: Option<&'static str>,
    pub result: Option<Check>,
    /// Short status after an action ("Saved", "Removed").
    pub note: Option<String>,
    /// The last check failed to reach the provider: offer "Save anyway".
    pub unsaved: Option<String>,
}

impl KeyBox {
    pub fn busy(&self) -> bool {
        self.job.is_some()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum MicState {
    Idle,
    Recording,
    Transcribing,
    Done(String),
    Failed(String),
}

pub struct Mic {
    pub state: Arc<Mutex<MicState>>,
    level: Arc<AtomicU32>,
    stop: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
}

impl Mic {
    fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(MicState::Idle)),
            level: Arc::new(AtomicU32::new(0)),
            stop: Arc::new(AtomicBool::new(false)),
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn state(&self) -> MicState {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn busy(&self) -> bool {
        matches!(self.state(), MicState::Recording | MicState::Transcribing)
    }

    /// Record up to `secs` seconds, then transcribe with the Groq key if
    /// there is one.
    pub fn start(&mut self, hwnd: HWND, cfg: config::VoiceCfg, secs: u32) {
        if self.busy() {
            return;
        }
        self.cancel.store(true, Ordering::Relaxed);
        self.stop = Arc::new(AtomicBool::new(false));
        self.cancel = Arc::new(AtomicBool::new(false));
        *self.state.lock().unwrap_or_else(|e| e.into_inner()) = MicState::Recording;
        let (state, level, stop, cancel) =
            (self.state.clone(), self.level.clone(), self.stop.clone(), self.cancel.clone());
        let h = SendHwnd::new(hwnd);
        let _ = std::thread::Builder::new().name("panel-mic".into()).spawn(move || {
            use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
            let wake = || unsafe {
                let _ = PostMessageW(Some(h.hwnd()), WM_PANEL_WAKE, WPARAM(0), LPARAM(0));
            };
            let set = |s: MicState| *state.lock().unwrap_or_else(|e| e.into_inner()) = s;
            unsafe {
                let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            }
            let r = audio::capture(&stop, secs, |l| level.store(l.to_bits(), Ordering::Relaxed));
            unsafe { CoUninitialize() };
            level.store(0, Ordering::Relaxed);
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            let samples = match r {
                Ok(s) => s,
                Err(e) => {
                    set(MicState::Failed(e));
                    wake();
                    return;
                }
            };
            if samples.len() < (audio::SAMPLE_RATE / 2) as usize || audio::rms(&samples) < 0.002 {
                set(MicState::Failed(
                    "Nothing was heard. Check that the right microphone is the Windows default.".into(),
                ));
                wake();
                return;
            }
            let (None, Some(key)) = (cfg.missing(), cfg.key()) else {
                let msg = match cfg.provider().id {
                    "custom" => "The microphone works. Set up the speech server to try transcription too.".into(),
                    _ => format!("The microphone works. Add a {} key to try transcription too.", cfg.provider().name),
                };
                set(MicState::Done(msg));
                wake();
                return;
            };
            set(MicState::Transcribing);
            wake();
            let wav = audio::wav(&samples);
            let s = match stt::transcribe(&cfg, &key, &wav, &cancel) {
                Ok(t) if t.text.trim().is_empty() => {
                    MicState::Failed("Transcribed, but no words were recognized.".into())
                }
                Ok(t) => MicState::Done(format!("“{}”", t.text.trim())),
                Err(e) => MicState::Failed(e),
            };
            if !cancel.load(Ordering::Relaxed) {
                set(s);
                wake();
            }
        });
    }

    pub fn stop_recording(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }

    fn shutdown(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        self.stop.store(true, Ordering::Relaxed);
    }
}

pub struct Shared {
    pub hwnd: HWND,
    pub cfg: Config,
    /// The config file has an error; edits are paused so they don't clobber it.
    pub cfg_error: Option<String>,
    pub keys: HashMap<&'static str, KeyBox>,
    /// Live model lists from passing key checks, by service id.
    pub models: HashMap<String, Vec<String>>,
    pub mic: Mic,
    pub hook: HookStatus,
    pub hook_note: Option<(bool, String)>,
    /// Codex / OpenCode setup, in `Agent::ALL` order.
    pub agents: Vec<(Agent, AgentStatus)>,
    pub agent_note: Option<(Agent, bool, String)>,
    pub monitors: usize,
    /// Artwork of what is playing now (for the wizard's notch illustration).
    pub cover: Option<ImageData>,
    cover_job: Option<Job<Option<(ImageData, bool)>>>,
    /// Background model list loads, by service id (one try per session).
    model_jobs: HashMap<&'static str, Job<Check>>,
    models_tried: Vec<String>,
}

impl Shared {
    pub fn new(hwnd: HWND) -> Self {
        let mut s = Self {
            hwnd,
            cfg: Config::default(),
            cfg_error: None,
            keys: HashMap::new(),
            models: HashMap::new(),
            mic: Mic::new(),
            hook: claude_hook::status(),
            hook_note: None,
            agents: agent_statuses(),
            agent_note: None,
            monitors: monitor_count(),
            cover: None,
            cover_job: None,
            model_jobs: HashMap::new(),
            models_tried: Vec::new(),
        };
        s.reload();
        s
    }

    /// Re-read config.toml (after outside edits).
    pub fn reload(&mut self) {
        match config::load() {
            LoadResult::Ok(c) => {
                self.cfg = c;
                self.cfg_error = None;
            }
            LoadResult::Invalid(e) => self.cfg_error = Some(e),
        }
        self.monitors = monitor_count();
        self.hook = claude_hook::status();
        self.agents = agent_statuses();
    }

    /// Persist one value (the caller already updated `self.cfg`).
    pub fn set<T: Serialize + ?Sized>(&self, section: &str, key: &str, value: &T) {
        if self.cfg_error.is_none() {
            config::set(section, key, value);
        }
    }

    pub fn key(&mut self, var: &'static str) -> &mut KeyBox {
        self.keys.entry(var).or_default()
    }

    /// Fetch the current track's artwork in the background.
    pub fn load_cover(&mut self) {
        if self.cover_job.is_none() && self.cover.is_none() {
            self.cover_job = Some(Job::spawn(self.hwnd, |_| {
                use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_MULTITHREADED};
                unsafe {
                    let _ = RoInitialize(RO_INIT_MULTITHREADED);
                }
                crate::modules::media::current_art()
            }));
        }
    }

    /// Load the live model list for `service` in the background, once, when
    /// a key (or, for "custom", an endpoint) is available.
    pub fn ensure_models(&mut self, service: &'static str, var: &'static str, endpoint: String) {
        let tried = format!("{service}\u{1}{endpoint}");
        if self.models.contains_key(service)
            || self.model_jobs.contains_key(service)
            || self.models_tried.contains(&tried)
        {
            return;
        }
        let key = dotenv::get(var).unwrap_or_default();
        if key.is_empty() && (!keycheck::key_optional(service) || endpoint.trim().is_empty()) {
            return;
        }
        self.models_tried.push(tried);
        self.model_jobs
            .insert(service, Job::spawn(self.hwnd, move |cancel| keycheck::check(service, &endpoint, &key, cancel)));
    }

    /// Collect finished background work.
    pub fn poll(&mut self) {
        let done: Vec<&'static str> =
            self.model_jobs.iter().filter_map(|(s, j)| j.slot.lock().ok()?.is_some().then_some(*s)).collect();
        for svc in done {
            if let Some(Check::Valid { models, .. }) = self.model_jobs.remove(svc).and_then(|j| j.take()) {
                if !models.is_empty() {
                    self.models.insert(svc.to_string(), models);
                }
            }
        }
        if let Some(r) = self.cover_job.as_ref().and_then(Job::take) {
            self.cover = r.map(|(img, _)| img);
            self.cover_job = None;
        }
        let mut found: Vec<(String, Vec<String>)> = Vec::new();
        for (var, kb) in self.keys.iter_mut() {
            let Some(job) = &kb.job else { continue };
            let Some(res) = job.take() else { continue };
            kb.job = None;
            let key = kb.testing.take().unwrap_or_default();
            kb.unsaved = None;
            match &res {
                Check::Valid { .. } | Check::Limited(_) if !key.is_empty() => {
                    match secrets::set(var, &key) {
                        Ok(()) => {
                            kb.input.clear();
                            kb.note = Some("Saved".into());
                        }
                        Err(e) => kb.note = Some(format!("Could not save the key: {e}")),
                    }
                    if let Check::Valid { models, .. } = &res {
                        if let Some(svc) = kb.service.or_else(|| service_for(var)) {
                            found.push((svc.to_string(), models.clone()));
                        }
                    }
                }
                Check::Valid { models, .. } => {
                    if let Some(svc) = kb.service.or_else(|| service_for(var)) {
                        found.push((svc.to_string(), models.clone()));
                    }
                }
                Check::Network(_) if !key.is_empty() => kb.unsaved = Some(key),
                _ => {}
            }
            kb.result = Some(res);
        }
        for (svc, models) in found {
            if !models.is_empty() {
                self.models.insert(svc, models);
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.keys.values().any(KeyBox::busy) || self.mic.busy()
    }

    /// Test `var`'s key for `service`: the typed one, else the stored one.
    pub fn test_key(&mut self, var: &'static str, service: &'static str, endpoint: String) {
        let hwnd = self.hwnd;
        let kb = self.key(var);
        let typed = kb.input.trim().to_string();
        let key = if typed.is_empty() { dotenv::get(var).unwrap_or_default() } else { typed.clone() };
        kb.note = None;
        kb.unsaved = None;
        if key.is_empty() && !keycheck::key_optional(service) {
            kb.result = Some(Check::Invalid("Paste a key first.".into()));
            return;
        }
        if let Some(p) = keycheck::format_problem(service, &key) {
            kb.result = Some(Check::Invalid(p));
            return;
        }
        kb.result = None;
        kb.testing = Some(typed);
        kb.service = Some(service);
        kb.job = Some(Job::spawn(hwnd, move |cancel| keycheck::check(service, &endpoint, &key, cancel)));
    }

    pub fn save_anyway(&mut self, var: &'static str) {
        let kb = self.key(var);
        if let Some(k) = kb.unsaved.take() {
            match secrets::set(var, &k) {
                Ok(()) => {
                    kb.input.clear();
                    kb.note = Some("Saved without checking".into());
                    kb.result = None;
                }
                Err(e) => kb.note = Some(format!("Could not save the key: {e}")),
            }
        }
    }

    pub fn remove_key(&mut self, var: &'static str) {
        self.models_tried.clear();
        let kb = self.key(var);
        kb.result = None;
        kb.unsaved = None;
        kb.note = Some(match secrets::delete(var) {
            Ok(()) => "Removed".into(),
            Err(e) => format!("Could not remove the key: {e}"),
        });
    }

    pub fn shutdown(&mut self) {
        self.keys.clear(); // drops jobs, which cancels them
        self.mic.shutdown();
    }
}

/// Human-readable source of a key, and whether it was saved by us.
pub fn key_source(var: &str) -> Option<(String, bool)> {
    let (_, src) = dotenv::lookup(var)?;
    Some(match src {
        KeySource::Env => (format!("From the {var} environment variable"), false),
        KeySource::File(p) => (format!("From {}", p.display()), false),
        KeySource::Vault => ("Saved in Windows Credential Manager".into(), true),
    })
}

fn service_for(var: &str) -> Option<&'static str> {
    if var == config::GROQ_KEY_VAR || var == config::CUSTOM_STT_KEY_VAR {
        return config::STT_PROVIDERS.iter().find(|p| p.key_var == var).map(|p| p.service);
    }
    config::PROVIDERS.iter().find(|p| p.key_var == var).map(|p| p.id)
}

fn monitor_count() -> usize {
    use windows::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_CMONITORS};
    unsafe { GetSystemMetrics(SM_CMONITORS) }.max(1) as usize
}

pub fn agent_statuses() -> Vec<(Agent, AgentStatus)> {
    Agent::ALL.into_iter().map(|a| (a, a.status())).collect()
}
