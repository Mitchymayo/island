//! Draws him and his desk once, at launch, into small pictures. After that, moving him costs almost nothing.

use crate::walker::Frame;
use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::f64::consts::PI;
use std::ffi::c_void;

pub type Image = *mut c_void;
type Ctx = *mut c_void;

#[link(name = "CoreGraphics", kind = "framework")]
extern "C" {
    fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
    fn CGColorSpaceRelease(s: *mut c_void);
    fn CGBitmapContextCreate(data: *mut c_void, w: usize, h: usize, bits: usize, row: usize, space: *mut c_void, info: u32) -> Ctx;
    fn CGBitmapContextCreateImage(c: Ctx) -> Image;
    fn CGContextRelease(c: Ctx);
    fn CGImageRelease(i: Image);
    fn CGContextScaleCTM(c: Ctx, x: f64, y: f64);
    fn CGContextSetRGBFillColor(c: Ctx, r: f64, g: f64, b: f64, a: f64);
    fn CGContextSetRGBStrokeColor(c: Ctx, r: f64, g: f64, b: f64, a: f64);
    fn CGContextSetLineWidth(c: Ctx, w: f64);
    fn CGContextSetLineCap(c: Ctx, cap: i32);
    fn CGContextSetLineJoin(c: Ctx, join: i32);
    fn CGContextBeginPath(c: Ctx);
    fn CGContextMoveToPoint(c: Ctx, x: f64, y: f64);
    fn CGContextAddLineToPoint(c: Ctx, x: f64, y: f64);
    fn CGContextAddArc(c: Ctx, x: f64, y: f64, r: f64, a: f64, b: f64, clockwise: i32);
    fn CGContextAddPath(c: Ctx, p: *mut c_void);
    fn CGContextFillPath(c: Ctx);
    fn CGContextStrokePath(c: Ctx);
    fn CGContextClip(c: Ctx);
    fn CGContextFillRect(c: Ctx, r: NSRect);
    fn CGContextSaveGState(c: Ctx);
    fn CGContextRestoreGState(c: Ctx);
    fn CGPathCreateWithRoundedRect(r: NSRect, w: f64, h: f64, t: *const c_void) -> *mut c_void;
    fn CGPathRelease(p: *mut c_void);
}

const INK: u32 = 0x566076;
const SHIRT: u32 = 0x23262f;
const SHIRT_LIGHT: u32 = 0x3d4250;
const TROUSERS: u32 = 0x343946;
const HAIR: u32 = 0x2a2d37;
const HAIR_LIGHT: u32 = 0x6b758c;
const BLACK: u32 = 0x16181f;
const EDGE: u32 = 0x4a5060;
const LIGHT: u32 = 0x4cc9ff;

/// Body, and the arm further away: one pair for each of the eight.
const BODIES: [(u32, u32); 8] = [
    (0x6f9cf0, 0x5581d6),
    (0xf0655e, 0xcc4a45),
    (0x4fc27a, 0x3a9e5f),
    (0xf59e3d, 0xd07f24),
    (0xa77bf3, 0x885cd4),
    (0xf27fb9, 0xd0619b),
    (0xf1cf4b, 0xcfae2f),
    (0x3cc6cb, 0x2aa0a5),
];

/// Size of his picture, and how far above its bottom edge his feet are.
pub const GUY: (f64, f64) = (64.0, 84.0);
pub const FEET: f64 = 3.0;
pub const DESK: (f64, f64) = (80.0, 50.0);
/// How far behind the front of his desk he sits.
pub const BEHIND: f64 = 8.0;

struct Pen(Ctx);

fn rect(x: f64, y: f64, w: f64, h: f64) -> NSRect {
    NSRect::new(NSPoint::new(x, y), NSSize::new(w, h))
}

impl Pen {
    fn fill_colour(&self, c: u32) {
        let f = |s: u32| f64::from(c >> s & 255) / 255.0;
        unsafe { CGContextSetRGBFillColor(self.0, f(16), f(8), f(0), 1.0) }
    }
    fn line_colour(&self, c: u32, w: f64) {
        let f = |s: u32| f64::from(c >> s & 255) / 255.0;
        unsafe {
            CGContextSetRGBStrokeColor(self.0, f(16), f(8), f(0), 1.0);
            CGContextSetLineWidth(self.0, w);
        }
    }
    fn round(&self, r: NSRect, k: f64) {
        unsafe {
            let k = k.min(r.size.width / 2.0).min(r.size.height / 2.0);
            let p = CGPathCreateWithRoundedRect(r, k, k, std::ptr::null());
            CGContextBeginPath(self.0);
            CGContextAddPath(self.0, p);
            CGPathRelease(p);
        }
    }
    /// A filled rounded box with an ink outline.
    fn boxed(&self, r: NSRect, k: f64, c: u32) {
        self.round(r, k);
        self.fill_colour(c);
        unsafe { CGContextFillPath(self.0) };
        self.round(r, k);
        self.line_colour(INK, 2.0);
        unsafe { CGContextStrokePath(self.0) };
    }
    fn trace(&self, p: &[(f64, f64)]) {
        unsafe {
            CGContextBeginPath(self.0);
            CGContextMoveToPoint(self.0, p[0].0, p[0].1);
            p[1..].iter().for_each(|q| CGContextAddLineToPoint(self.0, q.0, q.1));
        }
    }
    fn line(&self, p: &[(f64, f64)], c: u32, w: f64) {
        self.trace(p);
        self.line_colour(c, w);
        unsafe { CGContextStrokePath(self.0) };
    }
    /// An arm or a leg: an ink line with a thinner coloured one on top.
    fn limb(&self, p: &[(f64, f64)], c: u32) {
        self.line(p, INK, 7.0);
        self.line(p, c, 3.6);
    }
    /// A black box with a paler edge, so it still shows on a dark wallpaper.
    fn dark(&self, r: NSRect, k: f64) {
        self.round(r, k);
        self.fill_colour(BLACK);
        unsafe { CGContextFillPath(self.0) };
        self.round(r, k);
        self.line_colour(EDGE, 1.4);
        unsafe { CGContextStrokePath(self.0) };
    }
    fn body(&self, up: f64, skin: u32) {
        self.boxed(rect(18.0, 10.0 + up, 28.0, 35.0), 13.0, skin);
        unsafe {
            CGContextSaveGState(self.0);
            self.round(rect(19.0, 11.0 + up, 26.0, 33.0), 12.0);
            CGContextClip(self.0);
            self.fill_colour(SHIRT);
            CGContextFillRect(self.0, rect(18.0, 10.0 + up, 28.0, 13.5));
            self.fill_colour(SHIRT_LIGHT);
            CGContextFillRect(self.0, rect(18.0, 22.0 + up, 28.0, 1.6));
            CGContextRestoreGState(self.0);
        }
    }
    /// Black spikes, with a few paler strands.
    fn hair(&self, p: &[(f64, f64)], up: f64) {
        let mut p: Vec<_> = p.iter().map(|q| (q.0, q.1 + up)).collect();
        self.trace(&p);
        self.fill_colour(HAIR);
        unsafe { CGContextFillPath(self.0) };
        p.push(p[0]);
        self.line(&p, INK, 1.8);
        for q in [[(21.5, 41.0), (20.5, 45.0)], [(26.0, 45.0), (26.5, 49.5)], [(34.0, 45.5), (35.5, 50.5)]] {
            self.line(&q.map(|(x, y)| (x, y + up)), HAIR_LIGHT, 1.2);
        }
    }
    fn dot(&self, x: f64, y: f64, r: f64, c: u32) {
        unsafe {
            CGContextBeginPath(self.0);
            CGContextAddArc(self.0, x, y, r, 0.0, 2.0 * PI, 0);
        }
        self.fill_colour(c);
        unsafe { CGContextFillPath(self.0) };
    }
}

/// Working: he faces us from behind his screen, so only his top half shows.
fn at_desk(p: &Pen, hand: u8, skin: u32) {
    let (up, n) = (14.0, f64::from(hand));
    p.dark(rect(15.0, 14.0, 34.0, 26.0), 6.0);
    p.limb(&[(21.0, 25.0 + up), (12.0, 18.0 + up), (14.0, 20.0 + up + n * 3.0)], skin);
    p.limb(&[(43.0, 25.0 + up), (52.0, 18.0 + up), (50.0, 23.0 + up - n * 3.0)], skin);
    p.body(up, skin);
    p.hair(&[(17.5, 33.0), (13.0, 41.0), (18.0, 42.5), (15.5, 49.5), (23.0, 47.5), (25.5, 55.0), (31.5, 49.5), (37.5, 55.0), (40.5, 47.5), (48.0, 49.5), (46.0, 42.5), (51.0, 41.0), (46.5, 33.0), (43.0, 38.5), (39.5, 35.5), (35.5, 39.0), (32.0, 35.5), (28.0, 39.0), (24.5, 35.5), (21.0, 38.5)], up);
    for x in [27.5, 36.5] {
        p.dot(x, 30.5 + up, 2.1, BLACK);
        p.dot(x + 0.7, 31.3 + up, 0.7, 0xffffff);
    }
}

/// Draws at twice the size, for sharp edges on a Retina screen.
fn picture(size: (f64, f64), draw: impl Fn(&Pen)) -> Image {
    unsafe {
        let space = CGColorSpaceCreateDeviceRGB();
        // 8-bit RGBA with premultiplied alpha.
        let c = CGBitmapContextCreate(std::ptr::null_mut(), (size.0 * 2.0) as usize, (size.1 * 2.0) as usize, 8, 0, space, 1);
        CGColorSpaceRelease(space);
        CGContextScaleCTM(c, 2.0, 2.0);
        CGContextSetLineCap(c, 1);
        CGContextSetLineJoin(c, 1);
        draw(&Pen(c));
        let image = CGBitmapContextCreateImage(c);
        CGContextRelease(c);
        image
    }
}

pub const FRAMES: [Frame; 12] = [
    Frame::Stand,
    Frame::Blink,
    Frame::Walk(0),
    Frame::Walk(1),
    Frame::Walk(2),
    Frame::Walk(3),
    Frame::Sit,
    Frame::Type(0),
    Frame::Type(1),
    Frame::Wave(0),
    Frame::Wave(1),
    Frame::Hop,
];

/// Facing right. The layer that shows it turns it round.
pub fn guy(frame: Frame, colour: usize) -> Image {
    let (skin, skin_dark) = BODIES[colour % BODIES.len()];
    picture(GUY, |p| {
        if let Frame::Type(hand) = frame {
            return at_desk(p, hand, skin);
        }
        let (mut up, mut seated) = (0.0, false);
        // Feet, then hands, as (x, y). The far one first.
        let (mut far_foot, mut near_foot) = ((36.0, FEET + 2.0), (27.0, FEET + 2.0));
        let (mut far_hand, mut near_hand) = ((47.0, 19.0), (19.0, 18.0));
        match frame {
            Frame::Stand | Frame::Blink => {}
            Frame::Walk(n) => {
                let (a, lift): (f64, f64) = [(7.0, 0.0), (2.0, 3.0), (-7.0, 0.0), (-2.0, 3.0)][n as usize % 4];
                let first = n < 2;
                far_foot = (32.0 + a, FEET + 2.0 + if first { 0.0 } else { lift });
                near_foot = (32.0 - a, FEET + 2.0 + if first { lift } else { 0.0 });
                far_hand = (45.0 - a * 0.5, 20.0);
                near_hand = (20.0 + a * 0.7, 18.0);
                up = if lift > 0.0 { 1.5 } else { 0.0 };
            }
            Frame::Sit => {
                up = -7.0;
                far_foot = (51.0, FEET + 2.0);
                near_foot = (47.0, FEET + 2.0);
                far_hand = (45.0, 12.0);
                near_hand = (21.0, 8.0);
                seated = true;
            }
            Frame::Type(_) => {}
            Frame::Wave(n) => {
                far_hand = (56.0 + f64::from(n) * 3.0, 32.0 - f64::from(n) * 5.0);
            }
            Frame::Hop => {
                far_foot = (41.0, FEET + 5.0);
                near_foot = (24.0, FEET + 3.0);
                far_hand = (51.0, 34.0);
                near_hand = (13.0, 33.0);
            }
        }
        let hip = 13.0 + up;
        let leg = |x: f64, foot: (f64, f64)| {
            let path = if seated { vec![(x, hip), (foot.0, hip), foot] } else { vec![(x, hip), foot] };
            p.limb(&path, TROUSERS);
            p.line(&[foot, (foot.0 + 3.0, foot.1)], INK, 6.0);
            p.line(&[foot, (foot.0 + 3.0, foot.1)], BLACK, 3.4);
        };
        let shoulder = 24.0 + up;
        leg(36.0, far_foot);
        p.limb(&[(42.0, shoulder), far_hand], skin_dark);
        p.body(up, skin);
        leg(27.0, near_foot);
        p.hair(&[(17.5, 33.0), (13.0, 41.0), (18.5, 42.0), (15.5, 50.0), (23.5, 47.5), (25.0, 56.0), (31.0, 49.5), (36.5, 56.5), (38.5, 48.0), (46.0, 51.0), (44.5, 43.5), (49.5, 41.5), (45.5, 36.0), (42.0, 39.5), (38.0, 35.5), (34.0, 39.5), (29.5, 36.0), (26.0, 39.0), (22.0, 33.0)], up);
        // Face. He looks the way he is going.
        let eye = 30.5 + up;
        for x in [35.0, 42.0] {
            if frame == Frame::Blink {
                p.line(&[(x - 1.8, eye), (x + 1.8, eye)], BLACK, 1.6);
            } else {
                p.dot(x, eye, 2.1, BLACK);
                p.dot(x + 0.7, eye + 0.8, 0.7, 0xffffff);
            }
        }
        p.limb(&[(23.0, shoulder), near_hand], skin);
        if let Frame::Wave(_) = frame {
            p.boxed(rect(21.0, 62.0, 22.0, 19.0), 7.0, 0xffffff);
            p.line(&[(32.0, 77.0), (32.0, 71.5)], 0xd92d3a, 3.2);
            p.dot(32.0, 66.5, 1.8, 0xd92d3a);
        }
    })
}

/// The desk from the front: its panel and the back of the screen face us.
pub fn desk(on: bool) -> Image {
    picture(DESK, |p| {
        p.dark(rect(5.0, 1.0, 70.0, 19.0), 2.0);
        p.dark(rect(1.5, 18.5, 77.0, 4.5), 1.5);
        p.line(&[(8.0, 16.5), (72.0, 16.5)], if on { LIGHT } else { EDGE }, 1.4);
        p.line(&[(40.0, 23.0), (40.0, 30.0)], EDGE, 4.0);
        p.line(&[(33.0, 24.0), (47.0, 24.0)], EDGE, 2.4);
        let screen = rect(21.0, 26.0, 38.0, 16.0);
        if on {
            // The screen lights up the air around its edge.
            p.round(rect(19.5, 24.5, 41.0, 19.0), 4.0);
            unsafe {
                CGContextSetRGBStrokeColor(p.0, 0.3, 0.79, 1.0, 0.45);
                CGContextSetLineWidth(p.0, 3.0);
                CGContextStrokePath(p.0);
            }
        }
        p.dark(screen, 2.5);
        p.dot(40.0, 34.0, 2.0, if on { LIGHT } else { EDGE });
    })
}

pub fn free(image: Image) {
    unsafe { CGImageRelease(image) };
}
