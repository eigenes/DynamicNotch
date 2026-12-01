//! Immediate-mode widgets for the settings window: buttons, toggles,
//! sliders, segmented controls, dropdowns, text fields, a shortcut recorder
//! and a drag-to-reorder list.
//!
//! Widgets are described every frame. `Kit` keeps the little state that must
//! survive between frames (focus, the open dropdown, drags, animations); the
//! per-frame `Ctx` pairs it with the painter and the input snapshot.

use std::collections::HashMap;
use std::time::Instant;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

use crate::gfx::{Align, Painter, TextStyle};
use crate::sys::clip;
use crate::util::{palette, Color, Rect};

pub type Id = u64;

/// Stable widget id from a string key (FNV-1a).
pub fn id(key: &str) -> Id {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

/// Segoe Fluent Icons code points used by the panel.
pub mod glyph {
    pub const CHEVRON_DOWN: char = '\u{E70D}';
    pub const CHEVRON_UP: char = '\u{E70E}';
    pub const GRIP: char = '\u{E784}';
    pub const EYE: char = '\u{E7B3}';
    pub const EYE_OFF: char = '\u{ED1A}';
    pub const CHECK: char = '\u{E73E}';
    pub const WARNING: char = '\u{E7BA}';
    pub const ERROR: char = '\u{EA39}';
    pub const INFO: char = '\u{E946}';
    pub const KEY: char = '\u{E192}';
    pub const KEYBOARD: char = '\u{E765}';
    pub const BRUSH: char = '\u{E771}';
    pub const LAYOUT: char = '\u{F0E2}';
    pub const APPS: char = '\u{E71D}';
    pub const SPARKLE: char = '\u{E945}';
    pub const MIC: char = '\u{E720}';
    pub const MUSIC: char = '\u{EC4F}';
    pub const TIMER: char = '\u{E916}';
    pub const CLIPBOARD: char = '\u{E77F}';
    pub const DOWNLOAD: char = '\u{E896}';
    pub const BATTERY: char = '\u{E83F}';
    pub const LOCK: char = '\u{E72E}';
    pub const PACKAGE: char = '\u{E7B8}';
    pub const GLOBE: char = '\u{E774}';
    pub const VOLUME: char = '\u{E767}';
    pub const BLUETOOTH: char = '\u{E702}';
    pub const SETTINGS: char = '\u{E713}';
    pub const CODE: char = '\u{E943}';
    pub const HELP: char = '\u{E897}';
    pub const HOME: char = '\u{E80F}';
    pub const TRASH: char = '\u{E74D}';
    pub const ADD: char = '\u{E710}';
    pub const FOLDER: char = '\u{E8B7}';
    pub const PULSE: char = '\u{E9D9}';
    pub const CAMERA: char = '\u{E714}';
    pub const STOP: char = '\u{E71A}';
    pub const SYNC: char = '\u{E895}';
}

pub mod col {
    use crate::util::Color;
    pub const BG: Color = Color::hex(0x1B1B1D);
    pub const SIDEBAR: Color = Color::rgba(1.0, 1.0, 1.0, 0.03);
    pub const FIELD: Color = Color::rgba(1.0, 1.0, 1.0, 0.06);
    pub const FIELD_HOVER: Color = Color::rgba(1.0, 1.0, 1.0, 0.09);
    pub const FIELD_STROKE: Color = Color::rgba(1.0, 1.0, 1.0, 0.10);
    pub const POPUP: Color = Color::hex(0x2A2A2D);
    pub const ACCENT: Color = Color::hex(0x0A84FF);
}

/// One key press, with the modifiers held at the time.
#[derive(Clone, Copy, Debug)]
pub struct KeyPress {
    pub vk: u16,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub win: bool,
}

#[derive(Default, Clone, Debug)]
pub struct Input {
    pub mouse: Option<(f32, f32)>,
    /// Left button is held.
    pub down: bool,
    /// Left button went down this frame, at this position.
    pub pressed: Option<(f32, f32)>,
    /// Left button went up this frame, at this position.
    pub released: Option<(f32, f32)>,
    pub double: bool,
    /// Wheel notches this frame (positive = up).
    pub wheel: f32,
    pub keys: Vec<KeyPress>,
    pub chars: Vec<char>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Arrow,
    Hand,
    IBeam,
    Grab,
}

struct Popup {
    owner: Id,
    anchor: Rect,
    /// Window bounds, to open upwards when there is no room below.
    view: Rect,
    items: Vec<String>,
    selected: usize,
    /// Keyboard highlight.
    hot: usize,
    /// First visible row offset in px (long lists scroll).
    scroll: f32,
    opened: Instant,
}

const POP_ROW: f32 = 34.0;
const POP_PAD: f32 = 6.0;
const POP_ROWS: usize = 8;

struct Drag {
    owner: Id,
    from: usize,
    /// Mouse y minus the row's top when the drag started.
    grab: f32,
}

#[derive(Default)]
struct Edit {
    caret: usize,
    anchor: usize,
    scroll: f32,
}

/// State that lives between frames.
pub struct Kit {
    pub hwnd: HWND,
    pub focus: Option<Id>,
    /// The widget the mouse is captured by (slider drag, button press).
    pub active: Option<Id>,
    /// Field that lost focus and still owes its owner a `Commit`.
    blurred: Option<Id>,
    edit: Edit,
    popup: Option<Popup>,
    /// A dropdown choice made last frame: (owner, index).
    picked: Option<(Id, usize)>,
    /// Shortcut field currently listening for keys.
    pub recording: Option<Id>,
    drag: Option<Drag>,
    anims: HashMap<Id, f32>,
    scroll: HashMap<Id, f32>,
    pub blink: Instant,
    /// Set by a widget when the frame should be redrawn soon (animation).
    pub animating: bool,
}

impl Kit {
    pub fn new(hwnd: HWND) -> Self {
        Self {
            hwnd,
            focus: None,
            active: None,
            blurred: None,
            edit: Edit::default(),
            popup: None,
            picked: None,
            recording: None,
            drag: None,
            anims: HashMap::new(),
            scroll: HashMap::new(),
            blink: Instant::now(),
            animating: false,
        }
    }

    pub fn set_focus(&mut self, f: Option<Id>) {
        if self.focus != f {
            if self.focus.is_some() {
                self.blurred = self.focus;
            }
            self.focus = f;
            self.edit = Edit::default();
            self.blink = Instant::now();
        }
    }

    /// Something text-like has keyboard focus (Tab/Enter go to it).
    pub fn wants_keys(&self) -> bool {
        self.focus.is_some() || self.recording.is_some() || self.popup.is_some()
    }

    /// The field `wid` is being edited, or just lost focus and has not
    /// reported its `Commit` yet (its draft text must be kept).
    pub fn editing(&self, wid: Id) -> bool {
        self.focus == Some(wid) || self.blurred == Some(wid)
    }

    pub fn close_popup(&mut self) {
        self.popup = None;
    }

    pub fn scroll_to_top(&mut self, owner: Id) {
        self.scroll.remove(&owner);
    }
}

/// Visual weight of a button.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Btn {
    Primary,
    Secondary,
    Ghost,
    Danger,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldEvent {
    None,
    /// Text changed (every keystroke).
    Changed,
    /// Enter, Tab or focus left the field.
    Commit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlideEvent {
    None,
    Dragging,
    /// Mouse released (or clicked): persist now.
    Done,
}

#[derive(Default, Clone, Copy)]
pub struct FieldOpts<'a> {
    pub placeholder: &'a str,
    pub password: bool,
    pub mono: bool,
    pub enabled_off: bool,
}

pub struct Ctx<'p, 'a> {
    pub p: &'p mut Painter<'a>,
    pub kit: &'p mut Kit,
    pub input: &'p Input,
    pub now: Instant,
    pub cursor: Cursor,
    /// Hit testing is limited to this rect (scroll views).
    clip: Option<Rect>,
    /// Area covered by the open dropdown: widgets below it ignore the mouse.
    blocked: Option<Rect>,
    /// A click this frame that landed on no widget (clears focus).
    pub consumed_click: bool,
    pub accent: Color,
    /// The whole window (logical units).
    pub view: Rect,
}

fn st(size: f32, c: Color) -> TextStyle {
    TextStyle::new(size, c)
}

impl<'p, 'a> Ctx<'p, 'a> {
    pub fn new(p: &'p mut Painter<'a>, kit: &'p mut Kit, input: &'p Input, view: Rect) -> Self {
        let blocked = kit.popup.as_ref().map(popup_rect);
        kit.animating = false;
        Self {
            p,
            kit,
            input,
            now: Instant::now(),
            cursor: Cursor::Arrow,
            clip: None,
            blocked,
            consumed_click: false,
            accent: col::ACCENT,
            view,
        }
    }

    // -- hit testing ---------------------------------------------------------

    fn usable(&self, x: f32, y: f32) -> bool {
        self.clip.is_none_or(|c| c.contains(x, y)) && self.blocked.is_none_or(|b| !b.contains(x, y))
    }

    pub fn hovered(&self, r: Rect) -> bool {
        self.input.mouse.is_some_and(|(x, y)| r.contains(x, y) && self.usable(x, y))
    }

    pub fn pressed_in(&self, r: Rect) -> bool {
        self.input.pressed.is_some_and(|(x, y)| r.contains(x, y) && self.usable(x, y))
    }

    /// Press-and-release on `r` (the press made `wid` active).
    fn click(&mut self, wid: Id, r: Rect) -> bool {
        if self.pressed_in(r) {
            self.kit.active = Some(wid);
            self.consumed_click = true;
        }
        if self.kit.active == Some(wid) {
            if let Some((x, y)) = self.input.released {
                self.kit.active = None;
                self.consumed_click = true;
                return r.contains(x, y) && self.usable(x, y);
            }
        }
        false
    }

    fn held(&self, wid: Id) -> bool {
        self.kit.active == Some(wid) && self.input.down
    }

    /// Smoothly move a per-widget value toward `target` (0..1).
    pub fn anim(&mut self, wid: Id, target: f32) -> f32 {
        let v = self.kit.anims.entry(wid).or_insert(target);
        let d = target - *v;
        if d.abs() < 0.01 {
            *v = target;
        } else {
            *v += d * 0.35;
            self.kit.animating = true;
        }
        *v
    }

    // -- text ----------------------------------------------------------------

    pub fn text(&mut self, s: &str, r: Rect, style: TextStyle) {
        self.p.text(s, r, &style);
    }

    /// Wrapped paragraph; returns its height.
    pub fn para(&mut self, s: &str, x: f32, y: f32, w: f32, style: TextStyle) -> f32 {
        let style = style.wrap().top();
        let h = self.p.measure_wrapped(s, &style, w);
        self.p.text(s, Rect::new(x, y, w, h + 2.0), &style);
        h
    }

    pub fn glyph(&mut self, g: char, r: Rect, size: f32, c: Color) {
        self.p.glyph(g, r, size, c);
    }

    // -- buttons ---------------------------------------------------------------

    pub fn button(&mut self, key: &str, r: Rect, label: &str, kind: Btn, enabled: bool) -> bool {
        self.button_g(key, r, None, label, kind, enabled)
    }

    /// Button with an optional leading glyph.
    pub fn button_g(&mut self, key: &str, r: Rect, g: Option<char>, label: &str, kind: Btn, enabled: bool) -> bool {
        let wid = id(key);
        let hover = enabled && self.hovered(r);
        let down = hover && self.held(wid);
        if hover {
            self.cursor = Cursor::Hand;
        }
        let (bg, fg) = match kind {
            Btn::Primary => (self.accent, Color::white(1.0)),
            Btn::Secondary => (Color::white(0.10), palette::TEXT),
            Btn::Ghost => (Color::white(0.0), palette::TEXT_DIM),
            Btn::Danger => (Color::white(0.08), palette::RED),
        };
        let bg = if !enabled {
            Color::white(0.05)
        } else if down {
            bg.lerp(Color::black(bg.a.max(0.2)), 0.12)
        } else if hover {
            if kind == Btn::Ghost {
                Color::white(0.07)
            } else {
                bg.lerp(Color::white(bg.a.max(0.2)), 0.10)
            }
        } else {
            bg
        };
        let fg = if enabled { fg } else { palette::TEXT_FAINT };
        self.p.fill_rounded(r, 8.0, bg);
        if kind == Btn::Secondary || kind == Btn::Danger {
            self.p.stroke_rounded(r.inset(0.5), 7.5, 1.0, Color::white(0.06));
        }
        let ts = st(13.0, fg).medium().center();
        match g {
            Some(g) => {
                let (tw, _) = self.p.measure(label, &ts);
                let gap = if label.is_empty() { 0.0 } else { 7.0 };
                let total = 14.0 + gap + tw;
                let x = r.cx() - total * 0.5;
                self.p.glyph(g, Rect::new(x, r.y, 14.0, r.h), 13.0, fg);
                let tr = Rect::new(x + 14.0 + gap, r.y, tw + 2.0, r.h);
                self.p.text(label, tr, &TextStyle { align: Align::Start, ..ts });
            }
            None => self.p.text(label, r, &ts),
        }
        enabled && self.click(wid, r)
    }

    /// Invisible click target (the caller draws it).
    pub fn hit(&mut self, key: &str, r: Rect) -> bool {
        if self.hovered(r) {
            self.cursor = Cursor::Hand;
        }
        self.click(id(key), r)
    }

    /// Square glyph-only button.
    pub fn icon_button(&mut self, key: &str, r: Rect, g: char, tint: Color, enabled: bool) -> bool {
        let wid = id(key);
        let hover = enabled && self.hovered(r);
        if hover {
            self.cursor = Cursor::Hand;
            self.p.fill_rounded(r, 6.0, Color::white(if self.held(wid) { 0.12 } else { 0.08 }));
        }
        let c = if enabled { tint } else { palette::TEXT_FAINT.alpha(0.6) };
        self.p.glyph(g, r, (r.h * 0.5).min(14.0), c);
        enabled && self.click(wid, r)
    }

    /// Text link; returns true when clicked.
    pub fn link(&mut self, key: &str, x: f32, y: f32, label: &str) -> bool {
        let ts = st(13.0, self.accent.lerp(Color::white(1.0), 0.25));
        let (w, h) = self.p.measure(label, &ts);
        let r = Rect::new(x, y, w, h.max(18.0));
        let hover = self.hovered(r);
        if hover {
            self.cursor = Cursor::Hand;
        }
        self.p.text(label, r, &ts);
        if hover {
            self.p.fill_rect(Rect::new(x, r.cy() + h * 0.5 - 1.0, w, 1.0), ts.color.alpha(0.6));
        }
        self.click(id(key), r)
    }

    // -- toggle ----------------------------------------------------------------

    /// iOS-style switch, 40 × 22, vertically centred in `r` at its right edge.
    pub fn toggle(&mut self, key: &str, r: Rect, on: &mut bool) -> bool {
        let wid = id(key);
        let sw = Rect::new(r.right() - 40.0, r.cy() - 11.0, 40.0, 22.0);
        let hit = sw.expand(4.0);
        if self.hovered(hit) {
            self.cursor = Cursor::Hand;
        }
        let clicked = self.click(wid, hit);
        if clicked {
            *on = !*on;
        }
        let t = self.anim(wid, if *on { 1.0 } else { 0.0 });
        let track = Color::white(0.16).lerp(self.accent, t);
        self.p.fill_rounded(sw, 11.0, track);
        let kx = sw.x + 11.0 + t * 18.0;
        self.p.fill_circle(kx, sw.cy(), 8.5, Color::white(0.97));
        clicked
    }

    // -- slider ----------------------------------------------------------------

    pub fn slider(&mut self, key: &str, r: Rect, value: &mut f32, min: f32, max: f32, step: f32) -> SlideEvent {
        let wid = id(key);
        let track = Rect::new(r.x + 8.0, r.cy() - 2.0, r.w - 16.0, 4.0);
        let hit = Rect::new(r.x, r.cy() - 12.0, r.w, 24.0);
        if self.hovered(hit) {
            self.cursor = Cursor::Hand;
        }
        let mut ev = SlideEvent::None;
        if self.pressed_in(hit) {
            self.kit.active = Some(wid);
            self.consumed_click = true;
        }
        if self.kit.active == Some(wid) {
            if let Some((mx, _)) = self.input.mouse.or(self.input.released) {
                let f = ((mx - track.x) / track.w).clamp(0.0, 1.0);
                let mut v = min + f * (max - min);
                if step > 0.0 {
                    v = (v / step).round() * step;
                }
                let v = v.clamp(min, max);
                if (v - *value).abs() > f32::EPSILON {
                    *value = v;
                    ev = SlideEvent::Dragging;
                }
            }
            if self.input.released.is_some() || !self.input.down {
                self.kit.active = None;
                self.consumed_click = true;
                ev = SlideEvent::Done;
            } else if ev == SlideEvent::None {
                ev = SlideEvent::Dragging;
            }
        }
        // keyboard-free wheel nudges
        let wheel = if self.hovered(hit) { self.input.wheel } else { 0.0 };
        if wheel != 0.0 && step > 0.0 {
            *value = (*value + step * wheel.signum()).clamp(min, max);
            ev = SlideEvent::Done;
        }
        let f = if max > min { ((*value - min) / (max - min)).clamp(0.0, 1.0) } else { 0.0 };
        self.p.fill_rounded(track, 2.0, Color::white(0.16));
        self.p.fill_rounded(Rect::new(track.x, track.y, (track.w * f).max(4.0), 4.0), 2.0, self.accent);
        let kx = track.x + track.w * f;
        let grow = self.anim(wid ^ 1, if self.kit.active == Some(wid) { 1.0 } else { 0.0 });
        self.p.fill_circle(kx, r.cy(), 9.0 + grow, Color::white(0.97));
        self.p.fill_circle(kx, r.cy(), 4.0, self.accent.alpha(0.35 + 0.65 * grow));
        ev
    }

    // -- segmented ----------------------------------------------------------------

    pub fn segmented(&mut self, key: &str, r: Rect, items: &[&str], sel: &mut usize) -> bool {
        let n = items.len().max(1) as f32;
        self.p.fill_rounded(r, 8.0, col::FIELD);
        let w = (r.w - 4.0) / n;
        let wid = id(key);
        let t = self.anim(wid, *sel as f32);
        let pill = Rect::new(r.x + 2.0 + t * w, r.y + 2.0, w, r.h - 4.0);
        self.p.fill_rounded(pill, 6.0, Color::white(0.14));
        let mut changed = false;
        for (i, label) in items.iter().enumerate() {
            let cr = Rect::new(r.x + 2.0 + i as f32 * w, r.y + 2.0, w, r.h - 4.0);
            if self.hovered(cr) && i != *sel {
                self.cursor = Cursor::Hand;
            }
            if self.click(wid.wrapping_add(i as u64 + 1), cr) && i != *sel {
                *sel = i;
                changed = true;
            }
            let c = if i == *sel { palette::TEXT } else { palette::TEXT_DIM };
            self.p.text(label, cr, &st(13.0, c).medium().center());
        }
        changed
    }

    // -- dropdown ----------------------------------------------------------------

    /// Closed dropdown button; the list is drawn by [`Ctx::finish`].
    /// `sel` may be out of range (shows `fallback`, dimmed).
    pub fn dropdown(&mut self, key: &str, r: Rect, items: &[String], sel: &mut usize, fallback: &str) -> bool {
        let wid = id(key);
        let mut changed = false;
        if let Some((owner, i)) = self.kit.picked {
            if owner == wid {
                self.kit.picked = None;
                if i != *sel && i < items.len() {
                    *sel = i;
                    changed = true;
                }
            }
        }
        let enabled = !items.is_empty();
        let open = self.kit.popup.as_ref().is_some_and(|p| p.owner == wid);
        let hover = enabled && self.hovered(r);
        if hover {
            self.cursor = Cursor::Hand;
        }
        let bg = if open {
            Color::white(0.04)
        } else if hover {
            col::FIELD_HOVER
        } else {
            col::FIELD
        };
        self.p.fill_rounded(r, 8.0, bg);
        if open {
            self.p.stroke_rounded(r.inset(0.75), 7.25, 1.5, self.accent);
        } else {
            self.p.stroke_rounded(r.inset(0.5), 7.5, 1.0, col::FIELD_STROKE);
        }
        let (label, fg) = match items.get(*sel) {
            Some(l) => (l.as_str(), palette::TEXT),
            None => (fallback, palette::TEXT_DIM),
        };
        let fg = if enabled { fg } else { palette::TEXT_FAINT };
        self.p.text(label, Rect::new(r.x + 12.0, r.y, r.w - 44.0, r.h), &st(13.5, fg));
        let g = if open { glyph::CHEVRON_UP } else { glyph::CHEVRON_DOWN };
        self.p.glyph(
            g,
            Rect::new(r.right() - 32.0, r.y, 24.0, r.h),
            10.0,
            if enabled { palette::TEXT_DIM } else { palette::TEXT_FAINT },
        );
        if enabled && self.click(wid, r) {
            if open {
                self.kit.popup = None;
            } else {
                self.kit.set_focus(None);
                let selected = (*sel).min(items.len());
                let mut pop = Popup {
                    owner: wid,
                    anchor: r,
                    view: self.view,
                    items: items.to_vec(),
                    selected,
                    hot: selected.min(items.len() - 1),
                    scroll: 0.0,
                    opened: self.now,
                };
                pop.scroll = scroll_for(&pop, pop.hot);
                self.kit.popup = Some(pop);
                self.kit.animating = true;
            }
        }
        changed
    }

    // -- text field ----------------------------------------------------------------

    pub fn field(&mut self, key: &str, r: Rect, value: &mut String, o: FieldOpts) -> FieldEvent {
        let wid = id(key);
        let mut ev = FieldEvent::None;
        if self.kit.blurred == Some(wid) {
            self.kit.blurred = None;
            ev = FieldEvent::Commit;
        }
        let focused = self.kit.focus == Some(wid);
        let hover = self.hovered(r);
        if hover {
            self.cursor = Cursor::IBeam;
        }
        let ts = if o.mono { st(13.0, palette::TEXT).mono() } else { st(13.5, palette::TEXT) };
        let shown: String = if o.password { "•".repeat(value.chars().count()) } else { value.clone() };
        let inner = Rect::new(r.x + 11.0, r.y, r.w - 22.0, r.h);

        if self.pressed_in(r) {
            self.consumed_click = true;
            if !focused {
                self.kit.set_focus(Some(wid));
                self.kit.blurred = None;
            }
            let (mx, _) = self.input.pressed.unwrap_or_default();
            let pos = self.char_at(&shown, &ts, mx - inner.x + self.kit.edit.scroll);
            if self.input.double {
                self.kit.edit.anchor = 0;
                self.kit.edit.caret = value.chars().count();
            } else {
                self.kit.edit.caret = pos;
                self.kit.edit.anchor = pos;
            }
            self.kit.active = Some(wid);
            self.kit.blink = self.now;
        } else if self.held(wid) && focused {
            if let Some((mx, _)) = self.input.mouse {
                self.kit.edit.caret = self.char_at(&shown, &ts, mx - inner.x + self.kit.edit.scroll);
            }
        } else if self.kit.active == Some(wid) && self.input.released.is_some() {
            self.kit.active = None;
        }

        let focused = self.kit.focus == Some(wid);
        if focused {
            let e = self.edit_keys(value, o.password);
            if e != FieldEvent::None {
                ev = e;
            }
        }

        // draw
        let shown: String = if o.password { "•".repeat(value.chars().count()) } else { value.clone() };
        let bg = if focused {
            Color::white(0.04)
        } else if hover {
            col::FIELD_HOVER
        } else {
            col::FIELD
        };
        self.p.fill_rounded(r, 8.0, bg);
        if focused {
            self.p.stroke_rounded(r.inset(0.75), 7.25, 1.5, self.accent);
        } else {
            self.p.stroke_rounded(r.inset(0.5), 7.5, 1.0, col::FIELD_STROKE);
        }
        let n = value.chars().count();
        let caret = self.kit.edit.caret.min(n);
        let caret_x = if focused { self.prefix_w(&shown, &ts, caret) } else { 0.0 };
        if focused {
            // keep the caret visible
            let s = &mut self.kit.edit.scroll;
            if caret_x - *s > inner.w - 2.0 {
                *s = caret_x - inner.w + 2.0;
            } else if caret_x < *s {
                *s = caret_x;
            }
        }
        let scroll = if focused { self.kit.edit.scroll } else { 0.0 };
        self.p.push_clip(inner);
        if shown.is_empty() {
            if !o.placeholder.is_empty() {
                self.p.text(o.placeholder, inner, &st(13.5, palette::TEXT_FAINT));
            }
        } else {
            if focused && self.kit.edit.anchor != caret {
                let a = self.kit.edit.anchor.min(n);
                let (lo, hi) = (a.min(caret), a.max(caret));
                let x0 = self.prefix_w(&shown, &ts, lo) - scroll;
                let x1 = self.prefix_w(&shown, &ts, hi) - scroll;
                self.p.fill_rect(Rect::new(inner.x + x0, r.cy() - 9.0, x1 - x0, 18.0), self.accent.alpha(0.45));
            }
            let tr = Rect::new(inner.x - scroll, r.y, inner.w + scroll + 4000.0, r.h);
            let ts2 = if o.enabled_off { ts.color(palette::TEXT_DIM) } else { ts };
            self.p.text(&shown, tr, &ts2);
        }
        if focused {
            let on = (self.now.duration_since(self.kit.blink).as_millis() / 530).is_multiple_of(2);
            if on {
                self.p.fill_rect(Rect::new(inner.x + caret_x - scroll, r.cy() - 9.0, 1.5, 18.0), palette::TEXT);
            }
        }
        self.p.pop_clip();
        ev
    }

    fn prefix_w(&mut self, s: &str, ts: &TextStyle, chars: usize) -> f32 {
        if chars == 0 {
            return 0.0;
        }
        let pre: String = s.chars().take(chars).collect();
        self.p.measure(&pre, ts).0
    }

    fn char_at(&mut self, s: &str, ts: &TextStyle, x: f32) -> usize {
        let n = s.chars().count();
        let mut prev = 0.0;
        for i in 1..=n {
            let w = self.prefix_w(s, ts, i);
            if x < (prev + w) * 0.5 {
                return i - 1;
            }
            prev = w;
        }
        n
    }

    fn edit_keys(&mut self, value: &mut String, password: bool) -> FieldEvent {
        let mut ev = FieldEvent::None;
        let mut chars: Vec<char> = value.chars().collect();
        let e = &mut self.kit.edit;
        e.caret = e.caret.min(chars.len());
        e.anchor = e.anchor.min(chars.len());
        let mut changed = false;
        let mut leave = false;
        let del_sel = |chars: &mut Vec<char>, e: &mut Edit| -> bool {
            if e.anchor == e.caret {
                return false;
            }
            let (lo, hi) = (e.anchor.min(e.caret), e.anchor.max(e.caret));
            chars.drain(lo..hi);
            e.caret = lo;
            e.anchor = lo;
            true
        };
        for k in &self.input.keys {
            let vk = VIRTUAL_KEY(k.vk);
            match vk {
                VK_LEFT | VK_RIGHT | VK_HOME | VK_END => {
                    let to = match vk {
                        VK_LEFT if !k.shift && e.anchor != e.caret => e.anchor.min(e.caret),
                        VK_RIGHT if !k.shift && e.anchor != e.caret => e.anchor.max(e.caret),
                        VK_LEFT if k.ctrl => word_left(&chars, e.caret),
                        VK_RIGHT if k.ctrl => word_right(&chars, e.caret),
                        VK_LEFT => e.caret.saturating_sub(1),
                        VK_RIGHT => (e.caret + 1).min(chars.len()),
                        VK_HOME => 0,
                        _ => chars.len(),
                    };
                    e.caret = to;
                    if !k.shift {
                        e.anchor = to;
                    }
                }
                VK_BACK => {
                    if !del_sel(&mut chars, e) && e.caret > 0 {
                        let from = if k.ctrl { word_left(&chars, e.caret) } else { e.caret - 1 };
                        chars.drain(from..e.caret);
                        e.caret = from;
                        e.anchor = from;
                    }
                    changed = true;
                }
                VK_DELETE => {
                    if !del_sel(&mut chars, e) && e.caret < chars.len() {
                        chars.remove(e.caret);
                    }
                    changed = true;
                }
                VK_RETURN | VK_TAB => {
                    ev = FieldEvent::Commit;
                    leave = vk == VK_TAB;
                }
                VK_ESCAPE => leave = true,
                _ if k.ctrl && !k.alt => match k.vk as u8 {
                    b'A' => {
                        e.anchor = 0;
                        e.caret = chars.len();
                    }
                    b'C' | b'X' if !password && e.anchor != e.caret => {
                        let (lo, hi) = (e.anchor.min(e.caret), e.anchor.max(e.caret));
                        let s: String = chars[lo..hi].iter().collect();
                        clip::set_text(self.kit.hwnd, &s);
                        if k.vk as u8 == b'X' {
                            del_sel(&mut chars, e);
                            changed = true;
                        }
                    }
                    b'V' => {
                        if let Some(t) = clip::get_text(self.kit.hwnd) {
                            // keys are often pasted with a stray newline or spaces
                            let t: String = t.trim().chars().filter(|c| !c.is_control()).collect();
                            del_sel(&mut chars, e);
                            for (i, c) in t.chars().enumerate() {
                                chars.insert(e.caret + i, c);
                            }
                            e.caret += t.chars().count();
                            e.anchor = e.caret;
                            changed = true;
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        for &c in &self.input.chars {
            if c.is_control() {
                continue;
            }
            del_sel(&mut chars, e);
            chars.insert(e.caret, c);
            e.caret += 1;
            e.anchor = e.caret;
            changed = true;
        }
        if !self.input.keys.is_empty() || !self.input.chars.is_empty() {
            self.kit.blink = self.now;
        }
        if changed {
            let s: String = chars.into_iter().collect();
            if s != *value {
                *value = s;
                if ev == FieldEvent::None {
                    ev = FieldEvent::Changed;
                }
            }
        }
        if leave {
            self.kit.focus = None;
            ev = FieldEvent::Commit;
        }
        ev
    }

    // -- shortcut recorder -------------------------------------------------------

    /// Click to record a shortcut, then press it. Esc cancels, Backspace or
    /// Delete clears it. Returns true when `value` changed.
    pub fn shortcut(&mut self, key: &str, r: Rect, value: &mut String) -> bool {
        let wid = id(key);
        let recording = self.kit.recording == Some(wid);
        let hover = self.hovered(r);
        if hover {
            self.cursor = Cursor::Hand;
        }
        let mut changed = false;
        if self.click(wid, r) {
            self.kit.set_focus(None);
            self.kit.recording = if recording { None } else { Some(wid) };
        } else if recording && self.input.pressed.is_some() && !self.pressed_in(r) {
            self.kit.recording = None;
        }
        if self.kit.recording == Some(wid) {
            for k in &self.input.keys {
                match VIRTUAL_KEY(k.vk) {
                    VK_ESCAPE if !(k.ctrl || k.alt || k.shift || k.win) => self.kit.recording = None,
                    VK_BACK | VK_DELETE if !(k.ctrl || k.alt || k.shift || k.win) => {
                        value.clear();
                        changed = true;
                        self.kit.recording = None;
                    }
                    _ => {
                        if let Some(s) = shortcut_string(k) {
                            if *value != s {
                                *value = s;
                                changed = true;
                            }
                            self.kit.recording = None;
                        }
                    }
                }
            }
        }
        let recording = self.kit.recording == Some(wid);
        self.p.fill_rounded(
            r,
            8.0,
            if recording {
                self.accent.alpha(0.18)
            } else if hover {
                col::FIELD_HOVER
            } else {
                col::FIELD
            },
        );
        if recording {
            self.p.stroke_rounded(r.inset(0.75), 7.25, 1.5, self.accent);
            self.p.text(
                "Press a shortcut…  (Esc cancels, ⌫ clears)",
                r.inset_xy(12.0, 0.0),
                &st(13.0, palette::TEXT_DIM),
            );
            self.kit.animating = true;
        } else if value.is_empty() {
            self.p.text("Off — click to record", r.inset_xy(12.0, 0.0), &st(13.0, palette::TEXT_FAINT));
        } else {
            // key caps
            let mut x = r.x + 10.0;
            for part in value.split('+').map(str::trim).filter(|p| !p.is_empty()) {
                let ts = st(12.5, palette::TEXT).medium();
                let (w, _) = self.p.measure(part, &ts);
                let cap = Rect::new(x, r.cy() - 11.0, w + 14.0, 22.0);
                self.p.fill_rounded(cap, 5.0, Color::white(0.12));
                self.p.fill_rect(Rect::new(cap.x + 3.0, cap.bottom() - 1.5, cap.w - 6.0, 1.5), Color::black(0.25));
                self.p.text(part, cap, &ts.center());
                x = cap.right() + 5.0;
            }
        }
        changed
    }

    // -- reorderable list ---------------------------------------------------------

    /// Rows of height `row_h` starting at `top`, reordered by dragging the
    /// grip on their left. `row` draws the rest of each row (the rect it
    /// gets excludes the grip). Returns true when the order changed.
    pub fn reorder<T>(
        &mut self,
        key: &str,
        top: Rect,
        row_h: f32,
        items: &mut Vec<T>,
        mut row: impl FnMut(&mut Self, Rect, &mut T, usize),
    ) -> bool {
        let wid = id(key);
        let n = items.len();
        let gap = 6.0;
        let pitch = row_h + gap;
        let mut changed = false;
        let dragging = self.kit.drag.as_ref().filter(|d| d.owner == wid).map(|d| (d.from, d.grab));
        // start a drag on a grip
        if dragging.is_none() {
            for i in 0..n {
                let grip = Rect::new(top.x, top.y + i as f32 * pitch, 30.0, row_h);
                if self.hovered(grip) {
                    self.cursor = Cursor::Grab;
                }
                if self.pressed_in(grip) {
                    let (_, my) = self.input.pressed.unwrap_or_default();
                    self.kit.drag = Some(Drag { owner: wid, from: i, grab: my - grip.y });
                    self.consumed_click = true;
                }
            }
        }
        let dragging = self.kit.drag.as_ref().filter(|d| d.owner == wid).map(|d| (d.from, d.grab));
        let mut target = None;
        let mut drag_y = 0.0;
        if let Some((from, grab)) = dragging {
            self.cursor = Cursor::Grab;
            let my = self.input.mouse.or(self.input.released).map(|m| m.1).unwrap_or(top.y);
            drag_y = (my - grab).clamp(top.y, top.y + (n.saturating_sub(1)) as f32 * pitch);
            let t = (((drag_y - top.y) / pitch).round() as usize).min(n.saturating_sub(1));
            target = Some((from, t));
            if self.input.released.is_some() || !self.input.down {
                self.kit.drag = None;
                self.consumed_click = true;
                if t != from {
                    let it = items.remove(from);
                    items.insert(t, it);
                    changed = true;
                }
                target = None;
            }
            self.kit.animating = true;
        }
        #[allow(clippy::needless_range_loop)] // the row callback needs `&mut items[i]`
        for i in 0..items.len() {
            // where this row sits while another one is dragged
            let slot = match target {
                Some((from, _)) if i == from => None,
                Some((from, t)) if from < t && i > from && i <= t => Some(i - 1),
                Some((from, t)) if from > t && i >= t && i < from => Some(i + 1),
                _ => Some(i),
            };
            let y = match slot {
                Some(s) => {
                    let goal = top.y + s as f32 * pitch;
                    let k = wid ^ (0x9E37_79B9 + i as u64);
                    let cur = self.kit.anims.get(&k).copied().unwrap_or(goal);
                    let v = if (goal - cur).abs() < 0.5 { goal } else { cur + (goal - cur) * 0.35 };
                    if v != goal {
                        self.kit.animating = true;
                    }
                    self.kit.anims.insert(k, v);
                    v
                }
                None => drag_y,
            };
            if slot.is_none() {
                continue; // drawn last, above the others
            }
            self.list_row(Rect::new(top.x, y, top.w, row_h), false);
            let rr = Rect::new(top.x + 30.0, y, top.w - 30.0, row_h);
            row(self, rr, &mut items[i], i);
        }
        if let Some((from, _)) = target {
            let r = Rect::new(top.x, drag_y, top.w, row_h);
            self.list_row(r, true);
            let rr = Rect::new(top.x + 30.0, drag_y, top.w - 30.0, row_h);
            row(self, rr, &mut items[from], from);
            let k = wid ^ (0x9E37_79B9 + from as u64);
            self.kit.anims.insert(k, drag_y);
        }
        changed
    }

    fn list_row(&mut self, r: Rect, lifted: bool) {
        self.p.fill_rounded(r, 10.0, if lifted { Color::hex(0x333336) } else { Color::white(0.05) });
        self.p.glyph(glyph::GRIP, Rect::new(r.x + 4.0, r.y, 24.0, r.h), 12.0, palette::TEXT_FAINT);
    }

    /// Total height of a reorder list.
    pub fn reorder_height(n: usize, row_h: f32) -> f32 {
        if n == 0 {
            0.0
        } else {
            n as f32 * (row_h + 6.0) - 6.0
        }
    }

    // -- scrolling ----------------------------------------------------------------

    /// Begin a vertically scrolling region; returns the y offset to draw at.
    pub fn begin_scroll(&mut self, key: &str, view: Rect) -> f32 {
        let wid = id(key);
        let off = *self.kit.scroll.get(&wid).unwrap_or(&0.0);
        self.p.push_clip(view);
        self.clip = Some(view);
        -off
    }

    /// End the region started by [`Ctx::begin_scroll`] with the content height.
    pub fn end_scroll(&mut self, key: &str, view: Rect, content_h: f32) {
        let wid = id(key);
        self.p.pop_clip();
        self.clip = None;
        let max = (content_h - view.h).max(0.0);
        let mut off = *self.kit.scroll.get(&wid).unwrap_or(&0.0);
        if self.hovered(view) && self.input.wheel != 0.0 && self.kit.popup.is_none() {
            off -= self.input.wheel * 60.0;
        }
        off = off.clamp(0.0, max);
        self.kit.scroll.insert(wid, off);
        if max > 0.0 {
            let th = (view.h * view.h / content_h).max(30.0);
            let ty = view.y + (view.h - th) * (off / max);
            self.p.fill_rounded(Rect::new(view.right() - 6.0, ty + 2.0, 3.0, th - 4.0), 1.5, Color::white(0.18));
        }
    }

    // -- popups ----------------------------------------------------------------

    /// Draw the open dropdown list on top of everything and resolve clicks,
    /// wheel and keys on it. Call once at the end of the frame.
    pub fn finish(&mut self) {
        let Some(pop) = self.kit.popup.as_mut() else {
            if self.input.pressed.is_some() && !self.consumed_click {
                self.kit.set_focus(None);
            }
            return;
        };
        let pr = popup_rect(pop);
        let n = pop.items.len();
        let content = n as f32 * POP_ROW;
        let inner = Rect::new(pr.x + POP_PAD, pr.y + POP_PAD, pr.w - 2.0 * POP_PAD, pr.h - 2.0 * POP_PAD);
        let max_scroll = (content - inner.h).max(0.0);
        // wheel and keys
        if self.input.mouse.is_some_and(|(x, y)| pr.contains(x, y)) && self.input.wheel != 0.0 {
            pop.scroll = (pop.scroll - self.input.wheel * POP_ROW * 2.0).clamp(0.0, max_scroll);
        }
        let mut pick = None;
        let mut close = false;
        for k in &self.input.keys {
            match VIRTUAL_KEY(k.vk) {
                VK_ESCAPE => close = true,
                VK_DOWN => pop.hot = (pop.hot + 1).min(n - 1),
                VK_UP => pop.hot = pop.hot.saturating_sub(1),
                VK_HOME => pop.hot = 0,
                VK_END => pop.hot = n - 1,
                VK_RETURN | VK_SPACE => pick = Some(pop.hot),
                _ => continue,
            }
            pop.scroll = scroll_for(pop, pop.hot);
        }
        // a short fade and drop as it opens
        let t = (self.now.duration_since(pop.opened).as_secs_f32() / 0.12).min(1.0);
        let ease = 1.0 - (1.0 - t) * (1.0 - t);
        if t < 1.0 {
            self.kit.animating = true;
        }
        let pop = self.kit.popup.as_ref().expect("popup checked above");
        let (owner, sel, hot, scroll) = (pop.owner, pop.selected, pop.hot, pop.scroll);
        let items = pop.items.clone();
        let above = pr.bottom() <= pop.anchor.y;
        let dy = (1.0 - ease) * if above { 6.0 } else { -6.0 };
        let pr = pr.translate(0.0, dy);
        let inner = inner.translate(0.0, dy);
        let old_alpha = self.p.alpha;
        self.p.alpha = ease;
        self.p.fill_rounded(pr, 12.0, col::POPUP);
        self.p.stroke_rounded(pr.inset(0.5), 11.5, 1.0, Color::white(0.10));
        self.p.push_clip(inner);
        let mouse_in = self.input.mouse.filter(|&(x, y)| inner.contains(x, y));
        for (i, it) in items.iter().enumerate() {
            let r = Rect::new(inner.x, inner.y + i as f32 * POP_ROW - scroll, inner.w, POP_ROW);
            if r.bottom() < inner.y || r.y > inner.bottom() {
                continue;
            }
            let hover = mouse_in.is_some_and(|(x, y)| r.contains(x, y));
            if hover {
                self.cursor = Cursor::Hand;
            }
            if hover || (mouse_in.is_none() && i == hot) {
                self.p.fill_rounded(r.inset_xy(0.0, 1.0), 7.0, Color::white(0.08));
            }
            let selected = i == sel;
            let ts = if selected { st(13.5, palette::TEXT).semibold() } else { st(13.5, palette::TEXT.alpha(0.9)) };
            self.p.text(it, Rect::new(r.x + 12.0, r.y, r.w - 44.0, r.h), &ts);
            if selected {
                self.p.glyph(glyph::CHECK, Rect::new(r.right() - 30.0, r.y, 22.0, r.h), 12.0, self.accent);
            }
            if self.input.released.is_some_and(|(x, y)| r.contains(x, y) && inner.contains(x, y)) {
                pick = Some(i);
            }
        }
        self.p.pop_clip();
        if max_scroll > 0.0 {
            let th = (inner.h * inner.h / content).max(24.0);
            let ty = inner.y + (inner.h - th) * (scroll / max_scroll);
            self.p.fill_rounded(Rect::new(pr.right() - 5.0, ty, 3.0, th), 1.5, Color::white(0.22));
        }
        self.p.alpha = old_alpha;
        let pressed_outside = self.input.pressed.is_some_and(|(x, y)| !pr.contains(x, y));
        let on_anchor =
            self.input.pressed.is_some_and(|(x, y)| self.kit.popup.as_ref().is_some_and(|p| p.anchor.contains(x, y)));
        if let Some(i) = pick {
            self.kit.picked = Some((owner, i));
            self.kit.popup = None;
            self.kit.animating = true;
        } else if close || (pressed_outside && !on_anchor) {
            self.kit.popup = None;
        }
    }
}

/// Where the list goes: below the control, or above it when it would run
/// off the bottom of the window. At most `POP_ROWS` rows; the rest scroll.
fn popup_rect(p: &Popup) -> Rect {
    let rows = p.items.len().min(POP_ROWS) as f32;
    let h = rows * POP_ROW + 2.0 * POP_PAD;
    let w = p.anchor.w.max(180.0);
    let x = p.anchor.x.min(p.view.right() - w - 8.0).max(p.view.x + 8.0);
    let below = p.anchor.bottom() + 6.0;
    let y = if below + h > p.view.bottom() - 8.0 && p.anchor.y - 6.0 - h >= p.view.y + 8.0 {
        p.anchor.y - 6.0 - h
    } else {
        below.min((p.view.bottom() - 8.0 - h).max(p.view.y + 8.0))
    };
    Rect::new(x, y, w, h)
}

/// Scroll offset that keeps row `i` visible.
fn scroll_for(p: &Popup, i: usize) -> f32 {
    let view_h = p.items.len().min(POP_ROWS) as f32 * POP_ROW;
    let max = (p.items.len() as f32 * POP_ROW - view_h).max(0.0);
    let top = i as f32 * POP_ROW;
    let s = p.scroll;
    let s = if top < s {
        top
    } else if top + POP_ROW > s + view_h {
        top + POP_ROW - view_h
    } else {
        s
    };
    s.clamp(0.0, max)
}

fn word_left(c: &[char], mut i: usize) -> usize {
    while i > 0 && c[i - 1].is_whitespace() {
        i -= 1;
    }
    while i > 0 && !c[i - 1].is_whitespace() {
        i -= 1;
    }
    i
}

fn word_right(c: &[char], mut i: usize) -> usize {
    while i < c.len() && !c[i].is_whitespace() {
        i += 1;
    }
    while i < c.len() && c[i].is_whitespace() {
        i += 1;
    }
    i
}

/// "Ctrl+Alt+K" for a key press, in the syntax `hotkeys::parse` reads.
/// `None` for lone modifiers and keys the parser does not know.
pub fn shortcut_string(k: &KeyPress) -> Option<String> {
    let vk = VIRTUAL_KEY(k.vk);
    let name: String = match vk {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_MENU | VK_LMENU | VK_RMENU | VK_SHIFT | VK_LSHIFT | VK_RSHIFT
        | VK_LWIN | VK_RWIN => return None,
        VK_SPACE => "Space".into(),
        VK_RETURN => "Enter".into(),
        VK_TAB => "Tab".into(),
        VK_ESCAPE => "Esc".into(),
        VK_UP => "Up".into(),
        VK_DOWN => "Down".into(),
        VK_LEFT => "Left".into(),
        VK_RIGHT => "Right".into(),
        VK_HOME => "Home".into(),
        VK_END => "End".into(),
        VK_PRIOR => "PageUp".into(),
        VK_NEXT => "PageDown".into(),
        VK_INSERT => "Insert".into(),
        VK_DELETE => "Delete".into(),
        VK_OEM_3 => "`".into(),
        VK_OEM_MINUS => "-".into(),
        VK_OEM_PLUS => "=".into(),
        VK_OEM_4 => "[".into(),
        VK_OEM_6 => "]".into(),
        VK_OEM_1 => ";".into(),
        VK_OEM_7 => "'".into(),
        VK_OEM_COMMA => ",".into(),
        VK_OEM_PERIOD => ".".into(),
        VK_OEM_2 => "/".into(),
        _ if (0x30..=0x39).contains(&k.vk) || (0x41..=0x5A).contains(&k.vk) => (k.vk as u8 as char).to_string(),
        _ if (VK_F1.0..=VK_F24.0).contains(&k.vk) => format!("F{}", k.vk - VK_F1.0 + 1),
        _ => return None,
    };
    let mut parts = Vec::new();
    if k.ctrl {
        parts.push("Ctrl".to_string());
    }
    if k.alt {
        parts.push("Alt".to_string());
    }
    if k.shift {
        parts.push("Shift".to_string());
    }
    if k.win {
        parts.push("Win".to_string());
    }
    // a bare letter would fire while typing anywhere
    let fkey = (VK_F1.0..=VK_F24.0).contains(&k.vk);
    if parts.is_empty() && !fkey {
        return None;
    }
    parts.push(name);
    let s = parts.join("+");
    crate::hotkeys::parse(&s).map(|_| s)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kp(vk: u16, ctrl: bool, alt: bool, shift: bool) -> KeyPress {
        KeyPress { vk, ctrl, shift, alt, win: false }
    }

    #[test]
    fn shortcut_strings_round_trip() {
        assert_eq!(shortcut_string(&kp(b'N' as u16, true, true, false)).as_deref(), Some("Ctrl+Alt+N"));
        assert_eq!(shortcut_string(&kp(VK_SPACE.0, true, true, false)).as_deref(), Some("Ctrl+Alt+Space"));
        assert_eq!(shortcut_string(&kp(VK_F5.0, false, false, false)).as_deref(), Some("F5"));
        assert_eq!(shortcut_string(&kp(b'N' as u16, false, false, false)), None, "bare letter");
        assert_eq!(shortcut_string(&kp(VK_CONTROL.0, true, false, false)), None, "lone modifier");
    }

    #[test]
    fn word_motion() {
        let c: Vec<char> = "ab cd  ef".chars().collect();
        assert_eq!(word_left(&c, 9), 7);
        assert_eq!(word_left(&c, 7), 3);
        assert_eq!(word_right(&c, 0), 3);
        assert_eq!(word_right(&c, 3), 7);
    }
}
