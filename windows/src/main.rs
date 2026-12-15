//! Island for Windows. There is no notch, so a small handle sits at the top centre of the
//! main screen and the panel drops down from it. The panel itself and the Agency tab are the
//! same code as on the Mac; this crate is the window around them and the Windows parts.
#![windows_subsystem = "windows"]

use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use sysinfo::{Disks, System};
use tauri::{Emitter, Manager, PhysicalPosition, PhysicalSize};

mod actions;
#[path = "../../src-tauri/src/agency.rs"]
mod agency;
mod clips;
mod drops;
mod info;
mod shelf;
mod win;

const WIN_W: f64 = 460.0;
const PANEL_W: f64 = 440.0;
const PANEL_H: f64 = 252.0;
/// The most the panel may grow for a long list, as on the Mac.
const MAX_EXTRA: f64 = 400.0;
/// The window is a little taller than the panel, for its shadow.
const ROOM: f64 = 40.0;
/// The bar at the top edge: what the pointer has to reach.
const HANDLE_W: f64 = 120.0;
const HANDLE_H: f64 = 5.0;
const PEEK_W: f64 = 320.0;
/// Resting on the bar this long opens the panel. Longer than on the Mac, because browser tabs
/// and title bars of maximized windows are right behind it.
const OPEN_DWELL: Duration = Duration::from_millis(600);
const REST_DWELL: Duration = Duration::from_millis(280);
/// Slower than this, in points a second, counts as resting.
const REST_SPEED: f64 = 90.0;
const CLOSE_DELAY: Duration = Duration::from_millis(300);
const KEEP_MARGIN: f64 = 20.0;
/// Time the closing animation needs before the window may shrink.
const SETTLE: Duration = Duration::from_millis(380);

/// What other threads ask the closed panel to show, and what keeps the open one open.
#[derive(Default)]
pub struct Signals {
    peek: Mutex<Option<(String, Instant)>>,
    attention: AtomicBool,
    pinned: AtomicBool,
    timer: AtomicBool,
    extra: AtomicU32,
    /// The window that had the keyboard before the panel opened.
    before: AtomicIsize,
}

impl Signals {
    /// Shows one line at the top of the screen for a few seconds.
    pub fn peek(&self, text: impl Into<String>) {
        *self.peek.lock().unwrap() = Some((text.into(), Instant::now() + Duration::from_millis(4500)));
    }
    pub fn set_timer(&self, on: bool) {
        self.timer.store(on, Ordering::Relaxed);
    }
}

type Shared<'a> = tauri::State<'a, Arc<Signals>>;

#[tauri::command]
fn set_panel_extra(px: f64, signals: Shared<'_>) {
    signals.extra.store(px.clamp(0.0, MAX_EXTRA).round() as u32, Ordering::Relaxed);
}

#[tauri::command]
fn set_pinned(on: bool, signals: Shared<'_>) {
    signals.pinned.store(on, Ordering::Relaxed);
}

#[tauri::command]
fn is_expanded(open: tauri::State<'_, Arc<AtomicBool>>) -> bool {
    open.load(Ordering::Relaxed)
}

#[derive(serde::Serialize)]
struct Layout {
    notch_w: f64,
    notch_h: f64,
    peek_w: f64,
    wing: f64,
}

#[tauri::command]
fn layout() -> Layout {
    Layout { notch_w: HANDLE_W, notch_h: HANDLE_H, peek_w: PEEK_W, wing: 64.0 }
}

fn main() {
    if !win::only_copy() {
        return;
    }
    tauri::Builder::default()
        .invoke_handler(tauri::generate_handler![
            set_panel_extra,
            set_pinned,
            is_expanded,
            layout,
            info::timer_start,
            info::timer_cancel,
            info::timer_remaining,
            info::top_apps,
            info::top_memory,
            info::quit_app,
            clips::clip_list,
            clips::clip_copy,
            clips::clip_clear,
            shelf::shelf_list,
            shelf::shelf_add,
            shelf::shelf_remove,
            shelf::shelf_clear,
            shelf::shelf_drag,
            shelf::reveal,
            shelf::is_dir,
            actions::projects,
            actions::pick_folder,
            actions::launch_claude,
            actions::focus_session,
            agency::agency_workers,
            agency::agency_check,
            agency::agency_launch,
            agency::agency_rewrite,
            agency::agency_open,
            agency::agency_stop,
            agency::agency_clear
        ])
        .setup(|app| {
            let signals = Arc::new(Signals::default());
            let open = Arc::new(AtomicBool::new(false));
            app.manage(signals.clone());
            app.manage(open.clone());
            app.manage(info::Timer::default());
            app.manage(info::Procs(Mutex::new((System::new(), Vec::new()))));
            shelf::start(app);
            clips::start(app);
            drops::start(app.handle().clone());
            tray(app, signals.clone())?;
            shortcut(app, signals.clone());
            background(app.handle().clone(), signals.clone());
            stats(app.handle().clone(), open.clone());

            let window = app.get_webview_window("main").expect("the panel's window");
            let app = app.handle().clone();
            thread::spawn(move || hover(app, window, signals, open));
            Ok(())
        })
        // Alt+F4 in the panel must not end the app.
        .on_window_event(|_, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
            }
        })
        .run(tauri::generate_context!())
        .expect("error while running Island");
}

/// Watches the pointer, opens and closes the panel, and tells the page what to show.
fn hover(app: tauri::AppHandle, window: tauri::WebviewWindow, signals: Arc<Signals>, open_flag: Arc<AtomicBool>) {
    let Ok(hwnd) = window.hwnd().map(|h| h.0 as isize) else { return };
    let mut screen = win::Screen::default();
    let mut checked: Option<Instant> = None;
    let mut hidden = true;
    let (mut inside, mut rest, mut outside): (Option<Instant>, Option<Instant>, Option<Instant>) = (None, None, None);
    let mut last = (win::pointer(), Instant::now());
    let mut height = 0.0;
    let mut shrink_at: Option<Instant> = None;
    let (mut peek, mut attention, mut timer) = (None::<String>, false, false);
    let mut was_down = false;
    let mut declined = false;
    // Something is dragged in from outside: the button went down away from the open panel.
    let mut from_outside = false;
    let mut dragging: Option<&str> = None;
    let mut uncover_at: Option<Instant> = None;
    win::click_through(hwnd, true);

    loop {
        // Follow the screen's size, its scaling, and an app going full screen.
        if checked.is_none_or(|t| t.elapsed() > Duration::from_secs(1)) {
            checked = Some(Instant::now());
            let now = win::main_screen();
            if now != screen {
                screen = now;
                height = 0.0; // Placed again below.
            }
            let hide = win::full_screen_app(hwnd) && !open_flag.load(Ordering::Relaxed);
            if hide != hidden {
                hidden = hide;
                win::show(hwnd, !hide);
            }
        }
        let scale = screen.scale;
        let (px, py) = win::pointer();
        let dx = (px as f64 - screen.center as f64).abs() / scale;
        let down = (py - screen.top) as f64 / scale;
        let pressed = win::pressed();
        let clicked = pressed && !was_down;
        was_down = pressed;

        let secs = last.1.elapsed().as_secs_f64().max(0.001);
        let speed = (((px - last.0.0) as f64).powi(2) + ((py - last.0.1) as f64).powi(2)).sqrt() / scale / secs;
        last = ((px, py), Instant::now());

        let extra = signals.extra.load(Ordering::Relaxed) as f64;
        let pinned = signals.pinned.load(Ordering::Relaxed);
        let mut open = open_flag.load(Ordering::Relaxed);
        let on_handle = !hidden && dx <= HANDLE_W / 2.0 && (-2.0..=HANDLE_H).contains(&down);
        let on_panel = dx <= PANEL_W / 2.0 + KEEP_MARGIN && (-2.0..=PANEL_H + extra + KEEP_MARGIN).contains(&down);

        if !open {
            // A click at the top edge is meant for the window behind the bar, and a window being
            // dragged there is about to be maximized. Neither opens the panel.
            if clicked || (on_handle && pressed && win::dragging_window()) {
                declined = true;
            }
            declined &= on_handle;
            if pinned || (on_handle && !declined) {
                let since = *inside.get_or_insert_with(Instant::now);
                let resting = speed < REST_SPEED && !pressed;
                let rested = if resting { rest.get_or_insert_with(Instant::now).elapsed() >= REST_DWELL } else { rest = None; false };
                // A file dragged up to the bar opens it after the longer wait.
                if pinned || rested || since.elapsed() >= OPEN_DWELL {
                    open = true;
                    outside = None;
                    if !pinned {
                        signals.before.store(win::front(), Ordering::Relaxed);
                    }
                    open_flag.store(true, Ordering::Relaxed);
                    win::click_through(hwnd, false);
                    let _ = app.emit("island-expanded", true);
                }
            } else {
                inside = None;
                rest = None;
            }
        } else if on_panel || pinned {
            outside = None;
            // A click outside lets go of a panel held open by a text box.
            if pinned && clicked && !on_panel {
                signals.pinned.store(false, Ordering::Relaxed);
            }
        } else if outside.get_or_insert_with(Instant::now).elapsed() >= CLOSE_DELAY {
            open = false;
            inside = None;
            rest = None;
            open_flag.store(false, Ordering::Relaxed);
            win::click_through(hwnd, true);
            // Hand the keyboard back to the app that had it.
            if win::front() == hwnd {
                win::focus(signals.before.load(Ordering::Relaxed));
            }
            let _ = app.emit("island-expanded", false);
        }

        if clicked {
            from_outside = !(open && on_panel);
        }
        let over = (open && on_panel && pressed && from_outside && !win::dragging_window()).then(|| drops::side(screen.center));
        if over != dragging {
            if over.is_some() && dragging.is_none() {
                drops::cover(screen, PANEL_W, PANEL_H + extra);
                uncover_at = None;
            } else if over.is_none() {
                // Windows hands the files over just after the button is let go.
                uncover_at = Some(Instant::now() + Duration::from_millis(400));
            }
            dragging = over;
            let _ = app.emit("island-drag", dragging);
        }
        if uncover_at.is_some_and(|t| t <= Instant::now()) {
            uncover_at = None;
            drops::uncover();
        }

        // The window is only as tall as it needs to be, so it covers as little as possible.
        // It grows before the page does, and shrinks after.
        let want = if open { PANEL_H + extra + ROOM } else { PANEL_H + ROOM };
        if want > height || (want < height && shrink_at.is_some_and(|t| t.elapsed() >= SETTLE)) {
            height = want;
            shrink_at = None;
            let w = (WIN_W * scale).round() as i32;
            let _ = window.set_size(PhysicalSize::new(w as u32, (height * scale).round() as u32));
            let _ = window.set_position(PhysicalPosition::new(screen.center - w / 2, screen.top));
        } else if want < height {
            shrink_at.get_or_insert_with(Instant::now);
        } else {
            shrink_at = None;
        }

        let peek_now = {
            let mut p = signals.peek.lock().unwrap();
            if p.as_ref().is_some_and(|(_, until)| *until <= Instant::now()) {
                *p = None;
            }
            p.as_ref().map(|(text, _)| text.clone())
        };
        if peek_now != peek {
            peek = peek_now;
            let _ = app.emit("island-peek", peek.clone().map(|text| (text, None::<f32>)));
        }
        let attention_now = signals.attention.load(Ordering::Relaxed);
        if attention_now != attention {
            attention = attention_now;
            let _ = app.emit("island-attention", attention);
        }
        let timer_now = signals.timer.load(Ordering::Relaxed);
        if timer_now != timer {
            timer = timer_now;
            let _ = app.emit("island-wings", (timer, false));
        }

        let near = down < 80.0 && dx < PANEL_W;
        thread::sleep(Duration::from_millis(if near || open { 16 } else { 60 }));
    }
}

/// The icon in the tray: open the panel, start with Windows, quit.
fn tray(app: &tauri::App, signals: Arc<Signals>) -> tauri::Result<()> {
    use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
    use tauri::tray::TrayIconBuilder;
    let open = MenuItem::with_id(app, "open", "Open Island\tCtrl+Alt+Space", true, None::<&str>)?;
    let login = CheckMenuItem::with_id(app, "login", "Start with Windows", true, win::starts_with_windows(), None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit Island", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &login, &PredefinedMenuItem::separator(app)?, &quit])?;
    let mut icon = TrayIconBuilder::new().tooltip("Island").menu(&menu);
    if let Some(image) = app.default_window_icon() {
        icon = icon.icon(image.clone());
    }
    icon.on_menu_event(move |app, event| match event.id().as_ref() {
        "open" => open_for_keyboard(app, &signals),
        "login" => {
            win::set_starts_with_windows(!win::starts_with_windows());
            let _ = login.set_checked(win::starts_with_windows());
        }
        "quit" => app.exit(0),
        _ => {}
    })
    .build(app)?;
    Ok(())
}

/// Opens the panel and gives it the keyboard. Escape or a click outside lets it close.
fn open_for_keyboard(app: &tauri::AppHandle, signals: &Signals) {
    signals.pinned.store(true, Ordering::Relaxed);
    if let Some(hwnd) = app.get_webview_window("main").and_then(|w| w.hwnd().ok()) {
        // Remembered before the panel takes the keyboard, so closing gives it back.
        signals.before.store(win::front(), Ordering::Relaxed);
        win::focus(hwnd.0 as isize);
    }
    let _ = app.emit("island-focus", ());
}

fn shortcut(app: &tauri::App, signals: Arc<Signals>) {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};
    let plugin = tauri_plugin_global_shortcut::Builder::new()
        .with_handler(move |app, _, event| {
            if event.state() != ShortcutState::Pressed {
                return;
            }
            if signals.pinned.load(Ordering::Relaxed) {
                signals.pinned.store(false, Ordering::Relaxed);
            } else {
                open_for_keyboard(app, &signals);
            }
        })
        .build();
    if app.handle().plugin(plugin).is_ok() {
        let _ = app.global_shortcut().register(Shortcut::new(Some(Modifiers::CONTROL | Modifiers::ALT), Code::Space));
    }
}

/// Once a second: the timer. Every 10 seconds: Claude sessions that wait for an answer.
fn background(app: tauri::AppHandle, signals: Arc<Signals>) {
    thread::spawn(move || {
        let mut waiting: Vec<String> = Vec::new();
        for tick in 0u64.. {
            thread::sleep(Duration::from_secs(1));
            if app.state::<info::Timer>().finished() {
                signals.set_timer(false);
                signals.peek("Timer finished");
                win::chime();
            }
            if tick % 10 == 0 && actions::claude_bin().is_some() {
                let now = agency::waiting_names();
                if let Some(new) = now.iter().find(|n| !waiting.contains(n)) {
                    signals.peek(format!("Claude needs you: {}", new.chars().take(30).collect::<String>()));
                }
                signals.attention.store(!now.is_empty(), Ordering::Relaxed);
                waiting = now;
            }
        }
    });
}

#[derive(Clone, serde::Serialize)]
struct Stats {
    cpu: f32,
    mem: f32,
    disk_free_gb: f64,
    battery_pct: Option<u8>,
    battery_state: &'static str,
}

/// Stats are only measured while the panel is open.
fn stats(app: tauri::AppHandle, open: Arc<AtomicBool>) {
    thread::spawn(move || {
        let mut sys = System::new();
        let (mut free, mut slow): (f64, Option<Instant>) = (0.0, None);
        loop {
            if !open.load(Ordering::Relaxed) {
                thread::sleep(Duration::from_millis(200));
                continue;
            }
            sys.refresh_cpu_usage();
            sys.refresh_memory();
            if slow.is_none_or(|t| t.elapsed() > Duration::from_secs(30)) {
                slow = Some(Instant::now());
                let system = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
                free = Disks::new_with_refreshed_list()
                    .iter()
                    .find(|d| d.mount_point().to_string_lossy().starts_with(&system))
                    .map_or(0.0, |d| d.available_space() as f64 / 1e9);
            }
            let (battery_pct, battery_state) = win::battery();
            let mem = sys.used_memory() as f32 / sys.total_memory().max(1) as f32 * 100.0;
            let _ = app.emit("island-stats", Stats { cpu: sys.global_cpu_usage(), mem, disk_free_gb: free, battery_pct, battery_state });
            thread::sleep(Duration::from_millis(1500));
        }
    });
}
