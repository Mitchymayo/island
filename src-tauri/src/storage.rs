//! What is using the disk: the biggest folders in the home folder and Applications,
//! measured with `du` on a few background threads so the panel never waits on it.
//! A finished scan is kept for ten minutes; the panel can ask for a fresh one.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use sysinfo::Disks;

use crate::actions::home;

#[derive(serde::Serialize, Clone)]
pub struct Folder {
    name: String,
    path: String,
    gb: f64,
}

#[derive(serde::Serialize)]
pub struct Storage {
    total_gb: f64,
    free_gb: f64,
    /// The biggest folders, largest first.
    folders: Vec<Folder>,
    /// Used space that none of the measured folders account for (macOS itself, other
    /// users, snapshots, purgeable space). Only known once the scan has finished.
    other_gb: Option<f64>,
    done: usize,
    todo: usize,
}

struct Scan {
    started: Option<Instant>,
    found: Vec<Folder>,
    todo: usize,
    done: usize,
}

static SCAN: Mutex<Scan> = Mutex::new(Scan { started: None, found: Vec::new(), todo: 0, done: 0 });

/// How long a finished scan is reused before a new one starts by itself.
const FRESH_FOR: Duration = Duration::from_secs(600);
/// `du` runs this many at a time, at low priority.
const WORKERS: usize = 4;
/// How many folders the panel lists.
const SHOWN: usize = 14;
const GB: f64 = 1_073_741_824.0;

/// Library folders worth measuring on their own. The rest of Library is left out on
/// purpose: other apps' containers and the private folders (Mail, Messages, Safari)
/// either ask for permission or need Full Disk Access.
const LIBRARY: [&str; 3] = ["Caches", "Application Support", "Developer"];

/// Every folder in the home folder (hidden ones too, where tool caches and models
/// live), the chosen Library folders, and Applications.
fn targets() -> Vec<(String, PathBuf)> {
    let home = home();
    let mut out = Vec::new();
    if let Ok(entries) = std::fs::read_dir(&home) {
        for e in entries.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            // Library is split up below; the Trash needs Full Disk Access.
            if name == "Library" || name == ".Trash" {
                continue;
            }
            // Folders only, and never through a link.
            if e.file_type().is_ok_and(|t| t.is_dir()) {
                out.push((format!("~/{name}"), e.path()));
            }
        }
    }
    for name in LIBRARY {
        let p = home.join("Library").join(name);
        if p.is_dir() {
            out.push((format!("Library/{name}"), p));
        }
    }
    out.push(("Applications".into(), PathBuf::from("/Applications")));
    out
}

/// Size of a folder in bytes. Folders it may not read are skipped, so a partly
/// readable folder still reports what it could count.
fn measure(path: &Path) -> u64 {
    let Ok(out) = Command::new("/usr/bin/nice")
        .args(["-n", "15", "/usr/bin/du", "-sxk"])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
    else {
        return 0;
    };
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .next()
        .and_then(|kb| kb.parse::<u64>().ok())
        .map_or(0, |kb| kb * 1024)
}

fn start(scan: &mut Scan) {
    let queue = Arc::new(Mutex::new(targets()));
    scan.started = Some(Instant::now());
    scan.found.clear();
    scan.todo = queue.lock().unwrap().len();
    scan.done = 0;
    for _ in 0..WORKERS {
        let queue = queue.clone();
        std::thread::spawn(move || {
            loop {
                let Some((name, path)) = queue.lock().unwrap().pop() else { return };
                let bytes = measure(&path);
                let mut s = SCAN.lock().unwrap();
                s.done += 1;
                s.found.push(Folder { name, path: path.to_string_lossy().into_owned(), gb: bytes as f64 / GB });
            }
        });
    }
}

/// Size and free space of the startup disk.
fn disk() -> (f64, f64) {
    Disks::new_with_refreshed_list()
        .iter()
        .find(|d| d.mount_point() == Path::new("/"))
        .map_or((0.0, 0.0), |d| (d.total_space() as f64 / GB, d.available_space() as f64 / GB))
}

/// What is using the disk so far. Starts a scan when there is none, the last one is old,
/// or `rescan` is set; the panel asks again until `done` reaches `todo`.
#[tauri::command(async)]
pub fn storage_use(rescan: bool) -> Storage {
    let (total_gb, free_gb) = disk();
    let mut s = SCAN.lock().unwrap();
    let running = s.done < s.todo;
    let stale = s.started.is_none_or(|t| t.elapsed() > FRESH_FOR);
    if !running && (stale || rescan) {
        start(&mut s);
    }
    let mut folders = s.found.clone();
    folders.sort_by(|a, b| b.gb.total_cmp(&a.gb));
    let finished = s.done >= s.todo;
    let other_gb = finished.then(|| (total_gb - free_gb - folders.iter().map(|f| f.gb).sum::<f64>()).max(0.0));
    folders.truncate(SHOWN);
    Storage { total_gb, free_gb, folders, other_gb, done: s.done, todo: s.todo }
}

/// Shows a measured folder in Finder. Only folders from the last scan are allowed.
#[tauri::command]
pub fn storage_reveal(path: String) -> Result<(), String> {
    if !SCAN.lock().unwrap().found.iter().any(|f| f.path == path) {
        return Err("That folder is no longer in the list.".into());
    }
    Command::new("/usr/bin/open").arg("-R").arg(&path).status().map_err(|e| e.to_string())?;
    Ok(())
}
