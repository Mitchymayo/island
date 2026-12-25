//! The bridge to the Swift part (native/*.swift): one call to run a command, one function
//! that receives its events and turns them into lines under the notch.

use std::ffi::{c_char, CStr, CString};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread;
use std::time::Duration;

use serde_json::{json, Value};
use tauri::{Emitter, Manager};

use crate::ask::{Ask, Next};
use crate::{side, Signals};

unsafe extern "C" {
    fn isl_start(callback: extern "C" fn(*const c_char, *const c_char));
    fn isl_call(name: *const c_char, args: *const c_char) -> *mut c_char;
    fn isl_free(p: *mut c_char);
}

static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
/// Odd while the menu bar panel is open. Each opening has its own number, so an old feed stops.
static MENU: AtomicU64 = AtomicU64::new(0);

pub fn run(name: &str, args: Value) -> Result<Value, String> {
    let (n, a) = (CString::new(name).map_err(|e| e.to_string())?, CString::new(args.to_string()).map_err(|e| e.to_string())?);
    let text = unsafe {
        let p = isl_call(n.as_ptr(), a.as_ptr());
        if p.is_null() {
            return Err("No answer.".into());
        }
        let t = CStr::from_ptr(p).to_string_lossy().into_owned();
        isl_free(p);
        t
    };
    let mut v: Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
    match v.get("error").and_then(|e| e.as_str()) {
        Some(e) => Err(e.to_string()),
        None => Ok(v["ok"].take()),
    }
}

/// What the page may ask for. Switches go through `set_switch`, so they are remembered.
const FOR_PAGE: [&str; 16] = [
    "clip.list", "clip.copy", "clip.pin", "clip.remove", "clip.clear", "clip.text", "sound.apps", "sound.set", "sound.mac", "sound.set_mac", "mic.mute", "mic.state",
    "bright.get", "bright.set", "camera.effects", "grid.toggle",
];

#[tauri::command(async)]
pub fn native(name: String, args: Option<Value>) -> Result<Value, String> {
    if !FOR_PAGE.contains(&name.as_str()) {
        return Err("Unknown command.".into());
    }
    run(&name, args.unwrap_or(json!({})))
}

/// Moves the window you were using.
#[tauri::command(async)]
pub fn window_snap(action: String) -> Result<(), String> {
    run("snap", json!({ "action": action })).map(|_| ())
}

/// Windows that look like they belong together, and whether the last group can go back.
#[tauri::command(async)]
pub fn window_groups() -> Result<Value, String> {
    run("snap.groups", json!({}))
}

/// Lays a group out side by side, or puts the last one back when no group is given.
#[tauri::command(async)]
pub fn window_arrange(group: Option<usize>, title: String) -> Result<(), String> {
    match group {
        Some(id) => run("snap.arrange", json!({ "id": id, "title": title })),
        None => run("snap.back", json!({})),
    }
    .map(|_| ())
}

extern "C" fn event(name: *const c_char, body: *const c_char) {
    let (name, body) = unsafe { (CStr::from_ptr(name).to_string_lossy(), CStr::from_ptr(body).to_string_lossy()) };
    let Some(app) = APP.get() else { return };
    let v: Value = serde_json::from_str(&body).unwrap_or(Value::Null);
    let signals = app.state::<Arc<Signals>>().inner().clone();
    let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let level = v.get("level").and_then(|x| x.as_u64()).unwrap_or(0);
    let prefs = || *app.state::<crate::features::Prefs>().0.lock().unwrap();
    match name.as_ref() {
        "snap.note" => app.state::<Arc<Signals>>().peek(text("text")),
        "power" if prefs().power => {
            let on = v["plugged"].as_bool().unwrap_or(false);
            signals.peek_bar(if on { format!("Charging · {level}%") } else { format!("On battery · {level}%") }, level as f32 / 100.0);
        }
        "battery.low" if prefs().power => signals.peek_bar(format!("Battery low · {level}%"), level as f32 / 100.0),
        "headphones" if prefs().power => {
            let name = text("name");
            // Their battery level is known a few seconds after they connect.
            thread::spawn(move || {
                signals.peek(format!("{name} connected"));
                thread::sleep(Duration::from_secs(4));
                if let Some(b) = crate::everyday::batteries().into_iter().find(|b| b.name == name) {
                    signals.peek_bar(format!("{name} · {}%", b.level), f32::from(b.level) / 100.0);
                }
            });
        }
        "call" => {
            let on = prefs().calls && v.get("bundle").is_some();
            signals.set_side(side::CALL, on);
            let _ = app.emit("island-call", if on { v.clone() } else { Value::Null });
        }
        "notice" => {
            let id = v["id"].as_u64().unwrap_or(0);
            let (from, body) = (text("app"), text("body"));
            let title = if from.is_empty() || from == text("title") { text("title") } else { format!("{from} · {}", text("title")) };
            let line: String = if body.is_empty() { title } else { format!("{title}: {body}") }.chars().take(200).collect();
            signals.ask(Ask::new(line, "Open", move || {
                let _ = run("notify.open", json!({ "id": id }));
                Next::Nothing
            }));
        }
        "dictate" => {
            let said = text("text");
            // The newest words matter most, so a long line keeps its end.
            let tail: String = { let n = said.chars().count(); said.chars().skip(n.saturating_sub(46)).collect() };
            match text("state").as_str() {
                "listening" => signals.peek_for(if tail.is_empty() { "Listening…".into() } else { tail }, 60_000),
                "error" => signals.peek(said),
                "nothing" => signals.peek("Nothing was heard"),
                _ => signals.peek_for(tail, 700),
            }
        }
        "menu" => {
            let open = v["open"].as_bool().unwrap_or(false);
            let was = MENU.load(Ordering::Relaxed);
            if open != (was % 2 == 1) {
                MENU.store(was + 1, Ordering::Relaxed);
                if open {
                    thread::spawn(move || menu_feed(was + 1));
                }
            }
        }
        "menu.do" => {
            let (what, value) = (text("what"), v["value"].clone());
            let app = app.clone();
            thread::spawn(move || menu_do(&app, &what, &value));
        }
        _ => {}
    }
}

fn menu_do(app: &tauri::AppHandle, what: &str, value: &Value) {
    let on = value.as_bool().unwrap_or(false);
    let _ = match what {
        "playpause" | "next" | "previous" => crate::media::send(what, 0.0),
        "awake" => crate::actions::set_keep_awake(on, app.state(), app.state()).map(|_| ()),
        "mic" => run("mic.mute", json!({ "on": on })).map(|_| ()),
        "grid" => run("grid.toggle", json!({})).map(|_| ()),
        "timer" => {
            if crate::features::timer_remaining(app.state()).is_some() {
                crate::features::timer_cancel(app.state(), app.state());
            } else {
                crate::features::timer_start(1500, Some("Focus".into()), app.state(), app.state());
            }
            Ok(())
        }
        _ => Ok(()),
    };
}

/// Sends the menu bar panel its numbers while it is open.
fn menu_feed(turn_id: u64) {
    let Some(app) = APP.get() else { return };
    let mut meter = crate::everyday::Meter::new();
    let mut turn = 0u32;
    let (mut free, mut next) = (0.0, String::new());
    while MENU.load(Ordering::Relaxed) == turn_id {
        let (cpu, mem, down, up) = meter.read();
        if turn % 30 == 0 {
            free = crate::everyday::disk_free();
            let e = crate::calendar::next(&app.state::<crate::calendar::JoinLink>());
            next = e.title.unwrap_or_default();
        }
        turn += 1;
        let song = crate::media::read(&app.state::<crate::media::Media>());
        let left = crate::features::timer_remaining(app.state()).map(|s| format!("{}:{:02}", s / 60, s % 60)).unwrap_or_default();
        let mic = run("mic.state", json!({})).unwrap_or_default();
        let _ = run(
            "menu.update",
            json!({
                "title": song.as_ref().map(|s| s.title.clone()), "artist": song.as_ref().map(|s| s.artist.clone()), "playing": song.as_ref().is_some_and(|s| s.playing),
                "awake": crate::actions::keep_awake_on(app.state()), "timer": left, "mic_muted": mic["muted"],
                "cpu": cpu, "mem": mem, "disk": free, "down": crate::everyday::speed(down), "up": crate::everyday::speed(up), "next": next,
            }),
        );
        thread::sleep(Duration::from_millis(1000));
    }
}

/// Shift-Command-Space, taken from other apps only while the grid is on.
pub fn grid_shortcut(app: &tauri::AppHandle, on: bool) {
    use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut};
    let key = Shortcut::new(Some(Modifiers::SHIFT | Modifiers::SUPER), Code::Space);
    let keys = app.global_shortcut();
    if on != keys.is_registered(key) {
        let _ = if on { keys.register(key) } else { keys.unregister(key) };
    }
}

pub fn start(app: tauri::AppHandle) {
    let _ = APP.set(app.clone());
    unsafe { isl_start(event) };
    let p = *app.state::<crate::features::Prefs>().0.lock().unwrap();
    // Off the main thread: each call waits for the main thread to be free.
    thread::spawn(move || {
        grid_shortcut(&app, p.app_grid);
        let _ = run("grid.enable", json!({ "on": p.app_grid }));
        let _ = run("snap.enable", p.snap(false));
        let _ = run("yard.enable", json!({ "on": p.yard }));
        for (on, name) in [(p.menu_bar, "menu.enable"), (p.notices, "notify.enable"), (p.dictation, "dictate.enable")] {
            // A rebuilt app loses its permissions; say so rather than look switched on.
            if on && run(name, json!({ "on": true, "key": p.dictation_key() })).is_err() {
                app.state::<Arc<Signals>>().peek(if name == "dictate.enable" { "Dictation needs permission again" } else { "Notifications need permission again" });
            }
        }
    });
}

/// A calendar app, a browser: opens whatever holds the call.
#[tauri::command(async)]
pub fn call_open() -> Result<(), String> {
    let bundle = run("mic.state", json!({}))?["bundle"].as_str().map(str::to_string).ok_or("The call has ended.")?;
    Command::new("/usr/bin/open").args(["-b", &bundle]).status().map_err(|e| e.to_string())?;
    Ok(())
}

/// The helper that looks through Downloads. It prints what it found and ends.
pub fn yard_scan() {
    unsafe extern "C" {
        fn isl_yard_scan();
    }
    unsafe { isl_yard_scan() }
}
