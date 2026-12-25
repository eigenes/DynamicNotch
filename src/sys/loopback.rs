//! Loudness of what the speakers are playing, in four frequency bands, for
//! the visualizer.
//!
//! A WASAPI loopback stream on the default output device: it hears exactly
//! what Windows mixes for the speakers, without a microphone and without the
//! privacy indicator. The thread only exists while the bars are on screen
//! and music plays (`Meter::start` / `stop`), reads about 60 times a second,
//! runs one 1024-point FFT per read and posts `WM_APP_LEVELS` to the UI
//! thread (at most one message in flight). When nothing is rendered, Windows
//! sends no packets at all, so the bars fall back to rest on their own.

use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use windows::core::GUID;
use windows::Win32::Foundation::{LPARAM, WPARAM};
use windows::Win32::Media::Audio::{
    eConsole, eRender, IAudioCaptureClient, IAudioClient, IMMDevice, IMMDeviceEnumerator, MMDeviceEnumerator,
    AUDCLNT_BUFFERFLAGS_SILENT, AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, WAVEFORMATEX,
    WAVEFORMATEXTENSIBLE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_ALL, COINIT_MULTITHREADED,
};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use crate::util::SendHwnd;
use crate::window::WM_APP_LEVELS;

pub const BANDS: usize = 4;
const N: usize = 1024;
/// Band edges in Hz: bass, low mids, mids, highs.
const EDGES: [f32; BANDS + 1] = [40.0, 160.0, 640.0, 2_500.0, 10_000.0];
const TICK: Duration = Duration::from_millis(16);
/// How often the default output device is checked (headphones plugged in).
const DEVICE_CHECK: Duration = Duration::from_secs(1);
/// A stream that ran this long worked: an error after it is a new problem
/// (e.g. the device's format was changed), not another failed attempt.
const WORKED: Duration = Duration::from_secs(5);

const WAVE_FORMAT_IEEE_FLOAT: u16 = 3;
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;
const SUBTYPE_FLOAT: GUID = GUID::from_u128(0x00000003_0000_0010_8000_00aa00389b71);

struct Shared {
    stop: AtomicBool,
    /// A `WM_APP_LEVELS` is posted and not yet read.
    pending: AtomicBool,
    /// Loopback could not be opened: the UI keeps the canned animation.
    failed: AtomicBool,
    levels: [AtomicU32; BANDS],
}

/// One capture thread at a time; `start`/`stop` are cheap to call every frame.
pub struct Meter {
    hwnd: SendHwnd,
    current: Option<Arc<Shared>>,
}

impl Meter {
    pub fn new(hwnd: SendHwnd) -> Self {
        Self { hwnd, current: None }
    }

    pub fn running(&self) -> bool {
        self.current.is_some()
    }

    pub fn start(&mut self) {
        if self.current.is_some() {
            return;
        }
        let shared = Arc::new(Shared {
            stop: AtomicBool::new(false),
            pending: AtomicBool::new(false),
            failed: AtomicBool::new(false),
            levels: Default::default(),
        });
        let (s2, hwnd) = (shared.clone(), self.hwnd);
        if std::thread::Builder::new().name("loopback".into()).spawn(move || run(s2, hwnd)).is_ok() {
            self.current = Some(shared);
        }
    }

    /// The thread notices within one tick and exits on its own.
    pub fn stop(&mut self) {
        if let Some(s) = self.current.take() {
            s.stop.store(true, Ordering::Release);
        }
    }

    /// Latest levels (0..1), or `None` when loopback is unavailable.
    /// Called on `WM_APP_LEVELS`.
    pub fn take(&self) -> Option<[f32; BANDS]> {
        let s = self.current.as_ref()?;
        s.pending.store(false, Ordering::Release);
        if s.failed.load(Ordering::Acquire) {
            return None;
        }
        Some(std::array::from_fn(|i| f32::from_bits(s.levels[i].load(Ordering::Relaxed))))
    }

    pub fn failed(&self) -> bool {
        self.current.as_ref().is_some_and(|s| s.failed.load(Ordering::Acquire))
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.stop();
    }
}

fn post(shared: &Shared, hwnd: SendHwnd) {
    if !shared.pending.swap(true, Ordering::AcqRel) {
        unsafe {
            if PostMessageW(Some(hwnd.hwnd()), WM_APP_LEVELS, WPARAM(0), LPARAM(0)).is_err() {
                shared.pending.store(false, Ordering::Release);
            }
        }
    }
}

fn run(shared: Arc<Shared>, hwnd: SendHwnd) {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
    let mut an = Analyzer::new(48_000);
    let mut failures = 0u32;
    while !shared.stop.load(Ordering::Acquire) {
        let t0 = Instant::now();
        match unsafe { stream(&shared, hwnd, &mut an) } {
            Ok(()) => failures = 0,
            Err(e) => {
                failures = if t0.elapsed() >= WORKED { 1 } else { failures + 1 };
                crate::log!("loopback: {e}");
                if failures >= 3 {
                    shared.failed.store(true, Ordering::Release);
                    post(&shared, hwnd);
                    break;
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        }
    }
    unsafe { CoUninitialize() };
}

/// Capture from the current default device until asked to stop (`Ok`) or the
/// default device changes (`Ok`, the caller reopens) or something fails.
unsafe fn stream(shared: &Shared, hwnd: SendHwnd, an: &mut Analyzer) -> Result<(), String> {
    fn e(what: &'static str) -> impl Fn(windows::core::Error) -> String {
        move |err| format!("{what}: {err}")
    }
    let enumerator: IMMDeviceEnumerator =
        CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(e("enumerator"))?;
    let device = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).map_err(e("no output device"))?;
    let id = device_id(&device);
    let client: IAudioClient = device.Activate(CLSCTX_ALL, None).map_err(e("activate"))?;
    let fmt_ptr = client.GetMixFormat().map_err(e("mix format"))?;
    let fmt = Format::read(fmt_ptr);
    let init = client.Initialize(AUDCLNT_SHAREMODE_SHARED, AUDCLNT_STREAMFLAGS_LOOPBACK, 1_000_000, 0, fmt_ptr, None);
    CoTaskMemFree(Some(fmt_ptr as *const _));
    init.map_err(e("initialize"))?;
    let fmt = fmt.ok_or("unsupported mix format")?;
    an.set_rate(fmt.rate);
    let cap: IAudioCaptureClient = client.GetService().map_err(e("capture client"))?;
    client.Start().map_err(e("start"))?;

    let mut last_check = Instant::now();
    let mut was_rest = false;
    let result = loop {
        if shared.stop.load(Ordering::Acquire) {
            break Ok(());
        }
        std::thread::sleep(TICK);
        let mut fresh = 0usize;
        loop {
            let n = match cap.GetNextPacketSize() {
                Ok(n) => n,
                Err(err) => return Err(format!("packet: {err}")), // device gone: reopen
            };
            if n == 0 {
                break;
            }
            let mut data: *mut u8 = std::ptr::null_mut();
            let (mut frames, mut flags) = (0u32, 0u32);
            if let Err(err) = cap.GetBuffer(&mut data, &mut frames, &mut flags, None, None) {
                return Err(format!("buffer: {err}"));
            }
            let silent = flags & AUDCLNT_BUFFERFLAGS_SILENT.0 as u32 != 0 || data.is_null();
            let bytes = frames as usize * fmt.block;
            let slice = if silent { &[][..] } else { std::slice::from_raw_parts(data, bytes) };
            an.push(&fmt, slice, frames as usize);
            fresh += frames as usize;
            let _ = cap.ReleaseBuffer(frames);
        }
        let levels = an.update(fresh > 0);
        // at rest (paused, silent track): one last update, then quiet
        let rest = levels.iter().all(|&v| v == 0.0);
        if !(rest && was_rest) {
            for (slot, v) in shared.levels.iter().zip(levels) {
                slot.store(v.to_bits(), Ordering::Relaxed);
            }
            post(shared, hwnd);
        }
        was_rest = rest;
        if last_check.elapsed() >= DEVICE_CHECK {
            last_check = Instant::now();
            let now = enumerator.GetDefaultAudioEndpoint(eRender, eConsole).ok().map(|d| device_id(&d));
            if now != Some(id.clone()) {
                break Ok(()); // default device changed: reopen on the new one
            }
        }
    };
    let _ = client.Stop();
    result
}

unsafe fn device_id(d: &IMMDevice) -> String {
    match d.GetId() {
        Ok(p) => {
            let s = p.to_string().unwrap_or_default();
            CoTaskMemFree(Some(p.0 as *const _));
            s
        }
        Err(_) => String::new(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Sample {
    F32,
    I16,
    I24,
    I32,
}

#[derive(Clone, Copy, Debug)]
struct Format {
    rate: u32,
    channels: usize,
    block: usize,
    sample: Sample,
}

impl Format {
    unsafe fn read(p: *const WAVEFORMATEX) -> Option<Self> {
        if p.is_null() {
            return None;
        }
        let w = std::ptr::read_unaligned(p);
        let float = match w.wFormatTag {
            WAVE_FORMAT_IEEE_FLOAT => true,
            WAVE_FORMAT_EXTENSIBLE if w.cbSize >= 22 => {
                let x = std::ptr::read_unaligned(p as *const WAVEFORMATEXTENSIBLE);
                let sub = x.SubFormat;
                sub == SUBTYPE_FLOAT
            }
            _ => false,
        };
        Self::from_parts(w.nSamplesPerSec, w.nChannels, w.nBlockAlign, w.wBitsPerSample, float)
    }

    fn from_parts(rate: u32, channels: u16, block: u16, bits: u16, float: bool) -> Option<Self> {
        let sample = match (float, bits) {
            (true, 32) => Sample::F32,
            (false, 16) => Sample::I16,
            (false, 24) => Sample::I24,
            (false, 32) => Sample::I32,
            _ => return None,
        };
        let (channels, block) = (channels as usize, block as usize);
        let width = bits as usize / 8;
        if rate == 0 || channels == 0 || block < channels * width {
            return None;
        }
        Some(Self { rate, channels, block, sample })
    }

    /// Mono value of frame `f` (average of all channels), -1..1.
    fn mono(&self, data: &[u8], f: usize) -> f32 {
        let base = f * self.block;
        let mut sum = 0.0;
        for c in 0..self.channels {
            sum += match self.sample {
                Sample::F32 => {
                    let o = base + c * 4;
                    f32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]])
                }
                Sample::I16 => {
                    let o = base + c * 2;
                    i16::from_le_bytes([data[o], data[o + 1]]) as f32 / 32768.0
                }
                Sample::I24 => {
                    let o = base + c * 3;
                    (i32::from_le_bytes([0, data[o], data[o + 1], data[o + 2]]) >> 8) as f32 / 8_388_608.0
                }
                Sample::I32 => {
                    let o = base + c * 4;
                    i32::from_le_bytes([data[o], data[o + 1], data[o + 2], data[o + 3]]) as f32 / 2_147_483_648.0
                }
            };
        }
        sum / self.channels as f32
    }
}

/// Ring buffer of mono samples → smoothed, auto-gained band levels.
struct Analyzer {
    rate: u32,
    ring: Vec<f32>,
    pos: usize,
    window: Vec<f32>,
    bins: [(usize, usize); BANDS],
    /// Loudest band level recently heard (dB), falls slowly: automatic gain,
    /// so quiet tracks and low volume still move the bars.
    reference: f32,
    /// The same per band, so treble moves even under heavy bass; never more
    /// than `BAND_SPREAD_DB` below `reference`, so a near-empty band stays low.
    band_ref: [f32; BANDS],
    out: [f32; BANDS],
}

/// Dynamic range shown by the bars below the reference level.
const RANGE_DB: f32 = 30.0;
const BAND_SPREAD_DB: f32 = 18.0;
/// Quietest reference: below this the bars stop amplifying.
const MIN_REF_DB: f32 = -60.0;
/// Reference fall per tick (~5 dB/s).
const REF_DECAY_DB: f32 = 0.08;

impl Analyzer {
    fn new(rate: u32) -> Self {
        let window = (0..N).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / (N - 1) as f32).cos()).collect();
        let mut a = Self {
            rate: 0,
            ring: vec![0.0; N],
            pos: 0,
            window,
            bins: [(1, 2); BANDS],
            reference: MIN_REF_DB,
            band_ref: [MIN_REF_DB; BANDS],
            out: [0.0; BANDS],
        };
        a.set_rate(rate);
        a
    }

    fn set_rate(&mut self, rate: u32) {
        if rate == self.rate {
            return;
        }
        self.rate = rate;
        let hz_per_bin = rate as f32 / N as f32;
        let bin = |hz: f32| ((hz / hz_per_bin).round() as usize).clamp(1, N / 2);
        for b in 0..BANDS {
            let lo = bin(EDGES[b]);
            self.bins[b] = (lo, bin(EDGES[b + 1]).max(lo + 1));
        }
    }

    /// Append `frames` frames (`data` empty = silence).
    fn push(&mut self, fmt: &Format, data: &[u8], frames: usize) {
        for f in 0..frames {
            let v = if data.is_empty() { 0.0 } else { fmt.mono(data, f) };
            self.ring[self.pos] = v;
            self.pos = (self.pos + 1) % N;
        }
    }

    /// New smoothed levels. Without fresh audio the bars sink to rest.
    fn update(&mut self, fresh: bool) -> [f32; BANDS] {
        let target = if fresh { self.measure() } else { [0.0; BANDS] };
        for (o, t) in self.out.iter_mut().zip(target) {
            // fast attack, slower release
            let k = if t > *o { 0.65 } else { 0.22 };
            *o += (t - *o) * k;
            if *o < 0.002 {
                *o = 0.0;
            }
        }
        self.out
    }

    fn measure(&mut self) -> [f32; BANDS] {
        let mut re = [0.0f32; N];
        let mut im = [0.0f32; N];
        for (i, r) in re.iter_mut().enumerate() {
            *r = self.ring[(self.pos + i) % N] * self.window[i];
        }
        fft(&mut re, &mut im);
        let mut db = [-120.0f32; BANDS];
        for (b, &(lo, hi)) in self.bins.iter().enumerate() {
            let p: f32 = (lo..hi).map(|k| re[k] * re[k] + im[k] * im[k]).sum::<f32>() / (hi - lo) as f32;
            // normalise so a full-scale sine is ~0 dB
            let amp = p.sqrt() / (N as f32 / 4.0);
            db[b] = 20.0 * amp.max(1e-7).log10();
        }
        let loudest = db.iter().copied().fold(f32::MIN, f32::max);
        self.reference = loudest.max(self.reference - REF_DECAY_DB).max(MIN_REF_DB);
        if loudest < -75.0 {
            return [0.0; BANDS]; // digital near-silence
        }
        let floor = self.reference - BAND_SPREAD_DB;
        std::array::from_fn(|b| {
            let r = db[b].max(self.band_ref[b] - REF_DECAY_DB).max(floor);
            self.band_ref[b] = r;
            ((db[b] - (r - RANGE_DB)) / RANGE_DB).clamp(0.0, 1.0)
        })
    }
}

/// In-place iterative radix-2 FFT; `re.len()` must be a power of two.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let (wr, wi) = (ang.cos(), ang.sin());
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let tr = re[b] * cr - im[b] * ci;
                let ti = re[b] * ci + im[b] * cr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wr - ci * wi;
                ci = cr * wi + ci * wr;
                cr = ncr;
            }
        }
        len <<= 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine_bytes(fmt: &Format, hz: f32, amp: f32, frames: usize) -> Vec<u8> {
        let mut out = Vec::new();
        for f in 0..frames {
            let v = amp * (2.0 * PI * hz * f as f32 / fmt.rate as f32).sin();
            for _ in 0..fmt.channels {
                out.extend(v.to_le_bytes());
            }
        }
        out
    }

    #[test]
    fn fft_finds_the_tone() {
        let mut re: Vec<f32> = (0..64).map(|i| (2.0 * PI * 5.0 * i as f32 / 64.0).cos()).collect();
        let mut im = vec![0.0; 64];
        fft(&mut re, &mut im);
        let mags: Vec<f32> = (0..32).map(|k| (re[k] * re[k] + im[k] * im[k]).sqrt()).collect();
        let peak = mags.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1)).unwrap().0;
        assert_eq!(peak, 5);
        assert!((mags[5] - 32.0).abs() < 1e-3);
    }

    #[test]
    fn formats() {
        let f = Format::from_parts(48_000, 2, 8, 32, true).unwrap();
        assert_eq!(f.sample, Sample::F32);
        let data: Vec<u8> = [0.5f32, -0.25].iter().flat_map(|v| v.to_le_bytes()).collect();
        assert!((f.mono(&data, 0) - 0.125).abs() < 1e-6);

        let f = Format::from_parts(44_100, 1, 2, 16, false).unwrap();
        assert!((f.mono(&i16::MIN.to_le_bytes(), 0) + 1.0).abs() < 1e-6);

        let f = Format::from_parts(48_000, 1, 3, 24, false).unwrap();
        assert!((f.mono(&[0x00, 0x00, 0x40], 0) - 0.5).abs() < 1e-6);
        assert!((f.mono(&[0x00, 0x00, 0xC0], 0) + 0.5).abs() < 1e-6);

        assert!(Format::from_parts(48_000, 2, 8, 64, true).is_none());
        assert!(Format::from_parts(48_000, 2, 2, 16, false).is_none(), "block too small");
    }

    #[test]
    fn bass_tone_lights_the_bass_bar() {
        let fmt = Format::from_parts(48_000, 2, 8, 32, true).unwrap();
        let mut an = Analyzer::new(48_000);
        let bytes = sine_bytes(&fmt, 90.0, 0.3, N);
        let mut levels = [0.0; BANDS];
        for _ in 0..20 {
            an.push(&fmt, &bytes, N);
            levels = an.update(true);
        }
        assert!(levels[0] > 0.9, "{levels:?}");
        assert!(levels[2] < 0.3 && levels[3] < 0.3, "{levels:?}");

        // treble tone moves the highs instead
        let bytes = sine_bytes(&fmt, 5_000.0, 0.3, N);
        for _ in 0..30 {
            an.push(&fmt, &bytes, N);
            levels = an.update(true);
        }
        assert!(levels[3] > 0.9 && levels[0] < 0.3, "{levels:?}");
    }

    #[test]
    fn quiet_music_is_gained_up_and_silence_rests() {
        let fmt = Format::from_parts(48_000, 1, 4, 32, true).unwrap();
        let mut an = Analyzer::new(48_000);
        let bytes = sine_bytes(&fmt, 300.0, 0.01, N); // -40 dBFS
        let mut levels = [0.0; BANDS];
        for _ in 0..20 {
            an.push(&fmt, &bytes, N);
            levels = an.update(true);
        }
        assert!(levels[1] > 0.9, "{levels:?}");
        for _ in 0..40 {
            levels = an.update(false); // no packets: nothing is playing
        }
        assert_eq!(levels, [0.0; BANDS]);
    }
}

/// Opt-in check against the real output device: play some audio, then
/// `cargo test loopback_live -- --ignored --nocapture`.
#[cfg(test)]
mod live {
    use super::*;

    #[test]
    #[ignore]
    fn loopback_live() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let shared = Shared {
            stop: AtomicBool::new(false),
            pending: AtomicBool::new(true), // never post: there is no window
            failed: AtomicBool::new(false),
            levels: Default::default(),
        };
        let mut an = Analyzer::new(48_000);
        let mut peak = [0.0f32; BANDS];
        std::thread::scope(|s| {
            s.spawn(|| {
                std::thread::sleep(Duration::from_secs(2));
                shared.stop.store(true, Ordering::Release);
            });
            s.spawn(|| {
                while !shared.stop.load(Ordering::Acquire) {
                    for (p, l) in peak.iter_mut().zip(&shared.levels) {
                        *p = p.max(f32::from_bits(l.load(Ordering::Relaxed)));
                    }
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
            let r = unsafe { stream(&shared, SendHwnd(0), &mut an) };
            println!("stream result: {r:?}");
        });
        println!("peak levels: {peak:?}");
    }
}
