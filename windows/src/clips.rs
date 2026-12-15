//! Clipboard history: text only, kept in memory, gone when Island quits. Anything a password
//! manager marks as private is skipped.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::thread;
use std::time::Duration;

use tauri::Manager;
use windows_sys::Win32::Foundation::HGLOBAL;
use windows_sys::Win32::System::DataExchange::*;

use crate::win::wide;

pub struct Clips(Mutex<VecDeque<String>>);

const LIMIT: usize = 30;
/// The marks Windows defines for "do not keep this".
const SKIP: &str = "ExcludeClipboardContentFromMonitorProcessing";
const HISTORY: &str = "CanIncludeInClipboardHistory";

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GlobalLock(mem: HGLOBAL) -> *mut core::ffi::c_void;
    fn GlobalUnlock(mem: HGLOBAL) -> i32;
}

fn private() -> bool {
    unsafe {
        if IsClipboardFormatAvailable(RegisterClipboardFormatW(wide(SKIP).as_ptr())) != 0 {
            return true;
        }
        // This one holds a number, and 0 means "leave me out".
        let format = RegisterClipboardFormatW(wide(HISTORY).as_ptr());
        if IsClipboardFormatAvailable(format) == 0 {
            return false;
        }
        // If the mark is there but cannot be read, the text is left out to be safe.
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return true;
        }
        let data = GetClipboardData(format);
        let value = if data.is_null() { std::ptr::null_mut() } else { GlobalLock(data) };
        let out = value.is_null() || *(value as *const u32) == 0;
        if !value.is_null() {
            GlobalUnlock(data);
        }
        CloseClipboard();
        out
    }
}

pub fn start(app: &tauri::App) {
    app.manage(Clips(Mutex::new(VecDeque::new())));
    let app = app.handle().clone();
    // The change counter costs next to nothing to read.
    thread::spawn(move || {
        let mut seen = unsafe { GetClipboardSequenceNumber() };
        loop {
            thread::sleep(Duration::from_millis(500));
            let now = unsafe { GetClipboardSequenceNumber() };
            if now == seen {
                continue;
            }
            seen = now;
            if private() {
                continue;
            }
            let Ok(text) = arboard::Clipboard::new().and_then(|mut c| c.get_text()) else { continue };
            if text.trim().is_empty() || text.len() > 200_000 {
                continue;
            }
            let clips = app.state::<Clips>();
            let mut list = clips.0.lock().unwrap();
            list.retain(|t| *t != text);
            list.push_front(text);
            list.truncate(LIMIT);
        }
    });
}

#[derive(serde::Serialize)]
pub struct Clip {
    id: usize,
    preview: String,
    chars: usize,
}

#[tauri::command]
pub fn clip_list(clips: tauri::State<'_, Clips>) -> Vec<Clip> {
    let list = clips.0.lock().unwrap();
    list.iter().enumerate().map(|(id, t)| Clip { id, preview: t.trim().chars().take(240).collect(), chars: t.chars().count() }).collect()
}

#[tauri::command]
pub fn clip_copy(id: usize, clips: tauri::State<'_, Clips>) -> Result<(), String> {
    let mut list = clips.0.lock().unwrap();
    let text = list.get(id).cloned().ok_or("That entry is gone.")?;
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text.clone())).map_err(|_| "Windows did not let Island copy that. Try again.")?;
    list.remove(id);
    list.push_front(text);
    Ok(())
}

#[tauri::command]
pub fn clip_clear(clips: tauri::State<'_, Clips>) {
    clips.0.lock().unwrap().clear();
}
