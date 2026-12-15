//! Everyday tools: audio output switching, grabbing text or a QR code from the screen,
//! quick notes, and a speed test.

use std::ffi::c_void;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::Arc;

use crate::actions::home;
use crate::Signals;

// ---------------------------------------------------------------------------------------
// Audio output, through Core Audio's C interface.

#[repr(C)]
pub struct Address {
    pub selector: u32,
    pub scope: u32,
    pub element: u32,
}

#[link(name = "CoreAudio", kind = "framework")]
unsafe extern "C" {
    fn AudioObjectGetPropertyDataSize(id: u32, addr: *const Address, q_size: u32, q: *const c_void, size: *mut u32) -> i32;
    pub fn AudioObjectGetPropertyData(id: u32, addr: *const Address, q_size: u32, q: *const c_void, size: *mut u32, data: *mut c_void) -> i32;
    pub fn AudioObjectSetPropertyData(id: u32, addr: *const Address, q_size: u32, q: *const c_void, size: u32, data: *const c_void) -> i32;
}
#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFStringGetCString(s: *const c_void, buf: *mut u8, len: isize, encoding: u32) -> u8;
    fn CFRelease(obj: *const c_void);
}

pub const fn code(s: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*s)
}
pub const SYSTEM: u32 = 1;
pub const GLOBAL: u32 = code(b"glob");
const OUTPUT: u32 = code(b"outp");
const DEVICES: u32 = code(b"dev#");
const DEFAULT_OUTPUT: u32 = code(b"dOut");
const STREAMS: u32 = code(b"stm#");
const NAME: u32 = code(b"lnam");
const UTF8: u32 = 0x0800_0100;

#[derive(serde::Serialize)]
pub struct Output {
    id: u32,
    name: String,
    current: bool,
}

fn default_output() -> u32 {
    let addr = Address { selector: DEFAULT_OUTPUT, scope: GLOBAL, element: 0 };
    let (mut id, mut size) = (0u32, 4u32);
    unsafe { AudioObjectGetPropertyData(SYSTEM, &addr, 0, std::ptr::null(), &mut size, (&mut id as *mut u32).cast()) };
    id
}

pub fn device_ids() -> Vec<u32> {
    let addr = Address { selector: DEVICES, scope: GLOBAL, element: 0 };
    let mut size = 0u32;
    if unsafe { AudioObjectGetPropertyDataSize(SYSTEM, &addr, 0, std::ptr::null(), &mut size) } != 0 {
        return Vec::new();
    }
    let mut ids = vec![0u32; size as usize / 4];
    if unsafe { AudioObjectGetPropertyData(SYSTEM, &addr, 0, std::ptr::null(), &mut size, ids.as_mut_ptr().cast()) } != 0 {
        return Vec::new();
    }
    ids
}

/// Whether a device plays (`outp`) or records (`inpt`).
pub fn has_streams(id: u32, scope: u32) -> bool {
    let streams = Address { selector: STREAMS, scope, element: 0 };
    let mut size = 0u32;
    unsafe { AudioObjectGetPropertyDataSize(id, &streams, 0, std::ptr::null(), &mut size) == 0 && size > 0 }
}

pub fn device_name(id: u32) -> Option<String> {
    let addr = Address { selector: NAME, scope: GLOBAL, element: 0 };
    let mut cf: *const c_void = std::ptr::null();
    let mut size = std::mem::size_of::<*const c_void>() as u32;
    if unsafe { AudioObjectGetPropertyData(id, &addr, 0, std::ptr::null(), &mut size, (&mut cf as *mut *const c_void).cast()) } != 0 || cf.is_null() {
        return None;
    }
    let mut buf = [0u8; 256];
    let ok = unsafe { CFStringGetCString(cf, buf.as_mut_ptr(), buf.len() as isize, UTF8) } != 0;
    unsafe { CFRelease(cf) };
    let len = buf.iter().position(|b| *b == 0).unwrap_or(0);
    ok.then(|| String::from_utf8_lossy(&buf[..len]).into_owned())
}

/// Every device that can play sound.
#[tauri::command(async)]
pub fn audio_outputs() -> Vec<Output> {
    let current = default_output();
    device_ids()
        .into_iter()
        .filter(|id| has_streams(*id, OUTPUT))
        .filter_map(|id| device_name(id).map(|name| Output { id, name, current: id == current }))
        .collect()
}

#[tauri::command(async)]
pub fn set_audio_output(id: u32) -> Result<Vec<Output>, String> {
    if !audio_outputs().iter().any(|o| o.id == id) {
        return Err("That device is no longer connected.".into());
    }
    let addr = Address { selector: DEFAULT_OUTPUT, scope: GLOBAL, element: 0 };
    if unsafe { AudioObjectSetPropertyData(SYSTEM, &addr, 0, std::ptr::null(), 4, (&id as *const u32).cast()) } != 0 {
        return Err("macOS did not switch to that device.".into());
    }
    Ok(audio_outputs())
}

// ---------------------------------------------------------------------------------------
// Grab text or a QR code from a part of the screen, with Apple's Vision framework.

#[link(name = "Vision", kind = "framework")]
unsafe extern "C" {}

fn read_image(path: &str) -> Option<String> {
    use objc2::msg_send;
    use objc2::rc::{autoreleasepool, Retained};
    use objc2::runtime::{AnyClass, AnyObject};
    use objc2_foundation::NSString;
    autoreleasepool(|_| unsafe {
        let nil: *mut AnyObject = std::ptr::null_mut();
        let url: *mut AnyObject = msg_send![AnyClass::get(c"NSURL")?, fileURLWithPath: &*NSString::from_str(path)];
        let options: *mut AnyObject = msg_send![AnyClass::get(c"NSDictionary")?, dictionary];
        let handler: *mut AnyObject = msg_send![AnyClass::get(c"VNImageRequestHandler")?, alloc];
        let handler: *mut AnyObject = msg_send![handler, initWithURL: url, options: options];
        let text_req: *mut AnyObject = msg_send![AnyClass::get(c"VNRecognizeTextRequest")?, new];
        let _: () = msg_send![text_req, setUsesLanguageCorrection: true];
        let code_req: *mut AnyObject = msg_send![AnyClass::get(c"VNDetectBarcodesRequest")?, new];
        let requests: *mut AnyObject = msg_send![AnyClass::get(c"NSMutableArray")?, array];
        let _: () = msg_send![requests, addObject: text_req];
        let _: () = msg_send![requests, addObject: code_req];
        let no_error: *mut *mut AnyObject = std::ptr::null_mut();
        let ok: bool = msg_send![handler, performRequests: requests, error: no_error];
        let mut lines: Vec<String> = Vec::new();
        if ok {
            // A QR code's content wins over the text around it.
            let codes: *mut AnyObject = msg_send![code_req, results];
            let n: usize = if codes.is_null() { 0 } else { msg_send![codes, count] };
            for i in 0..n {
                let obs: *mut AnyObject = msg_send![codes, objectAtIndex: i];
                let payload: Option<Retained<NSString>> = msg_send![obs, payloadStringValue];
                if let Some(p) = payload {
                    lines.push(p.to_string());
                }
            }
            if lines.is_empty() {
                let found: *mut AnyObject = msg_send![text_req, results];
                let n: usize = if found.is_null() { 0 } else { msg_send![found, count] };
                for i in 0..n {
                    let obs: *mut AnyObject = msg_send![found, objectAtIndex: i];
                    let best: *mut AnyObject = msg_send![obs, topCandidates: 1usize];
                    let first: *mut AnyObject = msg_send![best, firstObject];
                    if first.is_null() {
                        continue;
                    }
                    let s: Option<Retained<NSString>> = msg_send![first, string];
                    if let Some(s) = s {
                        lines.push(s.to_string());
                    }
                }
            }
        }
        let _: () = msg_send![handler, release];
        let _: () = msg_send![text_req, release];
        let _: () = msg_send![code_req, release];
        let _ = nil;
        (!lines.is_empty()).then(|| lines.join("\n"))
    })
}

/// Lets you drag a box on the screen, reads the text or QR code inside it and copies the
/// result. The picture is deleted straight away. macOS asks once for Screen Recording.
#[tauri::command(async)]
pub fn grab_text(signals: tauri::State<'_, Arc<Signals>>) -> Result<(), String> {
    signals.set_pinned(false);
    let shot = home().join("Library/Caches/com.mitchell.island-rs/grab.png");
    let _ = std::fs::create_dir_all(shot.parent().unwrap());
    let _ = std::fs::remove_file(&shot);
    let _ = Command::new("/usr/sbin/screencapture").args(["-i", "-x"]).arg(&shot).status();
    if !shot.exists() {
        return Ok(()); // Cancelled with Escape.
    }
    let text = read_image(&shot.to_string_lossy());
    let _ = std::fs::remove_file(&shot);
    match text {
        Some(t) => {
            let mut pb = Command::new("/usr/bin/pbcopy").stdin(Stdio::piped()).spawn().map_err(|e| e.to_string())?;
            pb.stdin.take().unwrap().write_all(t.as_bytes()).map_err(|e| e.to_string())?;
            let _ = pb.wait();
            signals.peek(format!("Copied {} characters from the screen", t.chars().count()));
        }
        None => signals.peek("No text or code found there"),
    }
    Ok(())
}

// ---------------------------------------------------------------------------------------
// Quick notes

fn notes_dir() -> std::path::PathBuf {
    let brain = home().join("Documents/operation-brain/inbox");
    if brain.is_dir() { brain } else { home().join("Documents") }
}

/// Adds one line to today's quick-notes file and says where it went.
#[tauri::command(async)]
pub fn quick_note(text: String) -> Result<String, String> {
    let text = text.trim();
    if text.is_empty() {
        return Err("Type something first.".into());
    }
    let stamp = Command::new("/bin/date").arg("+%F %H:%M").output().map_err(|e| e.to_string())?;
    let stamp = String::from_utf8_lossy(&stamp.stdout).trim().to_string();
    let (day, time) = stamp.split_once(' ').ok_or("The date could not be read.")?;
    let file = notes_dir().join(format!("{day}-quick-notes.md"));
    let new = !file.exists();
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&file).map_err(|e| e.to_string())?;
    if new {
        writeln!(f, "# Quick notes {day}\n").map_err(|e| e.to_string())?;
    }
    writeln!(f, "- {time} {}", text.replace('\n', " ")).map_err(|e| e.to_string())?;
    Ok(file.file_name().unwrap().to_string_lossy().into_owned())
}

// ---------------------------------------------------------------------------------------
// Speed test, with the tool that ships with macOS. Takes about 15 seconds.

#[tauri::command(async)]
pub fn speed_test(signals: tauri::State<'_, Arc<Signals>>) -> Result<String, String> {
    let out = Command::new("/usr/bin/networkQuality").arg("-c").stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "The speed test gave no result. Check the connection.".to_string())?;
    let mbps = |k: &str| v.get(k).and_then(|x| x.as_f64()).map(|b| b / 1e6);
    let (Some(down), Some(up)) = (mbps("dl_throughput"), mbps("ul_throughput")) else { return Err("The speed test gave no result.".into()) };
    let line = format!("Down {down:.0} Mbps, up {up:.0} Mbps");
    signals.peek(line.clone());
    Ok(line)
}
