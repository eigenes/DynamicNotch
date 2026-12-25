//! The setup wizard: a few steps in a centred column, with Back / Next and
//! a way out at every step.

use crate::config::PROVIDERS;
use crate::gfx::TextStyle;
use crate::setup::claude_hook::HookStatus;
use crate::sys::{dotenv, state};
use crate::util::{palette, Color, Rect};

use super::kit::{self, glyph, Btn, Ctx};
use super::sections::{self, Lay, Scratch};
use super::shared::Shared;
use super::SetupKind;

const COL_W: f32 = 660.0;
const BAR_H: f32 = 72.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Step {
    Welcome,
    Look,
    Ai,
    Dictation,
    Shortcuts,
    Claude,
    Done,
}

impl Step {
    fn title(self) -> &'static str {
        match self {
            Step::Welcome => "Welcome",
            Step::Look => "Modules & look",
            Step::Ai => "Ask AI",
            Step::Dictation => "Dictation",
            Step::Shortcuts => "Shortcuts",
            Step::Claude => "Claude Code",
            Step::Done => "Done",
        }
    }
}

pub enum Exit {
    Close,
    Settings,
}

pub struct Wizard {
    kind: SetupKind,
    steps: Vec<Step>,
    at: usize,
    scratch: Scratch,
    finished: bool,
}

impl Wizard {
    pub fn new(kind: SetupKind, sh: &mut Shared) -> Self {
        sh.load_cover();
        let steps = match kind {
            SetupKind::Update => vec![Step::Welcome, Step::Ai, Step::Dictation, Step::Done],
            _ => vec![Step::Welcome, Step::Look, Step::Ai, Step::Dictation, Step::Shortcuts, Step::Claude, Step::Done],
        };
        Self { kind, steps, at: 0, scratch: Scratch::default(), finished: false }
    }

    /// The window is closing (or switching to settings) before Finish:
    /// count it as skipped so it is not offered again.
    pub fn leave(&mut self) {
        if !self.finished {
            state::mark_setup_done(true);
            self.finished = true;
        }
    }

    fn finish(&mut self) {
        state::mark_setup_done(false);
        self.finished = true;
    }

    pub fn draw(&mut self, cx: &mut Ctx, size: Rect, sh: &mut Shared) -> Option<Exit> {
        let step = self.steps[self.at];
        let w = COL_W.min(size.w - 64.0);
        let x = ((size.w - w) * 0.5).round();

        // progress: one segment per step
        let n = self.steps.len();
        let seg_w = (w - (n as f32 - 1.0) * 6.0) / n as f32;
        for i in 0..n {
            let r = Rect::new(x + i as f32 * (seg_w + 6.0), 22.0, seg_w, 4.0);
            let c = if i <= self.at { cx.accent } else { Color::white(0.12) };
            cx.p.fill_rounded(r, 2.0, c);
        }
        let label = format!("Step {} of {}  ·  {}", self.at + 1, n, step.title());
        cx.text(&label, Rect::new(x, 32.0, w, 20.0), TextStyle::new(12.0, palette::TEXT_DIM));

        // content
        let view = Rect::new(0.0, 60.0, size.w, size.h - 60.0 - BAR_H);
        let key = format!("wizard.{:?}", step);
        let off = cx.begin_scroll(&key, view);
        let mut l = Lay::new(x, view.y + 16.0 + off, w);
        let start = l.y;
        match step {
            Step::Welcome => self.welcome(cx, sh, &mut l),
            Step::Look => {
                sections::heading(cx, &mut l, "Pick what you want", "Everything can be changed later in Settings.");
                sections::modules(cx, sh, &mut l, false);
                sections::look_rows(cx, sh, &mut l);
            }
            Step::Ai => {
                sections::heading(
                    cx,
                    &mut l,
                    "Ask AI",
                    "Press Ctrl+Alt+Space anywhere to ask a quick question. Gemini's free tier is enough to start. The key is checked with the provider, then stored encrypted in the Windows Credential Manager.",
                );
                sections::ai(cx, sh, &mut self.scratch, &mut l, false);
            }
            Step::Dictation => {
                sections::heading(
                    cx,
                    &mut l,
                    "Dictation",
                    "Hold Ctrl+Alt+D and speak: the text is typed into the app you're in. It uses Groq's Whisper API by default, which has a free tier; OpenAI or your own speech server work too.",
                );
                sections::dictation(cx, sh, &mut self.scratch, &mut l, false);
            }
            Step::Shortcuts => {
                sections::heading(
                    cx,
                    &mut l,
                    "Shortcuts",
                    "Click a shortcut and press new keys to change it. Backspace turns it off.",
                );
                sections::hotkeys(cx, sh, &mut l, false);
            }
            Step::Claude => {
                sections::heading(
                    cx,
                    &mut l,
                    "Claude Code",
                    "If you use Claude Code, the notch can tell you when Claude finishes or needs you, and bring its terminal back with a click. This adds two hooks to ~/.claude/settings.json (a backup is made first).",
                );
                sections::claude(cx, sh, &mut l, false);
            }
            Step::Done => self.done(cx, sh, &mut l),
        }
        let content_h = l.y - start + 24.0;
        cx.end_scroll(&key, view, content_h);

        // bottom bar
        let bar = Rect::new(0.0, size.h - BAR_H, size.w, BAR_H);
        cx.p.fill_rect(Rect::new(0.0, bar.y, size.w, 1.0), Color::white(0.07));
        let by = bar.cy() - 18.0;
        let last = self.at + 1 == n;
        let mut exit = None;
        if !last {
            let skip_label = if self.kind == SetupKind::Update { "Not now" } else { "Skip setup" };
            if cx.button("wz.skip", Rect::new(x - 8.0, by, 120.0, 36.0), skip_label, Btn::Ghost, true) {
                self.leave();
                exit = Some(Exit::Close);
            }
        }
        let next_r = Rect::new(x + w - 140.0, by, 140.0, 36.0);
        let back_r = Rect::new(next_r.x - 110.0, by, 100.0, 36.0);
        if self.at > 0 && cx.button("wz.back", back_r, "Back", Btn::Secondary, true) {
            self.at -= 1;
            cx.kit.set_focus(None);
        }
        let next_label = match step {
            Step::Welcome => "Get started",
            Step::Done => "Finish",
            _ => "Next",
        };
        let enter = cx.input.keys.iter().any(|k| k.vk == 0x0D) && !cx.kit.wants_keys();
        if cx.button("wz.next", next_r, next_label, Btn::Primary, true) || enter {
            if last {
                self.finish();
                exit = Some(Exit::Close);
            } else {
                self.at += 1;
                crate::log!("setup: step {} ({:?})", self.at + 1, self.steps[self.at]);
                cx.kit.set_focus(None);
                cx.kit.close_popup();
                cx.kit.scroll_to_top(kit::id(&format!("wizard.{:?}", self.steps[self.at])));
            }
        }
        if step == Step::Done
            && cx.button(
                "wz.settings",
                Rect::new(back_r.x - 160.0, by, 150.0, 36.0),
                "Open Settings",
                Btn::Secondary,
                true,
            )
        {
            self.finish();
            exit = Some(Exit::Settings);
        }
        exit
    }

    fn welcome(&self, cx: &mut Ctx, sh: &Shared, l: &mut Lay) {
        // a little notch illustration
        // a screen with the notch hanging from its top edge, playing music,
        // drawn with the same shape (and ear corners) as the real one
        let art = Rect::new(l.x, l.y, l.w, 120.0);
        cx.p.fill_rounded(art, 16.0, Color::white(0.04));
        cx.p.push_clip(art);
        let t = crate::ui::epoch_secs();
        // the notch breathes a little, like a live activity settling in
        let nw = 280.0 + 6.0 * (t * 1.3).sin();
        let nh = 40.0;
        let body = Rect::new(art.cx() - nw * 0.5, 0.0, nw, nh);
        cx.p.set_local(1.0, 0.0, 0.0, 0.0, art.y);
        if let Some(g) = crate::gfx::notch_path(cx.p, body, 14.0, 8.0) {
            cx.p.fill_geometry(&g, Color::black(1.0));
        }
        cx.p.reset_local();
        let notch = Rect::new(body.x, art.y, nw, nh);
        // album art on the left wing: the real cover when something plays
        let cover = Rect::new(notch.x + 10.0, notch.cy() - 13.0, 26.0, 26.0);
        let tint = match &sh.cover {
            Some(img) => {
                cx.p.image(img, cover, 6.0, 1.0);
                img.accent.unwrap_or(palette::PINK).brighten_for_dark()
            }
            None => {
                draw_cover(cx, cover, t);
                palette::PINK
            }
        };
        // visualizer on the right wing
        let n = 5;
        for i in 0..n {
            let f = i as f32;
            let wave = ((t * (5.1 + f * 1.7) + f * 1.9).sin() * 0.5 + 0.5) * 0.65
                + ((t * (2.3 + f * 0.9) + f).sin() * 0.5 + 0.5) * 0.35;
            let bh = 4.0 + 14.0 * wave;
            let bx = notch.right() - 16.0 - (n - i) as f32 * 5.0;
            cx.p.fill_rounded(Rect::new(bx, notch.cy() - bh * 0.5, 3.0, bh), 1.5, tint);
        }
        cx.p.pop_clip();
        cx.kit.animating = true;
        cx.text(
            "Your music, timers, downloads and AI, right at the top of the screen",
            Rect::new(art.x, art.bottom() - 34.0, art.w, 20.0),
            TextStyle::new(12.5, palette::TEXT_DIM).center(),
        );
        l.y += 140.0;
        let (title, intro) = match self.kind {
            SetupKind::Update => (
                "Settings, now in a window",
                "Dynamic Notch has a settings window and a setup guide. You haven't added an AI or dictation key yet: it only takes a minute, and keys now live safely in the Windows Credential Manager instead of a .env file. You can skip this; it won't ask again.",
            ),
            _ => (
                "Welcome to Dynamic Notch",
                "A small island at the top of your screen for music, timers, downloads, dictation and AI. It grows when something happens and gets out of the way when nothing does. Let's set it up: a few short steps, and every one can be skipped.",
            ),
        };
        cx.text(title, Rect::new(l.x, l.y, l.w, 36.0), TextStyle::new(26.0, palette::TEXT).semibold().display());
        l.y += 44.0;
        l.y += cx.para(intro, l.x, l.y, l.w, TextStyle::new(14.0, palette::TEXT_DIM)) + 20.0;
        let tips: &[(char, &str)] = &[
            (glyph::HOME, "Hover the notch or press Ctrl+Alt+N to open it."),
            (glyph::SETTINGS, "The gear in the open notch, or the tray icon, opens Settings."),
            (glyph::KEY, "API keys are optional: everything else works without one."),
        ];
        for (g, t) in tips {
            cx.glyph(*g, Rect::new(l.x, l.y, 24.0, 24.0), 14.0, cx.accent);
            cx.text(t, Rect::new(l.x + 34.0, l.y, l.w - 34.0, 24.0), TextStyle::new(13.5, palette::TEXT));
            l.y += 32.0;
        }
    }

    fn done(&self, cx: &mut Ctx, sh: &mut Shared, l: &mut Lay) {
        sections::heading(
            cx,
            l,
            "You're all set",
            "Here is what is ready. Anything else can be changed in Settings at any time.",
        );
        let ai = &sh.cfg.ai;
        let prov = PROVIDERS.iter().find(|p| p.id == ai.provider).map(|p| p.name).unwrap_or("Gemini");
        let ai_key = dotenv::get(ai.key_var()).is_some() || ai.provider == "custom";
        let voice_ready = sh.cfg.voice.missing().is_none();
        let voice_name = sh.cfg.voice.provider().name;
        let mut items: Vec<(bool, String)> = vec![
            (
                ai_key,
                if ai_key {
                    format!("Ask AI with {prov} ({})", ai.model)
                } else {
                    "Ask AI: no key yet (add one in Settings → Ask AI)".into()
                },
            ),
            (
                voice_ready,
                if voice_ready {
                    format!("Dictation with {voice_name}")
                } else {
                    "Dictation: not set up yet (Settings → Dictation)".into()
                },
            ),
        ];
        let toggle = &sh.cfg.hotkeys.toggle;
        if !toggle.is_empty() {
            items.push((true, format!("Open the notch with {toggle}")));
        }
        if self.kind != SetupKind::Update {
            match sh.hook {
                HookStatus::Installed => items.push((true, "Claude Code hooks installed".into())),
                HookStatus::NoClaude => {}
                _ => items.push((false, "Claude Code hooks not installed".into())),
            }
            if sh.cfg.general.hide_in_fullscreen {
                items.push((true, "Hides during fullscreen videos, games and presentations".into()));
            }
            if sh.cfg.general.start_with_windows {
                items.push((true, "Starts with Windows".into()));
            }
        }
        for (ok, t) in items {
            let r = l.take(46.0);
            cx.p.fill_rounded(r, 10.0, Color::white(0.045));
            let (g, c) = if ok { (glyph::CHECK, palette::GREEN) } else { (glyph::INFO, palette::TEXT_DIM) };
            cx.glyph(g, Rect::new(r.x + 14.0, r.y, 20.0, r.h), 13.0, c);
            cx.text(&t, Rect::new(r.x + 44.0, r.y, r.w - 56.0, r.h), TextStyle::new(13.5, palette::TEXT));
        }
    }
}

/// A made-up album cover for when nothing is playing: a warm gradient-ish
/// square with a soft sun and a note.
fn draw_cover(cx: &mut Ctx, r: Rect, t: f32) {
    cx.p.fill_rounded(r, 6.0, palette::PURPLE.lerp(Color::hex(0x2A0F4F), 0.35));
    cx.p.push_clip(r);
    let k = (t * 0.8).sin() * 1.5;
    cx.p.fill_circle(r.x + r.w * 0.72, r.y + r.h * 0.3 + k, r.w * 0.42, palette::PINK.alpha(0.85));
    cx.p.fill_circle(r.x + r.w * 0.2, r.bottom() - 2.0, r.w * 0.38, palette::ORANGE.alpha(0.7));
    cx.p.pop_clip();
    cx.glyph(glyph::MUSIC, r, 11.0, Color::white(0.95));
}
