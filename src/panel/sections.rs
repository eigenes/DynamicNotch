//! The settings sections. Each draws its rows from the top of a column and
//! persists every change right away; the wizard reuses the same functions.

use std::collections::HashMap;

use crate::config::{self, Hotkeys, Modules, PROVIDERS, STT_PROVIDERS};
use crate::gfx::TextStyle;
use crate::setup::agent_hooks::AgentStatus;
use crate::setup::claude_hook::{self, HookStatus};
use crate::setup::keycheck::{self, Check};
use crate::sys::{self, state};
use crate::util::{palette, Color, Rect};

use super::kit::{self, col, glyph, Btn, Ctx, FieldEvent, FieldOpts, SlideEvent};
use super::shared::{self, MicState, Shared};

/// Width of the control column on the right of a row.
pub const CTRL_W: f32 = 290.0;
const ROW_GAP: f32 = 4.0;

/// Layout cursor: rows are stacked from `y` down.
pub struct Lay {
    pub x: f32,
    pub y: f32,
    pub w: f32,
}

impl Lay {
    pub fn new(x: f32, y: f32, w: f32) -> Self {
        Self { x, y, w }
    }
    pub fn take(&mut self, h: f32) -> Rect {
        let r = Rect::new(self.x, self.y, self.w, h);
        self.y += h + ROW_GAP;
        r
    }
}

/// A module as the settings know it.
pub struct ModInfo {
    pub id: &'static str,
    pub title: &'static str,
    pub glyph: char,
    pub desc: &'static str,
    /// Has a tab in the open notch.
    pub page: bool,
    /// Can show a small tile on the home page.
    pub tile: bool,
}

/// Every module, in built-in order (see `modules::all`).
pub const MODS: &[ModInfo] = &[
    ModInfo {
        id: "media",
        title: "Media",
        glyph: glyph::MUSIC,
        desc: "Now playing, artwork and controls",
        page: false,
        tile: false,
    },
    ModInfo {
        id: "timer",
        title: "Timer",
        glyph: glyph::TIMER,
        desc: "Timers and a stopwatch with a countdown ring",
        page: true,
        tile: true,
    },
    ModInfo {
        id: "stats",
        title: "System Stats",
        glyph: glyph::PULSE,
        desc: "CPU, RAM and GPU load on the home page",
        page: false,
        tile: true,
    },
    ModInfo {
        id: "voice",
        title: "Dictation",
        glyph: glyph::MIC,
        desc: "Speak and the text is typed for you (Groq)",
        page: true,
        tile: false,
    },
    ModInfo {
        id: "clipboard",
        title: "Clipboard",
        glyph: glyph::CLIPBOARD,
        desc: "Your recent copies, kept in memory only",
        page: true,
        tile: true,
    },
    ModInfo {
        id: "downloads",
        title: "Downloads",
        glyph: glyph::DOWNLOAD,
        desc: "Browser downloads with progress and a peek when done",
        page: true,
        tile: true,
    },
    ModInfo {
        id: "shelf",
        title: "Shelf",
        glyph: glyph::PACKAGE,
        desc: "Drop files on the notch, drag them out later",
        page: true,
        tile: true,
    },
    ModInfo {
        id: "ports",
        title: "Dev Servers",
        glyph: glyph::GLOBE,
        desc: "Local dev servers on localhost",
        page: true,
        tile: true,
    },
    ModInfo {
        id: "ai",
        title: "Ask AI",
        glyph: glyph::SPARKLE,
        desc: "Quick questions with streamed answers",
        page: true,
        tile: false,
    },
    ModInfo {
        id: "privacy",
        title: "Mic & Camera",
        glyph: glyph::CAMERA,
        desc: "A dot while an app uses your mic or camera",
        page: false,
        tile: false,
    },
    ModInfo {
        id: "battery",
        title: "Battery",
        glyph: glyph::BATTERY,
        desc: "Charge level and plug-in peeks",
        page: false,
        tile: false,
    },
    ModInfo {
        id: "locks",
        title: "Lock Keys",
        glyph: glyph::LOCK,
        desc: "A peek when Caps Lock or Num Lock changes",
        page: false,
        tile: false,
    },
    ModInfo {
        id: "osd",
        title: "Volume & Brightness",
        glyph: glyph::VOLUME,
        desc: "Replaces the Windows volume flyout",
        page: false,
        tile: false,
    },
    ModInfo {
        id: "bluetooth",
        title: "Bluetooth",
        glyph: glyph::BLUETOOTH,
        desc: "Connect peeks with the device's battery",
        page: false,
        tile: false,
    },
    ModInfo {
        id: "updates",
        title: "Updates",
        glyph: glyph::SYNC,
        desc: "A daily check for a new release on GitHub",
        page: false,
        tile: false,
    },
];

pub fn mod_info(id: &str) -> Option<&'static ModInfo> {
    MODS.iter().find(|m| m.id == id)
}

fn module_flag<'a>(m: &'a mut Modules, id: &str) -> Option<&'a mut bool> {
    Some(match id {
        "media" => &mut m.media,
        "timer" => &mut m.timer,
        "downloads" => &mut m.downloads,
        "privacy" => &mut m.privacy,
        "clipboard" => &mut m.clipboard,
        "battery" => &mut m.battery,
        "ai" => &mut m.ai,
        "voice" => &mut m.voice,
        "shelf" => &mut m.shelf,
        "ports" => &mut m.ports,
        "locks" => &mut m.locks,
        "osd" => &mut m.osd,
        "bluetooth" => &mut m.bluetooth,
        "stats" => &mut m.stats,
        "updates" => &mut m.updates,
        _ => return None,
    })
}

// ---------------------------------------------------------------------------
// Row helpers
// ---------------------------------------------------------------------------

fn ts(size: f32, c: Color) -> TextStyle {
    TextStyle::new(size, c)
}

/// Page heading with an optional intro paragraph.
pub fn heading(cx: &mut Ctx, l: &mut Lay, title: &str, intro: &str) {
    cx.text(title, Rect::new(l.x, l.y, l.w, 34.0), ts(24.0, palette::TEXT).semibold().display());
    l.y += 38.0;
    if !intro.is_empty() {
        l.y += cx.para(intro, l.x, l.y, l.w.min(620.0), ts(13.5, palette::TEXT_DIM)) + 6.0;
    }
    l.y += 14.0;
}

/// Small caps label above a group of rows.
pub fn group(cx: &mut Ctx, l: &mut Lay, label: &str) {
    l.y += 10.0;
    cx.text(label, Rect::new(l.x + 2.0, l.y, l.w, 18.0), ts(12.0, palette::TEXT_DIM).semibold());
    l.y += 24.0;
}

/// A setting row: label and description on the left; returns the rect for
/// the control on the right (`ctrl_w` wide, 32 tall, vertically centred).
pub fn row(cx: &mut Ctx, l: &mut Lay, label: &str, desc: &str, ctrl_w: f32) -> Rect {
    let text_w = l.w - ctrl_w - 52.0;
    let desc_h = if desc.is_empty() { 0.0 } else { cx.p.measure_wrapped(desc, &ts(12.5, palette::TEXT_DIM), text_w) };
    let h = (if desc.is_empty() { 52.0 } else { 34.0 + desc_h + 12.0 }).max(56.0);
    let r = l.take(h);
    cx.p.fill_rounded(r, 10.0, Color::white(0.045));
    let ty = if desc.is_empty() { r.cy() - 10.0 } else { r.y + 13.0 };
    cx.text(label, Rect::new(r.x + 18.0, ty, text_w, 20.0), ts(14.0, palette::TEXT).medium());
    if !desc.is_empty() {
        cx.para(desc, r.x + 18.0, ty + 22.0, text_w, ts(12.5, palette::TEXT_DIM));
    }
    Rect::new(r.right() - 16.0 - ctrl_w, r.cy() - 16.0, ctrl_w, 32.0)
}

pub fn toggle_row(cx: &mut Ctx, l: &mut Lay, key: &str, label: &str, desc: &str, v: &mut bool) -> bool {
    let c = row(cx, l, label, desc, 60.0);
    cx.toggle(key, c, v)
}

/// Slider with its value shown to the left. Returns true when the value
/// should be persisted (released, or nudged with the wheel).
#[allow(clippy::too_many_arguments)]
pub fn slider_row(
    cx: &mut Ctx,
    l: &mut Lay,
    key: &str,
    label: &str,
    desc: &str,
    v: &mut f32,
    (min, max, step): (f32, f32, f32),
    fmt: impl Fn(f32) -> String,
) -> bool {
    let c = row(cx, l, label, desc, CTRL_W);
    let val = Rect::new(c.x, c.y, 64.0, c.h);
    cx.text(&fmt(*v), val, ts(13.0, palette::TEXT_DIM).right());
    let ev = cx.slider(key, Rect::new(c.x + 74.0, c.y, c.w - 74.0, c.h), v, min, max, step);
    ev == SlideEvent::Done
}

/// Text setting that only persists on Enter / leaving the field. `current`
/// is what config holds; the draft lives in `drafts` while editing.
pub fn text_setting(
    cx: &mut Ctx,
    drafts: &mut HashMap<String, String>,
    key: &str,
    r: Rect,
    current: &str,
    o: FieldOpts,
) -> Option<String> {
    let wid = kit::id(key);
    let editing = cx.kit.editing(wid);
    let d = drafts.entry(key.to_string()).or_insert_with(|| current.to_string());
    if !editing {
        *d = current.to_string();
    }
    match cx.field(key, r, d, o) {
        FieldEvent::Commit => {
            let v = d.clone();
            (v != current).then_some(v)
        }
        _ => None,
    }
}

fn status_line(cx: &mut Ctx, x: f32, y: f32, w: f32, g: char, c: Color, msg: &str) -> f32 {
    cx.glyph(g, Rect::new(x, y, 16.0, 20.0), 12.0, c);
    cx.para(msg, x + 22.0, y + 1.0, w - 22.0, ts(13.0, c.lerp(palette::TEXT, 0.35))).max(18.0) + 6.0
}

fn spinner(cx: &mut Ctx, x: f32, y: f32) {
    let t = crate::ui::epoch_secs() * 5.0;
    cx.p.arc(x, y, 6.0, t, 4.2, 2.0, palette::TEXT_DIM);
    cx.kit.animating = true;
}

/// Comma-separated list <-> Vec.
fn split_list(s: &str) -> Vec<String> {
    s.split(',').map(|p| p.trim().to_string()).filter(|p| !p.is_empty()).collect()
}

fn join<T: ToString>(v: &[T]) -> String {
    v.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
}

// ---------------------------------------------------------------------------
// Composite widgets
// ---------------------------------------------------------------------------

/// Key entry for `var`: where the current key comes from, a masked field,
/// Test & save, the result, and where to get a key.
pub fn key_box(
    cx: &mut Ctx,
    sh: &mut Shared,
    l: &mut Lay,
    var: &'static str,
    service: &'static str,
    endpoint: &str,
    get_url: &str,
) {
    let top = l.y;
    let inner = Rect::new(l.x + 18.0, l.y + 16.0, l.w - 36.0, 0.0);
    let mut y = inner.y;
    cx.text(&format!("API key  ·  {var}"), Rect::new(inner.x, y, inner.w, 20.0), ts(14.0, palette::TEXT).medium());
    y += 26.0;
    // where the active key comes from
    let src = shared::key_source(var);
    let saved_here = src.as_ref().is_some_and(|s| s.1);
    match &src {
        Some((msg, true)) => y += status_line(cx, inner.x, y, inner.w - 120.0, glyph::KEY, palette::GREEN, msg),
        Some((msg, false)) => {
            let m = format!("{msg}. It takes priority over a key saved here.");
            y += status_line(cx, inner.x, y, inner.w - 120.0, glyph::INFO, palette::TEAL, &m)
        }
        None if keycheck::key_optional(service) => {
            y += status_line(
                cx,
                inner.x,
                y,
                inner.w,
                glyph::INFO,
                palette::TEXT_DIM,
                "Optional: local servers usually need no key.",
            )
        }
        None => y += status_line(cx, inner.x, y, inner.w, glyph::WARNING, palette::ORANGE, "No key yet."),
    }
    if saved_here {
        let rb = Rect::new(inner.right() - 100.0, inner.y + 22.0, 100.0, 28.0);
        if cx.button_g(&format!("{var}.remove"), rb, Some(glyph::TRASH), "Remove", Btn::Danger, true) {
            sh.remove_key(var);
        }
    }
    y += 4.0;
    // field + eye + test
    let busy = sh.key(var).busy();
    let bw = 120.0;
    let fr = Rect::new(inner.x, y, inner.w - bw - 46.0, 34.0);
    let eye = Rect::new(fr.right() + 6.0, y + 2.0, 30.0, 30.0);
    let br = Rect::new(inner.right() - bw, y, bw, 34.0);
    let placeholder = if src.is_some() { "Paste a new key to replace it…" } else { "Paste your key…" };
    let kb = sh.key(var);
    let show = kb.show;
    let ev = cx.field(
        &format!("{var}.field"),
        fr,
        &mut kb.input,
        FieldOpts { placeholder, password: !show, mono: true, ..Default::default() },
    );
    if cx.icon_button(
        &format!("{var}.eye"),
        eye,
        if show { glyph::EYE_OFF } else { glyph::EYE },
        palette::TEXT_DIM,
        true,
    ) {
        let kb = sh.key(var);
        kb.show = !kb.show;
    }
    let label = if sh.key(var).input.trim().is_empty() && src.is_some() { "Test key" } else { "Test & save" };
    let can_test = !busy && (src.is_some() || !sh.key(var).input.trim().is_empty() || keycheck::key_optional(service));
    let enter =
        ev == FieldEvent::Commit && !sh.key(var).input.trim().is_empty() && cx.input.keys.iter().any(|k| k.vk == 0x0D);
    if (cx.button(&format!("{var}.test"), br, label, Btn::Primary, can_test) || enter) && !busy {
        sh.test_key(var, service, endpoint.to_string());
    }
    y += 42.0;
    // result
    let kb = sh.key(var);
    let note = kb.note.clone();
    let unsaved = kb.unsaved.is_some();
    if busy {
        spinner(cx, inner.x + 8.0, y + 10.0);
        cx.text(
            "Checking with the provider…",
            Rect::new(inner.x + 22.0, y, inner.w, 20.0),
            ts(13.0, palette::TEXT_DIM),
        );
        y += 26.0;
    } else if let Some(r) = kb.result.clone() {
        let saved = note.as_deref() == Some("Saved");
        y += match r {
            Check::Valid { models, note: extra } => {
                let mut m =
                    if saved { "The key works and is saved.".to_string() } else { "The key works.".to_string() };
                if !models.is_empty() {
                    m.push_str(&format!(" {} models available.", models.len()));
                }
                if let Some(e) = extra {
                    m.push(' ');
                    m.push_str(&e);
                }
                status_line(cx, inner.x, y, inner.w, glyph::CHECK, palette::GREEN, &m)
            }
            Check::Invalid(e) => status_line(cx, inner.x, y, inner.w, glyph::ERROR, palette::RED, &e),
            Check::Limited(e) => {
                let m = if saved { format!("{e} The key itself is valid and was saved.") } else { e };
                status_line(cx, inner.x, y, inner.w, glyph::WARNING, palette::ORANGE, &m)
            }
            Check::Network(e) => status_line(
                cx,
                inner.x,
                y,
                inner.w - 130.0,
                glyph::WARNING,
                palette::ORANGE,
                &format!("Could not reach the provider: {e}"),
            ),
        };
        if unsaved {
            let r = Rect::new(inner.right() - 120.0, y - 30.0, 120.0, 28.0);
            if cx.button(&format!("{var}.anyway"), r, "Save anyway", Btn::Secondary, true) {
                sh.save_anyway(var);
            }
        }
    } else if let Some(n) = note {
        y += status_line(cx, inner.x, y, inner.w, glyph::CHECK, palette::TEXT_DIM, &n);
    }
    if !get_url.is_empty() {
        let label = format!("Get a key at {}", get_url.trim_start_matches("https://"));
        if cx.link(&format!("{var}.get"), inner.x, y, &label) {
            sys::shell_open(get_url);
        }
        y += 24.0;
    }
    y += 12.0;
    let card = Rect::new(l.x, top, l.w, y - top);
    // background behind what was drawn: a faint outline keeps it light
    cx.p.stroke_rounded(card.inset(0.5), 10.0, 1.0, Color::white(0.08));
    l.y = y + ROW_GAP;
}

/// Record a few seconds and transcribe them.
pub fn mic_test(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    let st = sh.mic.state();
    let c = row(
        cx,
        l,
        "Test your microphone",
        "Records up to 5 seconds from the default microphone, then transcribes it with your Groq key.",
        170.0,
    );
    match st {
        MicState::Recording => {
            if cx.button_g("mic.stop", c, Some(glyph::STOP), "Stop", Btn::Secondary, true) {
                sh.mic.stop_recording();
            }
        }
        MicState::Transcribing => {
            cx.button("mic.wait", c, "Transcribing…", Btn::Secondary, false);
        }
        _ => {
            if cx.button_g("mic.start", c, Some(glyph::MIC), "Start test", Btn::Secondary, true) {
                let cfg = sh.cfg.voice.clone();
                sh.mic.start(sh.hwnd, cfg, 5);
            }
        }
    }
    let x = l.x + 18.0;
    let w = l.w - 36.0;
    match sh.mic.state() {
        MicState::Recording => {
            let lv = sh.mic.level().clamp(0.0, 1.0);
            let bar = Rect::new(x, l.y + 4.0, w, 8.0);
            cx.p.fill_rounded(bar, 4.0, Color::white(0.1));
            cx.p.fill_rounded(Rect::new(bar.x, bar.y, (bar.w * lv).max(8.0), 8.0), 4.0, palette::GREEN);
            cx.kit.animating = true;
            l.y += 22.0;
        }
        MicState::Transcribing => {
            spinner(cx, x + 8.0, l.y + 10.0);
            cx.text("Sending to Groq…", Rect::new(x + 22.0, l.y, w, 20.0), ts(13.0, palette::TEXT_DIM));
            l.y += 28.0;
        }
        MicState::Done(t) => l.y += status_line(cx, x, l.y, w, glyph::CHECK, palette::GREEN, &t) + 6.0,
        MicState::Failed(e) => l.y += status_line(cx, x, l.y, w, glyph::ERROR, palette::RED, &e) + 6.0,
        MicState::Idle => {}
    }
}

// ---------------------------------------------------------------------------
// Sections
// ---------------------------------------------------------------------------

pub struct Section {
    pub id: &'static str,
    pub title: &'static str,
    pub glyph: char,
}

pub const SECTIONS: &[Section] = &[
    Section { id: "general", title: "General", glyph: glyph::SETTINGS },
    Section { id: "appearance", title: "Appearance", glyph: glyph::BRUSH },
    Section { id: "layout", title: "Layout", glyph: glyph::LAYOUT },
    Section { id: "modules", title: "Modules", glyph: glyph::APPS },
    Section { id: "hotkeys", title: "Shortcuts", glyph: glyph::KEYBOARD },
    Section { id: "ai", title: "Ask AI", glyph: glyph::SPARKLE },
    Section { id: "dictation", title: "Dictation", glyph: glyph::MIC },
    Section { id: "media", title: "Media", glyph: glyph::MUSIC },
    Section { id: "timer", title: "Timer", glyph: glyph::TIMER },
    Section { id: "clipboard", title: "Clipboard", glyph: glyph::CLIPBOARD },
    Section { id: "downloads", title: "Downloads", glyph: glyph::DOWNLOAD },
    Section { id: "battery", title: "Battery", glyph: glyph::BATTERY },
    Section { id: "locks", title: "Lock Keys", glyph: glyph::LOCK },
    Section { id: "shelf", title: "Shelf", glyph: glyph::PACKAGE },
    Section { id: "ports", title: "Dev Servers", glyph: glyph::GLOBE },
    Section { id: "osd", title: "Volume & Brightness", glyph: glyph::VOLUME },
    Section { id: "bluetooth", title: "Bluetooth", glyph: glyph::BLUETOOTH },
    Section { id: "claude", title: "Claude Code", glyph: glyph::CODE },
    Section { id: "agents", title: "Codex & OpenCode", glyph: glyph::CODE },
    Section { id: "about", title: "About", glyph: glyph::HELP },
];

/// Per-window scratch state for the sections.
#[derive(Default)]
pub struct Scratch {
    pub drafts: HashMap<String, String>,
    pub confirm_reset: bool,
}

pub fn draw(id: &str, cx: &mut Ctx, sh: &mut Shared, sc: &mut Scratch, l: &mut Lay) {
    match id {
        "general" => general(cx, sh, l),
        "appearance" => appearance(cx, sh, sc, l),
        "layout" => layout(cx, sh, l),
        "modules" => modules(cx, sh, l, true),
        "hotkeys" => hotkeys(cx, sh, l, true),
        "ai" => ai(cx, sh, sc, l, true),
        "dictation" => dictation(cx, sh, sc, l, true),
        "media" => media(cx, sh, l),
        "timer" => timer(cx, sh, sc, l),
        "clipboard" => clipboard(cx, sh, l),
        "downloads" => downloads(cx, sh, sc, l),
        "battery" => battery(cx, sh, l),
        "locks" => locks(cx, sh, l),
        "shelf" => shelf(cx, sh, l),
        "ports" => ports(cx, sh, sc, l),
        "osd" => osd(cx, sh, l),
        "bluetooth" => bluetooth(cx, sh, l),
        "claude" => claude(cx, sh, l, true),
        "agents" => agents(cx, sh, l),
        _ => about(cx, sh, sc, l),
    }
}

pub fn general(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    heading(cx, l, "General", "Where the notch lives and how it behaves.");
    look_rows(cx, sh, l);
    let g = &mut sh.cfg.general;
    group(cx, l, "Behavior");
    if toggle_row(
        cx,
        l,
        "gen.hover",
        "Open on hover",
        "Hover the notch to open it; it closes when the mouse leaves.",
        &mut g.expand_on_hover,
    ) {
        sh.set("general", "expand_on_hover", &sh.cfg.general.expand_on_hover);
    }
    let g = &mut sh.cfg.general;
    let mut d = g.hover_delay_ms as f32;
    if slider_row(
        cx,
        l,
        "gen.hdelay",
        "Hover delay",
        "How long to hover before it opens.",
        &mut d,
        (0.0, 1000.0, 10.0),
        |v| format!("{v:.0} ms"),
    ) {
        sh.cfg.general.hover_delay_ms = d as u32;
        sh.set("general", "hover_delay_ms", &(d as u32));
    } else {
        g.hover_delay_ms = d as u32;
    }
    let g = &mut sh.cfg.general;
    let mut d = g.collapse_delay_ms as f32;
    if slider_row(
        cx,
        l,
        "gen.cdelay",
        "Close delay",
        "How long the notch stays open after the mouse leaves.",
        &mut d,
        (0.0, 1000.0, 10.0),
        |v| format!("{v:.0} ms"),
    ) {
        sh.cfg.general.collapse_delay_ms = d as u32;
        sh.set("general", "collapse_delay_ms", &(d as u32));
    } else {
        g.collapse_delay_ms = d as u32;
    }
}

/// Monitor, idle style, fullscreen and startup rows (also in the wizard).
pub fn look_rows(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    group(cx, l, "Display");
    // monitor
    let mut items = vec!["Primary monitor".to_string(), "Follow the active window".to_string()];
    for i in 0..sh.monitors {
        items.push(format!("Monitor {}", i + 1));
    }
    let mut sel = match sh.cfg.general.monitor.as_str() {
        "primary" => 0,
        "active" => 1,
        n => n.parse::<usize>().map(|n| n + 1).unwrap_or(0),
    };
    let c = row(cx, l, "Screen", "Which monitor shows the notch.", 240.0);
    if cx.dropdown("gen.monitor", c, &items, &mut sel, "Primary monitor") {
        let v = match sel {
            0 => "primary".to_string(),
            1 => "active".to_string(),
            n => (n - 1).to_string(),
        };
        sh.cfg.general.monitor = v.clone();
        sh.set("general", "monitor", &v);
    }
    // idle style
    let styles = ["notch", "pill", "hidden"];
    let mut sel = styles.iter().position(|s| *s == sh.cfg.general.idle_style).unwrap_or(0);
    let c =
        row(cx, l, "When idle", "Notch: always visible. Pill: a slim line. Hidden: only on activity or hover.", 240.0);
    if cx.segmented("gen.idle", c, &["Notch", "Pill", "Hidden"], &mut sel) {
        sh.cfg.general.idle_style = styles[sel].to_string();
        sh.set("general", "idle_style", styles[sel]);
    }
    if toggle_row(
        cx,
        l,
        "gen.fs",
        "Hide during fullscreen",
        "Get out of the way while a video, game or presentation fills the screen the notch is on.",
        &mut sh.cfg.general.hide_in_fullscreen,
    ) {
        sh.set("general", "hide_in_fullscreen", &sh.cfg.general.hide_in_fullscreen);
    }
    if toggle_row(
        cx,
        l,
        "gen.auto",
        "Start with Windows",
        "Launch the notch when you sign in.",
        &mut sh.cfg.general.start_with_windows,
    ) {
        sh.set("general", "start_with_windows", &sh.cfg.general.start_with_windows);
    }
}

pub fn appearance(cx: &mut Ctx, sh: &mut Shared, sc: &mut Scratch, l: &mut Lay) {
    heading(cx, l, "Appearance", "Size, glass and motion. Changes show on the notch right away.");
    group(cx, l, "Glass");
    if toggle_row(
        cx,
        l,
        "ap.blur",
        "Frosted glass",
        "Blur what is behind the open notch (Windows 11 looks best).",
        &mut sh.cfg.appearance.blur,
    ) {
        sh.set("appearance", "blur", &sh.cfg.appearance.blur);
    }
    if toggle_row(cx, l, "ap.shadow", "Shadow", "A soft shadow under the open notch.", &mut sh.cfg.appearance.shadow) {
        sh.set("appearance", "shadow", &sh.cfg.appearance.shadow);
    }
    let pct = |v: f32| format!("{:.0}%", v * 100.0);
    let a = &mut sh.cfg.appearance;
    if slider_row(
        cx,
        l,
        "ap.eop",
        "Open opacity",
        "Lower shows more of the glass.",
        &mut a.expanded_opacity,
        (0.2, 1.0, 0.01),
        pct,
    ) {
        sh.set("appearance", "expanded_opacity", &round2(sh.cfg.appearance.expanded_opacity));
    }
    let a = &mut sh.cfg.appearance;
    if slider_row(
        cx,
        l,
        "ap.cop",
        "Closed opacity",
        "100% is solid black, like a real notch.",
        &mut a.collapsed_opacity,
        (0.2, 1.0, 0.01),
        pct,
    ) {
        sh.set("appearance", "collapsed_opacity", &round2(sh.cfg.appearance.collapsed_opacity));
    }
    group(cx, l, "Accent color");
    let auto = sh.cfg.appearance.accent.eq_ignore_ascii_case("auto");
    let c = row(cx, l, "Accent", "Taken from the album art, or a fixed color.", CTRL_W);
    let mut sel = if auto { 0 } else { 1 };
    if cx.segmented("ap.accmode", Rect::new(c.x, c.y, 130.0, c.h), &["Auto", "Fixed"], &mut sel) {
        let v = if sel == 0 { "auto".to_string() } else { "#0A84FF".to_string() };
        sh.cfg.appearance.accent = v.clone();
        sh.set("appearance", "accent", &v);
    }
    if !auto {
        let cur = sh.cfg.appearance.accent.clone();
        let sw = Rect::new(c.x + 140.0, c.y + 4.0, 24.0, 24.0);
        cx.p.fill_rounded(sw, 6.0, Color::parse(&cur).unwrap_or(col::ACCENT));
        let fr = Rect::new(sw.right() + 8.0, c.y, c.right() - sw.right() - 8.0, c.h);
        if let Some(v) = text_setting(
            cx,
            &mut sc.drafts,
            "ap.acc",
            fr,
            &cur,
            FieldOpts { placeholder: "#RRGGBB", mono: true, ..Default::default() },
        ) {
            let v = if v.starts_with('#') { v } else { format!("#{v}") };
            if Color::parse(&v).is_some() {
                sh.cfg.appearance.accent = v.clone();
                sh.set("appearance", "accent", &v);
            }
        }
        // swatches
        let colors = ["#0A84FF", "#30D158", "#FF9F0A", "#FF375F", "#BF5AF2", "#64D2FF", "#FFD60A", "#F2F2F7"];
        let mut x = l.x + 18.0;
        let y = l.y;
        for hex in colors {
            let r = Rect::new(x, y, 26.0, 26.0);
            let col = Color::parse(hex).unwrap_or(col::ACCENT);
            cx.p.fill_circle(r.cx(), r.cy(), 11.0, col);
            if sh.cfg.appearance.accent.eq_ignore_ascii_case(hex) {
                cx.p.stroke_circle(r.cx(), r.cy(), 13.5, 2.0, Color::white(0.9));
            }
            if cx.icon_button(&format!("ap.sw.{hex}"), r, ' ', col, true) {
                sh.cfg.appearance.accent = hex.to_string();
                sh.set("appearance", "accent", hex);
            }
            x += 34.0;
        }
        l.y += 34.0;
    }
    group(cx, l, "Size");
    let px = |v: f32| format!("{v:.0} px");
    let a = &mut sh.cfg.appearance;
    if slider_row(cx, l, "ap.nw", "Notch width", "", &mut a.notch_width, (80.0, 600.0, 2.0), px) {
        sh.set("appearance", "notch_width", &sh.cfg.appearance.notch_width.round());
    }
    let a = &mut sh.cfg.appearance;
    if slider_row(cx, l, "ap.nh", "Notch height", "", &mut a.notch_height, (18.0, 64.0, 1.0), px) {
        sh.set("appearance", "notch_height", &sh.cfg.appearance.notch_height.round());
    }
    let a = &mut sh.cfg.appearance;
    if slider_row(cx, l, "ap.ew", "Open width", "", &mut a.expanded_width, (420.0, 1000.0, 10.0), px) {
        sh.set("appearance", "expanded_width", &sh.cfg.appearance.expanded_width.round());
    }
    let a = &mut sh.cfg.appearance;
    if slider_row(
        cx,
        l,
        "ap.scale",
        "Scale",
        "On top of the Windows display scaling.",
        &mut a.scale,
        (0.5, 2.5, 0.05),
        |v| format!("{v:.2}×"),
    ) {
        sh.set("appearance", "scale", &round2(sh.cfg.appearance.scale));
    }
    group(cx, l, "Motion");
    let a = &mut sh.cfg.appearance;
    if slider_row(
        cx,
        l,
        "ap.bounce",
        "Bounce",
        "0 = no overshoot, 1 = very bouncy.",
        &mut a.bounce,
        (0.0, 1.0, 0.05),
        |v| format!("{v:.2}"),
    ) {
        sh.set("appearance", "bounce", &round2(sh.cfg.appearance.bounce));
    }
    let a = &mut sh.cfg.appearance;
    if slider_row(cx, l, "ap.speed", "Animation speed", "", &mut a.animation_speed, (0.25, 4.0, 0.05), |v| {
        format!("{v:.2}×")
    }) {
        sh.set("appearance", "animation_speed", &round2(sh.cfg.appearance.animation_speed));
    }
}

fn round2(v: f32) -> f64 {
    ((v as f64) * 100.0).round() / 100.0
}

/// Tab order and visibility, and the home page cards.
pub fn layout(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    heading(
        cx,
        l,
        "Layout",
        "Arrange the open notch. Drag the handles to reorder. Hidden tabs keep working: their shortcuts and peeks still open them.",
    );
    group(cx, l, "Tab bar");
    // the current order: configured ids first, then the rest in built-in order
    let lay = sh.cfg.layout.clone();
    let mut order: Vec<&'static ModInfo> = lay.tabs.iter().filter_map(|t| mod_info(t)).filter(|m| m.page).collect();
    for m in MODS.iter().filter(|m| m.page) {
        if !order.iter().any(|o| o.id == m.id) {
            order.push(m);
        }
    }
    // Home is always first
    let home = l.take(44.0);
    cx.p.fill_rounded(home, 10.0, Color::white(0.03));
    cx.glyph(glyph::HOME, Rect::new(home.x + 34.0, home.y, 24.0, home.h), 14.0, palette::TEXT_DIM);
    cx.text("Home", Rect::new(home.x + 66.0, home.y, 200.0, home.h), ts(14.0, palette::TEXT_DIM).medium());
    cx.text(
        "always first",
        Rect::new(home.right() - 200.0, home.y, 184.0, home.h),
        ts(12.5, palette::TEXT_FAINT).right(),
    );

    let top = Rect::new(l.x, l.y, l.w, 0.0);
    let mut hidden = lay.hidden_tabs.clone();
    let mut hidden_changed = false;
    let modules = sh.cfg.modules.clone();
    let changed = cx.reorder("lay.tabs", top, 44.0, &mut order, |cx, r, m, _| {
        let on = modules.is_enabled(m.id);
        cx.glyph(
            m.glyph,
            Rect::new(r.x + 4.0, r.y, 24.0, r.h),
            14.0,
            if on { palette::TEXT } else { palette::TEXT_FAINT },
        );
        cx.text(
            m.title,
            Rect::new(r.x + 36.0, r.y, 220.0, r.h),
            ts(14.0, if on { palette::TEXT } else { palette::TEXT_FAINT }).medium(),
        );
        if !on {
            cx.text("module off", Rect::new(r.x + 200.0, r.y, 120.0, r.h), ts(12.0, palette::TEXT_FAINT));
        }
        let mut shown = !hidden.iter().any(|h| h == m.id);
        cx.text(
            if shown { "Shown" } else { "Hidden" },
            Rect::new(r.right() - 140.0, r.y, 70.0, r.h),
            ts(12.5, palette::TEXT_DIM).right(),
        );
        if cx.toggle(&format!("lay.tab.{}", m.id), Rect::new(r.x, r.y, r.w - 14.0, r.h), &mut shown) {
            if shown {
                hidden.retain(|h| h != m.id);
            } else {
                hidden.push(m.id.to_string());
            }
            hidden_changed = true;
        }
    });
    l.y += Ctx::reorder_height(order.len(), 44.0) + 8.0;
    if changed {
        let ids: Vec<String> = order.iter().map(|m| m.id.to_string()).collect();
        sh.cfg.layout.tabs = ids.clone();
        sh.set("layout", "tabs", &ids);
    }
    if hidden_changed {
        sh.cfg.layout.hidden_tabs = hidden.clone();
        sh.set("layout", "hidden_tabs", &hidden);
    }
    let b = Rect::new(l.x, l.y, 150.0, 30.0);
    if cx.button(
        "lay.tabs.reset",
        b,
        "Reset tab order",
        Btn::Ghost,
        !lay.tabs.is_empty() || !lay.hidden_tabs.is_empty(),
    ) {
        sh.cfg.layout.tabs.clear();
        sh.cfg.layout.hidden_tabs.clear();
        sh.set("layout", "tabs", &Vec::<String>::new());
        sh.set("layout", "hidden_tabs", &Vec::<String>::new());
    }
    l.y += 38.0;

    group(cx, l, "Home page");
    let mut sel = if sh.cfg.layout.home_large == "clock" { 1 } else { 0 };
    let c = row(cx, l, "Large card", "Media shows what is playing and falls back to the clock.", 200.0);
    if cx.segmented("lay.large", c, &["Media", "Clock"], &mut sel) {
        let v = if sel == 1 { "clock" } else { "media" };
        sh.cfg.layout.home_large = v.to_string();
        sh.set("layout", "home_large", v);
    }
    let mut auto = sh.cfg.layout.home_tiles.is_empty();
    if toggle_row(
        cx,
        l,
        "lay.auto",
        "Choose tiles automatically",
        "Every module with something to show, in the usual order.",
        &mut auto,
    ) {
        let v: Vec<String> =
            if auto { Vec::new() } else { MODS.iter().filter(|m| m.tile).take(4).map(|m| m.id.to_string()).collect() };
        sh.cfg.layout.home_tiles = v.clone();
        sh.set("layout", "home_tiles", &v);
    }
    if !auto {
        let chosen = sh.cfg.layout.home_tiles.clone();
        let mut items: Vec<(&'static ModInfo, bool)> =
            chosen.iter().filter_map(|t| mod_info(t)).filter(|m| m.tile).map(|m| (m, true)).collect();
        for m in MODS.iter().filter(|m| m.tile) {
            if !items.iter().any(|(o, _)| o.id == m.id) {
                items.push((m, false));
            }
        }
        cx.text(
            "Up to 4 tiles show, top to bottom. Empty ones (no downloads, nothing on the shelf) are skipped.",
            Rect::new(l.x + 2.0, l.y, l.w, 20.0),
            ts(12.5, palette::TEXT_DIM),
        );
        l.y += 26.0;
        let top = Rect::new(l.x, l.y, l.w - 230.0, 0.0);
        let mut toggled = false;
        let moved = cx.reorder("lay.tiles", top, 40.0, &mut items, |cx, r, (m, on), _| {
            cx.glyph(m.glyph, Rect::new(r.x + 4.0, r.y, 24.0, r.h), 14.0, palette::TEXT);
            cx.text(m.title, Rect::new(r.x + 36.0, r.y, 200.0, r.h), ts(14.0, palette::TEXT).medium());
            if cx.toggle(&format!("lay.tile.{}", m.id), Rect::new(r.x, r.y, r.w - 12.0, r.h), on) {
                toggled = true;
            }
        });
        let list_h = Ctx::reorder_height(items.len(), 40.0);
        // preview
        let pv = Rect::new(l.x + l.w - 214.0, l.y, 214.0, 120.0);
        home_preview(
            cx,
            pv,
            &sh.cfg.layout.home_large,
            items.iter().filter(|(_, on)| *on).map(|(m, _)| m.title).take(4).collect(),
        );
        l.y += list_h.max(120.0) + 8.0;
        if moved || toggled {
            let v: Vec<String> = items.iter().filter(|(_, on)| *on).map(|(m, _)| m.id.to_string()).collect();
            sh.cfg.layout.home_tiles = v.clone();
            sh.set("layout", "home_tiles", &v);
        }
    }
}

fn home_preview(cx: &mut Ctx, r: Rect, large: &str, tiles: Vec<&str>) {
    cx.p.fill_rounded(r, 14.0, Color::black(0.55));
    cx.p.stroke_rounded(r.inset(0.5), 13.5, 1.0, Color::white(0.08));
    let inner = r.inset(8.0);
    let (left, right) =
        if tiles.is_empty() { (inner, Rect::default()) } else { inner.split_left((inner.w * 0.58).round(), 6.0) };
    cx.p.fill_rounded(left, 8.0, Color::white(0.09));
    let label = if large == "clock" { "Clock" } else { "Media" };
    cx.text(label, left, ts(12.0, palette::TEXT_DIM).center());
    if !tiles.is_empty() {
        let n = tiles.len() as f32;
        let h = (right.h - 4.0 * (n - 1.0)) / n;
        for (i, t) in tiles.iter().enumerate() {
            let tr = Rect::new(right.x, right.y + i as f32 * (h + 4.0), right.w, h);
            cx.p.fill_rounded(tr, 6.0, Color::white(0.07));
            cx.text(t, tr.inset_xy(4.0, 0.0), ts(10.5, palette::TEXT_DIM).center());
        }
    }
}

pub fn modules(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay, with_heading: bool) {
    if with_heading {
        heading(cx, l, "Modules", "Turn off what you don't use. A module that is off costs nothing.");
    }
    // two columns of compact rows
    let cols = if l.w >= 720.0 { 2 } else { 1 };
    let col_w = (l.w - 8.0 * (cols - 1) as f32) / cols as f32;
    let rows = MODS.len().div_ceil(cols);
    for (i, m) in MODS.iter().enumerate() {
        let (cidx, ridx) = (i / rows, i % rows);
        let r = Rect::new(l.x + cidx as f32 * (col_w + 8.0), l.y + ridx as f32 * 64.0, col_w, 58.0);
        let Some(flag) = module_flag(&mut sh.cfg.modules, m.id) else { continue };
        let on = *flag;
        cx.p.fill_rounded(r, 10.0, Color::white(if on { 0.06 } else { 0.03 }));
        cx.glyph(
            m.glyph,
            Rect::new(r.x + 12.0, r.y, 24.0, r.h),
            15.0,
            if on { palette::TEXT } else { palette::TEXT_FAINT },
        );
        cx.text(m.title, Rect::new(r.x + 46.0, r.y + 10.0, r.w - 110.0, 20.0), ts(14.0, palette::TEXT).medium());
        cx.text(m.desc, Rect::new(r.x + 46.0, r.y + 30.0, r.w - 110.0, 18.0), ts(12.0, palette::TEXT_DIM));
        let mut v = on;
        if cx.toggle(&format!("mod.{}", m.id), Rect::new(r.x, r.y, r.w - 14.0, r.h), &mut v) {
            if let Some(f) = module_flag(&mut sh.cfg.modules, m.id) {
                *f = v;
            }
            sh.set("modules", m.id, &v);
        }
    }
    l.y += rows as f32 * 64.0 + 6.0;
}

pub fn hotkeys(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay, with_heading: bool) {
    if with_heading {
        heading(cx, l, "Shortcuts", "Click a shortcut, then press the new keys. Backspace turns it off.");
    }
    let rows: [(&str, &str, &str); 7] = [
        ("toggle", "Open or close the notch", ""),
        ("ai", "Ask AI", ""),
        ("dictate", "Dictate", "Tap to start and stop, or hold to talk. Esc cancels."),
        ("paste_last", "Paste last dictation", "Types your last dictation again."),
        ("timer", "Timer", ""),
        ("clipboard", "Clipboard history", ""),
        ("play_pause", "Play / pause", ""),
    ];
    let h = sh.cfg.hotkeys.clone();
    let get = |h: &Hotkeys, k: &str| -> String {
        match k {
            "toggle" => h.toggle.clone(),
            "ai" => h.ai.clone(),
            "dictate" => h.dictate.clone(),
            "paste_last" => h.paste_last.clone(),
            "timer" => h.timer.clone(),
            "clipboard" => h.clipboard.clone(),
            _ => h.play_pause.clone(),
        }
    };
    for (k, label, desc) in rows {
        let mut v = get(&h, k);
        let dup = !v.is_empty() && rows.iter().filter(|(o, ..)| get(&h, o).eq_ignore_ascii_case(&v)).count() > 1;
        let desc = if dup { "Used twice: only one of them will work." } else { desc };
        let c = row(cx, l, label, desc, 250.0);
        if cx.shortcut(&format!("hk.{k}"), c, &mut v) {
            let hk = &mut sh.cfg.hotkeys;
            match k {
                "toggle" => hk.toggle = v.clone(),
                "ai" => hk.ai = v.clone(),
                "dictate" => hk.dictate = v.clone(),
                "paste_last" => hk.paste_last = v.clone(),
                "timer" => hk.timer = v.clone(),
                "clipboard" => hk.clipboard = v.clone(),
                _ => hk.play_pause = v.clone(),
            }
            sh.set("hotkeys", k, &v);
        }
    }
    let b = Rect::new(l.x, l.y + 4.0, 170.0, 30.0);
    if cx.button("hk.reset", b, "Restore defaults", Btn::Ghost, true) {
        let d = Hotkeys::default();
        for (k, ..) in rows {
            sh.set("hotkeys", k, &get(&d, k));
        }
        sh.cfg.hotkeys = d;
    }
    l.y += 42.0;
}

pub fn ai(cx: &mut Ctx, sh: &mut Shared, sc: &mut Scratch, l: &mut Lay, with_heading: bool) {
    if with_heading {
        heading(
            cx,
            l,
            "Ask AI",
            "Press Ctrl+Alt+Space (or your shortcut) to ask a quick question. Pick a provider and add its key; keys are stored encrypted in the Windows Credential Manager, never in config.toml.",
        );
        let mut on = sh.cfg.modules.ai;
        if toggle_row(cx, l, "ai.on", "Ask AI", "Turn the module on or off.", &mut on) {
            sh.cfg.modules.ai = on;
            sh.set("modules", "ai", &on);
        }
    }
    let names: Vec<String> = PROVIDERS.iter().map(|p| p.name.to_string()).collect();
    let mut sel = PROVIDERS.iter().position(|p| p.id == sh.cfg.ai.provider).unwrap_or(0);
    let prov = &PROVIDERS[sel];
    let c = row(cx, l, "Provider", prov.blurb, 220.0);
    if cx.dropdown("ai.provider", c, &names, &mut sel, "Gemini") {
        let p = &PROVIDERS[sel];
        sh.cfg.ai.provider = p.id.to_string();
        sh.set("ai", "provider", p.id);
        if !p.default_model.is_empty() {
            sh.cfg.ai.model = p.default_model.to_string();
            sh.set("ai", "model", p.default_model);
        }
        if p.id != "custom" {
            sh.cfg.ai.endpoint = p.endpoint.to_string();
            sh.set("ai", "endpoint", p.endpoint);
        }
    }
    let prov = sh.cfg.ai.provider();
    if prov.id == "custom" {
        let c = row(cx, l, "Endpoint", "OpenAI-compatible chat completions URL.", 360.0);
        let cur = sh.cfg.ai.endpoint.clone();
        let o =
            FieldOpts { placeholder: "http://localhost:11434/v1/chat/completions", mono: true, ..Default::default() };
        if let Some(v) = text_setting(cx, &mut sc.drafts, "ai.endpoint", c, &cur, o) {
            sh.cfg.ai.endpoint = v.trim().to_string();
            sh.set("ai", "endpoint", v.trim());
        }
    }
    let endpoint = sh.cfg.ai.endpoint().to_string();
    key_box(cx, sh, l, prov.key_var, prov.id, &endpoint, prov.key_url);
    // model: only ids the provider actually offers (its live list once a
    // key or endpoint works, the built-in suggestions until then)
    sh.ensure_models(prov.id, prov.key_var, endpoint.clone());
    let live = sh.models.get(prov.id).cloned();
    let mut models: Vec<String> = live.clone().unwrap_or_else(|| prov.models.iter().map(|m| m.to_string()).collect());
    let cur = sh.cfg.ai.model.clone();
    if !cur.is_empty() && !models.contains(&cur) {
        models.insert(0, cur.clone());
    }
    let desc = match (&live, prov.id) {
        (Some(_), _) => "Every chat model your key can use.",
        (None, "custom") => "Test the endpoint above to list its models.",
        (None, _) => "Recommended models. Add your key to see every model it can use.",
    };
    let c = row(cx, l, "Model", desc, 300.0);
    let mut msel = models.iter().position(|m| *m == cur).unwrap_or(usize::MAX);
    let fallback = if prov.id == "custom" { "No models yet" } else { "Choose a model" };
    if cx.dropdown("ai.model", c, &models, &mut msel, fallback) {
        if let Some(m) = models.get(msel) {
            sh.cfg.ai.model = m.clone();
            sh.set("ai", "model", m);
        }
    }
    if with_heading {
        group(cx, l, "Answers");
        let mut t = sh.cfg.ai.max_tokens as f32;
        if slider_row(
            cx,
            l,
            "ai.tokens",
            "Max answer length",
            "In tokens; longer answers cost more.",
            &mut t,
            (256.0, 16384.0, 256.0),
            |v| format!("{v:.0}"),
        ) {
            sh.cfg.ai.max_tokens = t as u32;
            sh.set("ai", "max_tokens", &(t as u32));
        } else {
            sh.cfg.ai.max_tokens = t as u32;
        }
        let c = row(cx, l, "Instructions", "The system prompt sent with every question.", 360.0);
        let cur = sh.cfg.ai.system_prompt.clone();
        if let Some(v) = text_setting(cx, &mut sc.drafts, "ai.prompt", c, &cur, FieldOpts::default()) {
            sh.cfg.ai.system_prompt = v.clone();
            sh.set("ai", "system_prompt", &v);
        }
    }
}

const LANGS: &[(&str, &str)] = &[
    ("", "Detect automatically"),
    ("en", "English"),
    ("de", "German"),
    ("fr", "French"),
    ("es", "Spanish"),
    ("it", "Italian"),
    ("pt", "Portuguese"),
    ("nl", "Dutch"),
    ("pl", "Polish"),
    ("tr", "Turkish"),
    ("ru", "Russian"),
    ("uk", "Ukrainian"),
    ("ja", "Japanese"),
    ("ko", "Korean"),
    ("zh", "Chinese"),
];

pub fn dictation(cx: &mut Ctx, sh: &mut Shared, sc: &mut Scratch, l: &mut Lay, full: bool) {
    if full {
        heading(
            cx,
            l,
            "Dictation",
            "Hold Ctrl+Alt+D (or your shortcut) and speak; the text is typed into the app you were using. Speech to text runs on Groq's Whisper API by default; OpenAI or your own server work too.",
        );
        let mut on = sh.cfg.modules.voice;
        if toggle_row(cx, l, "vo.on", "Dictation", "Turn the module on or off.", &mut on) {
            sh.cfg.modules.voice = on;
            sh.set("modules", "voice", &on);
        }
    }
    let names: Vec<String> = STT_PROVIDERS.iter().map(|p| p.name.to_string()).collect();
    let mut sel = STT_PROVIDERS.iter().position(|p| p.id == sh.cfg.voice.provider().id).unwrap_or(0);
    let c = row(cx, l, "Provider", STT_PROVIDERS[sel].blurb, 220.0);
    if cx.dropdown("vo.provider", c, &names, &mut sel, "Groq") {
        let p = &STT_PROVIDERS[sel];
        sh.cfg.voice.switch_provider(p.id);
        let v = sh.cfg.voice.clone();
        sh.set("voice", "provider", &v.provider);
        sh.set("voice", "endpoint", &v.endpoint);
        sh.set("voice", "model", &v.model);
        sh.set("voice", "cleanup_model", &v.cleanup_model);
    }
    let prov = sh.cfg.voice.provider();
    let custom = prov.id == "custom";
    if custom {
        let c = row(cx, l, "Server", "OpenAI-compatible API base URL (it serves /audio/transcriptions).", 360.0);
        let cur = sh.cfg.voice.endpoint.clone();
        let o = FieldOpts { placeholder: "http://localhost:8000/v1", mono: true, ..Default::default() };
        if let Some(v) = text_setting(cx, &mut sc.drafts, "vo.endpoint", c, &cur, o) {
            sh.cfg.voice.endpoint = v.trim().to_string();
            sh.set("voice", "endpoint", v.trim());
        }
    }
    let endpoint = sh.cfg.voice.endpoint().to_string();
    key_box(cx, sh, l, prov.key_var, prov.service, &endpoint, prov.key_url);
    if full || custom {
        sh.ensure_models(prov.service, prov.key_var, endpoint.clone());
    }
    if custom {
        speech_models(cx, sh, sc, l);
    }
    let mut sel = LANGS.iter().position(|(c, _)| *c == sh.cfg.voice.language).unwrap_or(0);
    let items: Vec<String> = LANGS.iter().map(|(_, n)| n.to_string()).collect();
    let c = row(cx, l, "Language", "Setting it makes short phrases more accurate.", 220.0);
    if cx.dropdown("vo.lang", c, &items, &mut sel, "Detect automatically") {
        let v = LANGS[sel].0;
        sh.cfg.voice.language = v.to_string();
        sh.set("voice", "language", v);
    }
    let modes = ["off", "light", "medium"];
    let mut sel = modes.iter().position(|m| *m == sh.cfg.voice.cleanup).unwrap_or(1);
    let c = row(cx, l, "Clean-up", "Light removes fillers and fixes punctuation; Medium also smooths wording.", 220.0);
    if cx.segmented("vo.clean", c, &["Off", "Light", "Medium"], &mut sel) {
        sh.cfg.voice.cleanup = modes[sel].to_string();
        sh.set("voice", "cleanup", modes[sel]);
    }
    if toggle_row(
        cx,
        l,
        "vo.paste",
        "Type into the app",
        "Otherwise the text is only copied to the clipboard.",
        &mut sh.cfg.voice.auto_paste,
    ) {
        sh.set("voice", "auto_paste", &sh.cfg.voice.auto_paste);
    }
    mic_test(cx, sh, l);
    if full {
        group(cx, l, "Advanced");
        let c = row(cx, l, "Vocabulary", "Names and terms to spell correctly, separated by commas.", 360.0);
        let cur = sh.cfg.voice.vocabulary.join(", ");
        if let Some(v) = text_setting(
            cx,
            &mut sc.drafts,
            "vo.vocab",
            c,
            &cur,
            FieldOpts { placeholder: "Groq, DynamicNotch", ..Default::default() },
        ) {
            let list = split_list(&v);
            sh.cfg.voice.vocabulary = list.clone();
            sh.set("voice", "vocabulary", &list);
        }
        let mut s = sh.cfg.voice.max_seconds as f32;
        if slider_row(
            cx,
            l,
            "vo.max",
            "Longest recording",
            "Recording stops automatically after this.",
            &mut s,
            (5.0, 780.0, 5.0),
            |v| sys_duration(v as u32),
        ) {
            sh.cfg.voice.max_seconds = s as u32;
            sh.set("voice", "max_seconds", &(s as u32));
        } else {
            sh.cfg.voice.max_seconds = s as u32;
        }
        if !custom {
            speech_models(cx, sh, sc, l);
        }
    }
}

/// Speech and clean-up model pickers for the selected dictation provider.
/// A custom server gets text fields: its model names are its own.
fn speech_models(cx: &mut Ctx, sh: &mut Shared, sc: &mut Scratch, l: &mut Lay) {
    let prov = sh.cfg.voice.provider();
    if prov.id == "custom" {
        let live = sh.models.get(prov.service).cloned().unwrap_or_default();
        if live.is_empty() {
            let c = row(cx, l, "Speech model", "The model id your server expects.", 300.0);
            let cur = sh.cfg.voice.model.clone();
            let o = FieldOpts { placeholder: "Systran/faster-whisper-large-v3", mono: true, ..Default::default() };
            if let Some(v) = text_setting(cx, &mut sc.drafts, "vo.cmodel_id", c, &cur, o) {
                sh.cfg.voice.model = v.trim().to_string();
                sh.set("voice", "model", v.trim());
            }
        } else {
            model_dropdown(cx, sh, l, live, "Every speech model the server lists.");
        }
        let c = row(cx, l, "Clean-up model", "A chat model on the same server; leave empty to skip clean-up.", 300.0);
        let cur = sh.cfg.voice.cleanup_model.clone();
        let o = FieldOpts { placeholder: "llama3.2", mono: true, ..Default::default() };
        if let Some(v) = text_setting(cx, &mut sc.drafts, "vo.ccleanup_id", c, &cur, o) {
            sh.cfg.voice.cleanup_model = v.trim().to_string();
            sh.set("voice", "cleanup_model", v.trim());
        }
        return;
    }
    let live = sh.models.get(prov.service).cloned().unwrap_or_default();
    let speech = model_choices(live, prov.models, &sh.cfg.voice.model);
    let desc = match prov.id {
        "groq" => "Turbo is faster; the full model is a little more accurate.",
        _ => "The model that turns speech into text.",
    };
    model_dropdown(cx, sh, l, speech, desc);
    // OpenAI: the chat models the Ask AI key check found, if any
    let chat = if prov.id == "openai" { sh.models.get("openai").cloned().unwrap_or_default() } else { Vec::new() };
    let cleanup = model_choices(chat, prov.cleanup_models, &sh.cfg.voice.cleanup_model);
    let mut sel = cleanup.iter().position(|m| *m == sh.cfg.voice.cleanup_model).unwrap_or(usize::MAX);
    let c = row(cx, l, "Clean-up model", "Used for the clean-up pass after transcription.", 260.0);
    if cx.dropdown("vo.cmodel", c, &cleanup, &mut sel, "Choose a model") {
        if let Some(m) = cleanup.get(sel) {
            sh.cfg.voice.cleanup_model = m.clone();
            sh.set("voice", "cleanup_model", m);
        }
    }
}

fn model_dropdown(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay, mut models: Vec<String>, desc: &str) {
    let cur = sh.cfg.voice.model.clone();
    if !cur.is_empty() && !models.contains(&cur) {
        models.insert(0, cur.clone());
    }
    let mut sel = models.iter().position(|m| *m == cur).unwrap_or(usize::MAX);
    let c = row(cx, l, "Speech model", desc, 260.0);
    if cx.dropdown("vo.model", c, &models, &mut sel, "Choose a model") {
        if let Some(m) = models.get(sel) {
            sh.cfg.voice.model = m.clone();
            sh.set("voice", "model", m);
        }
    }
}

/// A model list: `live` when the provider returned one, else `presets`,
/// with the configured model kept in it so it still shows.
fn model_choices(live: Vec<String>, presets: &[&str], current: &str) -> Vec<String> {
    let mut v = if live.is_empty() { presets.iter().map(|m| m.to_string()).collect() } else { live };
    if !current.is_empty() && !v.iter().any(|m| m == current) {
        v.insert(0, current.to_string());
    }
    v
}

fn sys_duration(s: u32) -> String {
    if s < 60 {
        format!("{s} s")
    } else if s.is_multiple_of(60) {
        format!("{} min", s / 60)
    } else {
        format!("{}:{:02} min", s / 60, s % 60)
    }
}

fn media(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    heading(cx, l, "Media", "Whatever plays through Windows' media controls: Spotify, browsers, players.");
    let m = &mut sh.cfg.media;
    if toggle_row(
        cx,
        l,
        "me.viz",
        "Visualizer",
        "Animated bars in the closed notch, colored from the artwork.",
        &mut m.visualizer,
    ) {
        sh.set("media", "visualizer", &sh.cfg.media.visualizer);
    }
    let m = &mut sh.cfg.media;
    if toggle_row(
        cx,
        l,
        "me.live",
        "Follow the music",
        "The bars move with what you hear. Listens to the speakers only while music plays, never the microphone.",
        &mut m.follow_audio,
    ) {
        sh.set("media", "follow_audio", &sh.cfg.media.follow_audio);
    }
    let m = &mut sh.cfg.media;
    if toggle_row(cx, l, "me.peek", "Peek on track change", "", &mut m.peek_on_track_change) {
        sh.set("media", "peek_on_track_change", &sh.cfg.media.peek_on_track_change);
    }
    let mut s = sh.cfg.media.linger_after_pause_secs as f32;
    if slider_row(
        cx,
        l,
        "me.linger",
        "Keep after pausing",
        "How long the player stays in the notch after you pause.",
        &mut s,
        (0.0, 300.0, 5.0),
        |v| sys_duration(v as u32),
    ) {
        sh.set("media", "linger_after_pause_secs", &(s as u32));
    }
    sh.cfg.media.linger_after_pause_secs = s as u32;
}

fn timer(cx: &mut Ctx, sh: &mut Shared, sc: &mut Scratch, l: &mut Lay) {
    heading(cx, l, "Timer", "");
    let c = row(cx, l, "Presets", "Minutes, separated by commas.", 260.0);
    let cur = join(&sh.cfg.timer.presets_min);
    if let Some(v) = text_setting(cx, &mut sc.drafts, "ti.presets", c, &cur, FieldOpts::default()) {
        let list: Vec<u32> = split_list(&v).iter().filter_map(|p| p.parse().ok()).filter(|m| *m > 0).collect();
        if !list.is_empty() {
            sh.cfg.timer.presets_min = list.clone();
            sh.set("timer", "presets_min", &list);
        }
    }
    if toggle_row(cx, l, "ti.sound", "Chime when done", "", &mut sh.cfg.timer.sound) {
        sh.set("timer", "sound", &sh.cfg.timer.sound);
    }
    let t = &mut sh.cfg.timer;
    if slider_row(cx, l, "ti.vol", "Chime volume", "", &mut t.sound_volume, (0.2, 3.0, 0.1), |v| format!("{v:.1}×")) {
        sh.set("timer", "sound_volume", &round2(sh.cfg.timer.sound_volume));
    }
}

fn clipboard(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    heading(cx, l, "Clipboard", "Kept in memory only and cleared when you quit. Content that password managers mark as sensitive is never read.");
    let mut n = sh.cfg.clipboard.history as f32;
    if slider_row(cx, l, "cl.n", "History length", "", &mut n, (1.0, 30.0, 1.0), |v| format!("{v:.0} items")) {
        sh.set("clipboard", "history", &(n as usize));
    }
    sh.cfg.clipboard.history = n as usize;
    if toggle_row(
        cx,
        l,
        "cl.flash",
        "Flash on copy",
        "A short peek when something is copied.",
        &mut sh.cfg.clipboard.flash_on_copy,
    ) {
        sh.set("clipboard", "flash_on_copy", &sh.cfg.clipboard.flash_on_copy);
    }
}

fn downloads(cx: &mut Ctx, sh: &mut Shared, sc: &mut Scratch, l: &mut Lay) {
    heading(cx, l, "Downloads", "Your Downloads folder is always watched.");
    if toggle_row(cx, l, "dl.peek", "Peek when a download finishes", "", &mut sh.cfg.downloads.peek_on_complete) {
        sh.set("downloads", "peek_on_complete", &sh.cfg.downloads.peek_on_complete);
    }
    group(cx, l, "Extra folders");
    let mut remove = None;
    for (i, f) in sh.cfg.downloads.folders.iter().enumerate() {
        let r = l.take(44.0);
        cx.p.fill_rounded(r, 10.0, Color::white(0.045));
        cx.glyph(glyph::FOLDER, Rect::new(r.x + 12.0, r.y, 24.0, r.h), 14.0, palette::TEXT_DIM);
        cx.text(f, Rect::new(r.x + 44.0, r.y, r.w - 100.0, r.h), ts(13.0, palette::TEXT));
        if cx.icon_button(
            &format!("dl.rm.{i}"),
            Rect::new(r.right() - 44.0, r.y + 7.0, 30.0, 30.0),
            glyph::TRASH,
            palette::TEXT_DIM,
            true,
        ) {
            remove = Some(i);
        }
    }
    if let Some(i) = remove {
        sh.cfg.downloads.folders.remove(i);
        sh.set("downloads", "folders", &sh.cfg.downloads.folders);
    }
    let r = l.take(40.0);
    let fr = Rect::new(r.x, r.y, r.w - 110.0, 34.0);
    let o = FieldOpts { placeholder: "Paste a folder path and press Enter", ..Default::default() };
    if let Some(v) = text_setting(cx, &mut sc.drafts, "dl.add", fr, "", o) {
        add_folder(sh, &v);
        sc.drafts.remove("dl.add");
    }
    if cx.button_g(
        "dl.browse",
        Rect::new(r.right() - 100.0, r.y, 100.0, 34.0),
        Some(glyph::ADD),
        "Browse…",
        Btn::Secondary,
        true,
    ) {
        // the picker runs a modal loop: open it outside this frame
        super::request_folder_pick(sh.hwnd);
    }
}

pub fn add_folder(sh: &mut Shared, p: &str) {
    let p = p.trim().trim_matches('"').to_string();
    if !p.is_empty() && std::path::Path::new(&p).is_dir() && !sh.cfg.downloads.folders.contains(&p) {
        sh.cfg.downloads.folders.push(p);
        sh.set("downloads", "folders", &sh.cfg.downloads.folders);
    }
}

/// The Windows folder picker.
pub fn pick_folder(owner: windows::Win32::Foundation::HWND) -> Option<String> {
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    };
    use windows::Win32::UI::Shell::{FileOpenDialog, IFileOpenDialog, FOS_PICKFOLDERS, SIGDN_FILESYSPATH};
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let o = d.GetOptions().ok()?;
        d.SetOptions(o | FOS_PICKFOLDERS).ok()?;
        d.Show(Some(owner)).ok()?;
        let item = d.GetResult().ok()?;
        let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
        s
    }
}

fn battery(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    heading(cx, l, "Battery", "");
    if toggle_row(cx, l, "ba.plug", "Peek when plugged in or unplugged", "", &mut sh.cfg.battery.peek_on_plug) {
        sh.set("battery", "peek_on_plug", &sh.cfg.battery.peek_on_plug);
    }
    let mut v = sh.cfg.battery.low_threshold as f32;
    if slider_row(cx, l, "ba.low", "Low battery warning", "", &mut v, (5.0, 50.0, 1.0), |v| format!("{v:.0}%")) {
        sh.set("battery", "low_threshold", &(v as u8));
    }
    sh.cfg.battery.low_threshold = v as u8;
}

fn locks(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    heading(cx, l, "Lock Keys", "A short peek when a lock key changes.");
    if toggle_row(cx, l, "lk.caps", "Caps Lock", "", &mut sh.cfg.locks.caps) {
        sh.set("locks", "caps", &sh.cfg.locks.caps);
    }
    if toggle_row(cx, l, "lk.num", "Num Lock", "", &mut sh.cfg.locks.num) {
        sh.set("locks", "num", &sh.cfg.locks.num);
    }
    if toggle_row(cx, l, "lk.scroll", "Scroll Lock", "", &mut sh.cfg.locks.scroll) {
        sh.set("locks", "scroll", &sh.cfg.locks.scroll);
    }
}

fn shelf(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    heading(cx, l, "Shelf", "Drop files on the notch to park them, then drag them out into any folder or app.");
    if toggle_row(
        cx,
        l,
        "sh.rem",
        "Remember across restarts",
        "Only the file paths are stored.",
        &mut sh.cfg.shelf.remember,
    ) {
        sh.set("shelf", "remember", &sh.cfg.shelf.remember);
    }
}

fn ports(cx: &mut Ctx, sh: &mut Shared, sc: &mut Scratch, l: &mut Lay) {
    heading(cx, l, "Dev Servers", "Local servers listening on localhost, each with an Open button.");
    if toggle_row(cx, l, "po.peek", "Peek when a server starts", "", &mut sh.cfg.ports.peek_on_start) {
        sh.set("ports", "peek_on_start", &sh.cfg.ports.peek_on_start);
    }
    let lists: [(&str, &str, &str); 2] = [
        ("extra_ports", "Always show these ports", "Port numbers, separated by commas."),
        ("ignore_ports", "Never show these ports", ""),
    ];
    for (k, label, desc) in lists {
        let c = row(cx, l, label, desc, 260.0);
        let cur = join(if k == "extra_ports" { &sh.cfg.ports.extra_ports } else { &sh.cfg.ports.ignore_ports });
        if let Some(v) = text_setting(
            cx,
            &mut sc.drafts,
            &format!("po.{k}"),
            c,
            &cur,
            FieldOpts { placeholder: "3000, 8080", ..Default::default() },
        ) {
            let list: Vec<u16> = split_list(&v).iter().filter_map(|p| p.parse().ok()).collect();
            if k == "extra_ports" {
                sh.cfg.ports.extra_ports = list.clone();
            } else {
                sh.cfg.ports.ignore_ports = list.clone();
            }
            sh.set("ports", k, &list);
        }
    }
    let c = row(cx, l, "Extra server programs", "Process names that count as dev servers.", 260.0);
    let cur = sh.cfg.ports.extra_processes.join(", ");
    if let Some(v) = text_setting(
        cx,
        &mut sc.drafts,
        "po.procs",
        c,
        &cur,
        FieldOpts { placeholder: "myserver.exe", ..Default::default() },
    ) {
        let list = split_list(&v);
        sh.cfg.ports.extra_processes = list.clone();
        sh.set("ports", "extra_processes", &list);
    }
}

fn osd(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    heading(cx, l, "Volume & Brightness", "");
    if toggle_row(cx, l, "os.vol", "Volume peeks", "", &mut sh.cfg.osd.volume) {
        sh.set("osd", "volume", &sh.cfg.osd.volume);
    }
    if toggle_row(
        cx,
        l,
        "os.flyout",
        "Replace the Windows volume flyout",
        "The notch handles the volume keys. The Windows flyout still shows while the notch is hidden or open.",
        &mut sh.cfg.osd.replace_system_flyout,
    ) {
        sh.set("osd", "replace_system_flyout", &sh.cfg.osd.replace_system_flyout);
    }
    let mut v = sh.cfg.osd.volume_step as f32;
    if slider_row(cx, l, "os.step", "Volume step", "Per key press.", &mut v, (1.0, 25.0, 1.0), |v| format!("{v:.0}%")) {
        sh.set("osd", "volume_step", &(v as u32));
    }
    sh.cfg.osd.volume_step = v as u32;
    if toggle_row(cx, l, "os.bright", "Brightness peeks", "Built-in display only.", &mut sh.cfg.osd.brightness) {
        sh.set("osd", "brightness", &sh.cfg.osd.brightness);
    }
}

fn bluetooth(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    heading(cx, l, "Bluetooth", "");
    if toggle_row(cx, l, "bt.con", "Peek on connect", "", &mut sh.cfg.bluetooth.peek_on_connect) {
        sh.set("bluetooth", "peek_on_connect", &sh.cfg.bluetooth.peek_on_connect);
    }
    if toggle_row(cx, l, "bt.dis", "Peek on disconnect", "", &mut sh.cfg.bluetooth.peek_on_disconnect) {
        sh.set("bluetooth", "peek_on_disconnect", &sh.cfg.bluetooth.peek_on_disconnect);
    }
    let mut v = sh.cfg.bluetooth.low_battery as f32;
    if slider_row(
        cx,
        l,
        "bt.low",
        "Low battery warning",
        "Once per device; 0 turns it off.",
        &mut v,
        (0.0, 50.0, 5.0),
        |v| if v == 0.0 { "Off".into() } else { format!("{v:.0}%") },
    ) {
        sh.set("bluetooth", "low_battery", &(v as u8));
    }
    sh.cfg.bluetooth.low_battery = v as u8;
}

pub fn claude(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay, with_heading: bool) {
    if with_heading {
        heading(
            cx,
            l,
            "Claude Code",
            "Get a peek when Claude Code finishes or needs you. Click it to jump back to the terminal. This adds two hooks to ~/.claude/settings.json; everything else in that file stays as it is, and a backup is written first.",
        );
    }
    let (g, c, msg) = match &sh.hook {
        HookStatus::Installed => (glyph::CHECK, palette::GREEN, "The hooks are installed.".to_string()),
        HookStatus::Partial => (glyph::WARNING, palette::ORANGE, "Only one of the two hooks is installed.".to_string()),
        HookStatus::NotInstalled => (glyph::INFO, palette::TEXT_DIM, "Not installed yet.".to_string()),
        HookStatus::NoClaude => (
            glyph::INFO,
            palette::TEXT_DIM,
            "Claude Code doesn't seem to be installed (no ~/.claude folder).".to_string(),
        ),
        HookStatus::Error(e) => (glyph::ERROR, palette::RED, format!("Could not read settings.json: {e}")),
    };
    let r = l.take(64.0);
    cx.p.fill_rounded(r, 10.0, Color::white(0.045));
    status_line(cx, r.x + 18.0, r.cy() - 10.0, r.w - 300.0, g, c, &msg);
    let installed = sh.hook == HookStatus::Installed;
    let can_install = matches!(sh.hook, HookStatus::NotInstalled | HookStatus::Partial);
    let b1 = Rect::new(r.right() - 16.0 - 130.0, r.cy() - 16.0, 130.0, 32.0);
    if installed {
        if cx.button("cl.remove", b1, "Remove hooks", Btn::Danger, true) {
            sh.hook_note = Some(match claude_hook::uninstall() {
                Ok(()) => (true, "Hooks removed.".into()),
                Err(e) => (false, e),
            });
            sh.hook = claude_hook::status();
        }
    } else if cx.button("cl.install", b1, "Install hooks", Btn::Primary, can_install) {
        sh.hook_note = Some(match claude_hook::install() {
            Ok(Some(b)) => (true, format!("Installed. Backup: {}", b.display())),
            Ok(None) => (true, "Installed.".into()),
            Err(e) => (false, e),
        });
        sh.hook = claude_hook::status();
    }
    if let Some((ok, n)) = sh.hook_note.clone() {
        l.y += status_line(
            cx,
            l.x + 18.0,
            l.y,
            l.w - 36.0,
            if ok { glyph::CHECK } else { glyph::ERROR },
            if ok { palette::GREEN } else { palette::RED },
            &n,
        );
    }
    if with_heading {
        if let Some(p) = claude_hook::settings_path() {
            if cx.link("cl.open", l.x + 2.0, l.y + 4.0, "Open settings.json") {
                sys::shell_open(&p.to_string_lossy());
            }
            l.y += 30.0;
        }
    }
}

fn agents(cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
    heading(
        cx,
        l,
        "Codex & OpenCode",
        "A peek when Codex or OpenCode finishes or needs you, like the Claude Code one. Click it to jump back to the terminal. Codex gets two hooks in ~/.codex/hooks.json (a backup is written first); OpenCode gets a small plugin file. Nothing else is changed.",
    );
    for i in 0..sh.agents.len() {
        let (agent, status) = sh.agents[i].clone();
        let (g, c, msg) = match &status {
            AgentStatus::Installed => (glyph::CHECK, palette::GREEN, format!("{} is set up.", agent.name())),
            AgentStatus::NeedsUpdate => (
                glyph::WARNING,
                palette::ORANGE,
                format!("{}: incomplete or for an older copy. Update it.", agent.name()),
            ),
            AgentStatus::NotInstalled => (glyph::INFO, palette::TEXT_DIM, format!("{}: not set up yet.", agent.name())),
            AgentStatus::NotFound => {
                (glyph::INFO, palette::TEXT_DIM, format!("{} doesn't seem to be installed.", agent.name()))
            }
            AgentStatus::Modified => (
                glyph::WARNING,
                palette::ORANGE,
                format!("{}: the plugin file was edited by hand, so it is left alone.", agent.name()),
            ),
            AgentStatus::Error(e) => (glyph::ERROR, palette::RED, format!("{}: {e}", agent.name())),
        };
        let r = l.take(64.0);
        cx.p.fill_rounded(r, 10.0, Color::white(0.045));
        status_line(cx, r.x + 18.0, r.cy() - 10.0, r.w - 300.0, g, c, &msg);
        let b1 = Rect::new(r.right() - 16.0 - 130.0, r.cy() - 16.0, 130.0, 32.0);
        let id = agent.id();
        let mut changed = false;
        match status {
            AgentStatus::Installed | AgentStatus::Modified => {
                if cx.button(&format!("ag.{id}.remove"), b1, "Remove", Btn::Danger, status == AgentStatus::Installed) {
                    sh.agent_note = Some(match agent.uninstall() {
                        Ok(()) => (agent, true, "Removed.".into()),
                        Err(e) => (agent, false, e),
                    });
                    changed = true;
                }
            }
            _ => {
                let label = if status == AgentStatus::NeedsUpdate { "Update" } else { "Set up" };
                let can = matches!(status, AgentStatus::NotInstalled | AgentStatus::NeedsUpdate);
                if cx.button(&format!("ag.{id}.install"), b1, label, Btn::Primary, can) {
                    sh.agent_note = Some(match agent.install() {
                        Ok(n) => (agent, true, n),
                        Err(e) => (agent, false, e),
                    });
                    changed = true;
                }
            }
        }
        if changed {
            sh.agents[i].1 = agent.status();
        }
        if let Some((_, ok, n)) = sh.agent_note.clone().filter(|n| n.0 == agent) {
            l.y += status_line(
                cx,
                l.x + 18.0,
                l.y,
                l.w - 36.0,
                if ok { glyph::CHECK } else { glyph::ERROR },
                if ok { palette::GREEN } else { palette::RED },
                &n,
            );
        }
        if let Some(p) = agent.file().filter(|p| p.exists()) {
            let label = format!("Open {}", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default());
            if cx.link(&format!("ag.{id}.open"), l.x + 2.0, l.y + 4.0, &label) {
                sys::shell_open(&p.to_string_lossy());
            }
            l.y += 30.0;
        }
        l.y += 8.0;
    }
}

fn about(cx: &mut Ctx, sh: &mut Shared, sc: &mut Scratch, l: &mut Lay) {
    heading(cx, l, "About", "");
    let r = l.take(70.0);
    cx.p.fill_rounded(r, 10.0, Color::white(0.045));
    cx.text("Dynamic Notch", Rect::new(r.x + 18.0, r.y + 14.0, 300.0, 22.0), ts(16.0, palette::TEXT).semibold());
    cx.text(
        &format!("Version {}", env!("CARGO_PKG_VERSION")),
        Rect::new(r.x + 18.0, r.y + 38.0, 300.0, 18.0),
        ts(12.5, palette::TEXT_DIM),
    );
    if cx.button("ab.web", Rect::new(r.right() - 146.0, r.cy() - 16.0, 130.0, 32.0), "Website", Btn::Secondary, true) {
        sys::shell_open(env!("CARGO_PKG_HOMEPAGE"));
    }
    group(cx, l, "Updates");
    match crate::modules::updates::available() {
        Some(rel) => {
            let label = format!("Version {} is available", rel.version);
            let c = row(cx, l, &label, "Opens the release page on GitHub.", 140.0);
            if cx.button("ab.upd.open", c, "See what's new", Btn::Primary, true) {
                sys::shell_open(&rel.url);
            }
        }
        None => {
            let on = sh.cfg.modules.updates;
            let desc = if on {
                "Asks GitHub now. The result shows as a peek in the notch."
            } else {
                "Turn on Updates under Modules to check."
            };
            let c = row(cx, l, "Check for updates", desc, 140.0);
            if cx.button("ab.upd.check", c, "Check now", Btn::Secondary, on) {
                // the notch runs the check; don't block this window on the round trip
                let _ = std::thread::Builder::new()
                    .name("update-request".into())
                    .spawn(|| crate::ipc::send_to_running(&["update".to_string()]));
            }
        }
    }
    group(cx, l, "Settings file");
    if let Some(e) = &sh.cfg_error {
        let m = format!("config.toml has an error, so changes here are paused until it is fixed: {e}");
        l.y += status_line(cx, l.x + 2.0, l.y, l.w, glyph::ERROR, palette::RED, &m) + 4.0;
    }
    let c = row(cx, l, "config.toml", &config::config_path().display().to_string(), 300.0);
    if cx.button("ab.open", Rect::new(c.x, c.y, 140.0, c.h), "Open file", Btn::Secondary, true) {
        sys::shell_open(&config::config_path().to_string_lossy());
    }
    if cx.button("ab.folder", Rect::new(c.x + 150.0, c.y, 150.0, c.h), "Open folder", Btn::Secondary, true) {
        sys::shell_open(&crate::util::app_dir().to_string_lossy());
    }
    let c = row(cx, l, "Run setup again", "Walk through the first-run setup.", 140.0);
    if cx.button("ab.setup", c, "Start setup", Btn::Secondary, true) {
        super::open(super::Open::Setup(super::SetupKind::Rerun));
    }
    let c = row(
        cx,
        l,
        "Reset all settings",
        "Renames config.toml to config.toml.bak and starts from the defaults. Saved API keys are kept.",
        140.0,
    );
    let label = if sc.confirm_reset { "Click to confirm" } else { "Reset…" };
    if cx.button("ab.reset", c, label, Btn::Danger, true) {
        if sc.confirm_reset {
            let p = config::config_path();
            let _ = std::fs::rename(&p, p.with_extension("toml.bak"));
            let _ = std::fs::write(&p, config::DEFAULT_TEMPLATE);
            sh.reload();
            sc.drafts.clear();
            sc.confirm_reset = false;
        } else {
            sc.confirm_reset = true;
        }
    }
    let _ = state::SETUP_VERSION;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The `[modules]` switches in config.toml's template.
    fn template_modules() -> Vec<String> {
        let t: toml::Table = toml::from_str(config::DEFAULT_TEMPLATE).unwrap();
        t["modules"].as_table().unwrap().keys().cloned().collect()
    }

    #[test]
    fn every_module_has_a_switch_in_settings() {
        let mut m = config::Modules::default();
        for id in template_modules() {
            assert!(mod_info(&id).is_some(), "module `{id}` is missing from MODS, so Settings → Modules has no switch");
            assert!(module_flag(&mut m, &id).is_some(), "module `{id}` is missing from module_flag");
        }
        for info in MODS {
            assert!(module_flag(&mut m, info.id).is_some(), "MODS lists `{}` but module_flag does not", info.id);
        }
    }

    #[test]
    fn module_switches_write_the_right_field() {
        for id in template_modules() {
            let mut m = config::Modules::default();
            *module_flag(&mut m, &id).unwrap() = false;
            // toggling one module must not touch another
            let off: Vec<String> =
                template_modules().into_iter().filter(|o| !*module_flag(&mut m, o).unwrap()).collect();
            assert_eq!(off, vec![id.clone()], "turning off `{id}` changed {off:?}");
        }
    }

    #[test]
    fn section_ids_unique() {
        let mut ids: Vec<&str> = SECTIONS.iter().map(|s| s.id).collect();
        ids.sort_unstable();
        let n = ids.len();
        ids.dedup();
        assert_eq!(ids.len(), n, "duplicate settings section id");
    }
}
