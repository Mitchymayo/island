//! island:// links, for Shortcuts, scripts and Terminal: `open "island://timer?minutes=25"`.
//! Any web page can open a link too, so these only do things that are harmless and easy to
//! undo. Nothing here reads a file, runs a command or answers a question.

use std::sync::Arc;

use serde_json::json;
use tauri::{Emitter, Manager};

use crate::Signals;

#[derive(Debug, PartialEq)]
enum Link {
    Timer(u64),
    Awake(bool),
    Tab(String),
    Say(String),
    Apps,
}

fn decode(s: &str) -> String {
    let b = s.replace('+', " ").into_bytes();
    let (mut out, mut i) = (Vec::new(), 0);
    while i < b.len() {
        let hex = (b[i] == b'%').then(|| b.get(i + 1..i + 3)).flatten().and_then(|h| std::str::from_utf8(h).ok()).and_then(|h| u8::from_str_radix(h, 16).ok());
        out.push(hex.unwrap_or(b[i]));
        i += if hex.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse(url: &str) -> Option<Link> {
    let rest = url.strip_prefix("island://")?;
    let (what, query) = rest.split_once('?').unwrap_or((rest, ""));
    let value = query.split('&').next().and_then(|p| p.split_once('=')).map(|(_, v)| decode(v)).unwrap_or_default();
    match what.trim_end_matches('/') {
        "timer" => value.parse().ok().filter(|m| (1..=180).contains(m)).map(Link::Timer),
        "awake" => Some(Link::Awake(matches!(value.as_str(), "" | "1" | "on" | "yes"))),
        "tab" => (!value.is_empty() && value.chars().all(|c| c.is_ascii_lowercase())).then_some(Link::Tab(value)),
        "say" => Some(value.chars().filter(|c| !c.is_control()).take(60).collect::<String>()).filter(|t| !t.is_empty()).map(Link::Say),
        "apps" => Some(Link::Apps),
        _ => None,
    }
}

pub fn open(app: &tauri::AppHandle, url: &str) {
    let signals = app.state::<Arc<Signals>>();
    match parse(url) {
        Some(Link::Timer(m)) => {
            crate::features::timer_start(m * 60, None, app.state(), app.state());
            signals.peek(format!("Timer · {m} min"));
        }
        Some(Link::Awake(on)) => {
            let _ = crate::actions::set_keep_awake(on, app.state(), app.state());
            signals.peek(if on { "Keeping the Mac awake" } else { "The Mac may sleep again" });
        }
        // Not over a question from Claude, where a click could land on Allow, and not the
        // clipboard, which others may see on a shared screen.
        Some(Link::Tab(t)) if t == "clip" || crate::answers::waiting(app) => signals.peek("Open that one from the notch"),
        Some(Link::Tab(t)) => {
            let _ = app.emit("island-tab", t);
            signals.set_held(true);
        }
        // Marked, so a web page cannot pass its words off as Island's or Claude's.
        Some(Link::Say(t)) => signals.peek(format!("Link: {t}")),
        Some(Link::Apps) => {
            let _ = crate::native::run("grid.toggle", json!({}));
        }
        None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn links_are_read_and_odd_ones_ignored() {
        assert_eq!(parse("island://timer?minutes=25"), Some(Link::Timer(25)));
        assert_eq!(parse("island://timer?minutes=9999"), None);
        assert_eq!(parse("island://awake?on=0"), Some(Link::Awake(false)));
        assert_eq!(parse("island://say?text=Build%20done+now%21"), Some(Link::Say("Build done now!".into())));
        assert_eq!(parse("island://say?text=%"), Some(Link::Say("%".into())));
        assert_eq!(parse("island://tab?name=../x"), None);
        assert_eq!(parse("island://run?cmd=ls"), None);
    }
}
