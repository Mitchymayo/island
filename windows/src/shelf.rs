//! The shelf: a list of file paths. Files are never copied or moved, only pointed at.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;

use tauri::Manager;

pub struct Shelf(Mutex<Vec<String>>);

#[derive(serde::Serialize)]
pub struct ShelfItem {
    name: String,
    path: String,
    is_dir: bool,
}

fn file() -> PathBuf {
    let dir = PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("Island");
    let _ = std::fs::create_dir_all(&dir);
    dir.join("shelf.json")
}

pub fn start(app: &tauri::App) {
    let saved = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    app.manage(Shelf(Mutex::new(saved)));
}

fn items(list: &[String]) -> Vec<ShelfItem> {
    list.iter()
        .filter(|p| Path::new(p).exists())
        .map(|p| ShelfItem {
            name: Path::new(p).file_name().map_or_else(|| p.clone(), |n| n.to_string_lossy().into_owned()),
            path: p.clone(),
            is_dir: Path::new(p).is_dir(),
        })
        .collect()
}

fn save(list: &[String]) -> Vec<ShelfItem> {
    let _ = std::fs::write(file(), serde_json::to_vec(list).unwrap_or_default());
    items(list)
}

#[tauri::command]
pub fn shelf_list(shelf: tauri::State<'_, Shelf>) -> Vec<ShelfItem> {
    items(&shelf.0.lock().unwrap())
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
    save(&list)
}

#[tauri::command]
pub fn shelf_remove(path: String, shelf: tauri::State<'_, Shelf>) -> Vec<ShelfItem> {
    let mut list = shelf.0.lock().unwrap();
    list.retain(|p| *p != path);
    save(&list)
}

#[tauri::command]
pub fn shelf_clear(shelf: tauri::State<'_, Shelf>) -> Vec<ShelfItem> {
    let mut list = shelf.0.lock().unwrap();
    list.clear();
    save(&list)
}

/// Starts a real drag of the file, so it can be dropped in a folder or another app.
#[tauri::command]
pub fn shelf_drag(path: String, window: tauri::WebviewWindow, shelf: tauri::State<'_, Shelf>) -> Result<(), String> {
    if !shelf.0.lock().unwrap().contains(&path) {
        return Err("That file is not on the shelf.".into());
    }
    let target = window.clone();
    // The drag has to run on the thread that owns the window.
    window
        .run_on_main_thread(move || {
            let icon = drag::Image::Raw(include_bytes!("../icons/32x32.png").to_vec());
            let _ = drag::start_drag(&target, drag::DragItem::Files(vec![path.into()]), icon, |_, _| {}, drag::Options::default());
        })
        .map_err(|e| e.to_string())
}

/// Shows a shelf item in File Explorer. Only paths that are on the shelf are accepted.
#[tauri::command(async)]
pub fn reveal(path: String, shelf: tauri::State<'_, Shelf>) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    if !shelf.0.lock().unwrap().contains(&path) {
        return Err("That file is not on the shelf.".into());
    }
    // Explorer reads its own command line, so the quotes have to sit exactly here. A Windows
    // path cannot hold a quote itself.
    Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn().map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn is_dir(path: String) -> bool {
    Path::new(&path).is_dir()
}
