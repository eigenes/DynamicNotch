//! The settings window and the setup wizard.
//!
//! A normal top-level window on its own UI thread, with its own Direct2D
//! device and composition host, drawn with the same painter as the notch.
//! It talks to the notch only through config.toml (the notch hot-reloads
//! every change) and `WM_APP_HOTKEYS` (pause global shortcuts while one is
//! being recorded).

mod kit;
mod sections;
mod settings;
mod shared;
mod wizard;

use std::cell::RefCell;
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use windows::core::{w, Result, BOOL, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmExtendFrameIntoClientArea, DwmSetWindowAttribute, DWMSBT_MAINWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
    DWMWA_USE_IMMERSIVE_DARK_MODE,
};
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::{RoInitialize, RO_INIT_SINGLETHREADED};
use windows::Win32::UI::Controls::MARGINS;
use windows::Win32::UI::HiDpi::GetDpiForWindow;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT, VK_CONTROL, VK_LWIN, VK_MENU,
    VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::gfx::{Gfx, Painter, Res};
use crate::host::Host;
use crate::log;
use crate::util::{Color, Rect};
use kit::{Ctx, Cursor, Input, KeyPress, Kit};
use shared::Shared;

/// Which setup flow to show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SetupKind {
    /// No config existed: full wizard.
    FirstRun,
    /// Existing user without any AI or dictation key, once after updating:
    /// short wizard (keys first), skippable.
    Update,
    /// Started from the tray ("Run setup again…") or `dynamic-notch setup`.
    Rerun,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// Settings, optionally at a section id (e.g. "ai", "layout").
    Settings(Option<&'static str>),
    Setup(SetupKind),
}

const CLASS: PCWSTR = w!("DynamicNotch.Panel");
const WM_PANEL_OPEN: u32 = WM_APP + 1;
/// A worker (key check, mic test) has news: redraw.
pub(crate) const WM_PANEL_WAKE: u32 = WM_APP + 2;
const WM_PANEL_FRAME: u32 = WM_APP + 3;
/// Open the folder picker (a modal loop) outside the panel borrow.
const WM_PANEL_PICK: u32 = WM_APP + 4;

pub(crate) fn request_folder_pick(hwnd: HWND) {
    unsafe {
        let _ = PostMessageW(Some(hwnd), WM_PANEL_PICK, WPARAM(0), LPARAM(0));
    }
}
const TIMER_ANIM: usize = 1;
const TIMER_BLINK: usize = 2;
/// Logical window size.
const WIN_W: f32 = 940.0;
const WIN_H: f32 = 660.0;
const MIN_W: f32 = 780.0;
const MIN_H: f32 = 540.0;

static PANEL_HWND: AtomicIsize = AtomicIsize::new(0);
static PENDING: Mutex<Option<Open>> = Mutex::new(None);
static STARTING: Mutex<bool> = Mutex::new(false);

/// Ids of the settings sidebar sections.
#[cfg(test)]
pub fn section_ids() -> impl Iterator<Item = &'static str> {
    sections::SECTIONS.iter().map(|s| s.id)
}

/// Show the window (or bring the open one to the front and switch to `what`).
/// Safe to call from any thread; never blocks.
pub fn open(what: Open) {
    *PENDING.lock().unwrap_or_else(|e| e.into_inner()) = Some(what);
    let h = PANEL_HWND.load(Ordering::Acquire);
    if h != 0 {
        unsafe {
            // the notch got the click; let the panel take the foreground
            let _ = AllowSetForegroundWindow(ASFW_ANY);
            let _ = PostMessageW(Some(HWND(h as *mut _)), WM_PANEL_OPEN, WPARAM(0), LPARAM(0));
        }
        return;
    }
    let mut starting = STARTING.lock().unwrap_or_else(|e| e.into_inner());
    if *starting {
        return; // the new thread picks up PENDING
    }
    *starting = true;
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    let spawned = std::thread::Builder::new().name("panel".into()).spawn(|| {
        if let Err(e) = run() {
            log!("settings window failed: {e}");
        }
        PANEL_HWND.store(0, Ordering::Release);
        *STARTING.lock().unwrap_or_else(|e| e.into_inner()) = false;
    });
    if spawned.is_err() {
        *starting = false;
    }
}

/// Whether the window is currently open.
#[allow(dead_code)]
pub fn is_open() -> bool {
    PANEL_HWND.load(Ordering::Acquire) != 0
}

fn take_pending() -> Option<Open> {
    PENDING.lock().unwrap_or_else(|e| e.into_inner()).take()
}

// ---------------------------------------------------------------------------
// Window thread
// ---------------------------------------------------------------------------

enum View {
    Settings(settings::Settings),
    Setup(wizard::Wizard),
}

struct Panel {
    hwnd: HWND,
    gfx: Gfx,
    res: Res,
    host: Host,
    scale: f32,
    mica: bool,
    kit: Kit,
    input: Input,
    tracking: bool,
    cursor: Cursor,
    frame_posted: bool,
    sh: Shared,
    view: View,
    was_recording: bool,
}

thread_local! {
    static PANEL: RefCell<Option<Box<Panel>>> = const { RefCell::new(None) };
}

fn with_panel<R>(f: impl FnOnce(&mut Panel) -> R) -> Option<R> {
    PANEL.with(|p| match p.try_borrow_mut() {
        Ok(mut g) => g.as_mut().map(|p| f(p)),
        Err(_) => None,
    })
}

fn run() -> Result<()> {
    unsafe {
        let _ = RoInitialize(RO_INIT_SINGLETHREADED);
    }
    let what = take_pending().unwrap_or(Open::Settings(None));
    let hwnd = create_window()?;
    PANEL_HWND.store(hwnd.0 as isize, Ordering::Release);
    *STARTING.lock().unwrap_or_else(|e| e.into_inner()) = false;

    let scale = unsafe { GetDpiForWindow(hwnd) } as f32 / 96.0;
    let mut rc = RECT::default();
    unsafe {
        let _ = GetClientRect(hwnd, &mut rc);
    }
    let gfx = Gfx::new()?;
    let res = Res::new(&gfx)?;
    let host = Host::new(hwnd, &gfx, (rc.right - rc.left).max(1), (rc.bottom - rc.top).max(1))?;
    let mica = enable_backdrop(hwnd);
    let mut sh = Shared::new(hwnd);
    let view = make_view(what, &mut sh);
    let panel = Panel {
        hwnd,
        gfx,
        res,
        host,
        scale,
        mica,
        kit: Kit::new(hwnd),
        input: Input::default(),
        tracking: false,
        cursor: Cursor::Arrow,
        frame_posted: false,
        sh,
        view,
        was_recording: false,
    };
    PANEL.with(|p| *p.borrow_mut() = Some(Box::new(panel)));
    with_panel(|p| p.frame());
    unsafe {
        let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
        let _ = SetForegroundWindow(hwnd);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    PANEL.with(|p| drop(p.borrow_mut().take()));
    Ok(())
}

fn make_view(what: Open, sh: &mut Shared) -> View {
    match what {
        Open::Settings(section) => View::Settings(settings::Settings::new(section)),
        Open::Setup(kind) => View::Setup(wizard::Wizard::new(kind, sh)),
    }
}

fn create_window() -> Result<HWND> {
    unsafe {
        let hinst = GetModuleHandleW(None)?;
        // MAKEINTRESOURCE(1): the app icon from dynamic-notch.rc
        #[allow(clippy::manual_dangling_ptr)]
        let icon = LoadIconW(Some(hinst.into()), PCWSTR(1 as *const u16)).unwrap_or_default();
        let wc = WNDCLASSEXW {
            cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: hinst.into(),
            hIcon: icon,
            hIconSm: icon,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&wc);
        // centre on the monitor under the cursor, sized for its DPI
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(mon, &mut mi);
        let wa = mi.rcWork;
        let mut dpi_x = 96u32;
        let mut dpi_y = 96u32;
        let _ = windows::Win32::UI::HiDpi::GetDpiForMonitor(
            mon,
            windows::Win32::UI::HiDpi::MDT_EFFECTIVE_DPI,
            &mut dpi_x,
            &mut dpi_y,
        );
        let s = dpi_x as f32 / 96.0;
        let w = ((WIN_W * s) as i32).min(wa.right - wa.left);
        let h = ((WIN_H * s) as i32).min(wa.bottom - wa.top);
        let x = wa.left + (wa.right - wa.left - w) / 2;
        let y = wa.top + (wa.bottom - wa.top - h) / 2;
        let hwnd = CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_APPWINDOW,
            CLASS,
            w!("Dynamic Notch Settings"),
            WS_OVERLAPPEDWINDOW,
            x,
            y,
            w,
            h,
            None,
            None,
            Some(hinst.into()),
            None,
        )?;
        let dark = BOOL(1);
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, &dark as *const _ as _, 4);
        Ok(hwnd)
    }
}

/// Mica behind the window on Windows 11 22H2+; false where unsupported (we
/// then paint an opaque background).
fn enable_backdrop(hwnd: HWND) -> bool {
    unsafe {
        let kind = DWMSBT_MAINWINDOW;
        let ok = DwmSetWindowAttribute(
            hwnd,
            DWMWA_SYSTEMBACKDROP_TYPE,
            &kind as *const _ as _,
            std::mem::size_of_val(&kind) as u32,
        )
        .is_ok();
        if ok {
            let m = MARGINS { cxLeftWidth: -1, cxRightWidth: -1, cyTopHeight: -1, cyBottomHeight: -1 };
            let _ = DwmExtendFrameIntoClientArea(hwnd, &m);
        }
        ok
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(|| handle(hwnd, msg, wp, lp)) {
        Ok(Some(r)) => r,
        Ok(None) => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
        Err(_) => {
            log!("settings window: recovered from panic in message {msg:#x}");
            unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
        }
    }
}

fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_GETMINMAXINFO => {
            let s = unsafe { GetDpiForWindow(hwnd) }.max(96) as f32 / 96.0;
            let mmi = unsafe { &mut *(lp.0 as *mut MINMAXINFO) };
            mmi.ptMinTrackSize = POINT { x: (MIN_W * s) as i32, y: (MIN_H * s) as i32 };
            Some(LRESULT(0))
        }
        WM_DPICHANGED => {
            let r = unsafe { &*(lp.0 as *const RECT) };
            with_panel(|p| p.scale = (wp.0 & 0xFFFF) as f32 / 96.0);
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            Some(LRESULT(0))
        }
        WM_SIZE => {
            let w = (lp.0 & 0xFFFF) as i32;
            let h = ((lp.0 >> 16) & 0xFFFF) as i32;
            if w > 0 && h > 0 {
                with_panel(|p| {
                    let _ = p.host.resize(w, h);
                    p.frame();
                });
            }
            Some(LRESULT(0))
        }
        WM_PAINT => {
            let mut ps = windows::Win32::Graphics::Gdi::PAINTSTRUCT::default();
            unsafe {
                windows::Win32::Graphics::Gdi::BeginPaint(hwnd, &mut ps);
                let _ = windows::Win32::Graphics::Gdi::EndPaint(hwnd, &ps);
            }
            with_panel(|p| p.request_frame());
            Some(LRESULT(0))
        }
        WM_SETCURSOR if (lp.0 & 0xFFFF) as u32 == HTCLIENT => {
            let c = with_panel(|p| p.cursor).unwrap_or(Cursor::Arrow);
            let id = match c {
                Cursor::Arrow => IDC_ARROW,
                Cursor::Hand => IDC_HAND,
                Cursor::IBeam => IDC_IBEAM,
                Cursor::Grab => IDC_SIZEALL,
            };
            unsafe {
                if let Ok(cur) = LoadCursorW(None, id) {
                    SetCursor(Some(cur));
                }
            }
            Some(LRESULT(1))
        }
        WM_MOUSEMOVE => {
            with_panel(|p| {
                let pt = p.logical(lp);
                p.input.mouse = Some(pt);
                if !p.tracking {
                    let mut t = TRACKMOUSEEVENT {
                        cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE,
                        hwndTrack: p.hwnd,
                        dwHoverTime: 0,
                    };
                    unsafe {
                        let _ = TrackMouseEvent(&mut t);
                    }
                    p.tracking = true;
                }
                p.request_frame();
            });
            Some(LRESULT(0))
        }
        0x02A3 /* WM_MOUSELEAVE */ => {
            with_panel(|p| {
                p.tracking = false;
                if !p.input.down {
                    p.input.mouse = None;
                }
                p.request_frame();
            });
            Some(LRESULT(0))
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            with_panel(|p| {
                let pt = p.logical(lp);
                p.input.mouse = Some(pt);
                p.input.down = true;
                p.input.pressed = Some(pt);
                p.input.double = msg == WM_LBUTTONDBLCLK;
                unsafe {
                    SetCapture(hwnd);
                }
                p.frame();
            });
            Some(LRESULT(0))
        }
        WM_LBUTTONUP => {
            with_panel(|p| {
                let pt = p.logical(lp);
                p.input.down = false;
                p.input.released = Some(pt);
                unsafe {
                    let _ = ReleaseCapture();
                }
                p.frame();
            });
            Some(LRESULT(0))
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as u16 as i16;
            with_panel(|p| {
                p.input.wheel += delta as f32 / 120.0;
                p.request_frame();
            });
            Some(LRESULT(0))
        }
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            let handled = with_panel(|p| {
                let k = KeyPress {
                    vk: wp.0 as u16,
                    ctrl: key_down(VK_CONTROL.0),
                    shift: key_down(VK_SHIFT.0),
                    alt: key_down(VK_MENU.0),
                    win: key_down(VK_LWIN.0) || key_down(VK_RWIN.0),
                };
                let recording = p.kit.recording.is_some();
                p.input.keys.push(k);
                p.frame();
                // keep Alt/F10 away from the (absent) menu while recording
                recording || msg == WM_KEYDOWN
            })
            .unwrap_or(false);
            if handled {
                Some(LRESULT(0))
            } else {
                None
            }
        }
        WM_SYSCHAR => {
            let recording = with_panel(|p| p.kit.recording.is_some()).unwrap_or(false);
            if recording {
                Some(LRESULT(0))
            } else {
                None
            }
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wp.0 as u32) {
                with_panel(|p| {
                    p.input.chars.push(c);
                    p.request_frame();
                });
            }
            Some(LRESULT(0))
        }
        WM_ACTIVATE => {
            if (wp.0 & 0xFFFF) as u32 != WA_INACTIVE {
                // pick up edits made to config.toml in an editor meanwhile
                with_panel(|p| {
                    p.sh.reload();
                    p.request_frame();
                });
            } else {
                // never leave the notch's shortcuts paused behind our back
                with_panel(|p| {
                    if p.kit.recording.take().is_some() {
                        p.frame();
                    }
                    p.kit.close_popup();
                });
            }
            None
        }
        WM_PANEL_PICK => {
            if let Some(path) = sections::pick_folder(hwnd) {
                with_panel(|p| {
                    sections::add_folder(&mut p.sh, &path);
                    p.request_frame();
                });
            }
            Some(LRESULT(0))
        }
        WM_TIMER => {
            with_panel(|p| p.frame());
            Some(LRESULT(0))
        }
        WM_PANEL_FRAME => {
            with_panel(|p| {
                p.frame_posted = false;
                p.frame();
            });
            Some(LRESULT(0))
        }
        WM_PANEL_WAKE => {
            with_panel(|p| p.frame());
            Some(LRESULT(0))
        }
        WM_PANEL_OPEN => {
            if let Some(what) = take_pending() {
                with_panel(|p| p.switch(what));
            }
            unsafe {
                if IsIconic(hwnd).as_bool() {
                    let _ = ShowWindow(hwnd, SW_RESTORE);
                }
                let _ = SetForegroundWindow(hwnd);
            }
            Some(LRESULT(0))
        }
        WM_CLOSE => {
            with_panel(|p| p.on_close());
            unsafe {
                let _ = DestroyWindow(hwnd);
            }
            Some(LRESULT(0))
        }
        WM_DESTROY => {
            PANEL_HWND.store(0, Ordering::Release);
            unsafe { PostQuitMessage(0) };
            Some(LRESULT(0))
        }
        _ => None,
    }
}

fn key_down(vk: u16) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

impl Panel {
    fn logical(&self, lp: LPARAM) -> (f32, f32) {
        let x = (lp.0 & 0xFFFF) as u16 as i16 as f32;
        let y = ((lp.0 >> 16) & 0xFFFF) as u16 as i16 as f32;
        (x / self.scale, y / self.scale)
    }

    fn request_frame(&mut self) {
        if !self.frame_posted {
            self.frame_posted = true;
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_PANEL_FRAME, WPARAM(0), LPARAM(0));
            }
        }
    }

    fn switch(&mut self, what: Open) {
        match (&mut self.view, what) {
            (View::Settings(s), Open::Settings(section)) => s.goto(section, &mut self.kit),
            (View::Setup(_), Open::Setup(_)) => {}
            (View::Setup(w), Open::Settings(section)) => {
                w.leave();
                self.view = View::Settings(settings::Settings::new(section));
            }
            (View::Settings(_), what) => self.view = make_view(what, &mut self.sh),
        }
        self.kit.set_focus(None);
        self.kit.close_popup();
        self.request_frame();
    }

    fn on_close(&mut self) {
        if let View::Setup(w) = &mut self.view {
            w.leave();
        }
        if self.was_recording {
            shared::pause_hotkeys(false);
            self.was_recording = false;
        }
        self.sh.shutdown();
    }

    fn frame(&mut self) {
        let (w, h) = self.host.size;
        let size = Rect::new(0.0, 0.0, w as f32 / self.scale, h as f32 / self.scale);
        let (dc, _) = match self.host.begin_draw() {
            Ok(v) => v,
            Err(e) => {
                log!("settings: BeginDraw failed: {e}");
                if self.gfx.recreate_devices().is_ok() {
                    let _ = self.host.set_rendering_device(&self.gfx);
                    if let Ok(r) = Res::new(&self.gfx) {
                        self.res = r;
                    }
                }
                return;
            }
        };
        let input = std::mem::take(&mut self.input);
        // keep the held state and position for the next frame
        self.input.mouse = input.mouse;
        self.input.down = input.down;
        let mut nav: Option<Open> = None;
        let mut close = false;
        let cursor;
        {
            let mut p = Painter::new(dc, &self.gfx, &mut self.res, self.scale, 0.0, 0.0);
            p.clear();
            if !self.mica {
                p.fill_rect(size, kit::col::BG);
            } else {
                p.fill_rect(size, Color::black(0.25));
            }
            let mut cx = Ctx::new(&mut p, &mut self.kit, &input, size);
            self.sh.poll();
            match &mut self.view {
                View::Settings(s) => s.draw(&mut cx, size, &mut self.sh),
                View::Setup(wz) => {
                    if let Some(next) = wz.draw(&mut cx, size, &mut self.sh) {
                        match next {
                            wizard::Exit::Close => close = true,
                            wizard::Exit::Settings => nav = Some(Open::Settings(None)),
                        }
                    }
                }
            }
            cx.finish();
            cursor = cx.cursor;
        }
        if let Err(e) = self.host.end_draw() {
            log!("settings: EndDraw failed: {e}");
        }
        self.res.end_frame();
        self.cursor = cursor;

        // global shortcuts must not swallow the keys being recorded
        let recording = self.kit.recording.is_some();
        if recording != self.was_recording {
            shared::pause_hotkeys(recording);
            self.was_recording = recording;
        }
        let animating = self.kit.animating || self.sh.busy();
        unsafe {
            if animating {
                SetTimer(Some(self.hwnd), TIMER_ANIM, 16, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_ANIM);
            }
            if self.kit.focus.is_some() || recording {
                SetTimer(Some(self.hwnd), TIMER_BLINK, 265, None);
            } else {
                let _ = KillTimer(Some(self.hwnd), TIMER_BLINK);
            }
        }
        if let Some(what) = nav {
            self.switch(what);
        }
        if close {
            unsafe {
                let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
            }
        }
        let _ = Duration::ZERO;
    }
}
