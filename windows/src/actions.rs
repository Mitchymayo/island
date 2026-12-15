//! Finding Claude Code and project folders, and opening both. Every command checks its input
//! here; the page never passes a command line.

use std::ffi::OsStr;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;

/// A command that does not flash a black console window.
pub fn quiet(program: impl AsRef<OsStr>) -> Command {
    let mut cmd = Command::new(program);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd
}

pub fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default())
}

/// Accepts only an existing folder. Projects on Windows often sit on another drive, so
/// unlike on the Mac it may be outside the home folder.
pub fn checked_dir(dir: Option<String>) -> Result<PathBuf, String> {
    let Some(dir) = dir else { return Ok(home()) };
    let path = PathBuf::from(&dir);
    if path.is_absolute() && path.is_dir() { Ok(path) } else { Err("That folder no longer exists.".into()) }
}

/// The real `claude.exe`. The `claude.cmd` that npm makes is passed over: a batch file cannot
/// take a prompt with line breaks.
pub fn claude_bin() -> Option<PathBuf> {
    let mut places = vec![home().join(r".local\bin\claude.exe")];
    if let Some(npm) = std::env::var_os("APPDATA") {
        places.push(PathBuf::from(npm).join(r"npm\node_modules\@anthropic-ai\claude-code\bin\claude.exe"));
    }
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            places.push(dir.join("claude.exe"));
            places.push(dir.join(r"node_modules\@anthropic-ai\claude-code\bin\claude.exe"));
        }
    }
    places.into_iter().find(|p| p.is_file())
}

#[derive(serde::Serialize)]
pub struct Project {
    name: String,
    path: String,
}

/// Folders in the usual places for projects, most recently changed first.
#[tauri::command(async)]
pub fn projects() -> Vec<Project> {
    let mut found: Vec<(std::time::SystemTime, Project)> = [r"source\repos", r"Documents\GitHub", "Developer", "Projects", "repos", "dev", "code"]
        .iter()
        .filter_map(|d| std::fs::read_dir(home().join(d)).ok())
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            let meta = e.metadata().ok()?;
            (meta.is_dir() && !name.starts_with('.'))
                .then(|| (meta.modified().unwrap_or(std::time::UNIX_EPOCH), Project { name, path: e.path().to_string_lossy().into_owned() }))
        })
        .collect();
    found.sort_by(|a, b| b.0.cmp(&a.0));
    found.into_iter().take(12).map(|(_, p)| p).collect()
}

/// Asks for a folder, for projects kept somewhere else.
#[tauri::command(async)]
pub fn pick_folder() -> Option<String> {
    rfd::FileDialog::new().set_title("Choose a project folder").pick_folder().map(|p| p.to_string_lossy().into_owned())
}

/// Runs Claude Code in a new terminal window.
pub fn claude_in_terminal(dir: &Path, args: &[&str]) -> Result<(), String> {
    let bin = claude_bin().ok_or("Claude Code was not found. Install it, then try again.")?;
    Command::new(bin).args(args).current_dir(dir).creation_flags(CREATE_NEW_CONSOLE).spawn().map(|_| ()).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn launch_claude(dir: Option<String>) -> Result<(), String> {
    claude_in_terminal(&checked_dir(dir)?, &[])
}

/// Brings the terminal a session runs in to the front: the closest parent with a window.
#[tauri::command(async)]
pub fn focus_session(pid: u32) -> Result<(), String> {
    use sysinfo::{Pid, ProcessesToUpdate, System};
    let mut sys = System::new();
    sys.refresh_processes(ProcessesToUpdate::All, true);
    let (mut chain, mut next) = (Vec::new(), Some(Pid::from_u32(pid)));
    while let Some(p) = next.filter(|p| chain.len() < 12 && !chain.contains(&p.as_u32())) {
        chain.push(p.as_u32());
        next = sys.process(p).and_then(|p| p.parent());
    }
    if crate::win::focus_process(&chain) { Ok(()) } else { Err("Could not find that session's window.".into()) }
}
