//! Claude sessions on your other Macs. Island asks each one over SSH, the way you would from
//! Terminal, so nothing has to be installed there. It needs Remote Login on that Mac and a key
//! that signs in without a password; Island never asks for or stores a password.

use std::collections::HashSet;
use std::io::Read;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

use tauri::Emitter;

use crate::actions::home;
use crate::Signals;

const MOST: usize = 6;
/// The answer comes from another machine, so it is never read without a limit.
const MAX_BYTES: u64 = 512 * 1024;
const MAX_WAIT: Duration = Duration::from_secs(12);

#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct Session {
    id: String,
    name: String,
    folder: String,
    status: String,
}
#[derive(serde::Serialize, Clone, Debug, PartialEq)]
pub struct Mac {
    pub name: String,
    /// "wait" before the first answer, then "ok", "off" or "setup".
    pub state: &'static str,
    /// What is wrong and what to do about it, or empty.
    pub note: String,
    pub sessions: Vec<Session>,
}

static LIST: Mutex<Vec<Mac>> = Mutex::new(Vec::new());
static SOON: AtomicBool = AtomicBool::new(false);
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

fn file() -> PathBuf {
    crate::features::support().join("macs.json")
}

/// A name from the SSH settings, an address, or user@address. Nothing that could be read as an option.
fn fine(name: &str) -> bool {
    name.len() <= 120 && name.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_') && name.chars().all(|c| c.is_ascii_alphanumeric() || "._-@".contains(c))
}

/// What the other Mac runs. Claude Code is often not on the path of a plain SSH command.
const ASK: &str = r#"PATH="$HOME/.local/bin:$HOME/.claude/local:/opt/homebrew/bin:/usr/local/bin:$PATH"; command -v claude >/dev/null 2>&1 || exit 93; exec claude agents --json"#;

fn short(v: &serde_json::Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").chars().filter(|c| !c.is_control()).take(120).collect()
}

fn read_sessions(out: &[u8]) -> Option<Vec<Session>> {
    // A greeting printed by the other Mac's shell may come first.
    let text = String::from_utf8_lossy(out);
    let list: Vec<serde_json::Value> = text.match_indices('[').find_map(|(i, _)| serde_json::Deserializer::from_str(&text[i..]).into_iter().next()?.ok())?;
    Some(
        list.iter()
            .take(50)
            .map(|s| {
                let folder = short(s, "cwd").rsplit('/').next().unwrap_or("").to_string();
                let name = Some(short(s, "name")).filter(|n| !n.is_empty()).unwrap_or_else(|| folder.clone());
                Session { id: short(s, "sessionId"), name, folder, status: short(s, "status") }
            })
            .collect(),
    )
}

/// Turns what SSH says into what to do.
fn trouble(name: &str, code: Option<i32>, err: &str) -> (&'static str, String) {
    let has = |t: &str| err.contains(t);
    if code == Some(93) {
        ("setup", format!("{name} answers, but Claude Code was not found there."))
    } else if has("Host key verification failed") || has("REMOTE HOST IDENTIFICATION HAS CHANGED") {
        ("setup", format!("Check {name} once in Terminal: ssh {name}"))
    } else if has("Permission denied") || has("Too many authentication") {
        ("setup", format!("{name} wants a password. Run once in Terminal: ssh-copy-id {name}"))
    } else if has("Could not resolve") {
        ("setup", format!("No Mac called {name} was found. Check the name."))
    } else if has("Connection refused") {
        ("setup", format!("Turn on Remote Login on {name}: System Settings, General, Sharing."))
    } else {
        ("off", format!("{name} does not answer. It may be asleep or off this network."))
    }
}

fn look(name: &str) -> Mac {
    let mac = |state, note: String, sessions| Mac { name: name.into(), state, note, sessions };
    let child = Command::new("/usr/bin/ssh")
        .args(["-n", "-T", "-x", "-a"])
        .args(["BatchMode=yes", "ConnectTimeout=6", "StrictHostKeyChecking=yes", "ServerAliveInterval=4", "ServerAliveCountMax=2", "ClearAllForwardings=yes", "PermitLocalCommand=no"].iter().flat_map(|o| ["-o", o]))
        .args(["--", name, ASK])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
    let Ok(mut child) = child else { return mac("off", "SSH could not start.".into(), vec![]) };
    let read = |pipe: Option<Box<dyn Read + Send>>| {
        thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(p) = pipe {
                let _ = p.take(MAX_BYTES).read_to_end(&mut b);
            }
            b
        })
    };
    let out = read(child.stdout.take().map(|p| Box::new(p) as _));
    let err = read(child.stderr.take().map(|p| Box::new(p) as _));
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Some(s),
            Ok(None) if started.elapsed() < MAX_WAIT => thread::sleep(Duration::from_millis(40)),
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                break None;
            }
        }
    };
    let (out, err) = (out.join().unwrap_or_default(), err.join().unwrap_or_default());
    if status.is_some_and(|s| s.success()) {
        return match read_sessions(&out) {
            Some(s) => mac("ok", String::new(), s),
            None => mac("setup", format!("Claude Code on {name} is too old to list its sessions. Update it there."), vec![]),
        };
    }
    let (state, note) = trouble(name, status.and_then(|s| s.code()), &String::from_utf8_lossy(&err));
    mac(state, note, vec![])
}

/// Sessions that wait now and did not before. A Mac seen for the first time stays quiet.
fn newly_waiting<'a>(before: &Mac, now: &'a Mac) -> Vec<&'a Session> {
    if before.state == "wait" {
        return vec![];
    }
    let old: HashSet<&str> = before.sessions.iter().filter(|s| s.status == "waiting").map(|s| s.id.as_str()).collect();
    now.sessions.iter().filter(|s| s.status == "waiting" && !old.contains(s.id.as_str())).collect()
}

fn tell() {
    if let Some(app) = APP.get() {
        let _ = app.emit("island-macs", LIST.lock().unwrap().clone());
    }
}

pub fn start(app: tauri::AppHandle, signals: Arc<Signals>, on: impl Fn() -> bool + Send + 'static, open: impl Fn() -> bool + Send + 'static) {
    let _ = APP.set(app);
    let saved: Vec<String> = std::fs::read(file()).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    *LIST.lock().unwrap() = saved.into_iter().filter(|n| fine(n)).take(MOST).map(fresh).collect();
    thread::spawn(move || {
        let mut last: Option<Instant> = None;
        // Sessions already told about, so a short break in the network does not repeat a line.
        let mut told: HashSet<String> = HashSet::new();
        loop {
            // Often while the panel is open, less often while it is closed.
            let every = Duration::from_secs(if open() { 10 } else { 30 });
            if !SOON.swap(false, Ordering::Relaxed) && last.is_some_and(|t| t.elapsed() < every) {
                thread::sleep(Duration::from_millis(500));
                continue;
            }
            last = Some(Instant::now());
            let names: Vec<String> = LIST.lock().unwrap().iter().map(|m| m.name.clone()).collect();
            // All at once: one that is asleep does not hold up the others.
            let jobs: Vec<_> = names.into_iter().map(|n| thread::spawn(move || look(&n))).collect();
            let mut changed = false;
            for now in jobs.into_iter().filter_map(|j| j.join().ok()) {
                let mut list = LIST.lock().unwrap();
                // It may have been removed while it was being asked.
                let Some(m) = list.iter_mut().find(|m| m.name == now.name) else { continue };
                if *m == now {
                    continue;
                }
                if now.state == "ok" {
                    let waiting: HashSet<&str> = now.sessions.iter().filter(|s| s.status == "waiting").map(|s| s.id.as_str()).collect();
                    let quiet = m.state == "wait";
                    let news: Vec<String> = newly_waiting(m, &now).iter().filter(|s| !told.contains(&format!("{} {}", now.name, s.id))).map(|s| s.name.clone()).collect();
                    told.retain(|t| t.split_once(' ').is_none_or(|(n, id)| n != now.name || waiting.contains(id)));
                    told.extend(waiting.iter().map(|id| format!("{} {id}", now.name)));
                    if !quiet && on() {
                        match news.as_slice() {
                            [] => {}
                            [one] => signals.peek(format!("{}: {one} needs you", now.name)),
                            many => signals.peek(format!("{}: {} sessions need you", now.name, many.len())),
                        }
                    }
                }
                *m = now;
                changed = true;
            }
            if changed {
                tell();
            }
        }
    });
}

fn fresh(name: String) -> Mac {
    Mac { name, state: "wait", note: String::new(), sessions: vec![] }
}

#[tauri::command]
pub fn macs() -> Vec<Mac> {
    LIST.lock().unwrap().clone()
}

/// Sets which Macs are watched. The ones that stay keep what is known about them.
#[tauri::command(async)]
pub fn macs_set(names: Vec<String>) -> Result<Vec<Mac>, String> {
    let mut seen = HashSet::new();
    let names: Vec<String> = names.into_iter().map(|n| n.trim().to_string()).filter(|n| seen.insert(n.clone())).collect();
    if let Some(bad) = names.iter().find(|n| !fine(n)) {
        return Err(format!("“{}” is not a name SSH can use. Try user@address.", bad.chars().take(40).collect::<String>()));
    }
    if names.len() > MOST {
        return Err(format!("Up to {MOST} Macs."));
    }
    std::fs::write(file(), serde_json::to_vec(&names).unwrap_or_default()).map_err(|e| e.to_string())?;
    let list = {
        let mut list = LIST.lock().unwrap();
        *list = names.into_iter().map(|n| list.iter().find(|m| m.name == n).cloned().unwrap_or_else(|| fresh(n))).collect();
        list.clone()
    };
    SOON.store(true, Ordering::Relaxed);
    Ok(list)
}

/// Names from this Mac's own SSH settings, to pick from.
fn hosts(config: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    config
        .lines()
        .filter_map(|l| {
            let mut words = l.split_whitespace();
            words.next().filter(|w| w.eq_ignore_ascii_case("host")).map(|_| words.map(String::from).collect::<Vec<_>>())
        })
        .flatten()
        .filter(|h| fine(h) && !h.contains("github") && !h.contains("gitlab") && seen.insert(h.clone()))
        .take(8)
        .collect()
}
#[tauri::command(async)]
pub fn macs_known() -> Vec<String> {
    hosts(&std::fs::read_to_string(home().join(".ssh/config")).unwrap_or_default())
}

/// Opens the other Mac's screen, or a Terminal window signed in to it.
#[tauri::command(async)]
pub fn mac_open(name: String, screen: bool) -> Result<(), String> {
    if !LIST.lock().unwrap().iter().any(|m| m.name == name) {
        return Err("That Mac is not on the list.".into());
    }
    let url = if screen {
        // The real address behind a short name.
        let out = Command::new("/usr/bin/ssh").args(["-G", "--", &name]).stdin(Stdio::null()).output().map_err(|e| e.to_string())?;
        let text = String::from_utf8_lossy(&out.stdout).into_owned();
        let host = text.lines().find_map(|l| l.strip_prefix("hostname ")).filter(|h| fine(h)).ok_or("That address could not be read.")?;
        format!("vnc://{host}")
    } else {
        format!("ssh://{name}")
    };
    Command::new("/usr/bin/open").arg(url).status().map_err(|e| e.to_string())?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_cannot_be_options_or_commands() {
        for ok in ["mini", "me@192.168.1.4", "studio.local", "a_b-c"] {
            assert!(fine(ok), "{ok}");
        }
        for bad in ["", "-oProxyCommand=x", "a b", "a;b", "$(x)", "a/b", "@x", ".x", "a\nb"] {
            assert!(!fine(bad), "{bad}");
        }
    }

    #[test]
    fn reads_sessions_after_a_greeting() {
        let s = read_sessions(b"Welcome [to] this Mac\n[{\"sessionId\":\"1\",\"name\":\"\",\"cwd\":\"/Users/a/site\",\"status\":\"waiting\"}]\n").unwrap();
        assert_eq!((s.len(), s[0].name.as_str(), s[0].status.as_str()), (1, "site", "waiting"));
        assert_eq!(read_sessions(b"[]"), Some(vec![]));
        assert_eq!(read_sessions(b"unknown command"), None);
    }

    #[test]
    fn a_wait_is_told_once_and_not_on_the_first_look() {
        let s = |id: &str, status: &str| Session { id: id.into(), name: id.into(), folder: String::new(), status: status.into() };
        let m = |state, sessions| Mac { name: "m".into(), state, note: String::new(), sessions };
        let now = m("ok", vec![s("a", "waiting"), s("b", "busy")]);
        assert!(newly_waiting(&m("wait", vec![]), &now).is_empty());
        assert_eq!(newly_waiting(&m("ok", vec![s("a", "busy")]), &now).len(), 1);
        assert!(newly_waiting(&now, &now).is_empty());
    }

    #[test]
    fn says_what_to_do() {
        assert!(trouble("mini", Some(255), "Permission denied (publickey).").1.contains("ssh-copy-id mini"));
        assert!(trouble("mini", Some(255), "connect: Connection refused").1.contains("Remote Login"));
        assert_eq!(trouble("mini", None, "").0, "off");
        assert_eq!(trouble("mini", Some(93), "").0, "setup");
    }

    #[test]
    fn hosts_leave_out_patterns_and_git() {
        assert_eq!(hosts("Host *\n  User x\nHost mini studio\nhost github.com\nHostName 1.2.3.4\n"), ["mini", "studio"]);
    }

    /// Asks a real Mac: ISLAND_TEST_MAC=name cargo test real_mac -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_mac() {
        let m = look(&std::env::var("ISLAND_TEST_MAC").unwrap());
        println!("{} {} {} sessions", m.state, m.note, m.sessions.len());
        assert_eq!(m.state, "ok");
    }
}
