//! The shelf, clipboard history, now playing, the timer, the settings switches, Claude
//! usage, and the background watcher that raises notch messages.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use tauri::{Emitter, Manager};

use crate::actions::{self, home};
use crate::{side, Signals};

/// Folder for the app's own small files (shelf list, shell hook, usage snapshot).
pub fn support() -> PathBuf {
    let dir = home().join("Library/Application Support/Island");
    let _ = std::fs::create_dir_all(&dir);
    dir
}

// ---------------------------------------------------------------------------------------
// Shelf: a list of file paths. Files are never copied or moved, only pointed at.

pub struct Shelf(Mutex<Vec<String>>);

#[derive(serde::Serialize)]
pub struct ShelfItem {
    name: String,
    path: String,
    is_dir: bool,
}

fn shelf_file() -> PathBuf {
    support().join("shelf.json")
}

fn shelf_items(list: &[String]) -> Vec<ShelfItem> {
    list.iter()
        .filter(|p| Path::new(p).exists())
        .map(|p| ShelfItem {
            name: Path::new(p).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.clone()),
            path: p.clone(),
            is_dir: Path::new(p).is_dir(),
        })
        .collect()
}

fn shelf_save(list: &[String]) {
    let _ = std::fs::write(shelf_file(), serde_json::to_vec(list).unwrap_or_default());
}

#[tauri::command]
pub fn shelf_list(shelf: tauri::State<'_, Shelf>) -> Vec<ShelfItem> {
    shelf_items(&shelf.0.lock().unwrap())
}

#[tauri::command]
pub fn shelf_add(paths: Vec<String>, shelf: tauri::State<'_, Shelf>) -> Vec<ShelfItem> {
    let mut list = shelf.0.lock().unwrap();
    for p in paths {
        if Path::new(&p).is_absolute() && Path::new(&p).exists() && !list.contains(&p) {
            list.push(p);
        }
    }
    let over = list.len().saturating_sub(40);
    list.drain(..over);
    shelf_save(&list);
    shelf_items(&list)
}

#[tauri::command]
pub fn shelf_remove(path: String, shelf: tauri::State<'_, Shelf>) -> Vec<ShelfItem> {
    let mut list = shelf.0.lock().unwrap();
    list.retain(|p| *p != path);
    shelf_save(&list);
    shelf_items(&list)
}

/// Adds files that arrived by themselves (a download, a screenshot) and tells the page.
pub fn put_on_shelf(app: &tauri::AppHandle, paths: &[String]) {
    shelf_add(paths.to_vec(), app.state::<Shelf>());
    let _ = app.emit("island-shelf", ());
}

/// Puts what is on the clipboard on the shelf: copied files as they are, a copied picture
/// saved to Downloads first.
#[tauri::command(async)]
pub fn shelf_paste(shelf: tauri::State<'_, Shelf>) -> Result<Vec<ShelfItem>, String> {
    let files = crate::native::run("clip.paste_files", serde_json::json!({}))?;
    Ok(shelf_add(files.as_array().into_iter().flatten().filter_map(|f| f.as_str().map(str::to_string)).collect(), shelf))
}

/// Opens AirDrop with some items, or with the whole shelf.
#[tauri::command(async)]
pub fn shelf_airdrop(paths: Option<Vec<String>>, shelf: tauri::State<'_, Shelf>) -> Result<(), String> {
    let list = shelf.0.lock().unwrap().clone();
    let send: Vec<String> = list.into_iter().filter(|p| paths.as_ref().is_none_or(|some| some.contains(p))).collect();
    crate::native::run("airdrop", serde_json::json!({ "paths": send })).map(|_| ())
}

/// Converts a shelf item and puts the copy on the shelf too.
#[tauri::command(async)]
pub fn shelf_convert(path: String, to: String, shelf: tauri::State<'_, Shelf>) -> Result<Vec<ShelfItem>, String> {
    if !shelf.0.lock().unwrap().contains(&path) {
        return Err("That file is not on the shelf.".into());
    }
    let made = crate::everyday::convert(Path::new(&path), &to)?;
    Ok(shelf_add(vec![made.to_string_lossy().into_owned()], shelf))
}

#[tauri::command]
pub fn shelf_clear(shelf: tauri::State<'_, Shelf>) -> Vec<ShelfItem> {
    let mut list = shelf.0.lock().unwrap();
    list.clear();
    shelf_save(&list);
    Vec::new()
}

/// Shows a shelf item in Finder. Only paths that are on the shelf are accepted.
#[tauri::command(async)]
pub fn reveal(path: String, shelf: tauri::State<'_, Shelf>) -> Result<(), String> {
    if !shelf.0.lock().unwrap().contains(&path) {
        return Err("That file is not on the shelf.".into());
    }
    Command::new("/usr/bin/open").arg("-R").arg(&path).status().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn is_dir(path: String) -> bool {
    Path::new(&path).is_dir()
}

// ---------------------------------------------------------------------------------------
// Timer: kept here, not in the page, because the page sleeps while the panel is closed.

/// When it ends, and what it is for ("Focus", "Break").
pub struct Timer(Mutex<Option<(Instant, String)>>);

#[tauri::command]
pub fn timer_start(secs: u64, label: Option<String>, timer: tauri::State<'_, Timer>, signals: tauri::State<'_, Arc<Signals>>) -> u64 {
    let secs = secs.clamp(1, 4 * 3600);
    signals.set_side(side::TIMER, true);
    let label = label.map(|l| l.chars().take(20).collect()).unwrap_or_else(|| "Timer".to_string());
    *timer.0.lock().unwrap() = Some((Instant::now() + Duration::from_secs(secs), label));
    secs
}

#[tauri::command]
pub fn timer_cancel(timer: tauri::State<'_, Timer>, signals: tauri::State<'_, Arc<Signals>>) {
    signals.set_side(side::TIMER, false);
    *timer.0.lock().unwrap() = None;
}

/// Seconds left, or nothing when no timer is running.
#[tauri::command]
pub fn timer_remaining(timer: tauri::State<'_, Timer>) -> Option<u64> {
    timer.0.lock().unwrap().as_ref().map(|(end, _)| end.saturating_duration_since(Instant::now()).as_secs())
}

// ---------------------------------------------------------------------------------------
// Switches in the More tab. Each one changes a file outside the app, only when pressed.

const LOGIN_LABEL: &str = "com.mitchell.island-rs";
const ZSH_MARK: &str = "# island-notch-ping";

fn login_plist() -> PathBuf {
    home().join("Library/LaunchAgents").join(format!("{LOGIN_LABEL}.plist"))
}
fn zshrc() -> PathBuf {
    home().join(".zshrc")
}
fn claude_settings() -> PathBuf {
    home().join(".claude/settings.json")
}
fn statusline_script() -> PathBuf {
    support().join("statusline.sh")
}
fn usage_file() -> PathBuf {
    support().join("usage.json")
}
fn pings_file() -> PathBuf {
    support().join("pings")
}

fn shell_ping_on() -> bool {
    std::fs::read_to_string(zshrc()).is_ok_and(|s| s.contains(ZSH_MARK))
}

fn usage_on() -> bool {
    let ours = statusline_script().to_string_lossy().into_owned();
    std::fs::read(claude_settings())
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v.pointer("/statusLine/command").and_then(|c| c.as_str()).map(|c| c.contains(&ours)))
        .unwrap_or(false)
}

/// Choices kept in the app's own folder. Anything that needs a permission starts off.
#[derive(serde::Serialize, serde::Deserialize, Clone, Copy)]
#[serde(default)]
pub struct PrefsData {
    /// Show a mark beside the closed notch while music plays, and a line when the track changes.
    pub song: bool,
    /// Show the words being sung under the closed notch.
    pub lyrics_line: bool,
    /// Offer the Mac's mic when macOS moves it to Bluetooth headphones.
    pub mic: bool,
    /// Show Shipyard's offer for a new download.
    pub shipyard: bool,
    /// Show Claude's sessions as workers on the Dock.
    pub boardwalk: bool,
    /// Lines for charging, a low battery, headphones and a nearly full disk.
    pub power: bool,
    /// Show how long a call has been going.
    pub calls: bool,
    /// Finished downloads and new screenshots land on the shelf.
    pub to_shelf: bool,
    /// Other apps' notifications as lines under the notch. Needs Accessibility.
    pub notices: bool,
    /// Hold a key to talk. Needs Accessibility, the microphone and speech recognition.
    pub dictation: bool,
    /// Talk with the right Option key instead of Fn.
    pub dictation_option: bool,
    /// Command-Shift-Space shows every app.
    pub app_grid: bool,
    pub menu_bar: bool,
    /// A small face beside the closed notch.
    pub face: bool,
    /// Stay out of sight while an app fills the screen.
    pub hide_full: bool,
    /// Open on a click only, not when the pointer rests on the notch.
    pub click_only: bool,
    /// Say when a Claude session on another Mac starts to wait.
    pub macs: bool,
    /// Draw a small notch on a screen that has none.
    pub drawn: bool,
    /// Suggest names and folders for downloads. Needs Downloads, which macOS asks about once.
    pub yard: bool,
    /// Control and Option with a key move the window in front. Needs Accessibility, like the next two.
    pub snap_keys: bool,
    /// A window dragged to a screen edge snaps there.
    pub snap_drag: bool,
    /// A snapped window that is dragged away gets its old size back.
    pub snap_restore: bool,
}
impl Default for PrefsData {
    fn default() -> Self {
        PrefsData {
            song: false, lyrics_line: false, mic: true, shipyard: true, boardwalk: false, power: true, calls: true, to_shelf: false, notices: false,
            dictation: false, dictation_option: false, app_grid: true, menu_bar: false, face: false, hide_full: false, click_only: false, macs: true, drawn: true,
            yard: false, snap_keys: false, snap_drag: false, snap_restore: false,
        }
    }
}
impl PrefsData {
    pub fn dictation_key(&self) -> &'static str {
        if self.dictation_option { "option" } else { "fn" }
    }
    /// What the window part should listen to. `ask` brings up macOS's permission question if needed.
    pub fn snap(&self, ask: bool) -> serde_json::Value {
        serde_json::json!({ "keys": self.snap_keys, "drag": self.snap_drag, "restore": self.snap_restore, "ask": ask })
    }
    /// The same choices with one of them changed. Nothing if there is no such choice.
    fn with(&self, name: &str, on: bool) -> Option<PrefsData> {
        let mut v = serde_json::to_value(self).ok()?;
        *v.get_mut(name)? = on.into();
        serde_json::from_value(v).ok()
    }
}
pub struct Prefs(pub Mutex<PrefsData>);

fn prefs_file() -> PathBuf {
    support().join("prefs.json")
}

#[derive(serde::Serialize)]
pub struct Switches {
    login: bool,
    shell_ping: bool,
    usage: bool,
    answers: bool,
    #[serde(flatten)]
    prefs: PrefsData,
}

fn answers_on() -> bool {
    std::fs::read(claude_settings()).ok().and_then(|b| serde_json::from_slice(&b).ok()).is_some_and(|v| crate::answers::has_hooks(&v, &crate::answers::hook_command()))
}

fn read_switches(prefs: &Prefs) -> Switches {
    let prefs = *prefs.0.lock().unwrap();
    Switches { login: login_plist().exists(), shell_ping: shell_ping_on(), usage: usage_on(), answers: answers_on(), prefs }
}

/// Adds or removes the hooks that let Claude Code ask through the notch.
fn set_answers(on: bool) -> Result<(), String> {
    if on {
        crate::answers::write_script()?;
    }
    let file = claude_settings();
    let bytes = std::fs::read(&file).map_err(|_| "Claude Code's settings file was not found.".to_string())?;
    let mut settings: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| "Claude Code's settings file could not be read, so it was left alone.".to_string())?;
    crate::answers::with_hooks(&mut settings, &crate::answers::hook_command(), on)?;
    // Fresh each time it is turned on: an old copy would bring back old settings.
    if on {
        std::fs::copy(&file, format!("{}.island-backup", file.to_string_lossy())).map_err(|e| e.to_string())?;
    }
    let out = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())? + "\n";
    replace_file(&file, &bytes, out.as_bytes())
}

#[tauri::command(async)]
pub fn switches(prefs: tauri::State<'_, Prefs>) -> Switches {
    read_switches(&prefs)
}

/// Swaps in the new text in one step, so a crash cannot leave half a file. Gives up if another
/// program changed the file since it was read.
fn replace_file(file: &Path, before: &[u8], after: &[u8]) -> Result<(), String> {
    let real = file.canonicalize().map_err(|e| e.to_string())?;
    let temp = PathBuf::from(format!("{}.island-tmp", real.to_string_lossy()));
    let work = || -> std::io::Result<bool> {
        std::fs::copy(&real, &temp)?; // keeps the file's permissions
        std::fs::write(&temp, after)?;
        std::fs::File::open(&temp)?.sync_all()?;
        if std::fs::read(&real)? != before {
            return Ok(false);
        }
        std::fs::rename(&temp, &real)?;
        Ok(true)
    };
    let done = work();
    if !matches!(done, Ok(true)) {
        let _ = std::fs::remove_file(&temp);
    }
    match done {
        Ok(true) => Ok(()),
        Ok(false) => Err("Claude Code changed its settings at the same moment. Try again.".into()),
        Err(e) => Err(e.to_string()),
    }
}

/// Copies a file aside once, before the app changes it for the first time.
fn backup_once(file: &Path) {
    let copy = PathBuf::from(format!("{}.island-backup", file.to_string_lossy()));
    if file.exists() && !copy.exists() {
        let _ = std::fs::copy(file, copy);
    }
}

fn set_login(on: bool) -> Result<(), String> {
    let file = login_plist();
    if !on {
        let _ = std::fs::remove_file(file);
        return Ok(());
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let escaped = exe.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;");
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
  <key>Label</key><string>{LOGIN_LABEL}</string>
  <key>ProgramArguments</key><array><string>{escaped}</string></array>
  <key>RunAtLoad</key><true/>
  <key>ProcessType</key><string>Interactive</string>
</dict>
</plist>
"#
    );
    std::fs::create_dir_all(file.parent().unwrap()).map_err(|e| e.to_string())?;
    std::fs::write(file, plist).map_err(|e| e.to_string())
}

fn set_shell_ping(on: bool) -> Result<(), String> {
    let hook = support().join("island.zsh");
    // Only the command's first word and how long it ran are recorded, never its arguments.
    let body = r#"# Island: tells the notch app when a command that ran 30 seconds or longer finishes.
zmodload zsh/datetime
autoload -Uz add-zsh-hook
_island_preexec() { _island_t=$EPOCHSECONDS; _island_c=${1%% *} }
_island_precmd() {
  [[ -n $_island_t ]] || return
  local d=$(( EPOCHSECONDS - _island_t ))
  (( d >= 30 )) && print -r -- "$d"$'\t'"${_island_c:t}" >> "$HOME/Library/Application Support/Island/pings"
  unset _island_t
}
add-zsh-hook preexec _island_preexec
add-zsh-hook precmd _island_precmd
"#;
    std::fs::write(&hook, body).map_err(|e| e.to_string())?;
    let rc = zshrc();
    let text = std::fs::read_to_string(&rc).unwrap_or_default();
    backup_once(&rc);
    let mut lines: Vec<&str> = text.lines().filter(|l| !l.contains(ZSH_MARK)).collect();
    let line = format!(r#"[ -f "$HOME/Library/Application Support/Island/island.zsh" ] && source "$HOME/Library/Application Support/Island/island.zsh" {ZSH_MARK}"#);
    if on {
        lines.push(&line);
    }
    std::fs::write(rc, lines.join("\n") + "\n").map_err(|e| e.to_string())
}

fn set_usage(on: bool) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let script = statusline_script();
    // Claude Code hands this script its session numbers; the script only saves them for
    // the notch app and prints an empty status line.
    let body = format!("#!/bin/sh\numask 077\ncat > '{0}.tmp' && mv '{0}.tmp' '{0}'\n", usage_file().to_string_lossy());
    std::fs::write(&script, body).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;

    let file = claude_settings();
    let bytes = std::fs::read(&file).map_err(|_| "Claude Code's settings file was not found.".to_string())?;
    let mut settings: serde_json::Value = serde_json::from_slice(&bytes).map_err(|_| "Claude Code's settings file could not be read, so it was left alone.".to_string())?;
    let obj = settings.as_object_mut().ok_or("Claude Code's settings file has an unexpected shape, so it was left alone.")?;
    let ours = script.to_string_lossy().into_owned();
    let current = obj.get("statusLine").and_then(|s| s.get("command")).and_then(|c| c.as_str()).map(str::to_string);
    match (on, current) {
        (true, Some(cmd)) if !cmd.contains(&ours) => return Err("Claude Code already has a status line. Island did not replace it.".into()),
        (true, _) => {
            obj.insert("statusLine".into(), serde_json::json!({ "type": "command", "command": format!("'{ours}'"), "refreshInterval": 60 }));
        }
        (false, Some(cmd)) if cmd.contains(&ours) => {
            obj.shift_remove("statusLine");
            let _ = std::fs::remove_file(usage_file());
        }
        (false, _) => return Ok(()),
    }
    backup_once(&file);
    let out = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())? + "\n";
    replace_file(&file, &bytes, out.as_bytes())
}

#[tauri::command(async)]
pub fn set_switch(app: tauri::AppHandle, name: String, on: bool, prefs: tauri::State<'_, Prefs>, signals: tauri::State<'_, Arc<Signals>>) -> Result<Switches, String> {
    match name.as_str() {
        "login" => set_login(on)?,
        "shell_ping" => set_shell_ping(on)?,
        "usage" => set_usage(on)?,
        "answers" => set_answers(on)?,
        _ => {
            let now = *prefs.0.lock().unwrap();
            let new = now.with(&name, on).ok_or("Unknown switch.")?;
            // The ones that need macOS's permission are tried first, and stay off if it says no.
            let key = serde_json::json!({ "on": on, "key": new.dictation_key() });
            match name.as_str() {
                "notices" => crate::native::run("notify.enable", key).map(|_| ())?,
                "dictation" => crate::native::run("dictate.enable", key).map(|_| ())?,
                "dictation_option" if new.dictation => crate::native::run("dictate.enable", serde_json::json!({ "on": true, "key": new.dictation_key() })).map(|_| ())?,
                "app_grid" => {
                    crate::native::run("grid.enable", key)?;
                    crate::native::grid_shortcut(&app, on);
                }
                "yard" => crate::native::run("yard.enable", key).map(|_| ())?,
                "snap_keys" | "snap_drag" | "snap_restore" => crate::native::run("snap.enable", new.snap(on)).map(|_| ())?,
                "menu_bar" => crate::native::run("menu.enable", key).map(|_| ())?,
                "boardwalk" => app.run_on_main_thread(move || boardwalk::set(on)).map_err(|e| e.to_string())?,
                "face" => signals.set_side(side::FACE, on),
                "calls" if !on => signals.set_side(side::CALL, false),
                "song" if !on => signals.set_music(false),
                _ => {}
            }
            signals.set_feel(&new);
            *prefs.0.lock().unwrap() = new;
            std::fs::write(prefs_file(), serde_json::to_vec(&new).unwrap_or_default()).map_err(|e| e.to_string())?;
        }
    }
    Ok(read_switches(&prefs))
}

#[derive(serde::Serialize)]
pub struct Usage {
    five_hour: Option<f64>,
    seven_day: Option<f64>,
    five_hour_resets_at: Option<u64>,
    seven_day_resets_at: Option<u64>,
    /// Seconds since Claude Code last reported.
    age_secs: u64,
}

/// Claude subscription limits, as last reported by a running Claude Code session.
#[tauri::command(async)]
pub fn claude_usage() -> Option<Usage> {
    let file = usage_file();
    let age_secs = std::fs::metadata(&file).ok()?.modified().ok()?.elapsed().ok()?.as_secs();
    let v: serde_json::Value = serde_json::from_slice(&std::fs::read(&file).ok()?).ok()?;
    let pct = |w: &str| v.pointer(&format!("/rate_limits/{w}/used_percentage")).and_then(|x| x.as_f64());
    let reset = |w: &str| v.pointer(&format!("/rate_limits/{w}/resets_at")).and_then(|x| x.as_u64());
    Some(Usage {
        five_hour: pct("five_hour"),
        seven_day: pct("seven_day"),
        five_hour_resets_at: reset("five_hour"),
        seven_day_resets_at: reset("seven_day"),
        age_secs,
    })
}

// ---------------------------------------------------------------------------------------
// Background watchers.

pub fn duration_words(secs: u64) -> String {
    match secs {
        s if s >= 3600 => format!("{}h {}m", s / 3600, s % 3600 / 60),
        s if s >= 60 => format!("{}m {}s", s / 60, s % 60),
        s => format!("{s}s"),
    }
}

pub fn start(app: tauri::AppHandle, signals: Arc<Signals>) {
    let saved: Vec<String> = std::fs::read(shelf_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    app.manage(Shelf(Mutex::new(saved)));
    app.manage(Timer(Mutex::new(None)));
    let saved: PrefsData = std::fs::read(prefs_file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    app.manage(Prefs(Mutex::new(saved)));
    signals.set_side(side::FACE, saved.face);
    signals.set_feel(&saved);
    if saved.boardwalk {
        let _ = app.run_on_main_thread(|| boardwalk::set(true));
    }
    {
        let on = |app: &tauri::AppHandle, read: fn(&PrefsData) -> bool| {
            let app = app.clone();
            move || read(&app.state::<Prefs>().0.lock().unwrap())
        };
        crate::mic::start(signals.clone(), on(&app, |p| p.mic));
        crate::filing::start(signals.clone(), on(&app, |p| p.shipyard));
        let expanded = app.state::<Arc<std::sync::atomic::AtomicBool>>().inner().clone();
        crate::macs::start(app.clone(), signals.clone(), on(&app, |p| p.macs), move || expanded.load(std::sync::atomic::Ordering::Relaxed));
    }

    app.manage(crate::media::Media::default());
    app.manage(crate::answers::Answers::default());
    crate::native::start(app.clone());
    crate::media::start(app.clone(), signals.clone());
    crate::answers::start(app.clone(), signals.clone());

    // Every 2 seconds, only with that switch on: new screenshots go to the shelf. On its own,
    // because the first look waits until macOS's question about the folder is answered.
    {
        let (app, signals) = (app.clone(), signals.clone());
        thread::spawn(move || {
            let mut since = std::time::SystemTime::now();
            let (mut dir, mut turn) = (PathBuf::new(), 0u32);
            loop {
                thread::sleep(Duration::from_secs(2));
                if !app.state::<Prefs>().0.lock().unwrap().to_shelf {
                    since = std::time::SystemTime::now();
                    continue;
                }
                let new = {
                    // Where screenshots go rarely changes, so that is asked once a minute.
                    if turn % 30 == 0 {
                        dir = crate::everyday::screenshot_dir();
                    }
                    turn += 1;
                    crate::everyday::new_screenshots(&dir, since)
                };
                if !new.is_empty() {
                    since = std::time::SystemTime::now();
                    put_on_shelf(&app, &new.iter().map(|p| p.to_string_lossy().into_owned()).collect::<Vec<_>>());
                    signals.peek("Screenshot is on the shelf");
                }
            }
        });
    }

    // Once a second: the timer and finished-command pings. Every 10 seconds: Claude sessions.
    thread::spawn(move || {
        let pings = pings_file();
        let mut pings_len = std::fs::metadata(&pings).map(|m| m.len()).unwrap_or(0);
        let mut waiting_before: Vec<u32> = Vec::new();
        let mut last_run: Option<crate::dev::Run> = None;
        let mut disk_told = false;
        let mut announced = (String::new(), 0i64);
        let mut joined = (String::new(), 0i64);
        let mut tick = 0u64;
        loop {
            thread::sleep(Duration::from_secs(1));
            tick += 1;

            {
                let timer = app.state::<Timer>();
                let mut end = timer.0.lock().unwrap();
                if end.as_ref().is_some_and(|(t, _)| *t <= Instant::now()) {
                    let label = end.take().map(|(_, l)| l).unwrap_or_default();
                    signals.set_side(side::TIMER, false);
                    signals.peek(format!("{label} finished"));
                    let _ = Command::new("/usr/bin/afplay").arg("/System/Library/Sounds/Glass.aiff").spawn();
                }
            }

            let len = std::fs::metadata(&pings).map(|m| m.len()).unwrap_or(0);
            if len > pings_len {
                if let Ok(text) = std::fs::read_to_string(&pings) {
                    if let Some((secs, cmd)) = text.lines().last().and_then(|l| l.split_once('\t')) {
                        let name: String = cmd.chars().filter(|c| !c.is_control()).take(24).collect();
                        signals.peek(format!("{name} finished after {}", duration_words(secs.parse().unwrap_or(0))));
                    }
                }
                if len > 64 * 1024 {
                    let _ = std::fs::write(&pings, "");
                }
            }
            pings_len = std::fs::metadata(&pings).map(|m| m.len()).unwrap_or(0);

            // Every 5 minutes: says once when the disk is nearly full.
            if tick % 300 == 20 {
                let free = crate::everyday::disk_free();
                if free < 20.0 && !disk_told && app.state::<Prefs>().0.lock().unwrap().power {
                    signals.peek(format!("Disk nearly full · {free:.0} GB left"));
                }
                disk_told = free < 25.0 && (disk_told || free < 20.0);
            }

            // Every minute, once calendar access was given: a heads-up 5 minutes before an event.
            if tick % 60 == 30 && crate::calendar::allowed() {
                let next = crate::calendar::next(&app.state::<crate::calendar::JoinLink>());
                if let (Some(title), Some(start)) = (next.title, next.start) {
                    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                    let mins = ((start - now) / 60.0).ceil() as i64;
                    // A minute before a video meeting: a line with a Join button.
                    if mins == 1 && next.has_link && joined != (title.clone(), start as i64) {
                        joined = (title.clone(), start as i64);
                        let app = app.clone();
                        signals.ask(crate::ask::Ask::new(format!("In 1 min: {title}"), "Join", move || match crate::calendar::join_event(app.state()) {
                            Ok(()) => crate::ask::Next::Nothing,
                            Err(e) => crate::ask::Next::Say(e),
                        }));
                    }
                    if (1..=5).contains(&mins) && announced != (title.clone(), start as i64) {
                        signals.peek(format!("In {mins} min: {}", title.chars().take(30).collect::<String>()));
                        announced = (title, start as i64);
                    }
                }
            }

            // Every 90 seconds: the newest CI run for the folder picked in the Dev tab.
            if tick % 90 == 5 {
                let dir = app.state::<crate::dev::ProjectDir>().0.lock().unwrap().clone();
                let now = dir.filter(|d| d.join(".git").exists()).and_then(|d| crate::dev::latest_run(&d));
                if let (Some(before), Some(now)) = (&last_run, &now) {
                    if before.id == now.id && before.status != "completed" && now.status == "completed" {
                        let word = if now.conclusion == "success" { "passed" } else { "failed" };
                        signals.peek(format!("CI {word}: {}", now.name.chars().take(28).collect::<String>()));
                    }
                }
                last_run = now;
            }

            if tick % 10 == 1 {
                let sessions = actions::claude_sessions().unwrap_or_default();
                let waiting: Vec<&actions::Session> = sessions.iter().filter(|s| s.status.to_lowercase().contains("wait")).collect();
                if let Some(new) = waiting.iter().find(|s| !waiting_before.contains(&s.pid)) {
                    let what = if new.name.is_empty() { &new.folder } else { &new.name };
                    signals.peek(format!("Claude needs you: {}", what.chars().take(30).collect::<String>()));
                }
                waiting_before = waiting.iter().map(|s| s.pid).collect();
                signals.set_attention(!waiting_before.is_empty());
                signals.set_side(side::AGENT, sessions.iter().any(|s| s.status == "busy"));
            }
        }
    });
}
