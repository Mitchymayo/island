//! Weather, batteries of Bluetooth devices, live numbers, the notes page, converting files and
//! new screenshots.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use serde_json::Value;
use sysinfo::{Disks, Networks, System};

use crate::features::support;

// ---------------------------------------------------------------------------------------
// Live numbers

pub struct Meter {
    sys: System,
    nets: Networks,
    at: Instant,
}

impl Meter {
    pub fn new() -> Meter {
        Meter { sys: System::new(), nets: Networks::new_with_refreshed_list(), at: Instant::now() }
    }
    /// CPU %, memory %, and bytes a second down and up since the last read.
    pub fn read(&mut self) -> (f32, f32, f64, f64) {
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        self.nets.refresh(true);
        let secs = self.at.elapsed().as_secs_f64().max(0.2);
        self.at = Instant::now();
        // Only real connections: a VPN's traffic would otherwise count twice.
        let (down, up) = self.nets.iter().filter(|(n, _)| n.starts_with("en")).fold((0, 0), |s, (_, d)| (s.0 + d.received(), s.1 + d.transmitted()));
        (self.sys.global_cpu_usage(), self.sys.used_memory() as f32 / self.sys.total_memory().max(1) as f32 * 100.0, down as f64 / secs, up as f64 / secs)
    }
}

pub fn disk_free() -> f64 {
    Disks::new_with_refreshed_list().iter().find(|d| d.mount_point() == Path::new("/")).map(|d| d.available_space() as f64 / 1e9).unwrap_or(0.0)
}

pub fn speed(bytes: f64) -> String {
    match bytes {
        b if b >= 1e6 => format!("{:.1} MB/s", b / 1e6),
        b => format!("{:.0} KB/s", b / 1e3),
    }
}

// ---------------------------------------------------------------------------------------
// Batteries

#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct Battery {
    pub name: String,
    pub level: u8,
}

/// The lowest level each connected device reports. A case is left out: it is not in use.
fn parse_batteries(v: &Value) -> Vec<Battery> {
    let mut out = Vec::new();
    for part in v["SPBluetoothDataType"].as_array().into_iter().flatten() {
        for dev in part["device_connected"].as_array().into_iter().flatten() {
            for (name, d) in dev.as_object().into_iter().flatten() {
                let level = ["Main", "Left", "Right", "Single"].iter().filter_map(|k| d[format!("device_batteryLevel{k}")].as_str()?.trim_end_matches('%').trim().parse::<u8>().ok()).min();
                if let Some(level) = level {
                    out.push(Battery { name: name.clone(), level });
                }
            }
        }
    }
    out
}

/// Asking macOS for this takes a moment, so it is only done while someone is looking.
#[tauri::command(async)]
pub fn batteries() -> Vec<Battery> {
    let Ok(out) = Command::new("/usr/sbin/system_profiler").args(["SPBluetoothDataType", "-json", "-timeout", "10"]).output() else { return Vec::new() };
    serde_json::from_slice(&out.stdout).map(|v| parse_batteries(&v)).unwrap_or_default()
}

// ---------------------------------------------------------------------------------------
// Weather, from Open-Meteo. It gets the place's name once and then its position, and nothing
// is asked until a city is typed.

fn get(url: &str, fields: &[(&str, String)]) -> Result<Value, String> {
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args(["-sS", "-m", "8", "--get", url]);
    for (k, v) in fields {
        cmd.arg("--data-urlencode").arg(format!("{k}={v}"));
    }
    let out = cmd.output().map_err(|e| e.to_string())?;
    serde_json::from_slice(&out.stdout).map_err(|_| "No answer. Check the connection.".into())
}

#[derive(serde::Serialize)]
pub struct City {
    name: String,
    lat: f64,
    lon: f64,
}

#[tauri::command(async)]
pub fn find_city(name: String) -> Result<City, String> {
    let v = get("https://geocoding-api.open-meteo.com/v1/search", &[("name", name.trim().chars().take(80).collect()), ("count", "1".into())])?;
    let r = &v["results"][0];
    let (Some(n), Some(lat), Some(lon)) = (r["name"].as_str(), r["latitude"].as_f64(), r["longitude"].as_f64()) else { return Err("That city was not found.".into()) };
    // Rounded to about a kilometre.
    let near = |x: f64| (x * 100.0).round() / 100.0;
    Ok(City { name: n.into(), lat: near(lat), lon: near(lon) })
}

fn sky(code: u64) -> &'static str {
    match code {
        0 => "Clear",
        1 | 2 => "Some clouds",
        3 => "Cloudy",
        45 | 48 => "Fog",
        51..=57 => "Drizzle",
        61..=67 | 80..=82 => "Rain",
        71..=77 | 85 | 86 => "Snow",
        95..=99 => "Storm",
        _ => "",
    }
}

#[derive(serde::Serialize)]
pub struct Weather {
    now: i64,
    high: i64,
    low: i64,
    sky: &'static str,
}

#[tauri::command(async)]
pub fn weather(lat: f64, lon: f64, celsius: bool) -> Result<Weather, String> {
    let v = get(
        "https://api.open-meteo.com/v1/forecast",
        &[
            ("latitude", lat.to_string()),
            ("longitude", lon.to_string()),
            ("current", "temperature_2m,weather_code".into()),
            ("daily", "temperature_2m_max,temperature_2m_min".into()),
            ("forecast_days", "1".into()),
            ("timezone", "auto".into()),
            ("temperature_unit", if celsius { "celsius" } else { "fahrenheit" }.into()),
        ],
    )?;
    let n = |p: &str| v.pointer(p).and_then(|x| x.as_f64()).map(|x| x.round() as i64);
    let (Some(now), Some(high), Some(low)) = (n("/current/temperature_2m"), n("/daily/temperature_2m_max/0"), n("/daily/temperature_2m_min/0")) else { return Err("No forecast for that place.".into()) };
    Ok(Weather { now, high, low, sky: sky(v.pointer("/current/weather_code").and_then(|x| x.as_u64()).unwrap_or(100)) })
}

// ---------------------------------------------------------------------------------------
// Notes: one page of text, kept in the app's own folder.

#[tauri::command(async)]
pub fn notes_read() -> String {
    std::fs::read_to_string(support().join("notes.txt")).unwrap_or_default()
}

#[tauri::command(async)]
pub fn notes_write(text: String) -> Result<(), String> {
    // Written aside first, so a crash cannot leave half a page.
    let (file, part) = (support().join("notes.txt"), support().join("notes.txt.part"));
    std::fs::write(&part, text).and_then(|_| std::fs::rename(part, file)).map_err(|e| e.to_string())
}

// ---------------------------------------------------------------------------------------
// Converting

const PICTURES: [&str; 5] = ["png", "jpeg", "heic", "tiff", "pdf"];
const TEXTS: [&str; 4] = ["txt", "rtf", "html", "docx"];

/// What a file can be turned into, going by its ending.
fn targets(path: &Path) -> Vec<&'static str> {
    let ext = path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let same = |t: &&&str| **t != ext && !(**t == "jpeg" && ext == "jpg") && !(**t == "tiff" && ext == "tif");
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "heic" | "tiff" | "tif" | "webp" | "gif" | "bmp" => PICTURES.iter().filter(same).copied().collect(),
        "txt" | "md" | "rtf" | "html" | "htm" | "doc" | "docx" | "odt" => TEXTS.iter().filter(same).copied().collect(),
        _ => Vec::new(),
    }
}

/// A name next to the original that is not taken.
fn beside(path: &Path, ext: &str) -> PathBuf {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    (1..).map(|n| path.with_file_name(if n == 1 { format!("{stem}.{ext}") } else { format!("{stem} {n}.{ext}") })).find(|p| !p.exists()).unwrap()
}

#[tauri::command]
pub fn convert_targets(path: String) -> Vec<&'static str> {
    targets(Path::new(&path))
}

/// Makes a converted copy next to the original, with tools that ship with macOS, and says where.
pub fn convert(path: &Path, to: &str) -> Result<PathBuf, String> {
    let to = targets(path).into_iter().find(|t| *t == to).ok_or("That file can't be turned into that.")?;
    let out = beside(path, if to == "jpeg" { "jpg" } else { to });
    let mut cmd = if PICTURES.contains(&to) {
        let mut c = Command::new("/usr/bin/sips");
        c.args(["-s", "format", to]).arg(path).arg("--out").arg(&out);
        c
    } else {
        let mut c = Command::new("/usr/bin/textutil");
        c.args(["-convert", to, "-output"]).arg(&out).arg(path);
        c
    };
    let _ = cmd.output();
    if out.exists() { Ok(out) } else { Err("macOS could not convert that file.".into()) }
}

// ---------------------------------------------------------------------------------------
// Screenshots

/// Where macOS puts screenshots: the Desktop unless it was changed.
pub fn screenshot_dir() -> PathBuf {
    let set = Command::new("/usr/bin/defaults").args(["read", "com.apple.screencapture", "location"]).output().ok().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default();
    let home = crate::actions::home();
    match set.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None if set.starts_with('/') => PathBuf::from(set),
        None => home.join("Desktop"),
    }
}

/// Screenshots newer than `since`. macOS marks its own with a hidden name first, which is skipped.
pub fn new_screenshots(dir: &Path, since: std::time::SystemTime) -> Vec<PathBuf> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| {
            let n = e.file_name().to_string_lossy().into_owned();
            (n.starts_with("Screenshot ") || n.starts_with("Screen Recording ")) && e.metadata().and_then(|m| m.created()).is_ok_and(|t| t > since)
        })
        .map(|e| e.path())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lowest_earbud_counts_and_the_case_does_not() {
        let v = serde_json::json!({ "SPBluetoothDataType": [{ "device_connected": [
            { "Earbuds": { "device_batteryLevelLeft": "80%", "device_batteryLevelRight": "71 %", "device_batteryLevelCase": "5%" } },
            { "Mouse": { "device_batteryLevelMain": "40%" } },
            { "Speaker": { "device_address": "x" } }
        ], "device_not_connected": [{ "Old": { "device_batteryLevelMain": "9%" } }] }] });
        assert_eq!(parse_batteries(&v), [Battery { name: "Earbuds".into(), level: 71 }, Battery { name: "Mouse".into(), level: 40 }]);
    }

    #[test]
    fn a_copy_never_replaces_a_file() {
        let dir = std::env::temp_dir().join(format!("island-convert-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let a = dir.join("page.txt");
        std::fs::write(&a, "hello").unwrap();
        std::fs::write(dir.join("page.rtf"), "mine").unwrap();
        let made = convert(&a, "rtf").unwrap();
        assert_eq!(made, dir.join("page 2.rtf"));
        assert_eq!(std::fs::read_to_string(dir.join("page.rtf")).unwrap(), "mine");
        assert!(convert(&a, "png").is_err());
        assert!(!targets(Path::new("a.JPG")).contains(&"jpeg"));
        std::fs::remove_dir_all(dir).unwrap();
    }
}
