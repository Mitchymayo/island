//! Developer tools: listening ports, the busiest apps, git and CI state, and the lights
//! for local servers.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;

use sysinfo::{ProcessesToUpdate, System};

use crate::actions::{checked_dir, home};

const PATH: &str = "/opt/homebrew/bin:/usr/local/bin:/usr/bin:/bin";

fn run(program: &str, args: &[&str], dir: Option<&Path>) -> Option<String> {
    let mut cmd = Command::new(program);
    cmd.args(args).env("PATH", PATH).stdin(Stdio::null()).stderr(Stdio::null());
    if let Some(d) = dir {
        cmd.current_dir(d);
    }
    let out = cmd.output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

// ---------------------------------------------------------------------------------------
// Ports

#[derive(serde::Serialize, Clone)]
pub struct Port {
    pid: u32,
    name: String,
    port: u16,
    /// True when it only answers on this Mac (127.0.0.1 or ::1).
    local_only: bool,
}

fn listening() -> Vec<Port> {
    // lsof prints one field per line: p = process id, c = command, n = address.
    let Some(text) = run("/usr/sbin/lsof", &["-nP", "-iTCP", "-sTCP:LISTEN", "-F", "pcn"], None) else { return Vec::new() };
    let (mut pid, mut name, mut found) = (0u32, String::new(), Vec::<Port>::new());
    for line in text.lines() {
        let (tag, rest) = line.split_at(1.min(line.len()));
        match tag {
            "p" => pid = rest.parse().unwrap_or(0),
            "c" => name = rest.to_string(),
            "n" => {
                let Some((addr, port)) = rest.rsplit_once(':') else { continue };
                let Ok(port) = port.parse::<u16>() else { continue };
                if !found.iter().any(|p| p.pid == pid && p.port == port) {
                    found.push(Port { pid, name: name.clone(), port, local_only: addr == "127.0.0.1" || addr == "[::1]" });
                }
            }
            _ => {}
        }
    }
    found.sort_by_key(|p| p.port);
    found
}

#[derive(serde::Deserialize, serde::Serialize, Clone)]
struct Server {
    name: String,
    port: u16,
}

#[derive(serde::Serialize)]
pub struct Light {
    name: String,
    port: u16,
    up: bool,
}

#[derive(serde::Serialize)]
pub struct Ports {
    lights: Vec<Light>,
    ports: Vec<Port>,
}

/// Servers to show a light for, from `servers.json` in the app's folder: a list of
/// `{"name": "...", "port": 1234}`. Edit that file to change them.
fn servers() -> Vec<Server> {
    let file = home().join("Library/Application Support/Island/servers.json");
    std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

#[tauri::command(async)]
pub fn ports() -> Ports {
    let ports = listening();
    let lights = servers().into_iter().map(|s| Light { up: ports.iter().any(|p| p.port == s.port), name: s.name, port: s.port }).collect();
    Ports { lights, ports }
}

/// Asks the process behind a listening port to stop. Only processes that are listening
/// right now are accepted, and macOS refuses any that are not yours.
#[tauri::command(async)]
pub fn stop_port(pid: u32) -> Result<(), String> {
    if pid <= 1 || pid == std::process::id() || !listening().iter().any(|p| p.pid == pid) {
        return Err("That process is no longer listening.".into());
    }
    let ok = Command::new("/bin/kill").args(["-TERM", &pid.to_string()]).status().is_ok_and(|s| s.success());
    if ok { Ok(()) } else { Err("macOS did not allow stopping that process.".into()) }
}

// ---------------------------------------------------------------------------------------
// Busiest apps

pub struct Procs(pub Mutex<(System, Vec<u32>)>);

#[derive(serde::Serialize)]
pub struct App {
    pid: u32,
    name: String,
    cpu: f32,
    mem_mb: u64,
}

/// The six processes using the most processor time since the last call.
#[tauri::command(async)]
pub fn top_apps(procs: tauri::State<'_, Procs>) -> Vec<App> {
    let mut guard = procs.0.lock().unwrap();
    guard.0.refresh_processes(ProcessesToUpdate::All, true);
    let mut list: Vec<App> = guard
        .0
        .processes()
        .iter()
        .map(|(pid, p)| App { pid: pid.as_u32(), name: p.name().to_string_lossy().into_owned(), cpu: p.cpu_usage(), mem_mb: p.memory() / 1_048_576 })
        .collect();
    list.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
    list.truncate(6);
    guard.1 = list.iter().map(|a| a.pid).collect();
    list
}

#[derive(serde::Serialize)]
pub struct MemApp {
    /// The biggest process of the group; only used to quit a single-process app.
    pid: u32,
    name: String,
    mem_mb: u64,
    /// How many processes share this name (browsers and editors run many helpers).
    count: u32,
}

#[derive(serde::Serialize)]
pub struct Memory {
    used_gb: f64,
    total_gb: f64,
    swap_gb: f64,
    apps: Vec<MemApp>,
}

/// What is using memory: totals, and the ten biggest users with helper processes of the
/// same name added together.
#[tauri::command(async)]
pub fn top_memory(procs: tauri::State<'_, Procs>) -> Memory {
    let mut guard = procs.0.lock().unwrap();
    guard.0.refresh_processes(ProcessesToUpdate::All, true);
    guard.0.refresh_memory();
    let mut groups: std::collections::HashMap<String, (u32, u64, u64, u32)> = std::collections::HashMap::new();
    for (pid, p) in guard.0.processes() {
        let mem = p.memory();
        let g = groups.entry(p.name().to_string_lossy().into_owned()).or_insert((pid.as_u32(), 0, 0, 0));
        if mem > g.1 {
            (g.0, g.1) = (pid.as_u32(), mem);
        }
        g.2 += mem;
        g.3 += 1;
    }
    let mut apps: Vec<MemApp> =
        groups.into_iter().map(|(name, (pid, _, total, count))| MemApp { pid, name, mem_mb: total / 1_048_576, count }).collect();
    apps.sort_by(|a, b| b.mem_mb.cmp(&a.mem_mb).then_with(|| a.name.cmp(&b.name)));
    apps.truncate(10);
    // Only single-process entries can be quit from the list.
    guard.1 = apps.iter().filter(|a| a.count == 1).map(|a| a.pid).collect();
    const GB: f64 = 1_073_741_824.0;
    Memory {
        used_gb: guard.0.used_memory() as f64 / GB,
        total_gb: guard.0.total_memory() as f64 / GB,
        swap_gb: guard.0.used_swap() as f64 / GB,
        apps,
    }
}

/// Asks one of the listed apps to quit. macOS refuses for processes that are not yours.
#[tauri::command(async)]
pub fn quit_app(pid: u32, procs: tauri::State<'_, Procs>) -> Result<(), String> {
    if pid <= 1 || pid == std::process::id() || !procs.0.lock().unwrap().1.contains(&pid) {
        return Err("That app is no longer in the list.".into());
    }
    let ok = Command::new("/bin/kill").args(["-TERM", &pid.to_string()]).status().is_ok_and(|s| s.success());
    if ok { Ok(()) } else { Err("macOS did not allow quitting that process.".into()) }
}

// ---------------------------------------------------------------------------------------
// Git and CI for the chosen folder

/// The folder picked in the Dev tab, remembered here so CI can be watched while the
/// panel is closed.
pub struct ProjectDir(pub Mutex<Option<PathBuf>>);

#[tauri::command]
pub fn set_project(dir: Option<String>, project: tauri::State<'_, ProjectDir>) {
    *project.0.lock().unwrap() = dir.and_then(|d| checked_dir(Some(d)).ok());
}

#[derive(serde::Serialize, Default)]
pub struct Git {
    branch: String,
    ahead: u32,
    behind: u32,
    changed: u32,
    pr: Option<String>,
    run: Option<Run>,
}

#[derive(serde::Serialize, Clone, PartialEq)]
pub struct Run {
    pub id: u64,
    pub name: String,
    /// "queued", "in_progress" or "completed".
    pub status: String,
    /// "success", "failure" and so on, once completed.
    pub conclusion: String,
}

fn gh() -> Option<&'static str> {
    ["/opt/homebrew/bin/gh", "/usr/local/bin/gh"].into_iter().find(|p| Path::new(p).is_file())
}

/// The newest CI run on the folder's current branch, through the `gh` tool.
pub fn latest_run(dir: &Path) -> Option<Run> {
    let branch = run("/usr/bin/git", &["rev-parse", "--abbrev-ref", "HEAD"], Some(dir))?;
    let out = run(gh()?, &["run", "list", "-L", "1", "-b", branch.trim(), "--json", "databaseId,status,conclusion,workflowName"], Some(dir))?;
    let v: serde_json::Value = serde_json::from_str(&out).ok()?;
    let r = v.get(0)?;
    let text = |k: &str| r.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    Some(Run { id: r.get("databaseId")?.as_u64()?, name: text("workflowName"), status: text("status"), conclusion: text("conclusion") })
}

/// Branch, commits ahead and behind, changed files, and (when the folder is a GitHub
/// repo and `gh` is installed) the open pull request and newest CI run.
#[tauri::command(async)]
pub fn git_state(dir: Option<String>) -> Result<Option<Git>, String> {
    let dir = checked_dir(dir)?;
    let Some(status) = run("/usr/bin/git", &["status", "--porcelain=v2", "--branch"], Some(&dir)) else { return Ok(None) };
    let mut git = Git::default();
    for line in status.lines() {
        if let Some(head) = line.strip_prefix("# branch.head ") {
            git.branch = head.to_string();
        } else if let Some(ab) = line.strip_prefix("# branch.ab ") {
            let mut parts = ab.split(' ');
            git.ahead = parts.next().and_then(|a| a.trim_start_matches('+').parse().ok()).unwrap_or(0);
            git.behind = parts.next().and_then(|b| b.trim_start_matches('-').parse().ok()).unwrap_or(0);
        } else if !line.starts_with('#') {
            git.changed += 1;
        }
    }
    if let Some(gh) = gh() {
        git.pr = run(gh, &["pr", "view", "--json", "number,title"], Some(&dir))
            .and_then(|o| serde_json::from_str::<serde_json::Value>(&o).ok())
            .and_then(|v| Some(format!("#{} {}", v.get("number")?.as_u64()?, v.get("title")?.as_str()?)));
        git.run = latest_run(&dir);
    }
    Ok(Some(git))
}
