//! What is playing, in any app, its controls, and synced lyrics. macOS only tells its own
//! programs, so the small helper in native/media.m is loaded by /usr/bin/perl for each question.

use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::Value;
use tauri::Manager;

use crate::features::{support, Prefs};
use crate::Signals;

static HELPER: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/media.dylib"));
const LOADER: &str = r#"use DynaLoader; my $l = DynaLoader::dl_load_file($ARGV[0], 0) or exit 1; my $s = DynaLoader::dl_find_symbol($l, "np_run") or exit 1; DynaLoader::dl_install_xsub("main::np", $s); np();"#;

/// The last picture and the last lyrics, so neither is fetched twice for the same song.
#[derive(Default)]
pub struct Media {
    art: Mutex<(String, String)>,
    lyrics: Mutex<(String, Arc<Vec<Line>>)>,
}

#[derive(serde::Serialize, Clone)]
pub struct NowPlaying {
    app: String,
    bundle: String,
    pub playing: bool,
    pub title: String,
    pub artist: String,
    album: String,
    art_url: String,
    pub position: f64,
    pub duration: f64,
    /// 1 off, 2 albums, 3 songs. Nothing when the app does not say.
    shuffle: Option<i64>,
    /// 1 off, 2 one song, 3 all.
    repeat: Option<i64>,
}

#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct Line {
    at: f64,
    text: String,
}

fn helper(env: &[(&str, &str)]) -> Option<String> {
    let file = support().join("media.dylib");
    {
        // Swapped in whole: macOS stops a program whose loaded code is changed under it.
        static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        if std::fs::read(&file).ok().as_deref() != Some(HELPER) {
            let temp = support().join("media.dylib.tmp");
            std::fs::write(&temp, HELPER).ok()?;
            std::fs::rename(&temp, &file).ok()?;
        }
    }
    let out = Command::new("/usr/bin/perl").args(["-e", LOADER]).arg(&file).envs(env.iter().copied()).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
    Some(String::from_utf8_lossy(&out.stdout).trim().to_string())
}

pub fn read(media: &Media) -> Option<NowPlaying> {
    let seen = media.art.lock().unwrap().0.clone();
    let v: Value = serde_json::from_str(&helper(&[("ISLAND_SEEN", &seen)])?).ok()?;
    let text = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let num = |k: &str| v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0);
    let key = v.get("key")?.as_str()?.to_string();
    let art_url = {
        let mut art = media.art.lock().unwrap();
        if let Some(data) = v.get("art").and_then(|a| a.as_str()) {
            *art = (key.clone(), format!("data:{};base64,{data}", text("art_type")));
        } else if art.0 != key {
            *art = Default::default();
        }
        art.1.clone()
    };
    Some(NowPlaying {
        app: text("app"),
        bundle: text("bundle"),
        playing: v["playing"].as_bool().unwrap_or(false),
        title: text("title"),
        artist: text("artist"),
        album: text("album"),
        art_url,
        position: num("position"),
        duration: num("duration"),
        shuffle: v["shuffle"].as_i64(),
        repeat: v["repeat"].as_i64(),
    })
}

pub fn send(action: &str, value: f64) -> Result<(), String> {
    if !["play", "pause", "playpause", "next", "previous", "seek", "shuffle", "repeat"].contains(&action) || !value.is_finite() {
        return Err("Unknown action.".into());
    }
    helper(&[("ISLAND_CMD", action), ("ISLAND_VALUE", &value.to_string())]).map(|_| ()).ok_or_else(|| "The player did not answer.".into())
}

#[tauri::command(async)]
pub fn media_state(media: tauri::State<'_, Media>) -> Option<NowPlaying> {
    read(&media)
}

#[tauri::command(async)]
pub fn media_cmd(action: String, value: Option<f64>) -> Result<(), String> {
    send(&action, value.unwrap_or(0.0))
}

/// Opens the app that is playing.
#[tauri::command(async)]
pub fn media_open(media: tauri::State<'_, Media>) -> Result<(), String> {
    let n = read(&media).filter(|n| !n.bundle.is_empty()).ok_or("Nothing is playing.")?;
    Command::new("/usr/bin/open").args(["-b", &n.bundle]).status().map_err(|e| e.to_string())?;
    Ok(())
}

/// Reads "[01:23.45] words" lines. One line of words can carry several times.
fn parse_lrc(text: &str) -> Vec<Line> {
    let mut out = Vec::new();
    for raw in text.lines() {
        let mut rest = raw.trim();
        let mut times = Vec::new();
        while let Some((stamp, after)) = rest.strip_prefix('[').and_then(|r| r.split_once(']')) {
            let Some(at) = stamp.split_once(':').and_then(|(m, s)| Some(m.parse::<f64>().ok()? * 60.0 + s.parse::<f64>().ok()?)) else { break };
            times.push(at);
            rest = after.trim_start();
        }
        out.extend(times.into_iter().map(|at| Line { at, text: rest.to_string() }));
    }
    out.sort_by(|a, b| a.at.total_cmp(&b.at));
    out
}

/// The line being sung at this moment.
fn line_at(lines: &[Line], at: f64) -> Option<&str> {
    lines.iter().rev().find(|l| l.at <= at + 0.25).map(|l| l.text.as_str()).filter(|t| !t.is_empty())
}

/// Looks the song up on LRCLIB, which gets its title, artist and length and nothing else.
fn find_lyrics(media: &Media, title: &str, artist: &str, duration: f64) -> Arc<Vec<Line>> {
    let key = format!("{title}|{artist}");
    {
        let known = media.lyrics.lock().unwrap();
        if known.0 == key {
            return known.1.clone();
        }
    }
    let mut cmd = Command::new("/usr/bin/curl");
    cmd.args(["-sS", "-m", "8", "--get", "https://lrclib.net/api/get", "--data-urlencode"]).arg(format!("track_name={title}"));
    cmd.arg("--data-urlencode").arg(format!("artist_name={artist}"));
    if duration > 0.0 {
        cmd.arg("--data-urlencode").arg(format!("duration={}", duration.round()));
    }
    let Ok(out) = cmd.output() else { return Default::default() };
    // With no connection the song is asked for again later; "not found" is remembered.
    let Ok(v) = serde_json::from_slice::<Value>(&out.stdout) else { return Default::default() };
    let found = Arc::new(v.get("syncedLyrics").and_then(|l| l.as_str()).map(parse_lrc).unwrap_or_default());
    *media.lyrics.lock().unwrap() = (key, found.clone());
    found
}

#[tauri::command(async)]
pub fn lyrics(title: String, artist: String, duration: f64, media: tauri::State<'_, Media>) -> Vec<Line> {
    find_lyrics(&media, &title, &artist, duration).to_vec()
}

/// With "Song by the notch" on: the moving bars, a line when the song changes and, if wanted,
/// the words being sung.
pub fn start(app: tauri::AppHandle, signals: Arc<Signals>) {
    thread::spawn(move || {
        let (mut last, mut fetched) = (String::new(), String::new());
        let mut now: Option<(NowPlaying, Instant)> = None;
        let mut words: Arc<Vec<Line>> = Default::default();
        loop {
            let p = *app.state::<Prefs>().0.lock().unwrap();
            if !p.song && !p.lyrics_line {
                if now.take().is_some() {
                    signals.set_music(false);
                    signals.set_lyric(None);
                }
                thread::sleep(Duration::from_secs(2));
                continue;
            }
            if now.as_ref().is_none_or(|(_, t)| t.elapsed() > Duration::from_secs(4)) {
                let media = app.state::<Media>();
                let playing = read(&media).filter(|n| n.playing);
                signals.set_music(p.song && playing.is_some());
                match playing {
                    Some(n) => {
                        let track = format!("{} · {}", n.title, n.artist);
                        if track != last {
                            if p.song {
                                signals.peek(track.chars().take(44).collect::<String>());
                            }
                            last = track;
                        }
                        // Also when lyrics are switched on in the middle of a song.
                        if fetched != last {
                            words = Default::default();
                            if p.lyrics_line {
                                words = find_lyrics(&media, &n.title, &n.artist, n.duration);
                                fetched = last.clone();
                            }
                        }
                        now = Some((n, Instant::now()));
                    }
                    None => {
                        signals.set_lyric(None);
                        now = None;
                        thread::sleep(Duration::from_secs(4));
                        continue;
                    }
                }
            }
            if let (true, Some((n, t))) = (p.lyrics_line && !words.is_empty(), &now) {
                signals.set_lyric(line_at(&words, n.position + t.elapsed().as_secs_f64()).map(|l| l.chars().take(60).collect()));
                thread::sleep(Duration::from_millis(250));
            } else {
                signals.set_lyric(None);
                thread::sleep(Duration::from_secs(1));
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lyrics_are_read_in_order_and_followed() {
        let l = parse_lrc("[ar:Someone]\n[00:10.50] Second\n[00:01.00][00:20.00] Twice\n[00:15.00]\nno time");
        assert_eq!(l.iter().map(|l| l.at).collect::<Vec<_>>(), [1.0, 10.5, 15.0, 20.0]);
        assert_eq!(line_at(&l, 0.0), None);
        assert_eq!(line_at(&l, 11.0), Some("Second"));
        assert_eq!(line_at(&l, 16.0), None, "an empty line is a pause");
        assert_eq!(line_at(&l, 60.0), Some("Twice"));
    }

    #[test]
    fn only_known_actions_reach_the_player() {
        assert!(send("quit", 0.0).is_err());
        assert!(send("seek", f64::NAN).is_err());
    }
}
