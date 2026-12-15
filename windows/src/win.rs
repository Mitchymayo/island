//! The calls into Windows itself. Everything unsafe is in this file and in `clips`.

use std::ptr::null_mut;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HWND, LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTOPRIMARY};
use windows_sys::Win32::System::Diagnostics::Debug::MessageBeep;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// False when Island is already running. The mutex lives as long as the process.
pub fn only_copy() -> bool {
    unsafe {
        let handle = CreateMutexW(null_mut(), 0, wide("com.mitchell.island").as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(handle);
            return false;
        }
    }
    true
}

/// The main screen, in real pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Screen {
    pub center: i32,
    /// Where the free area starts: under a taskbar that is docked at the top.
    pub top: i32,
    pub scale: f64,
}
impl Default for Screen {
    fn default() -> Self {
        Self { center: 0, top: 0, scale: 1.0 }
    }
}

fn monitor(handle: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> Option<MONITORINFO> {
    let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
    info.cbSize = size_of::<MONITORINFO>() as u32;
    (unsafe { GetMonitorInfoW(handle, &mut info) } != 0).then_some(info)
}

pub fn main_screen() -> Screen {
    let handle = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let Some(info) = monitor(handle) else { return Screen::default() };
    // The taskbar window is always on the main screen, so its DPI is that screen's.
    let dpi = unsafe {
        let bar = FindWindowW(wide("Shell_TrayWnd").as_ptr(), null_mut());
        if bar.is_null() { 96 } else { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(bar) }
    };
    Screen { center: (info.rcMonitor.left + info.rcMonitor.right) / 2, top: info.rcWork.top, scale: f64::from(dpi.max(96)) / 96.0 }
}

pub fn pointer() -> (i32, i32) {
    let mut p = POINT { x: 0, y: 0 };
    unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub fn pressed() -> bool {
    unsafe { GetAsyncKeyState(i32::from(VK_LBUTTON)) < 0 }
}

/// Shows or hides the panel's window without taking the keyboard from the app in front.
pub fn show(hwnd: isize, on: bool) {
    unsafe { ShowWindow(hwnd as HWND, if on { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

pub fn front() -> isize {
    unsafe { GetForegroundWindow() as isize }
}

pub fn focus(hwnd: isize) {
    unsafe {
        if hwnd != 0 && IsWindow(hwnd as HWND) != 0 {
            SetForegroundWindow(hwnd as HWND);
        }
    }
}

/// While closed, clicks go to whatever is behind the panel's window. It also stays out of
/// the Alt+Tab list.
pub fn click_through(hwnd: isize, on: bool) {
    unsafe {
        let hwnd = hwnd as HWND;
        let mut style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 | WS_EX_LAYERED | WS_EX_TOOLWINDOW;
        style &= !WS_EX_APPWINDOW;
        style = if on { style | WS_EX_TRANSPARENT } else { style & !WS_EX_TRANSPARENT };
        SetWindowLongW(hwnd, GWL_EXSTYLE, style as i32);
    }
}

/// True while the app in front is being moved or resized with the mouse.
pub fn dragging_window() -> bool {
    unsafe {
        let mut info: GUITHREADINFO = std::mem::zeroed();
        info.cbSize = size_of::<GUITHREADINFO>() as u32;
        let thread = GetWindowThreadProcessId(GetForegroundWindow(), null_mut());
        GetGUIThreadInfo(thread, &mut info) != 0 && info.flags & GUI_INMOVESIZE != 0
    }
}

/// True while the app in front covers the whole main screen: a game, a film, a slide show.
pub fn full_screen_app(own: isize) -> bool {
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null() || front as isize == own || front == GetDesktopWindow() || front == GetShellWindow() {
            return false;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(front, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        // The desktop itself covers the screen too.
        if ["WorkerW", "Progman"].contains(&String::from_utf16_lossy(&class[..n]).as_str()) {
            return false;
        }
        let handle = MonitorFromWindow(front, MONITOR_DEFAULTTOPRIMARY);
        if handle != MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) {
            return false;
        }
        let Some(info) = monitor(handle) else { return false };
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(front, &mut r);
        let m = info.rcMonitor;
        // A maximized window also reaches past the edges, but it keeps its caption.
        let caption = GetWindowLongW(front, GWL_STYLE) as u32 & WS_CAPTION == WS_CAPTION;
        !caption && r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }
}

pub fn battery() -> (Option<u8>, &'static str) {
    let mut s: SYSTEM_POWER_STATUS = unsafe { std::mem::zeroed() };
    if unsafe { GetSystemPowerStatus(&mut s) } == 0 || s.BatteryFlag & 128 != 0 || s.BatteryLifePercent > 100 {
        return (None, "battery");
    }
    let state = if s.BatteryFlag & 8 != 0 { "charging" } else if s.ACLineStatus == 1 { "plugged" } else { "battery" };
    (Some(s.BatteryLifePercent), state)
}

pub fn chime() {
    unsafe { MessageBeep(MB_ICONASTERISK) };
}

/// Brings the first visible window of one of these processes to the front.
pub fn focus_process(pids: &[u32]) -> bool {
    struct Search {
        pid: u32,
        found: HWND,
    }
    unsafe extern "system" fn look(hwnd: HWND, data: LPARAM) -> i32 {
        let search = unsafe { &mut *(data as *mut Search) };
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
        if pid == search.pid && unsafe { IsWindowVisible(hwnd) != 0 && GetWindowTextLengthW(hwnd) > 0 } {
            search.found = hwnd;
            return 0;
        }
        1
    }
    for &pid in pids {
        let mut search = Search { pid, found: null_mut() };
        unsafe { EnumWindows(Some(look), &mut search as *mut Search as LPARAM) };
        if !search.found.is_null() {
            unsafe {
                if IsIconic(search.found) != 0 {
                    ShowWindow(search.found, SW_RESTORE);
                }
                return SetForegroundWindow(search.found) != 0;
            }
        }
    }
    false
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

pub fn starts_with_windows() -> bool {
    winreg::HKCU.open_subkey(RUN).and_then(|k| k.get_value::<String, _>("Island")).is_ok()
}

pub fn set_starts_with_windows(on: bool) {
    let Ok((key, _)) = winreg::HKCU.create_subkey(RUN) else { return };
    if !on {
        let _ = key.delete_value("Island");
    } else if let Ok(exe) = std::env::current_exe() {
        let _ = key.set_value("Island", &format!("\"{}\"", exe.display()));
    }
}
