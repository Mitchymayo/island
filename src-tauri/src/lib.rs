//! Notch island prototype. The Rust side owns the window (placement over the notch,
//! click-through, hover detection) and the system stats; the web side draws the panel.

use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sysinfo::System;
use tauri::{Emitter, Manager};

mod actions;
mod answers;
mod ask;
mod calendar;
mod dev;
mod downloads;
mod everyday;
mod extras;
mod features;
mod filing;
mod links;
mod macs;
mod media;
mod mic;
mod native;
mod storage;
mod agency;

/// What stands beside the closed notch. Several can be on at once.
pub mod side {
    pub const TIMER: u8 = 1;
    pub const CALL: u8 = 2;
    pub const AWAKE: u8 = 4;
    pub const AGENT: u8 = 8;
    pub const FACE: u8 = 16;
}

/// Short messages and the "needs you" mark that other threads ask the notch to show.
pub struct Signals {
    /// Text, an optional 0 to 1 level drawn as a bar, and when it ends.
    peek: Mutex<Option<(String, Option<f32>, Instant)>>,
    /// Lines with a button, shown one at a time under the closed notch.
    pub asks: Mutex<ask::Asks>,
    /// The track is playing and "song by the notch" is on.
    music: AtomicBool,
    /// Extra height the open panel asked for, so a long list fits without scrolling.
    extra: std::sync::atomic::AtomicU32,
    attention: AtomicBool,
    /// A browser download is running; the closed notch shows its progress.
    pub downloading: AtomicBool,
    /// Held open by the keyboard shortcut, a focused text field or the prompter.
    pinned: AtomicBool,
    /// Draw a small notch on a screen that has none.
    drawn: AtomicBool,
    /// It is on the screen right now.
    drawn_now: AtomicBool,
    /// Set to close the panel at once, wherever the pointer is.
    shut: AtomicBool,
    /// What to show beside the closed notch: the bits in `side`.
    side: AtomicU8,
    /// The words being sung. Any other line goes first.
    lyric: Mutex<Option<String>>,
    /// Choices about how the notch behaves.
    hide_full: AtomicBool,
    click_only: AtomicBool,
    /// How long the panel stays after the pointer leaves, in milliseconds.
    close_ms: std::sync::atomic::AtomicU32,
    /// Held open by a deep press (Force Touch) on the top of the panel.
    held: AtomicBool,
}

impl Signals {
    pub fn set_held(&self, on: bool) {
        self.held.store(on, Ordering::Relaxed);
    }
    /// How much taller than usual the open panel should be, in points.
    pub fn set_extra(&self, px: f64) {
        self.extra.store(px.clamp(0.0, MAX_EXTRA).round() as u32, Ordering::Relaxed);
    }
    pub fn set_pinned(&self, on: bool) {
        self.pinned.store(on, Ordering::Relaxed);
    }
    pub fn set_side(&self, bit: u8, on: bool) {
        if on { self.side.fetch_or(bit, Ordering::Relaxed) } else { self.side.fetch_and(!bit, Ordering::Relaxed) };
    }
    pub fn set_lyric(&self, text: Option<String>) {
        *self.lyric.lock().unwrap() = text;
    }
    pub fn set_feel(&self, p: &features::PrefsData) {
        self.hide_full.store(p.hide_full, Ordering::Relaxed);
        self.click_only.store(p.click_only, Ordering::Relaxed);
        self.drawn.store(p.drawn, Ordering::Relaxed);
    }
    /// The same line with a small bar beside it.
    pub fn peek_bar(&self, text: impl Into<String>, level: f32) {
        *self.peek.lock().unwrap() = Some((text.into(), Some(level.clamp(0.0, 1.0)), Instant::now() + Duration::from_millis(4500)));
    }
    pub fn peek_for(&self, text: impl Into<String>, ms: u64) {
        *self.peek.lock().unwrap() = Some((text.into(), None, Instant::now() + Duration::from_millis(ms)));
    }
    /// Shows one line under the notch for a few seconds.
    pub fn peek(&self, text: impl Into<String>) {
        *self.peek.lock().unwrap() = Some((text.into(), None, Instant::now() + Duration::from_millis(4500)));
    }
    /// Shows one line with a button under the notch.
    pub fn ask(&self, ask: ask::Ask) {
        self.asks.lock().unwrap().add(ask, false);
    }
    pub fn set_music(&self, on: bool) {
        self.music.store(on, Ordering::Relaxed);
    }
    pub fn set_attention(&self, on: bool) {
        self.attention.store(on, Ordering::Relaxed);
    }
}

/// Size of the one-line strip, notch included.
fn peek_size(notch: (f64, f64)) -> (f64, f64) {
    ((notch.0 + 110.0).max(300.0), notch.1 + 30.0)
}

/// Size of the strip with a button, notch included.
fn ask_size(notch: (f64, f64)) -> (f64, f64) {
    ((notch.0 + 250.0).clamp(400.0, PANEL_W), notch.1 + 38.0)
}

/// Room on each side of the closed notch for a short readout.
const WING: f64 = 64.0;

/// Whether anything sits beside the closed notch. A working Claude alone does not count: its ring
/// only joins something else that is there. The page draws these on black, never on glass.
fn beside((bits, music): (u8, bool)) -> bool {
    bits & !side::AGENT != 0 || music
}

/// The thread that watches the pointer and tells the glass where to go.
static HOVER: std::sync::OnceLock<thread::Thread> = std::sync::OnceLock::new();

/// Lets the open panel grow taller (up to MAX_EXTRA) when its content needs the room.
#[tauri::command]
fn set_panel_extra(px: f64, signals: tauri::State<'_, Arc<Signals>>) {
    signals.set_extra(px);
    if let Some(t) = HOVER.get() {
        t.unpark();
    }
}

/// True when the app was started to play the walkthrough (ISLAND_TOUR=1).
#[tauri::command]
fn tour_demo() -> bool {
    std::env::var_os("ISLAND_TOUR").is_some()
}

/// Keeps the panel open (or lets it close again) no matter where the pointer is.
#[tauri::command]
fn set_pinned(on: bool, signals: tauri::State<'_, Arc<Signals>>) {
    signals.set_pinned(on);
}

/// How long the panel stays open after the pointer leaves it.
#[tauri::command]
fn set_close_delay(ms: u32, signals: tauri::State<'_, Arc<Signals>>) {
    signals.close_ms.store(ms.clamp(100, 5000), Ordering::Relaxed);
}

/// A deep press on the top of the panel holds it open; another one lets it go.
#[tauri::command]
fn set_held(on: bool, signals: tauri::State<'_, Arc<Signals>>) {
    signals.set_held(on);
}

#[derive(Clone, serde::Serialize)]
struct Layout {
    notch_w: f64,
    notch_h: f64,
    peek_w: f64,
    ask_w: f64,
    wing: f64,
    drawn: bool,
}

/// The notch size, so the page can keep its content clear of it.
#[tauri::command]
fn layout(geom: tauri::State<'_, Arc<Mutex<Geom>>>, signals: tauri::State<'_, Arc<Signals>>) -> Layout {
    let g = *geom.lock().unwrap();
    Layout { notch_w: g.notch_w, notch_h: g.notch_h, peek_w: peek_size((g.notch_w, g.notch_h)).0, ask_w: ask_size((g.notch_w, g.notch_h)).0, wing: WING, drawn: signals.drawn_now.load(Ordering::Relaxed) }
}

const WIN_W: f64 = 460.0;
/// The tallest the panel may grow beyond its usual height.
const MAX_EXTRA: f64 = 400.0;
/// The window is always tall enough for the grown panel; the unused part is see-through.
const WIN_H: f64 = 300.0 + MAX_EXTRA;
const PANEL_W: f64 = 440.0;
const PANEL_H: f64 = 252.0;
/// The pointer must rest on the notch this long before the panel opens, so a pass across
/// the menu bar does not open it.
const OPEN_DWELL: Duration = Duration::from_millis(400);
/// The panel opens sooner than OPEN_DWELL once the pointer has come to rest on the notch
/// for this long. A pointer that is only passing through never rests.
const REST_DWELL: Duration = Duration::from_millis(140);
/// Slower than this, in points per second, counts as resting.
const REST_SPEED: f64 = 90.0;
/// Coming back onto the panel this soon after it started closing reopens it at once.
const REENTRY: Duration = Duration::from_millis(280);
/// The pointer must be away this long before the panel closes.
const CLOSE_DELAY_MS: u32 = 300;
/// Option-clicking the notch makes Island step aside for this long.
const ASIDE: Duration = Duration::from_secs(60);
/// Extra room around the notch that counts as "on the notch", and around the open panel
/// that still counts as "on the panel".
const TRIGGER_PAD: f64 = 5.0;
const KEEP_MARGIN: f64 = 20.0;
/// The closed window is taken off screen this long after the close animation starts, so
/// the web view can sleep.
const HIDE_AFTER: Duration = Duration::from_millis(450);

/// Where the notch is, in screen points with the origin at the bottom left (AppKit's way).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Geom {
    /// Centre of the notched screen, x.
    cx: f64,
    /// Top edge of the notched screen, y.
    top: f64,
    notch_w: f64,
    notch_h: f64,
    /// The screen has a notch of its own.
    real: bool,
}

/// Screen lookups and window placement. All calls must be made on the main thread.
#[cfg(target_os = "macos")]
mod screen {
    use super::{Geom, WIN_H, WIN_W};
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::{NSEdgeInsets, NSPoint, NSRect, NSSize};

    /// Finds the screen with a notch (the built-in display). Without one, as with the lid closed or
    /// on a desktop Mac, uses a notch-sized strip in the middle of the menu bar of the screen the
    /// pointer is on. `stay` keeps it on the screen it is on, if that screen is still there.
    pub unsafe fn geom(stay: Option<Geom>) -> Option<Geom> {
        unsafe {
            let cls = AnyClass::get(c"NSScreen")?;
            let screens: *mut AnyObject = msg_send![cls, screens];
            let n: usize = msg_send![screens, count];
            let (px, py) = pointer();
            let (mut fallback, mut here, mut kept) = (None, None, None);
            for i in 0..n {
                let s: *mut AnyObject = msg_send![screens, objectAtIndex: i];
                let f: NSRect = msg_send![s, frame];
                let insets: NSEdgeInsets = msg_send![s, safeAreaInsets];
                if insets.top > 0.0 {
                    let l: NSRect = msg_send![s, auxiliaryTopLeftArea];
                    let r: NSRect = msg_send![s, auxiliaryTopRightArea];
                    let w = f.size.width - l.size.width - r.size.width;
                    return Some(Geom {
                        cx: f.origin.x + f.size.width / 2.0,
                        top: f.origin.y + f.size.height,
                        notch_w: if w > 60.0 { w } else { 190.0 },
                        notch_h: insets.top,
                        real: true,
                    });
                }
                let v: NSRect = msg_send![s, visibleFrame];
                let bar = (f.origin.y + f.size.height) - (v.origin.y + v.size.height);
                let g = Geom {
                    cx: f.origin.x + f.size.width / 2.0,
                    top: f.origin.y + f.size.height,
                    notch_w: 190.0,
                    // As tall as the menu bar. A bar that hides itself gives no height to go by.
                    notch_h: if (20.0..=44.0).contains(&bar) { bar } else { 30.0 },
                    real: false,
                };
                fallback.get_or_insert(g);
                if (f.origin.x..f.origin.x + f.size.width).contains(&px) && (f.origin.y..=f.origin.y + f.size.height).contains(&py) {
                    here = Some(g);
                }
                if stay.is_some_and(|k| (k.cx - g.cx).abs() < 1.0 && (k.top - g.top).abs() < 1.0) {
                    kept = Some(g);
                }
            }
            kept.or(here).or(fallback)
        }
    }

    /// True while a window covers the whole screen Island is on, like a full-screen video.
    pub unsafe fn covered(g: &Geom) -> bool {
        unsafe {
            let Some(cls) = AnyClass::get(c"NSScreen") else { return false };
            let screens: *mut AnyObject = msg_send![cls, screens];
            let n: usize = msg_send![screens, count];
            let frames: Vec<NSRect> = (0..n)
                .map(|i| {
                    let s: *mut AnyObject = msg_send![screens, objectAtIndex: i];
                    msg_send![s, frame]
                })
                .collect();
            // Window lists count from the top left of the first screen.
            let (Some(first), Some(f)) = (frames.first(), frames.iter().find(|f| (f.origin.x + f.size.width / 2.0 - g.cx).abs() < 1.0 && (f.origin.y + f.size.height - g.top).abs() < 1.0)) else { return false };
            let y = first.size.height - g.top;
            crate::native::run("screen.covered", serde_json::json!({ "x": f.origin.x, "y": y, "w": f.size.width, "h": f.size.height })).is_ok_and(|v| v == true)
        }
    }

    /// Puts the window at the top centre of the notched screen.
    pub unsafe fn place(ns_window: *mut AnyObject, g: &Geom) {
        unsafe {
            let rect = NSRect::new(NSPoint::new(g.cx - WIN_W / 2.0, g.top - WIN_H), NSSize::new(WIN_W, WIN_H));
            let _: () = msg_send![ns_window, setFrame: rect, display: true];
        }
    }

    /// True while something is being dragged with the mouse button held. `baseline` is the
    /// drag pasteboard's change count from the last time the button was up.
    pub fn dragging(baseline: &mut isize) -> bool {
        objc2::rc::autoreleasepool(|_| unsafe {
            let (Some(ev), Some(pb)) = (AnyClass::get(c"NSEvent"), AnyClass::get(c"NSPasteboard")) else { return false };
            let buttons: usize = msg_send![ev, pressedMouseButtons];
            let name = objc2_foundation::NSString::from_str("Apple CFPasteboard drag");
            let board: *mut AnyObject = msg_send![pb, pasteboardWithName: &*name];
            let count: isize = msg_send![board, changeCount];
            if buttons & 1 == 0 {
                *baseline = count;
                return false;
            }
            count != *baseline
        })
    }

    /// True while the Option key is held.
    pub fn option_held() -> bool {
        let Some(cls) = AnyClass::get(c"NSEvent") else { return false };
        let flags: usize = unsafe { msg_send![cls, modifierFlags] };
        flags & (1 << 19) != 0
    }

    /// True while an app fills the notched screen: macOS takes the menu bar away then.
    pub unsafe fn full(g: &Geom) -> bool {
        unsafe {
            let Some(cls) = AnyClass::get(c"NSScreen") else { return false };
            let screens: *mut AnyObject = msg_send![cls, screens];
            let n: usize = msg_send![screens, count];
            (0..n).any(|i| {
                let s: *mut AnyObject = msg_send![screens, objectAtIndex: i];
                let (f, v): (NSRect, NSRect) = (msg_send![s, frame], msg_send![s, visibleFrame]);
                let ours = (f.origin.x + f.size.width / 2.0 - g.cx).abs() < 1.0;
                ours && (f.origin.y + f.size.height) - (v.origin.y + v.size.height) < 2.0
            })
        }
    }

    /// True while the main mouse button is held.
    pub fn pressed() -> bool {
        let Some(cls) = AnyClass::get(c"NSEvent") else { return false };
        let buttons: usize = unsafe { msg_send![cls, pressedMouseButtons] };
        buttons & 1 == 1
    }

    /// Makes Island the active app with its window ready for typing.
    pub unsafe fn focus(ns_window: *mut AnyObject) {
        unsafe {
            if let Some(cls) = AnyClass::get(c"NSApplication") {
                let app: *mut AnyObject = msg_send![cls, sharedApplication];
                let _: () = msg_send![app, activateIgnoringOtherApps: true];
            }
            let nil: *mut AnyObject = std::ptr::null_mut();
            let _: () = msg_send![ns_window, makeKeyAndOrderFront: nil];
        }
    }

    /// While on, a click on the window does not make Island the active app, so a click on the line
    /// under the notch leaves the keyboard with whatever the person was typing in. It is off while
    /// the panel is open, where text fields need the keyboard. AppKit has no public call for this
    /// on a plain window, so it is skipped if a later macOS drops it.
    pub unsafe fn keep_focus_away(ns_window: *mut AnyObject, on: bool) {
        unsafe {
            let known: bool = msg_send![ns_window, respondsToSelector: objc2::sel!(_setPreventsActivation:)];
            if known {
                let _: () = msg_send![ns_window, _setPreventsActivation: on];
            }
        }
    }

    /// The pointer, in the same coordinates as `Geom`. Safe from any thread.
    pub fn pointer() -> (f64, f64) {
        let Some(cls) = AnyClass::get(c"NSEvent") else { return (0.0, 0.0) };
        let p: NSPoint = unsafe { msg_send![cls, mouseLocation] };
        (p.x, p.y)
    }
}

/// Apple's own glass, placed behind the web view, so the panel shows the desktop through it.
/// All calls must be made on the main thread.
#[cfg(target_os = "macos")]
mod glass {
    use objc2::msg_send;
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::{NSPoint, NSRect, NSSize};

    const PANEL_W: f64 = 440.0;
    const PANEL_H: f64 = 252.0;
    /// The view runs past the top of the window, so its top corners are cut off square.
    const OVERHANG: f64 = 40.0;
    const RADIUS: f64 = 30.0;

    /// 0 = tucked into the notch (invisible), 1 = a one-line strip under the notch,
    /// 2 = the full panel, 3 = "wings": the notch made a little wider on both sides,
    /// 4 = the strip with a button.
    fn frame(shape: u8, win_w: f64, win_h: f64, notch: (f64, f64), extra: f64) -> NSRect {
        let (w, h) = match shape {
            2 => (PANEL_W, PANEL_H + extra),
            1 => super::peek_size(notch),
            4 => super::ask_size(notch),
            _ => notch,
        };
        NSRect::new(NSPoint::new((win_w - w) / 2.0, win_h - h), NSSize::new(w, h + OVERHANG))
    }

    /// Adds the glass under the web view and returns it. Falls back to the older blur view
    /// on systems without the glass class.
    pub unsafe fn install(ns_window: *mut AnyObject, win_w: f64, win_h: f64) -> *mut AnyObject {
        unsafe {
            let content: *mut AnyObject = msg_send![ns_window, contentView];
            let rect = frame(0, win_w, win_h, (190.0, 34.0), 0.0);
            let view: *mut AnyObject = if let Some(cls) = AnyClass::get(c"NSGlassEffectView") {
                let v: *mut AnyObject = msg_send![cls, alloc];
                let v: *mut AnyObject = msg_send![v, initWithFrame: rect];
                // Frosted glass by default: see-through, but it blurs what is behind so text on
                // the panel stays readable. ISLAND_GLASS=clear and ISLAND_TINT=0.0..1.0 let the
                // look be compared without a rebuild.
                let frosted = !std::env::var("ISLAND_GLASS").is_ok_and(|v| v == "clear");
                let _: () = msg_send![v, setStyle: if frosted { 0isize } else { 1isize }];
                let _: () = msg_send![v, setCornerRadius: RADIUS];
                if let Some(color) = AnyClass::get(c"NSColor") {
                    // A dark dim under the content keeps white text readable on clear glass.
                    let dim = std::env::var("ISLAND_TINT").ok().and_then(|v| v.parse::<f64>().ok()).unwrap_or(0.2);
                    let tint: *mut AnyObject = msg_send![color, colorWithWhite: 0.0f64, alpha: dim];
                    let _: () = msg_send![v, setTintColor: tint];
                }
                v
            } else {
                let cls = AnyClass::get(c"NSVisualEffectView").expect("NSVisualEffectView");
                let v: *mut AnyObject = msg_send![cls, alloc];
                let v: *mut AnyObject = msg_send![v, initWithFrame: rect];
                let _: () = msg_send![v, setMaterial: 13isize]; // HUD window
                let _: () = msg_send![v, setBlendingMode: 0isize]; // behind window
                let _: () = msg_send![v, setState: 1isize]; // always active
                let _: () = msg_send![v, setWantsLayer: true];
                let layer: *mut AnyObject = msg_send![v, layer];
                let _: () = msg_send![layer, setCornerRadius: RADIUS];
                let _: () = msg_send![layer, setMasksToBounds: true];
                v
            };
            let _: () = msg_send![view, setAlphaValue: 0.0f64];
            {
                // The spring starts from the tucked-away shape, so the first opening is animated too.
                let mut s = SPRING.lock().unwrap();
                s.now = [rect.origin.x, rect.origin.y, rect.size.width, rect.size.height, 0.0, 12.0];
                s.goal = s.now;
                s.placed = true;
            }
            let nil: *mut AnyObject = std::ptr::null_mut();
            // NSWindowBelow = -1: behind every other subview, the web view included.
            let _: () = msg_send![content, addSubview: view, positioned: -1isize, relativeTo: nil];
            view
        }
    }

    /// The glass's place, size, opacity and corner radius, moved by a spring. A spring keeps
    /// its speed when the goal changes, so leaving while the panel is still opening turns
    /// it around smoothly; a timed curve would restart and jerk. Critically damped: it
    /// never overshoots.
    struct Spring {
        /// x, y, width, height, opacity, corner radius.
        now: [f64; 6],
        speed: [f64; 6],
        goal: [f64; 6],
        /// Roughly how long a move takes to look finished, in seconds.
        response: f64,
        moving: bool,
        placed: bool,
    }
    static SPRING: std::sync::Mutex<Spring> =
        std::sync::Mutex::new(Spring { now: [0.0; 6], speed: [0.0; 6], goal: [0.0; 6], response: 0.34, moving: false, placed: false });
    static DRIVER: std::sync::OnceLock<std::thread::Thread> = std::sync::OnceLock::new();

    const OPEN_RESPONSE: f64 = 0.34;
    const CLOSE_RESPONSE: f64 = 0.27;

    fn reduce_motion() -> bool {
        unsafe {
            let Some(ws_cls) = AnyClass::get(c"NSWorkspace") else { return false };
            let ws: *mut AnyObject = msg_send![ws_cls, sharedWorkspace];
            msg_send![ws, accessibilityDisplayShouldReduceMotion]
        }
    }

    unsafe fn apply(view: *mut AnyObject, v: [f64; 6]) {
        unsafe {
            let rect = NSRect::new(NSPoint::new(v[0], v[1]), NSSize::new(v[2].max(1.0), v[3].max(1.0)));
            let _: () = msg_send![view, setFrame: rect];
            let _: () = msg_send![view, setAlphaValue: v[4].clamp(0.0, 1.0)];
            if AnyClass::get(c"NSGlassEffectView").is_some() {
                let _: () = msg_send![view, setCornerRadius: v[5].max(0.0)];
            }
        }
    }

    /// Starts the thread that moves the glass. It sleeps whenever the glass is at rest.
    pub fn start_driver(app: tauri::AppHandle, view: usize) {
        let handle = std::thread::spawn(move || {
            let mut last = std::time::Instant::now();
            loop {
                let frame = {
                    let mut s = SPRING.lock().unwrap();
                    if !s.moving {
                        drop(s);
                        std::thread::park();
                        last = std::time::Instant::now();
                        continue;
                    }
                    // Long gaps (a stalled frame) are capped so the glass cannot jump.
                    let dt = last.elapsed().as_secs_f64().min(0.05);
                    last = std::time::Instant::now();
                    let w = std::f64::consts::TAU / s.response;
                    let decay = (-w * dt).exp();
                    let mut settled = true;
                    for i in 0..6 {
                        let d = s.now[i] - s.goal[i];
                        let k = s.speed[i] + w * d;
                        s.now[i] = s.goal[i] + (d + k * dt) * decay;
                        s.speed[i] = (s.speed[i] - k * w * dt) * decay;
                        // Opacity runs 0 to 1, the rest are in points.
                        let near = if i == 4 { 0.004 } else { 0.25 };
                        if (s.now[i] - s.goal[i]).abs() > near || s.speed[i].abs() > near * 8.0 {
                            settled = false;
                        }
                    }
                    if settled {
                        s.now = s.goal;
                        s.speed = [0.0; 6];
                        s.moving = false;
                    }
                    s.now
                };
                let _ = app.run_on_main_thread(move || unsafe { apply(view as *mut AnyObject, frame) });
                std::thread::sleep(std::time::Duration::from_micros(8_300));
            }
        });
        let _ = DRIVER.set(handle.thread().clone());
    }

    /// Sets where the glass should go: grown out of the notch, or drawn back in. The
    /// spring carries it there from wherever it is now.
    pub unsafe fn set_shape(view: *mut AnyObject, shape: u8, growing: bool, win_w: f64, win_h: f64, notch: (f64, f64), extra: f64) {
        if view.is_null() {
            return;
        }
        let rect = frame(shape, win_w, win_h, notch, extra);
        let radius: f64 = match shape { 2 => RADIUS, 1 | 4 => 18.0, _ => 12.0 };
        let goal = [rect.origin.x, rect.origin.y, rect.size.width, rect.size.height, if shape > 0 { 1.0 } else { 0.0 }, radius];
        let mut s = SPRING.lock().unwrap();
        s.goal = goal;
        s.response = if growing { OPEN_RESPONSE } else { CLOSE_RESPONSE };
        if !s.placed || reduce_motion() {
            // First placement, or Reduce Motion: go straight there.
            s.placed = true;
            s.now = goal;
            s.speed = [0.0; 6];
            s.moving = false;
            unsafe { apply(view, goal) };
            return;
        }
        s.moving = true;
        drop(s);
        if let Some(t) = DRIVER.get() {
            t.unpark();
        }
    }
}

#[derive(Clone, serde::Serialize)]
struct Stats {
    cpu: f32,
    mem: f32,
    /// Bytes a second.
    down: f64,
    up: f64,
    disk_free_gb: f64,
    battery_pct: Option<u8>,
    /// "charging", "charged", "plugged" or "battery".
    battery_state: &'static str,
}

/// Lets the page ask for the current state when it loads, in case it missed the event.
#[tauri::command]
fn is_expanded(state: tauri::State<'_, Arc<AtomicBool>>) -> bool {
    state.load(Ordering::Relaxed)
}

/// Holds the `caffeinate` child while "keep awake" is on.
pub struct KeepAwake(pub Mutex<Option<Child>>);

/// Opens the settings window, or brings it to the front, on one of its pages.
#[tauri::command(async)]
fn open_settings(page: Option<String>, app: tauri::AppHandle, signals: tauri::State<'_, Arc<Signals>>) -> Result<(), String> {
    // The panel closes now: it would cover the window that opens.
    signals.set_held(false);
    signals.pinned.store(false, Ordering::Relaxed);
    signals.shut.store(true, Ordering::Relaxed);
    let page = page.filter(|p| p.chars().all(|c| c.is_ascii_lowercase())).unwrap_or_default();
    if let Some(w) = app.get_webview_window("settings") {
        let _ = app.emit_to("settings", "settings-page", page);
        return w.unminimize().and_then(|_| w.show()).and_then(|_| w.set_focus()).map_err(|e| e.to_string());
    }
    let w = tauri::WebviewWindowBuilder::new(&app, "settings", tauri::WebviewUrl::App(format!("index.html?settings={page}").into()))
        .title("Island Settings")
        .inner_size(680.0, 600.0)
        .min_inner_size(560.0, 400.0)
        .theme(Some(tauri::Theme::Dark))
        .center()
        .build()
        .map_err(|e| e.to_string())?;
    w.set_focus().map_err(|e| e.to_string())
}

#[tauri::command]
fn quit(app: tauri::AppHandle, awake: tauri::State<'_, KeepAwake>) {
    if let Some(mut c) = awake.0.lock().unwrap().take() {
        let _ = c.kill();
    }
    app.exit(0);
}

/// Battery level and power state from `pmset`. None on a Mac without a battery.
fn battery() -> (Option<u8>, &'static str) {
    let Ok(out) = Command::new("/usr/bin/pmset").args(["-g", "batt"]).output() else { return (None, "battery") };
    let text = String::from_utf8_lossy(&out.stdout);
    let pct = text.split('%').next().and_then(|before| {
        let digits: String = before.chars().rev().take_while(|c| c.is_ascii_digit()).collect();
        digits.chars().rev().collect::<String>().parse::<u8>().ok()
    });
    let pct = if text.contains("InternalBattery") { pct } else { None };
    let state = if text.contains("; charging") {
        "charging"
    } else if text.contains("; charged") {
        "charged"
    } else if text.contains("AC Power") || text.contains("AC attached") {
        "plugged"
    } else {
        "battery"
    };
    (pct, state)
}

pub use native::yard_scan;

pub fn run() {
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            quit,
            open_settings,
            is_expanded,
            layout,
            set_pinned,
            set_held,
            set_panel_extra,
            tour_demo,
            dev::ports,
            dev::stop_port,
            dev::top_apps,
            dev::top_memory,
            dev::quit_app,
            storage::storage_use,
            storage::storage_reveal,
            dev::set_project,
            dev::git_state,
            extras::audio_outputs,
            extras::set_audio_output,
            extras::grab_text,
            extras::quick_note,
            extras::speed_test,
            calendar::next_event,
            calendar::calendar_ask,
            calendar::join_event,
            actions::focus_session,
            features::shelf_list,
            features::shelf_add,
            features::shelf_remove,
            features::shelf_clear,
            features::reveal,
            features::is_dir,
            features::timer_start,
            features::timer_cancel,
            features::timer_remaining,
            features::switches,
            features::set_switch,
            features::claude_usage,
            actions::projects,
            agency::agency_workers,
            agency::agency_check,
            agency::agency_launch,
            agency::agency_rewrite,
            agency::agency_open,
            agency::agency_stop,
            agency::agency_clear,
            actions::open_terminal,
            actions::launch_claude,
            actions::claude_sessions,
            macs::macs,
            macs::macs_set,
            macs::macs_known,
            macs::mac_open,
            native::window_snap, native::window_groups, native::window_arrange,
            filing::yard,
            filing::yard_do,
            filing::yard_empty,
            filing::yard_takeover,
            actions::toggle_dark_mode,
            actions::screenshot,
            actions::set_keep_awake,
            actions::keep_awake_on,
            ask::answer_ask,
            set_close_delay,
            native::native,
            native::call_open,
            media::media_state,
            media::media_cmd,
            media::media_open,
            media::lyrics,
            everyday::batteries,
            everyday::find_city,
            everyday::weather,
            everyday::notes_read,
            everyday::notes_write,
            everyday::convert_targets,
            features::shelf_paste,
            features::shelf_airdrop,
            features::shelf_convert,
            calendar::day_events,
            calendar::join_link,
            answers::cards,
            answers::agent_edits,
            answers::answer_card
        ])
        .plugin(tauri_plugin_dragout::init())
        .manage(KeepAwake(Mutex::new(None)))
        .setup(|app| {
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            let win = app.get_webview_window("main").expect("main window");
            win.set_ignore_cursor_events(true)?;
            let ns = win.ns_window()? as usize;

            let first = unsafe { screen::geom(None) }.expect("a screen");
            let geom = Arc::new(Mutex::new(first));
            let glass_view = unsafe {
                let w = ns as *mut objc2::runtime::AnyObject;
                // Above the menu bar, so the panel can cover the notch strip.
                let _: () = objc2::msg_send![w, setLevel: 25isize];
                // Every Space, over full-screen apps, and left out of window cycling:
                // canJoinAllSpaces | stationary | ignoresCycle | fullScreenAuxiliary.
                let _: () = objc2::msg_send![w, setCollectionBehavior: (1usize | 1 << 4 | 1 << 6 | 1 << 8)];
                screen::place(w, &first);
                glass::install(w, WIN_W, WIN_H) as usize
            };

            #[cfg(target_os = "macos")]
            glass::start_driver(app.handle().clone(), glass_view);

            let expanded = Arc::new(AtomicBool::new(false));
            app.manage(expanded.clone());
            app.manage(geom.clone());
            let signals = Arc::new(Signals {
                peek: Mutex::new(None),
                asks: Mutex::new(ask::Asks::default()),
                attention: AtomicBool::new(false),
                pinned: AtomicBool::new(false),
                drawn: AtomicBool::new(true),
                drawn_now: AtomicBool::new(false),
                shut: AtomicBool::new(false),
                side: AtomicU8::new(0),
                lyric: Mutex::new(None),
                hide_full: AtomicBool::new(false),
                click_only: AtomicBool::new(false),
                close_ms: std::sync::atomic::AtomicU32::new(CLOSE_DELAY_MS),
                held: AtomicBool::new(false),
                downloading: AtomicBool::new(false),
                music: AtomicBool::new(false),
                extra: std::sync::atomic::AtomicU32::new(0),
            });
            app.manage(signals.clone());
            if std::env::var_os("ISLAND_TOUR").is_some() {
                signals.set_pinned(true);
            }
            app.manage(dev::Procs(Mutex::new((System::new(), Vec::new()))));
            app.manage(dev::ProjectDir(Mutex::new(None)));
            app.manage(calendar::JoinLink(Mutex::new(None)));

            // Control-Option-Space opens the panel and keeps it open for the keyboard;
            // pressing it again (or Escape) lets it close. Control-Option-L starts Claude
            // Code in the folder picked in the Dev tab (home when none is picked).
            {
                use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
                let signals = signals.clone();
                let claude_key = Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::KeyL);
                let grid_key = Shortcut::new(Some(Modifiers::SHIFT | Modifiers::SUPER), Code::Space);
                let plugin = tauri_plugin_global_shortcut::Builder::new()
                    .with_handler(move |app, shortcut, event| {
                        if event.state() != ShortcutState::Pressed {
                            return;
                        }
                        if shortcut == &grid_key {
                            std::thread::spawn(|| native::run("grid.toggle", serde_json::json!({})));
                            return;
                        }
                        if shortcut == &claude_key {
                            let dir = app.state::<dev::ProjectDir>().0.lock().unwrap().clone();
                            let signals = signals.clone();
                            // Off the event thread: opening Terminal waits on `open`.
                            std::thread::spawn(move || {
                                let name = dir.as_ref().and_then(|d| d.file_name()).map(|n| n.to_string_lossy().into_owned());
                                match actions::launch_claude(dir.map(|d| d.to_string_lossy().into_owned())) {
                                    Ok(()) => signals.peek(format!("Claude · {}", name.as_deref().unwrap_or("Home"))),
                                    Err(e) => signals.peek(e),
                                }
                            });
                            return;
                        }
                        // The shortcut also lets go of a panel held open by a deep press.
                        let on = !(signals.pinned.load(Ordering::Relaxed) || signals.held.load(Ordering::Relaxed));
                        signals.set_held(false);
                        signals.set_pinned(on);
                        if on {
                            let _ = app.run_on_main_thread(move || unsafe { screen::focus(ns as *mut _) });
                            let _ = app.emit("island-focus", ());
                        }
                    })
                    .build();
                if app.handle().plugin(plugin).is_ok() {
                    let _ = app.global_shortcut().register(Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space));
                    let _ = app.global_shortcut().register(claude_key);
                }
            }
            features::start(app.handle().clone(), signals.clone());
            downloads::subscribe();
            downloads::start(app.handle().clone(), signals.clone());

            // Hover. The window stays off screen while closed and comes forward the moment
            // the pointer reaches the notch, so the page is awake by the time it opens.
            {
                let app = app.handle().clone();
                let win = win.clone();
                let expanded = expanded.clone();
                let geom = geom.clone();
                let signals = signals.clone();
                thread::spawn(move || {
                    let _ = HOVER.set(thread::current());
                    // Testing aid: ISLAND_FORCE_OPEN=1 holds the panel open without the pointer.
                    let force = std::env::var_os("ISLAND_FORCE_OPEN").is_some();
                    let on_main = |f: Box<dyn FnOnce() + Send>| {
                        let _ = app.run_on_main_thread(f);
                    };
                    let mut shown = false;
                    let mut inside_since: Option<Instant> = None;
                    let mut outside_since: Option<Instant> = None;
                    let mut last_needed = Instant::now();
                    let mut last_geom_check = Instant::now();
                    let mut extra = 0.0f64;
                    let mut reach = 0.0f64;
                    let mut last_pointer = (screen::pointer(), Instant::now());
                    let mut rest_since: Option<Instant> = None;
                    let mut closed_at: Option<Instant> = None;
                    let (mut shape, mut peek_text, mut attention, mut wings) = (0u8, None::<(String, Option<f32>)>, false, (0u8, false));
                    let mut aside: Option<Instant> = None;
                    let full = Arc::new(AtomicBool::new(false));
                    // The drawn notch, on a screen without a real one, and what covers that screen.
                    let (mut drawn, covered) = (false, Arc::new(AtomicBool::new(false)));
                    let mut last_cover = Instant::now() - Duration::from_secs(9);
                    let mut eyes = ((0i32, 0i32), Instant::now());
                    // The line with a button, and whether the window takes clicks for it right now.
                    let (mut asking, mut catching) = (None::<(u64, String, &'static str)>, false);
                    let mut drag_baseline = 0isize;
                    let mut held = false;
                    loop {
                        // Follow display changes, sleep and wake, and a lid that opens or closes.
                        // Without a notch it also follows the pointer to another screen, so it looks more often.
                        let real = geom.lock().unwrap().real;
                        if last_geom_check.elapsed() > Duration::from_millis(if real { 2000 } else { 300 }) {
                            last_geom_check = Instant::now();
                            let geom = geom.clone();
                            let app2 = app.clone();
                            let (full, check) = (full.clone(), signals.hide_full.load(Ordering::Relaxed));
                            let stay = (expanded.load(Ordering::Relaxed) || asking.is_some()).then(|| *geom.lock().unwrap());
                            let cover = (!real && last_cover.elapsed() > Duration::from_millis(1200)).then(|| covered.clone());
                            if cover.is_some() {
                                last_cover = Instant::now();
                            }
                            on_main(Box::new(move || unsafe {
                                if let Some(c) = cover {
                                    let g = *geom.lock().unwrap();
                                    c.store(screen::covered(&g), Ordering::Relaxed);
                                }
                                full.store(check && screen::full(&geom.lock().unwrap()), Ordering::Relaxed);
                                if let Some(now) = screen::geom(stay) {
                                    let mut g = geom.lock().unwrap();
                                    if *g != now {
                                        *g = now;
                                        screen::place(ns as *mut _, &now);
                                        let _ = app2.emit("island-layout", ());
                                    }
                                }
                            }));
                        }
                        let g = *geom.lock().unwrap();
                        let notch = (g.notch_w, g.notch_h);
                        let (px, py) = screen::pointer();
                        let dx = (px - g.cx).abs();
                        let down = g.top - py;
                        let near = down < 80.0 && dx < PANEL_W;
                        if aside.is_some_and(|t| t.elapsed() > ASIDE) {
                            aside = None;
                        }
                        let away = aside.is_some() || full.load(Ordering::Relaxed);
                        // The top of the screen stops the pointer, so anything at or past the edge counts.
                        let on_notch = !away && (force || (dx <= g.notch_w / 2.0 + TRIGGER_PAD && (-4.0..=g.notch_h + 2.0).contains(&down)));
                        // Option-click: Island gets out of the way, so what it covers can be clicked.
                        if on_notch && !force && screen::pressed() && screen::option_held() {
                            aside = Some(Instant::now());
                            continue;
                        }
                        // How fast the pointer is moving, to tell resting from passing through.
                        let secs = last_pointer.1.elapsed().as_secs_f64().max(0.001);
                        let speed = ((px - last_pointer.0.0).powi(2) + (py - last_pointer.0.1).powi(2)).sqrt() / secs;
                        last_pointer = ((px, py), Instant::now());
                        if on_notch && speed < REST_SPEED {
                            rest_since.get_or_insert_with(Instant::now);
                        } else {
                            rest_since = None;
                        }
                        let rested = rest_since.is_some_and(|t| t.elapsed() >= REST_DWELL);
                        // Still over where the panel was, just after it began to close.
                        let came_back = closed_at.is_some_and(|t| t.elapsed() < REENTRY)
                            && dx <= PANEL_W / 2.0
                            && (-4.0..=PANEL_H + extra).contains(&down);
                        let pinned = signals.pinned.load(Ordering::Relaxed);
                        let over = |extra: f64| dx <= PANEL_W / 2.0 + KEEP_MARGIN && (-4.0..=PANEL_H + extra + KEEP_MARGIN).contains(&down);
                        // A click low on a tall view can lead to a shorter one. The pointer is then
                        // below the panel without having moved, so the old height counts until it is
                        // back inside.
                        reach = if over(extra) { extra } else { reach.max(extra) };
                        let over_panel = over(reach);
                        // A deep press holds the panel open; a click anywhere else lets it go.
                        if signals.held.load(Ordering::Relaxed) && !over_panel && screen::pressed() {
                            signals.set_held(false);
                        }
                        let held_now = signals.held.load(Ordering::Relaxed);
                        if held_now != held {
                            held = held_now;
                            let _ = app.emit("island-held", held);
                        }
                        let pinned = pinned || held;
                        let on_panel = force || pinned || over_panel;
                        // A file dragged up to the notch opens the panel at once, so it can be dropped.
                        let drag = near && screen::dragging(&mut drag_baseline);
                        let drag_on_notch = drag && dx <= g.notch_w / 2.0 + 40.0 && down <= g.notch_h + 14.0;
                        let mut open = expanded.load(Ordering::Relaxed);

                        if !open {
                            if on_notch || drag_on_notch || pinned || came_back {
                                let since = *inside_since.get_or_insert_with(Instant::now);
                                // A click on the notch opens at once; resting on it opens after the dwell.
                                let clicked = on_notch && !drag && screen::pressed();
                                if force || pinned || clicked || drag_on_notch || came_back || (!signals.click_only.load(Ordering::Relaxed) && (rested || since.elapsed() >= OPEN_DWELL)) {
                                    open = true;
                                    expanded.store(true, Ordering::Relaxed);
                                    outside_since = None;
                                    reach = 0.0;
                                    if std::mem::take(&mut catching) {
                                        on_main(Box::new(move || unsafe { screen::keep_focus_away(ns as *mut _, false) }));
                                    }
                                    let _ = win.set_ignore_cursor_events(false);
                                    let _ = app.emit("island-expanded", true);
                                }
                            } else {
                                inside_since = None;
                            }
                        } else if on_panel && !signals.shut.load(Ordering::Relaxed) {
                            outside_since = None;
                        } else if signals.shut.load(Ordering::Relaxed) || outside_since.get_or_insert_with(Instant::now).elapsed() >= Duration::from_millis(u64::from(signals.close_ms.load(Ordering::Relaxed))) {
                            open = false;
                            // Shut on purpose: the pointer still being there does not open it again.
                            closed_at = (!signals.shut.swap(false, Ordering::Relaxed)).then(Instant::now);
                            expanded.store(false, Ordering::Relaxed);
                            inside_since = None;
                            let _ = win.set_ignore_cursor_events(true);
                            let _ = app.emit("island-expanded", false);
                        }

                        // The line with a button. Everything under it stays clickable: the window
                        // takes the mouse only while the pointer is on the line itself.
                        let (ask_w, ask_h) = ask_size(notch);
                        let over_ask = asking.is_some() && dx <= ask_w / 2.0 && down > g.notch_h + 2.0 && down <= ask_h;
                        let (ask_now, ready) = {
                            let (mut a, now) = (signals.asks.lock().unwrap(), Instant::now());
                            (a.now(now, open || over_ask), a.ready(now))
                        };
                        if ask_now != asking {
                            asking = ask_now;
                            let _ = app.emit("island-ask", asking.clone());
                        }
                        let catch = !open && asking.is_some() && over_ask && ready;
                        if catch != catching && !open {
                            catching = catch;
                            on_main(Box::new(move || unsafe { screen::keep_focus_away(ns as *mut _, catch) }));
                            let _ = win.set_ignore_cursor_events(!catch);
                        }

                        // One-line messages and the "needs you" mark.
                        let peek_now = {
                            let mut p = signals.peek.lock().unwrap();
                            // A message that comes while a line with a button is up waits its turn.
                            if let Some((_, _, until)) = p.as_mut().filter(|_| asking.is_some() && !open) {
                                *until = (*until).max(Instant::now() + Duration::from_millis(4500));
                            }
                            if p.as_ref().is_some_and(|(_, _, until)| *until <= Instant::now()) {
                                *p = None;
                            }
                            p.as_ref().map(|(t, l, _)| (t.clone(), *l)).or_else(|| signals.lyric.lock().unwrap().clone().filter(|_| !away).map(|t| (t, None)))
                        };
                        if peek_now != peek_text {
                            peek_text = peek_now;
                            let _ = app.emit("island-peek", peek_text.clone());
                        }
                        let attention_now = signals.attention.load(Ordering::Relaxed);
                        if attention_now != attention {
                            attention = attention_now;
                            let _ = app.emit("island-attention", attention);
                        }

                        // The window is on screen only while there is something to show.
                        let wings_now = if away { (0, false) } else { (signals.side.load(Ordering::Relaxed), signals.music.load(Ordering::Relaxed)) };
                        if wings_now != wings {
                            wings = wings_now;
                            let _ = app.emit("island-wings", wings);
                        }
                        // The face's eyes follow the pointer, a few times a second and only when it moved.
                        if wings.0 & side::FACE != 0 && !open && eyes.1.elapsed() > Duration::from_millis(90) {
                            let look = (((px - g.cx) / 24.0) as i32, (down / 24.0) as i32);
                            if look != eyes.0 {
                                eyes = (look, Instant::now());
                                let _ = app.emit("island-pointer", (px - g.cx, down));
                            }
                        }
                        let drawn_now = !g.real && !away && signals.drawn.load(Ordering::Relaxed) && !covered.load(Ordering::Relaxed);
                        if drawn_now != drawn {
                            drawn = drawn_now;
                            signals.drawn_now.store(drawn, Ordering::Relaxed);
                            let _ = app.emit("island-drawn", drawn);
                        }
                        let needed = open || drawn || on_notch || asking.is_some() || peek_text.is_some() || attention || beside(wings) || signals.downloading.load(Ordering::Relaxed);
                        if needed {
                            last_needed = Instant::now();
                            if !shown {
                                shown = true;
                                on_main(Box::new(move || unsafe {
                                    let _: () = objc2::msg_send![ns as *mut objc2::runtime::AnyObject, orderFrontRegardless];
                                }));
                            }
                        } else if shown && last_needed.elapsed() >= HIDE_AFTER {
                            shown = false;
                            on_main(Box::new(move || unsafe {
                                let nil: *mut objc2::runtime::AnyObject = std::ptr::null_mut();
                                let _: () = objc2::msg_send![ns as *mut objc2::runtime::AnyObject, orderOut: nil];
                            }));
                        }

                        let want = if open { 2 } else if asking.is_some() { 4 } else if peek_text.is_some() { 1 } else { 0 };
                        let extra_now = f64::from(signals.extra.load(Ordering::Relaxed));
                        if want != shape || (want == 2 && extra_now != extra) {
                            let size = |s: u8| match s { 2 => 3, 4 => 2, 1 => 1, _ => 0 };
                            let growing = size(want) > size(shape) || (want == shape && extra_now > extra);
                            shape = want;
                            extra = extra_now;
                            on_main(Box::new(move || unsafe {
                                glass::set_shape(glass_view as *mut _, want, growing, WIN_W, WIN_H, notch, extra_now)
                            }));
                        }

                        // Quick while the pointer is near the top of the screen, slow otherwise.
                        // A view that needs another height wakes it at once, so the glass moves with the content.
                        thread::park_timeout(Duration::from_millis(if near && !open { 16 } else if open || shown { 30 } else { 100 }));
                    }
                });
            }

            // Stats: only measured while the panel is open. Disk and battery change slowly,
            // so they are read far less often than CPU and memory.
            {
                let app = app.handle().clone();
                let expanded = expanded.clone();
                thread::spawn(move || {
                    let mut meter = everyday::Meter::new();
                    let mut slow_at: Option<Instant> = None;
                    let (mut free, mut batt) = (0.0f64, (None, "battery"));
                    loop {
                        if !expanded.load(Ordering::Relaxed) {
                            thread::sleep(Duration::from_millis(300));
                            continue;
                        }
                        let (cpu, mem, down, up) = meter.read();
                        if slow_at.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
                            slow_at = Some(Instant::now());
                            free = everyday::disk_free();
                            batt = battery();
                        }
                        let _ = app.emit(
                            "island-stats",
                            Stats {
                                cpu,
                                mem,
                                down,
                                up,
                                disk_free_gb: free,
                                battery_pct: batt.0,
                                battery_state: batt.1,
                            },
                        );
                        thread::sleep(Duration::from_millis(1500));
                    }
                });
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while starting island")
        .run(|app, event| {
            if let tauri::RunEvent::Opened { urls } = event {
                urls.iter().for_each(|u| links::open(app, u.as_str()));
            }
        });
}
