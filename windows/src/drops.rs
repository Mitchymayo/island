//! Catches files dragged onto the panel.
//!
//! The web view can take drops itself, but on some launches its inner windows are not
//! registered for them and the files are ignored. So a see-through window of our own lies over
//! the panel while something is being dragged, and only then.

use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::sync::OnceLock;
use std::thread;

use tauri::Emitter;
use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Shell::{DragAcceptFiles, DragFinish, DragQueryFileW, HDROP};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

use crate::win::{pointer, wide, Screen};

static WINDOW: AtomicIsize = AtomicIsize::new(0);
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

pub fn start(app: tauri::AppHandle) {
    let _ = APP.set(app);
    thread::spawn(|| unsafe {
        let class = wide("Island drops");
        let mut wc: WNDCLASSW = std::mem::zeroed();
        wc.lpfnWndProc = Some(on_message);
        wc.lpszClassName = class.as_ptr();
        RegisterClassW(&wc);
        let style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(style, class.as_ptr(), class.as_ptr(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), null_mut(), null());
        // Not fully see-through: Windows skips such a window when it looks for the one under the pointer.
        SetLayeredWindowAttributes(hwnd, 0, 1, LWA_ALPHA);
        DragAcceptFiles(hwnd, 1);
        WINDOW.store(hwnd as isize, Ordering::Relaxed);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            DispatchMessageW(&msg);
        }
    });
}

/// Lays the window over the panel, `width` by `height` points at the top of the screen.
pub fn cover(screen: Screen, width: f64, height: f64) {
    let (w, h) = ((width * screen.scale) as i32, (height * screen.scale) as i32);
    let hwnd = WINDOW.load(Ordering::Relaxed) as HWND;
    unsafe { SetWindowPos(hwnd, HWND_TOPMOST, screen.center - w / 2, screen.top, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW | SWP_ASYNCWINDOWPOS) };
}

pub fn uncover() {
    unsafe { ShowWindowAsync(WINDOW.load(Ordering::Relaxed) as HWND, SW_HIDE) };
}

/// Which half of the panel the pointer is on.
pub fn side(center: i32) -> &'static str {
    if pointer().0 > center { "claude" } else { "shelf" }
}

unsafe extern "system" fn on_message(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg != WM_DROPFILES {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let files = wparam as HDROP;
    let paths: Vec<String> = unsafe {
        let count = DragQueryFileW(files, u32::MAX, null_mut(), 0);
        let one = |i| {
            let mut name = vec![0u16; DragQueryFileW(files, i, null_mut(), 0) as usize + 1];
            let len = DragQueryFileW(files, i, name.as_mut_ptr(), name.len() as u32);
            String::from_utf16_lossy(&name[..len as usize])
        };
        (0..count).map(one).collect()
    };
    unsafe { DragFinish(files) };
    if let Some(app) = APP.get() {
        let _ = app.emit("island-drop", (side(crate::win::main_screen().center), paths));
    }
    0
}
