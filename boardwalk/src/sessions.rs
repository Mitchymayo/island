//! What Claude Code is doing, from the small status files it keeps in ~/.claude/sessions.
//! Only the status, the process number and the number Agency puts at the end of a name are used. These files are not documented by Anthropic, so a
//! Claude Code update can change them; with nothing readable he simply strolls.

use crate::walker::Mood;
use std::path::{Path, PathBuf};

extern "C" {
    fn kill(pid: i32, sig: i32) -> i32;
}

pub fn folder() -> PathBuf {
    if let Some(p) = std::env::var_os("BOARDWALK_SESSIONS") {
        return p.into();
    }
    let claude = std::env::var_os("CLAUDE_CONFIG_DIR").map(PathBuf::from);
    claude.unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".claude")).join("sessions")
}

fn after<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    let rest = &text[text.find(key)? + key.len()..];
    Some(rest.trim_start().strip_prefix(':')?.trim_start())
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Session {
    pub pid: i32,
    pub mood: Mood,
    /// Agency names its sessions "Title · 1" to "Title · 8". This is that number.
    pub number: Option<usize>,
}

fn read(text: &str) -> Option<Session> {
    let pid: String = after(text, "\"pid\"")?.chars().take_while(char::is_ascii_digit).collect();
    let status = after(text, "\"status\"")?.strip_prefix('"')?.split('"').next()?;
    let mood = if status.contains("wait") || status == "blocked" {
        Mood::Waiting
    } else if status == "busy" || status == "working" {
        Mood::Working
    } else {
        Mood::Idle
    };
    let name = after(text, "\"name\"").and_then(|n| n.strip_prefix('"')?.split('"').next()).unwrap_or("");
    let number = name.rsplit_once("· ").and_then(|(_, n)| n.parse().ok()).filter(|n| (1..=8).contains(n));
    Some(Session { pid: pid.parse().ok()?, mood, number })
}

/// Every session that is running, the lowest process number first.
pub fn running(folder: &Path) -> Vec<Session> {
    let mut all: Vec<Session> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter_map(|p| read(&std::fs::read_to_string(p).ok()?))
        // A session that crashed leaves its file behind. Signal 0 only asks whether the process exists.
        .filter(|s| s.pid > 0 && unsafe { kill(s.pid, 0) } == 0)
        .collect();
    all.sort_by_key(|s| s.pid);
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_only_what_it_needs() {
        let s = |pid, mood, number| Some(Session { pid, mood, number });
        assert_eq!(read(r#"{"pid":1055,"name":"the \"status\" page","statusUpdatedAt":5,"status":"busy"}"#), s(1055, Mood::Working, None));
        assert_eq!(read(r#"{ "pid" : 7, "name" : "Faster · 3", "status" : "waiting" }"#), s(7, Mood::Waiting, Some(3)));
        assert_eq!(read(r#"{"pid":7,"name":"Plan · 42","status":"idle"}"#), s(7, Mood::Idle, None));
        assert_eq!(read(r#"{"pid":7}"#), None);
        assert_eq!(read(""), None);
    }

    #[test]
    fn ended_sessions_do_not_count() {
        let d = std::env::temp_dir().join(format!("boardwalk-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let put = |n: &str, pid: u32| std::fs::write(d.join(n), format!(r#"{{"pid":{pid},"status":"busy"}}"#)).unwrap();
        put("dead.json", 99_999_999);
        assert!(running(&d).is_empty());
        put("a.json", std::process::id());
        assert_eq!(running(&d).len(), 1);
        std::fs::remove_dir_all(&d).unwrap();
        assert!(running(&d).is_empty());
    }

    /// Reads the real folder on this Mac: `cargo test real -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn real_sessions() {
        println!("{:?}", running(&folder()));
    }
}
