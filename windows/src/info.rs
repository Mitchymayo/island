//! The Info tab: the timer, and what is using the processor and the memory.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sysinfo::{ProcessesToUpdate, System};

use crate::Signals;

#[derive(Default)]
pub struct Timer(Mutex<Option<Instant>>);

impl Timer {
    /// True once, when a running timer reaches its end.
    pub fn finished(&self) -> bool {
        let mut end = self.0.lock().unwrap();
        let done = end.is_some_and(|t| t <= Instant::now());
        if done {
            *end = None;
        }
        done
    }
}

#[tauri::command]
pub fn timer_start(secs: u64, timer: tauri::State<'_, Timer>, signals: tauri::State<'_, Arc<Signals>>) -> u64 {
    let secs = secs.clamp(1, 4 * 3600);
    *timer.0.lock().unwrap() = Some(Instant::now() + Duration::from_secs(secs));
    signals.set_timer(true);
    secs
}

#[tauri::command]
pub fn timer_cancel(timer: tauri::State<'_, Timer>, signals: tauri::State<'_, Arc<Signals>>) {
    signals.set_timer(false);
    *timer.0.lock().unwrap() = None;
}

#[tauri::command]
pub fn timer_remaining(timer: tauri::State<'_, Timer>) -> Option<u64> {
    timer.0.lock().unwrap().map(|end| end.saturating_duration_since(Instant::now()).as_secs())
}

/// The process list, and the ids last shown to the user: only those may be quit.
pub struct Procs(pub Mutex<(System, Vec<u32>)>);

#[derive(serde::Serialize)]
pub struct TopApp {
    pid: u32,
    name: String,
    cpu: f32,
    mem_mb: u64,
}

fn plain(name: &std::ffi::OsStr) -> String {
    let name = name.to_string_lossy();
    name.strip_suffix(".exe").unwrap_or(&name).to_string()
}

#[tauri::command(async)]
pub fn top_apps(procs: tauri::State<'_, Procs>) -> Vec<TopApp> {
    let mut guard = procs.0.lock().unwrap();
    guard.0.refresh_processes(ProcessesToUpdate::All, true);
    // Windows counts every core as 100%. The tile shows the whole machine, so the list does too.
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get()) as f32;
    let mut list: Vec<TopApp> = guard
        .0
        .processes()
        .iter()
        // Process 0 is the idle time itself.
        .filter(|(pid, _)| pid.as_u32() != 0)
        .map(|(pid, p)| TopApp { pid: pid.as_u32(), name: plain(p.name()), cpu: p.cpu_usage() / cores, mem_mb: p.memory() / 1_048_576 })
        .collect();
    list.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
    list.truncate(6);
    guard.1 = list.iter().map(|a| a.pid).collect();
    list
}

#[derive(serde::Serialize)]
pub struct MemApp {
    pid: u32,
    name: String,
    mem_mb: u64,
    count: u32,
}

#[derive(serde::Serialize)]
pub struct Memory {
    used_gb: f64,
    total_gb: f64,
    swap_gb: f64,
    apps: Vec<MemApp>,
}

/// Totals, and the ten biggest users with processes of one name added together.
#[tauri::command(async)]
pub fn top_memory(procs: tauri::State<'_, Procs>) -> Memory {
    let mut guard = procs.0.lock().unwrap();
    guard.0.refresh_processes(ProcessesToUpdate::All, true);
    guard.0.refresh_memory();
    let mut groups: HashMap<String, MemApp> = HashMap::new();
    for (pid, p) in guard.0.processes() {
        let name = plain(p.name());
        let app = groups.entry(name.clone()).or_insert(MemApp { pid: pid.as_u32(), name, mem_mb: 0, count: 0 });
        app.mem_mb += p.memory() / 1_048_576;
        app.count += 1;
    }
    let mut apps: Vec<MemApp> = groups.into_values().collect();
    apps.sort_by(|a, b| b.mem_mb.cmp(&a.mem_mb).then_with(|| a.name.cmp(&b.name)));
    apps.truncate(10);
    guard.1 = apps.iter().filter(|a| a.count == 1).map(|a| a.pid).collect();
    const GB: f64 = 1_073_741_824.0;
    Memory { used_gb: guard.0.used_memory() as f64 / GB, total_gb: guard.0.total_memory() as f64 / GB, swap_gb: guard.0.used_swap() as f64 / GB, apps }
}

/// Asks an app to close, the way its own close button does. Nothing is forced.
#[tauri::command(async)]
pub fn quit_app(pid: u32, procs: tauri::State<'_, Procs>) -> Result<(), String> {
    if !procs.0.lock().unwrap().1.contains(&pid) || pid == std::process::id() {
        return Err("That app is no longer in the list.".into());
    }
    let mut cmd = crate::actions::quiet("taskkill");
    let out = cmd.args(["/PID", &pid.to_string()]).output().map_err(|e| e.to_string())?;
    if out.status.success() { Ok(()) } else { Err("It can't be closed from here. Close it from its own window.".into()) }
}
