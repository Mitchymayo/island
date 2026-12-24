//! Things the panel's buttons do: open a terminal, start Claude Code in a folder, list
//! Claude Code sessions, and a few quick actions. Every command checks its input here in
//! Rust; the page never passes a command line.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::KeepAwake;

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

/// Accepts only an existing folder inside the home folder. No folder given means home.
pub fn checked_dir(dir: Option<String>) -> Result<PathBuf, String> {
    let home = home().canonicalize().map_err(|e| e.to_string())?;
    let Some(dir) = dir else { return Ok(home) };
    let path = Path::new(&dir).canonicalize().map_err(|_| "That folder no longer exists.".to_string())?;
    if !path.is_dir() || !path.starts_with(&home) {
        return Err("Only folders inside your home folder can be opened.".into());
    }
    Ok(path)
}

/// Where the `claude` command lives. An app started from Finder has a bare PATH, so the
/// usual install places are checked directly.
pub fn claude_bin() -> Option<PathBuf> {
    [home().join(".local/bin/claude"), "/opt/homebrew/bin/claude".into(), "/usr/local/bin/claude".into(), home().join(".claude/local/claude")]
        .into_iter()
        .find(|p| p.is_file())
}

#[derive(serde::Serialize)]
pub struct Project {
    name: String,
    path: String,
}

/// Folders in ~/Developer, most recently changed first.
#[tauri::command(async)]
pub fn projects() -> Vec<Project> {
    let mut found: Vec<(std::time::SystemTime, Project)> = std::fs::read_dir(home().join("Developer"))
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let meta = e.metadata().ok()?;
            (meta.is_dir() && !name.starts_with('.')).then(|| {
                (meta.modified().unwrap_or(std::time::UNIX_EPOCH), Project { name, path: e.path().to_string_lossy().into_owned() })
            })
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().take(12).map(|(_, p)| p).collect()
}

/// Opens a new Terminal window in the folder.
#[tauri::command(async)]
pub fn open_terminal(dir: Option<String>) -> Result<(), String> {
    let dir = checked_dir(dir)?;
    Command::new("/usr/bin/open").args(["-a", "Terminal"]).arg(&dir).status().map_err(|e| e.to_string())?;
    Ok(())
}

/// Opens a new Terminal window in the folder and starts Claude Code there. The window runs
/// a small script file, so no text is typed into a shell and no Automation permission is
/// needed.
#[tauri::command(async)]
pub fn launch_claude(dir: Option<String>) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let dir = checked_dir(dir)?;
    let claude = claude_bin().ok_or("Claude Code was not found. Install it, then try again.")?;
    let quote = |p: &Path| format!("'{}'", p.to_string_lossy().replace('\'', "'\\''"));
    let cache = home().join("Library/Caches/com.mitchell.island-rs");
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let script = cache.join("Claude.command");
    std::fs::write(&script, format!("#!/bin/zsh -l\ncd -- {} || exit 1\nclear\nexec {}\n", quote(&dir), quote(&claude))).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    Command::new("/usr/bin/open").args(["-a", "Terminal"]).arg(&script).status().map_err(|e| e.to_string())?;
    Ok(())
}

#[derive(serde::Serialize)]
pub struct Session {
    pub pid: u32,
    pub name: String,
    pub folder: String,
    pub status: String,
    kind: String,
    /// Claude Code's own id for the session.
    pub id: String,
}

/// Claude Code sessions that are running now, from `claude agents --json` (the supported
/// way to read session state; transcripts and credentials are never touched).
#[tauri::command(async)]
pub fn claude_sessions() -> Result<Vec<Session>, String> {
    let claude = claude_bin().ok_or("Claude Code was not found.")?;
    let out = Command::new(claude).args(["agents", "--json"]).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
    let list: serde_json::Value = serde_json::from_slice(&out.stdout).map_err(|_| "Claude Code gave no session list.".to_string())?;
    let text = |v: &serde_json::Value, key: &str| v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string();
    Ok(list
        .as_array()
        .map(|a| {
            a.iter()
                .map(|s| Session {
                    pid: s.get("pid").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
                    name: text(s, "name"),
                    folder: Path::new(&text(s, "cwd")).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default(),
                    status: text(s, "status"),
                    kind: text(s, "kind"),
                    id: text(s, "sessionId"),
                })
                .collect()
        })
        .unwrap_or_default())
}

/// Brings the Terminal tab that runs a session to the front. macOS asks once for
/// permission to control Terminal.
#[tauri::command(async)]
pub fn focus_session(pid: u32) -> Result<(), String> {
    let out = Command::new("/bin/ps").args(["-o", "tty=", "-p", &pid.to_string()]).output().map_err(|e| e.to_string())?;
    let tty = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if !tty.starts_with("ttys") || !tty[4..].chars().all(|c| c.is_ascii_digit()) {
        return Err("That session is not running in a terminal window.".into());
    }
    let script = r#"on run argv
  set target to "/dev/" & (item 1 of argv)
  tell application "Terminal"
    repeat with w in windows
      repeat with t in tabs of w
        if tty of t is target then
          set selected of t to true
          set index of w to 1
          activate
          return "ok"
        end if
      end repeat
    end repeat
  end tell
  return "missing"
end run"#;
    let out = Command::new("/usr/bin/osascript").args(["-e", script, &tty]).output().map_err(|e| e.to_string())?;
    match String::from_utf8_lossy(&out.stdout).trim() {
        "ok" => Ok(()),
        "missing" => Err("That session is not in a Terminal window.".into()),
        _ => Err("macOS did not allow it. Allow Island under Privacy & Security, Automation.".into()),
    }
}

/// Switches between light and dark appearance. macOS asks once for permission to control
/// System Events.
#[tauri::command(async)]
pub fn toggle_dark_mode() -> Result<(), String> {
    let out = Command::new("/usr/bin/osascript")
        .args(["-e", "tell application \"System Events\" to tell appearance preferences to set dark mode to not dark mode"])
        .output()
        .map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err("macOS did not allow it. Allow Island under Privacy & Security, Automation.".into()) }
}

/// Opens the macOS screenshot toolbar.
#[tauri::command(async)]
pub fn screenshot() -> Result<(), String> {
    Command::new("/usr/bin/open").args(["-a", "Screenshot"]).status().map_err(|e| e.to_string())?;
    Ok(())
}

/// Keeps the Mac and its display awake while on. The helper ends by itself if Island quits.
#[tauri::command]
pub fn set_keep_awake(on: bool, awake: tauri::State<'_, KeepAwake>, signals: tauri::State<'_, std::sync::Arc<crate::Signals>>) -> Result<bool, String> {
    let mut slot = awake.0.lock().unwrap();
    if let Some(mut c) = slot.take() {
        let _ = c.kill();
        let _ = c.wait();
    }
    if on {
        let child = Command::new("/usr/bin/caffeinate").args(["-di", "-w", &std::process::id().to_string()]).spawn().map_err(|e| e.to_string())?;
        *slot = Some(child);
    }
    signals.set_side(crate::side::AWAKE, on);
    Ok(on)
}

#[tauri::command]
pub fn keep_awake_on(awake: tauri::State<'_, KeepAwake>) -> bool {
    awake.0.lock().unwrap().is_some()
}
