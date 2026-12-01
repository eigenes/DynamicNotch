//! The settings window: a sidebar of sections and a scrolling page.

use crate::gfx::TextStyle;
use crate::util::{palette, Color, Rect};

use super::kit::{self, col, glyph, Ctx, Kit};
use super::sections::{self, Lay, Scratch, SECTIONS};
use super::shared::Shared;

const SIDEBAR_W: f32 = 232.0;
const CONTENT_MAX: f32 = 760.0;

pub struct Settings {
    section: &'static str,
    scratch: Scratch,
    /// Content height of the last frame (for scrolling).
    content_h: f32,
}

impl Settings {
    pub fn new(section: Option<&'static str>) -> Self {
        let section = section.and_then(|s| SECTIONS.iter().find(|x| x.id == s)).map(|s| s.id).unwrap_or("general");
        Self { section, scratch: Scratch::default(), content_h: 0.0 }
    }

    pub fn goto(&mut self, section: Option<&'static str>, kit: &mut Kit) {
        if let Some(s) = section.and_then(|s| SECTIONS.iter().find(|x| x.id == s)) {
            self.section = s.id;
            kit.scroll_to_top(kit::id("settings.page"));
        }
    }

    pub fn draw(&mut self, cx: &mut Ctx, size: Rect, sh: &mut Shared) {
        // sidebar
        let side = Rect::new(0.0, 0.0, SIDEBAR_W, size.h);
        cx.p.fill_rect(side, col::SIDEBAR);
        cx.text(
            "Settings",
            Rect::new(24.0, 18.0, side.w - 40.0, 30.0),
            TextStyle::new(20.0, palette::TEXT).semibold().display(),
        );
        let mut y = 64.0;
        let list_h = size.h - y - 12.0;
        let item_h = (list_h / SECTIONS.len() as f32).clamp(26.0, 34.0);
        for s in SECTIONS {
            let r = Rect::new(10.0, y, side.w - 20.0, item_h - 2.0);
            let selected = s.id == self.section;
            let hover = cx.hovered(r);
            if selected {
                cx.p.fill_rounded(r, 7.0, Color::white(0.10));
                cx.p.fill_rounded(Rect::new(r.x, r.cy() - 8.0, 3.0, 16.0), 1.5, cx.accent);
            } else if hover {
                cx.p.fill_rounded(r, 7.0, Color::white(0.05));
            }
            let fg = if selected { palette::TEXT } else { palette::TEXT.alpha(0.8) };
            cx.glyph(s.glyph, Rect::new(r.x + 12.0, r.y, 20.0, r.h), 13.0, fg);
            cx.text(s.title, Rect::new(r.x + 42.0, r.y, r.w - 50.0, r.h), TextStyle::new(13.5, fg));
            // a whole-row hit target without drawing a button
            if cx.hit(&format!("nav.{}", s.id), r) && !selected {
                self.section = s.id;
                cx.kit.scroll_to_top(kit::id("settings.page"));
                cx.kit.set_focus(None);
            }
            y += item_h;
        }

        // page
        let view = Rect::new(SIDEBAR_W, 0.0, size.w - SIDEBAR_W, size.h);
        let w = (view.w - 72.0).min(CONTENT_MAX);
        let x = view.x + ((view.w - w) * 0.5).clamp(36.0, 56.0);
        let off = cx.begin_scroll("settings.page", view);
        let mut l = Lay::new(x, 30.0 + off, w);
        let start = l.y;
        if let Some(e) = sh.cfg_error.clone() {
            let r = l.take(52.0);
            cx.p.fill_rounded(r, 10.0, palette::RED.alpha(0.15));
            cx.glyph(glyph::ERROR, Rect::new(r.x + 12.0, r.y, 20.0, r.h), 13.0, palette::RED);
            let m = format!("config.toml has an error, so changes are paused until it is fixed: {e}");
            cx.text(&m, Rect::new(r.x + 40.0, r.y, r.w - 52.0, r.h), TextStyle::new(12.5, palette::TEXT).wrap());
        }
        sections::draw(self.section, cx, sh, &mut self.scratch, &mut l);
        self.content_h = l.y - start + 60.0;
        cx.end_scroll("settings.page", view, self.content_h);
        if self.section != "about" {
            self.scratch.confirm_reset = false;
        }
    }
}
