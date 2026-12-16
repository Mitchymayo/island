//! Where the Dock is. Uses two small macOS calls that need no permission. They are private, so if Apple
//! removes them he walks along the bottom of the screen instead.

use objc2_foundation::{NSPoint, NSRect, NSSize};
use std::ffi::{c_char, c_void};

extern "C" {
    fn dlsym(handle: *mut c_void, name: *const c_char) -> *mut c_void;
}
#[link(name = "ApplicationServices", kind = "framework")]
extern "C" {}

fn find(name: &'static std::ffi::CStr) -> Option<*mut c_void> {
    // -2 is RTLD_DEFAULT: look in everything already loaded.
    let p = unsafe { dlsym(-2isize as *mut c_void, name.as_ptr()) };
    (!p.is_null()).then_some(p)
}

/// The Dock's bar, measured from the top left of the main screen. None when it hides itself or sits at a side.
pub fn bar() -> Option<NSRect> {
    unsafe {
        let hides: extern "C" fn() -> u8 = std::mem::transmute(find(c"CoreDockGetAutoHideEnabled")?);
        let place: extern "C" fn(*mut i32, *mut i32) = std::mem::transmute(find(c"CoreDockGetOrientationAndPinning")?);
        let rect: extern "C" fn(*mut NSRect) = std::mem::transmute(find(c"CoreDockGetRect")?);
        let (mut side, mut pin) = (0, 0);
        place(&mut side, &mut pin);
        if hides() != 0 || side != 2 {
            return None;
        }
        let mut r = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(0.0, 0.0));
        rect(&mut r);
        (r.size.width > 80.0 && r.size.height > 10.0).then_some(r)
    }
}
