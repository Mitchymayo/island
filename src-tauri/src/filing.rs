//! Shows Shipyard's offer for a new download under the notch. Shipyard writes its offers to a
//! private folder; a click leaves a request there and Shipyard does the move, so its checks and
//! its undo list hold. Island never touches the file itself.

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use crate::actions::home;
use crate::ask::{Ask, Next};
use crate::Signals;

#[derive(serde::Deserialize, Clone)]
struct Offer {
    key: String,
    text: String,
    button: String,
}
#[derive(serde::Deserialize)]
struct Offers {
    pid: i32,
    offers: Vec<Offer>,
}
#[derive(serde::Serialize)]
struct Request<'a> {
    action: &'a str,
    key: &'a str,
}
#[derive(serde::Deserialize)]
struct Answer {
    ok: bool,
    text: String,
    undo: Option<String>,
}

/// Shipyard does not run a request older than 15 seconds, so waiting longer is pointless.
const WAIT: Duration = Duration::from_secs(16);

unsafe extern "C" {
    fn kill(pid: i32, signal: i32) -> i32;
}
fn running(pid: i32) -> bool {
    pid > 0 && unsafe { kill(pid, 0) } == 0
}

/// Offers already seen, so each one is shown once. Those that were waiting when Shipyard or Island
/// started are not new downloads and stay quiet.
#[derive(Default)]
struct Seen {
    pid: i32,
    keys: HashSet<String>,
}

impl Seen {
    fn fresh(&mut self, now: Offers) -> Vec<Offer> {
        let restarted = now.pid != self.pid;
        self.pid = now.pid;
        now.offers.into_iter().filter(|o| self.keys.insert(o.key.clone()) && !restarted).collect()
    }
}

/// Leaves a request and waits for what Shipyard says.
fn send(desk: &Path, action: &str, key: &str, wait: Duration) -> Result<Answer, String> {
    let stamp = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let name = format!("{stamp}-{}.json", std::process::id());
    let (request, answer) = (desk.join("requests").join(&name), desk.join("answers").join(&name));
    // Written under a hidden name first, so Shipyard never reads half a request.
    let temp = desk.join("requests").join(format!(".{name}"));
    let body = serde_json::to_vec(&Request { action, key }).map_err(|e| e.to_string())?;
    std::fs::write(&temp, body).and_then(|()| std::fs::rename(&temp, &request)).map_err(|_| "Shipyard could not be reached".to_string())?;
    let started = Instant::now();
    while started.elapsed() < wait {
        if let Some(a) = std::fs::read(&answer).ok().and_then(|b| serde_json::from_slice::<Answer>(&b).ok()) {
            let _ = std::fs::remove_file(&answer);
            return Ok(a);
        }
        thread::sleep(Duration::from_millis(40));
    }
    let _ = std::fs::remove_file(&request);
    Err("Shipyard did not answer. Check Downloads.".into())
}

fn ask(desk: PathBuf, offer: Offer) -> Ask {
    let button = match offer.button.as_str() {
        "File it" => "File it",
        "Rename" => "Rename",
        _ => "Trash it",
    };
    Ask::new(offer.text, button, move || match send(&desk, "accept", &offer.key, WAIT) {
        Ok(Answer { ok: true, text, undo: Some(to) }) => Next::Ask(Ask::new(text, "Undo", move || {
            Next::Say(send(&desk, "undo", &to, WAIT).map_or_else(|e| e, |a| a.text))
        })),
        Ok(a) => Next::Say(a.text),
        Err(e) => Next::Say(e),
    })
}

pub fn start(signals: Arc<Signals>, on: impl Fn() -> bool + Send + 'static) {
    let desk = home().join("Library/Application Support/Shipyard/notch");
    thread::spawn(move || {
        let file = desk.join("offers.json");
        let mut seen = Seen::default();
        let mut changed = None;
        loop {
            let now = std::fs::metadata(&file).and_then(|m| m.modified()).ok();
            if now.is_some() && now != changed {
                if let Some(offers) = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Offers>(&b).ok()) {
                    changed = now;
                    if running(offers.pid) {
                        let fresh = seen.fresh(offers);
                        // A whole batch would keep the notch busy for a minute, so it gets one line.
                        if on() && fresh.len() > 2 {
                            signals.peek(format!("{} downloads to sort in Shipyard", fresh.len()));
                        } else if on() {
                            fresh.into_iter().for_each(|o| signals.ask(ask(desk.clone(), o)));
                        }
                    }
                }
            }
            thread::sleep(Duration::from_secs(1));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn offers(pid: i32, keys: &[&str]) -> Offers {
        Offers { pid, offers: keys.iter().map(|k| Offer { key: k.to_string(), text: String::new(), button: String::new() }).collect() }
    }
    fn fresh(seen: &mut Seen, pid: i32, keys: &[&str]) -> Vec<String> {
        seen.fresh(offers(pid, keys)).into_iter().map(|o| o.key).collect()
    }

    #[test]
    fn only_new_offers_are_shown_and_only_once() {
        let mut seen = Seen::default();
        assert!(fresh(&mut seen, 5, &["a", "b"]).is_empty(), "waiting since before");
        assert_eq!(fresh(&mut seen, 5, &["a", "b", "c"]), ["c"]);
        assert!(fresh(&mut seen, 5, &["a"]).is_empty());
        assert!(fresh(&mut seen, 5, &["a", "c"]).is_empty(), "back after Undo");
        assert!(fresh(&mut seen, 6, &["a", "d"]).is_empty(), "Shipyard restarted");
        assert_eq!(fresh(&mut seen, 6, &["e"]), ["e"]);
    }

    #[test]
    fn a_request_is_answered_or_withdrawn() {
        let desk = std::env::temp_dir().join(format!("island-filing-{}", std::process::id()));
        for d in ["requests", "answers"] {
            std::fs::create_dir_all(desk.join(d)).unwrap();
        }
        assert!(send(&desk, "accept", "k", Duration::from_millis(100)).is_err());
        assert_eq!(std::fs::read_dir(desk.join("requests")).unwrap().count(), 0, "nothing is left to run later");

        let other = desk.clone();
        let shipyard = thread::spawn(move || loop {
            for f in std::fs::read_dir(other.join("requests")).unwrap().flatten() {
                let name = f.file_name().to_string_lossy().into_owned();
                if !name.starts_with('.') {
                    let body = std::fs::read_to_string(f.path()).unwrap();
                    std::fs::write(other.join("answers").join(&name), r#"{"ok":true,"text":"Filed","undo":"/x"}"#).unwrap();
                    return body;
                }
            }
            thread::sleep(Duration::from_millis(5));
        });
        let answer = send(&desk, "accept", "a|1|2", Duration::from_secs(5)).unwrap();
        assert!(answer.ok && answer.text == "Filed" && answer.undo.as_deref() == Some("/x"));
        assert_eq!(shipyard.join().unwrap(), r#"{"action":"accept","key":"a|1|2"}"#);
        std::fs::remove_dir_all(&desk).unwrap();
    }
}
