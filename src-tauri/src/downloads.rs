//! Browser downloads. Brave, Chrome and Safari publish the progress of each download
//! into the Downloads folder (it is what draws the bar on the file in Finder). Island
//! subscribes to that, so no browser extension is needed, and shows a thin line under
//! the closed notch while something downloads.

use std::ptr::null_mut;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use block2::RcBlock;
use objc2::ffi::{objc_release, objc_retain};
use objc2::msg_send;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_foundation::NSString;
use tauri::{Emitter, Manager};

use crate::Signals;

/// Downloads in progress, as retained NSProgress pointers. Properties are read only
/// while this lock is held, so a download that ends cannot be freed mid-read.
static LIVE: Mutex<Vec<usize>> = Mutex::new(Vec::new());
/// Downloads that ended since the last look: their name and whether they finished.
static ENDED: Mutex<Vec<(String, bool)>> = Mutex::new(Vec::new());

#[derive(Clone, PartialEq, serde::Serialize)]
pub struct Download {
    name: String,
    /// 0 to 1, or below 0 while the size is not known yet.
    fraction: f64,
    /// How many downloads are running.
    count: usize,
}

/// The file's name without the browser's "still downloading" ending. None until the
/// browser has named it.
unsafe fn name(p: *mut AnyObject) -> Option<String> {
    unsafe {
        let url: *mut AnyObject = msg_send![p, fileURL];
        if url.is_null() {
            return None;
        }
        let last: *mut NSString = msg_send![url, lastPathComponent];
        let mut s = last.as_ref()?.to_string();
        for end in [".crdownload", ".download", ".part"] {
            if let Some(cut) = s.strip_suffix(end) {
                s = cut.to_string();
            }
        }
        // Chrome and Brave use a placeholder name until the download is accepted.
        (!s.is_empty() && !s.starts_with("Unconfirmed ")).then_some(s)
    }
}

unsafe fn fraction(p: *mut AnyObject) -> f64 {
    unsafe {
        let total: i64 = msg_send![p, totalUnitCount];
        if total <= 0 {
            return -1.0;
        }
        let f: f64 = msg_send![p, fractionCompleted];
        f.clamp(0.0, 1.0)
    }
}

/// Starts listening for downloads. Call once, on the main thread.
pub fn subscribe() {
    unsafe {
        let (Some(progress), Some(url_cls)) = (AnyClass::get(c"NSProgress"), AnyClass::get(c"NSURL")) else { return };
        let path = NSString::from_str(&crate::actions::home().join("Downloads").to_string_lossy());
        let url: *mut AnyObject = msg_send![url_cls, fileURLWithPath: &*path, isDirectory: true];
        let handler = RcBlock::new(|p: *mut AnyObject| -> *mut AnyObject {
            if p.is_null() {
                return null_mut();
            }
            let key = objc_retain(p.cast()) as usize;
            LIVE.lock().unwrap().push(key);
            let ended = RcBlock::new(move || {
                let mut live = LIVE.lock().unwrap();
                let Some(i) = live.iter().position(|&k| k == key) else { return };
                live.remove(i);
                let p = key as *mut AnyObject;
                let done = fraction(p) >= 0.999;
                let n = name(p).unwrap_or_else(|| "A download".into());
                objc_release(p.cast());
                drop(live);
                ENDED.lock().unwrap().push((n, done));
            });
            // Handed over with its own reference: NSProgress copies it, and one small
            // block per download is left behind, which is fine.
            RcBlock::into_raw(ended).cast()
        });
        let token: *mut AnyObject = msg_send![progress, addSubscriberForFileURL: url, withPublishingHandler: &*handler];
        // The subscription lasts as long as the app.
        if !token.is_null() {
            objc_retain(token.cast());
        }
    }
}

/// Looks at the running downloads a few times a second and tells the page.
pub fn start(app: tauri::AppHandle, signals: Arc<Signals>) {
    thread::spawn(move || {
        let mut shown: Option<Download> = None;
        let mut announced: Vec<usize> = Vec::new();
        loop {
            let now = objc2::rc::autoreleasepool(|_| {
                let live = LIVE.lock().unwrap();
                announced.retain(|k| live.contains(k));
                let mut first: Option<(String, f64)> = None;
                for &k in live.iter() {
                    let p = k as *mut AnyObject;
                    let (n, f) = unsafe { (name(p), fraction(p)) };
                    // Says so once, as soon as the browser has named the file.
                    if let Some(n) = &n {
                        if !announced.contains(&k) {
                            announced.push(k);
                            signals.peek(format!("Downloading {n}"));
                        }
                    }
                    if first.is_none() {
                        first = Some((n.unwrap_or_else(|| "A download".into()), f));
                    }
                }
                first.map(|(name, fraction)| Download { name, fraction, count: live.len() })
            });
            for (n, done) in ENDED.lock().unwrap().drain(..) {
                if done {
                    signals.peek(format!("Downloaded {n}"));
                    if app.state::<crate::features::Prefs>().0.lock().unwrap().to_shelf {
                        let file = crate::actions::home().join("Downloads").join(&n);
                        crate::features::put_on_shelf(&app, &[file.to_string_lossy().into_owned()]);
                    }
                }
            }
            // Small steps are not worth a message to the page.
            let moved = match (&shown, &now) {
                (Some(a), Some(b)) => a.name != b.name || a.count != b.count || (a.fraction - b.fraction).abs() >= 0.005,
                (a, b) => a.is_some() != b.is_some(),
            };
            if moved {
                signals.downloading.store(now.is_some(), Ordering::Relaxed);
                let _ = app.emit("island-download", now.clone());
                shown = now;
            }
            thread::sleep(Duration::from_millis(if shown.is_some() { 400 } else { 1000 }));
        }
    });
}
