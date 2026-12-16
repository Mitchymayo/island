//! Boardwalk: little workers who walk along the Dock, and work at their desks while Claude Code works.
//! `set(true)` puts them there, `set(false)` takes everything away again, memory included.

mod art;
mod crew;
mod dock;
mod sessions;
mod walker;

use block2::RcBlock;
use crew::{Crew, Strip, PITCH, ROW};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{msg_send, MainThreadMarker, MainThreadOnly};
use objc2_app_kit::*;
use objc2_foundation::*;
use objc2_quartz_core::{CALayer, CATransaction};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::time::Instant;
use walker::{Frame, Pose};

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGMainDisplayID() -> u32;
    fn CGDisplayIsAsleep(d: u32) -> i32;
}

/// Room above the Dock for his hair and the speech bubble.
const HEADROOM: f64 = 92.0;
/// Between the Dock and the nearest desk.
const GAP: f64 = 46.0;

/// What is on screen for one worker.
struct Shown {
    guy: Retained<CALayer>,
    desk: Retained<CALayer>,
    /// Drawn the first time each is needed, in the order of `art::FRAMES`.
    frames: [Option<art::Image>; art::FRAMES.len()],
    look: Option<(Frame, bool)>,
    desk_on: Option<bool>,
    desk_at: Option<(f64, f64)>,
}

impl Drop for Shown {
    fn drop(&mut self) {
        self.guy.removeFromSuperlayer();
        self.desk.removeFromSuperlayer();
        self.frames.iter().flatten().for_each(|&i| art::free(i));
    }
}

struct Stage {
    window: Retained<NSWindow>,
    root: Retained<CALayer>,
    desks: [art::Image; 2],
    crew: Crew,
    /// By colour, which no two of them share.
    shown: BTreeMap<usize, Shown>,
    strip: Strip,
    frame: NSRect,
    last: Instant,
    looked: Option<Instant>,
    still: bool,
    timer: Option<Retained<NSTimer>>,
}

impl Drop for Stage {
    fn drop(&mut self) {
        if let Some(t) = &self.timer {
            t.invalidate();
        }
        self.shown.clear();
        self.window.orderOut(None);
        self.window.close();
        self.desks.iter().for_each(|&i| art::free(i));
    }
}

thread_local!(static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) });

/// The strip of screen they live in, and the places in it.
fn layout(mtm: MainThreadMarker) -> Option<(NSRect, Strip)> {
    let screens = NSScreen::screens(mtm);
    let main = screens.iter().next()?.frame();
    let Some(bar) = dock::bar() else {
        // No Dock to stand on: the bottom of the main screen.
        let w = main.size.width;
        let end = w - 8.0;
        let right = end - PITCH * 3.0 - 30.0;
        return Some((main, Strip { left: 60.0, right, top: 0.0, floor: 0.0, land: right, hop: false, desks_end: end, columns: 3 }));
    };
    let middle = bar.origin.x + bar.size.width / 2.0;
    // The Dock's numbers count down from the top of the main screen, a screen's count up from its bottom.
    let dock_top = main.size.height - bar.origin.y;
    let screen = screens.iter().map(|s| s.frame()).find(|f| {
        middle >= f.origin.x && middle < f.origin.x + f.size.width && dock_top > f.origin.y && dock_top <= f.origin.y + f.size.height
    })?;
    let top = dock_top - screen.origin.y - 3.0;
    let left = bar.origin.x - screen.origin.x;
    let edge = left + bar.size.width;
    let beside = ((screen.size.width - 4.0 - edge - GAP) / PITCH).floor();
    let strip = if beside >= 1.0 {
        Strip { left: left + 22.0, right: edge - 22.0, top, floor: 0.0, land: edge + 34.0, hop: true, desks_end: screen.size.width - 4.0, columns: beside.min(3.0) as usize }
    } else {
        let columns = (bar.size.width / 3.0 / PITCH).floor().clamp(1.0, 3.0);
        let right = edge - 10.0 - PITCH * columns - 30.0;
        Strip { left: left + 22.0, right, top, floor: top, land: right, hop: false, desks_end: edge - 10.0, columns: columns as usize }
    };
    Some((screen, strip))
}

fn layer(size: (f64, f64)) -> Retained<CALayer> {
    let l = CALayer::new();
    l.setBounds(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(size.0, size.1)));
    l.setAnchorPoint(NSPoint::new(0.5, 0.0));
    l.setContentsScale(2.0);
    l
}

fn set_image(l: &CALayer, image: art::Image) {
    unsafe { l.setContents(image.cast::<AnyObject>().as_ref()) };
}

impl Stage {
    fn new(mtm: MainThreadMarker) -> Option<Self> {
        let (screen, strip) = layout(mtm)?;
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), screen, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, true)
        };
        unsafe { window.setReleasedWhenClosed(false) };
        window.setOpaque(false);
        window.setBackgroundColor(Some(&NSColor::clearColor()));
        window.setHasShadow(false);
        // Clicks go to whatever is underneath.
        window.setIgnoresMouseEvents(true);
        // Just above the Dock, which is at 20.
        window.setLevel(21);
        window.setCollectionBehavior(
            NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle | NSWindowCollectionBehavior::FullScreenNone,
        );
        let view = window.contentView()?;
        view.setWantsLayer(true);
        let root = view.layer()?;
        let desks = [art::desk(false), art::desk(true)];
        let mut stage = Stage { window, root, desks, crew: Crew::default(), shown: BTreeMap::new(), strip, frame: NSRect::ZERO, last: Instant::now(), looked: None, still: false, timer: None };
        stage.look(mtm);
        stage.window.orderFrontRegardless();
        Some(stage)
    }

    /// Once a second: the sessions, the Dock, and whether motion is wanted.
    fn look(&mut self, mtm: MainThreadMarker) {
        self.looked = Some(Instant::now());
        self.still = NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
        let Some((screen, strip)) = layout(mtm) else { return };
        self.strip = strip;
        self.crew.meet(&sessions::running(&sessions::folder()), &strip);
        // Only as tall as the rows in use.
        let rows = self.crew.workers.iter().map(|w| strip.desk(w.desk).2).max().unwrap_or(0);
        let tall = (strip.top + HEADROOM).max(strip.floor + ROW * rows as f64 + HEADROOM + 16.0);
        let frame = NSRect::new(screen.origin, NSSize::new(screen.size.width, tall));
        if frame != self.frame {
            self.frame = frame;
            self.window.setFrame_display(frame, false);
        }
    }

    fn place(&mut self, colour: usize, pose: Pose) {
        let Some(desk) = self.crew.workers.iter().find(|w| w.colour == colour).map(|w| w.desk) else { return };
        let s = self.shown.entry(colour).or_insert_with(|| {
            let s = Shown { guy: layer(art::GUY), desk: layer(art::DESK), frames: Default::default(), look: None, desk_on: None, desk_at: None };
            self.root.addSublayer(&s.desk);
            self.root.addSublayer(&s.guy);
            s
        });
        s.guy.setPosition(NSPoint::new(pose.x.round(), (pose.y - art::FEET).round()));
        // Whoever stands lower on the screen is nearer.
        s.guy.setZPosition(-pose.y);
        if s.look != Some((pose.frame, pose.faces_left)) {
            s.look = Some((pose.frame, pose.faces_left));
            let n = art::FRAMES.iter().position(|f| *f == pose.frame).unwrap_or(0);
            set_image(&s.guy, *s.frames[n].get_or_insert_with(|| art::guy(pose.frame, colour)));
            let turn = NSNumber::new_f64(if pose.faces_left { -1.0 } else { 1.0 });
            let _: () = unsafe { msg_send![&*s.guy, setValue: &*turn, forKeyPath: ns_string!("transform.scale.x")] };
        }
        let (x, y, _) = self.strip.desk(desk);
        if s.desk_at != Some((x, y)) {
            s.desk_at = Some((x, y));
            s.desk.setPosition(NSPoint::new(x.round(), y.round()));
            s.desk.setZPosition(-y);
        }
        let on = matches!(pose.frame, Frame::Type(_));
        if s.desk_on != Some(on) {
            s.desk_on = Some(on);
            set_image(&s.desk, self.desks[usize::from(on)]);
        }
    }

    /// One step. Returns the seconds until the next one.
    fn tick(&mut self, mtm: MainThreadMarker) -> f64 {
        let dt = self.last.elapsed().as_secs_f64();
        self.last = Instant::now();
        // A full-screen app covers them, or the display sleeps: nothing to draw.
        let asleep = unsafe { CGDisplayIsAsleep(CGMainDisplayID()) != 0 };
        if asleep || !self.window.occlusionState().contains(NSWindowOcclusionState::Visible) {
            return 2.0;
        }
        if self.looked.is_none_or(|t| t.elapsed().as_secs_f64() >= 1.0) {
            self.look(mtm);
        }
        let (moved, next) = self.crew.tick(&self.strip, dt, self.still);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        let here = &self.crew.workers;
        self.shown.retain(|colour, _| here.iter().any(|w| w.colour == *colour));
        for (colour, pose) in moved {
            self.place(colour, pose);
        }
        CATransaction::commit();
        next
    }
}

fn step() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    STAGE.with_borrow_mut(|s| {
        let Some(s) = s else { return };
        let next = s.tick(mtm);
        if let Some(t) = s.timer.take() {
            t.invalidate();
        }
        let block = RcBlock::new(|_: std::ptr::NonNull<NSTimer>| step());
        let t = unsafe { NSTimer::scheduledTimerWithTimeInterval_repeats_block(next, false, &block) };
        t.setTolerance(next * 0.1);
        s.timer = Some(t);
    });
}

/// Shows the workers or takes them away. Call it on the main thread of a running app; anywhere else it does nothing.
pub fn set(on: bool) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    if on == STAGE.with_borrow(|s| s.is_some()) {
        return;
    }
    let stage = if on { Stage::new(mtm) } else { None };
    STAGE.with_borrow_mut(|s| *s = stage);
    step();
}

/// Writes every drawing as a PNG.
pub fn pictures(folder: &str) {
    let guys = (0..crew::MOST).flat_map(|c| art::FRAMES.iter().map(move |f| (format!("{c}-{f:?}"), art::guy(*f, c))));
    for (name, image) in guys.chain([("DeskOff".to_string(), art::desk(false)), ("DeskOn".to_string(), art::desk(true))]) {
        unsafe {
            let rep: Retained<NSBitmapImageRep> = msg_send![msg_send![objc2::class!(NSBitmapImageRep), alloc], initWithCGImage: image.cast::<CGImageOpaque>()];
            if let Some(data) = rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new()) {
                let _ = std::fs::write(format!("{folder}/{name}.png"), data.to_vec());
            }
        }
        art::free(image);
    }
}

/// Only so the call above carries the type macOS expects.
#[repr(C)]
struct CGImageOpaque {
    _private: [u8; 0],
}
unsafe impl objc2::encode::RefEncode for CGImageOpaque {
    const ENCODING_REF: objc2::encode::Encoding = objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGImage", &[]));
}
