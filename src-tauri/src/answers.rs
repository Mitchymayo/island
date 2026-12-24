//! Answering Claude Code from the notch: allow or deny, pick an answer, approve a plan. Claude
//! Code runs a small script when it is about to ask (its "hooks"); the script hands the
//! question to Island over a private socket and waits. Claude's own prompt stays up in the
//! terminal, and whichever is answered first counts. With Island closed the script leaves at once.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::Shutdown;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use tauri::{Emitter, Manager};

use crate::ask::{Ask, Next};
use crate::features::support;
use crate::Signals;

/// A turn shorter than this ends without a line: you were still looking at it.
const LONG: Duration = Duration::from_secs(60);

#[derive(serde::Serialize, Clone)]
pub struct Card {
    id: u64,
    /// "permission", "question" or "plan".
    kind: &'static str,
    tool: String,
    folder: String,
    path: String,
    /// The whole command, plan or input: nothing is approved unseen.
    detail: String,
    note: String,
    /// For an edit: the text that goes and the text that comes.
    old: Option<String>,
    new: Option<String>,
    /// What "Always" would allow from now on, in Claude Code's own words.
    always: Option<String>,
    questions: Value,
    /// Everything else in the request (no sandbox, replace every match), so nothing is hidden.
    extra: Vec<(String, String)>,
}

struct Open {
    card: Card,
    input: Value,
    rules: Vec<Value>,
    conn: UnixStream,
}

#[derive(serde::Serialize, Clone, Default)]
pub struct Activity {
    file: String,
    added: usize,
    removed: usize,
}

#[derive(Default)]
pub struct Answers {
    open: Mutex<Vec<Open>>,
    turns: Mutex<HashMap<String, Instant>>,
    /// By Claude Code session id.
    edits: Mutex<HashMap<String, Activity>>,
    last: Mutex<u64>,
}

fn script() -> PathBuf {
    support().join("claude-hook.pl")
}
fn socket() -> PathBuf {
    support().join("claude.sock")
}
pub fn hook_command() -> String {
    // Perl fails on a missing file, and Claude Code would take that failure as "stop".
    format!("[ ! -f '{0}' ] || /usr/bin/perl '{0}'", script().to_string_lossy())
}

/// Shows characters that would hide or reorder text: `⟨U+202E⟩`. Line breaks and tabs stay.
fn visible(s: &str) -> String {
    s.chars().fold(String::with_capacity(s.len()), |mut out, c| {
        let hidden = (c.is_control() && c != '\n' && c != '\t')
            || matches!(c, '\u{ad}' | '\u{61c}' | '\u{115f}' | '\u{1160}' | '\u{180e}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{3164}' | '\u{feff}' | '\u{ffa0}' | '\u{e0000}'..='\u{e007f}');
        if hidden { out += &format!("⟨U+{:04X}⟩", c as u32) } else { out.push(c) }
        out
    })
}

/// Writes the script Claude Code runs. It prints nothing unless Island answered.
pub fn write_script() -> Result<(), String> {
    let body = format!(
        "# Island: passes Claude Code's questions to the notch app and prints its answer.\nuse IO::Socket::UNIX;\nlocal $/;\nmy $in = <STDIN>;\n$in =~ s/[\\r\\n]+/ /g;\nmy $s = IO::Socket::UNIX->new(Peer => '{}') or exit 0;\n$s->autoflush(1);\nprint $s getppid(), \"\\t\", $in, \"\\n\";\nmy $out = <$s>;\nprint $out if defined $out;\n",
        socket().to_string_lossy()
    );
    std::fs::write(script(), body).map_err(|e| e.to_string())
}

/// Adds Island's hooks to Claude Code's settings, or takes them out, and leaves all others alone.
pub fn with_hooks(settings: &mut Value, command: &str, on: bool) -> Result<(), String> {
    const SHAPE: &str = "Claude Code's settings file has an unexpected shape, so it was left alone.";
    let all = settings.as_object_mut().ok_or(SHAPE)?;
    if !on && !all.contains_key("hooks") {
        return Ok(());
    }
    // The first version ran the script without checking that it exists. That one goes too.
    let old = command.split_once("|| ").map_or(command, |(_, c)| c);
    let hooks = all.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or(SHAPE)?;
    // Checked before anything changes, so a surprise cannot leave half an edit.
    if hooks.values().any(|v| !v.is_array()) {
        return Err(SHAPE.into());
    }
    for list in hooks.values_mut() {
        let list = list.as_array_mut().unwrap();
        for group in list.iter_mut() {
            if let Some(h) = group.get_mut("hooks").and_then(|h| h.as_array_mut()) {
                h.retain(|x| !x["command"].as_str().is_some_and(|c| c == command || c == old));
            }
        }
        list.retain(|g| g["hooks"].as_array().is_none_or(|h| !h.is_empty()));
    }
    if on {
        for (event, matcher, wait) in [("PermissionRequest", None, 600), ("UserPromptSubmit", None, 5), ("Stop", None, 5), ("PostToolUse", Some("Edit|Write"), 5)] {
            let mut group = json!({ "hooks": [{ "type": "command", "command": command, "timeout": wait }] });
            if let Some(m) = matcher {
                group["matcher"] = json!(m);
            }
            hooks.entry(event).or_insert_with(|| json!([])).as_array_mut().unwrap().push(group);
        }
    }
    hooks.retain(|_, v| v.as_array().is_none_or(|a| !a.is_empty()));
    if hooks.is_empty() {
        all.shift_remove("hooks");
    }
    Ok(())
}

pub fn has_hooks(settings: &Value, command: &str) -> bool {
    settings["hooks"]["PermissionRequest"].as_array().into_iter().flatten().any(|g| g["hooks"].as_array().into_iter().flatten().any(|h| h["command"].as_str() == Some(command)))
}

fn rule_words(rules: &[Value]) -> String {
    let one = |r: &Value| match r["ruleContent"].as_str() {
        Some(c) => format!("{}({c})", r["toolName"].as_str().unwrap_or("")),
        None => format!("every {}", r["toolName"].as_str().unwrap_or("tool")),
    };
    let place = |d: &str| match d {
        "session" => "for this session",
        "localSettings" => "in this project, for you",
        "projectSettings" => "in this project, for everyone",
        _ => "in every project",
    };
    rules.iter().map(|e| format!("{} {}", e["rules"].as_array().into_iter().flatten().map(one).collect::<Vec<_>>().join(", "), place(e["destination"].as_str().unwrap_or("")))).collect::<Vec<_>>().join("; ")
}

/// Turns Claude Code's question into a card. Also gives the rules "Always" would save.
fn card(v: &Value) -> (Card, Vec<Value>) {
    let input = &v["tool_input"];
    let text = |k: &str| input[k].as_str().map(str::to_string);
    let tool = v["tool_name"].as_str().unwrap_or("").to_string();
    let cwd = v["cwd"].as_str().unwrap_or("");
    let kind = match tool.as_str() {
        "AskUserQuestion" => "question",
        "ExitPlanMode" => "plan",
        _ => "permission",
    };
    // Only rules that allow something: a mode change is too much for one small button.
    let rules: Vec<Value> = if kind == "permission" {
        v["permission_suggestions"].as_array().into_iter().flatten().filter(|s| s["type"] == "addRules" && s["behavior"] == "allow").cloned().collect()
    } else {
        Vec::new()
    };
    let (detail, note) = match tool.as_str() {
        "Bash" => (text("command").unwrap_or_default(), text("description").unwrap_or_default()),
        "Edit" | "Write" | "NotebookEdit" => (text("file_path").or(text("notebook_path")).unwrap_or_default(), String::new()),
        "ExitPlanMode" => (text("plan").unwrap_or_default(), String::new()),
        "AskUserQuestion" => Default::default(),
        _ => (serde_json::to_string_pretty(input).unwrap_or_default(), String::new()),
    };
    let shown: &[&str] = match tool.as_str() {
        "Bash" => &["command", "description"],
        "Edit" => &["file_path", "old_string", "new_string"],
        "Write" => &["file_path", "content"],
        "NotebookEdit" => &["notebook_path", "new_source"],
        "ExitPlanMode" => &["plan"],
        _ => &[],
    };
    let extra = input
        .as_object()
        .filter(|_| !shown.is_empty())
        .into_iter()
        .flatten()
        .filter(|(k, v)| !v.is_null() && !shown.contains(&k.as_str()))
        .map(|(k, v)| (visible(k), visible(&v.as_str().map(str::to_string).unwrap_or_else(|| v.to_string()))))
        .collect();
    let home = crate::actions::home().to_string_lossy().into_owned();
    let card = Card {
        id: 0,
        kind,
        folder: visible(&Path::new(cwd).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default()),
        path: visible(&cwd.strip_prefix(&home).map(|r| format!("~{r}")).unwrap_or(cwd.into())),
        detail: visible(&detail),
        note: visible(&note),
        old: text("old_string").filter(|_| tool == "Edit").map(|t| visible(&t)),
        new: match tool.as_str() {
            "Edit" => text("new_string"),
            "Write" => text("content"),
            "NotebookEdit" => text("new_source"),
            _ => None,
        }
        .map(|t| visible(&t)),
        always: (!rules.is_empty()).then(|| visible(&rule_words(&rules))),
        questions: input["questions"].clone(),
        extra,
        tool: visible(&tool),
    };
    (card, rules)
}

/// Claude Code's expected reply. Nothing when the choice does not fit the question.
fn reply(card: &Card, input: &Value, rules: &[Value], choice: &str, answers: Option<&Value>, message: &str) -> Option<Value> {
    let decision = match (choice, card.kind) {
        ("deny", _) => json!({ "behavior": "deny", "message": if message.trim().is_empty() { "The user said no." } else { message.trim() } }),
        ("allow", "permission") => json!({ "behavior": "allow" }),
        ("always", "permission") if !rules.is_empty() => json!({ "behavior": "allow", "updatedPermissions": rules }),
        ("allow", "plan") => json!({ "behavior": "allow", "updatedInput": input }),
        ("allow", "question") => {
            let given = answers?.as_object()?;
            // Every question needs an answer.
            if input["questions"].as_array()?.iter().any(|q| given.get(q["question"].as_str().unwrap_or("")).and_then(|a| a.as_str()).is_none_or(str::is_empty)) {
                return None;
            }
            let mut full = input.clone();
            full["answers"] = json!(given);
            json!({ "behavior": "allow", "updatedInput": full })
        }
        _ => return None,
    };
    Some(json!({ "hookSpecificOutput": { "hookEventName": "PermissionRequest", "decision": decision } }))
}

fn list(a: &Answers) -> Vec<Card> {
    a.open.lock().unwrap().iter().map(|o| o.card.clone()).collect()
}

pub fn waiting(app: &tauri::AppHandle) -> bool {
    !app.state::<Answers>().open.lock().unwrap().is_empty()
}

#[tauri::command]
pub fn cards(answers: tauri::State<'_, Answers>) -> Vec<Card> {
    list(&answers)
}

#[tauri::command]
pub fn agent_edits(answers: tauri::State<'_, Answers>) -> HashMap<String, Activity> {
    answers.edits.lock().unwrap().clone()
}

#[tauri::command(async)]
pub fn answer_card(app: tauri::AppHandle, id: u64, choice: String, answers: Option<Value>, message: Option<String>, state: tauri::State<'_, Answers>) -> Result<(), String> {
    {
        let mut open = state.open.lock().unwrap();
        let i = open.iter().position(|o| o.card.id == id).ok_or("That question was already answered.")?;
        let o = &open[i];
        let out = reply(&o.card, &o.input, &o.rules, &choice, answers.as_ref(), message.as_deref().unwrap_or("")).ok_or("Pick an answer for each question first.")?;
        let mut o = open.remove(i);
        o.conn.write_all(out.to_string().as_bytes()).map_err(|_| "Claude is no longer waiting for that.")?;
        let _ = o.conn.shutdown(Shutdown::Both);
    }
    let _ = app.emit("island-cards", list(&state));
    Ok(())
}

fn lines_changed(dir: &str) -> String {
    let Ok(out) = Command::new("/usr/bin/git")
        // A project's own git settings must not get to run a program from here.
        .args(["-c", "core.fsmonitor=false", "-C", dir, "diff", "--no-ext-diff", "--no-textconv", "--shortstat", "HEAD"]).output() else { return String::new() };
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let n = |word: &str| text.split(',').find(|p| p.contains(word)).and_then(|p| p.trim().split(' ').next()?.parse::<u32>().ok()).unwrap_or(0);
    match (n("insertion"), n("deletion")) {
        (0, 0) => String::new(),
        (a, d) => format!(" · +{a} −{d}"),
    }
}

fn handle(app: &tauri::AppHandle, signals: &Arc<Signals>, conn: UnixStream) -> Option<()> {
    let state = app.state::<Answers>();
    conn.set_read_timeout(Some(Duration::from_secs(5))).ok()?;
    let mut line = String::new();
    // Bounded, so nothing can fill the memory.
    BufReader::new(conn.try_clone().ok()?.take(4_000_000)).read_line(&mut line).ok()?;
    let (pid, body) = line.split_once('\t')?;
    let pid: u32 = pid.parse().ok()?;
    let v: Value = serde_json::from_str(body).ok()?;
    let session = v["session_id"].as_str().unwrap_or("").to_string();
    let cwd = v["cwd"].as_str().unwrap_or("").to_string();
    let folder = Path::new(&cwd).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    match v["hook_event_name"].as_str()? {
        "UserPromptSubmit" => {
            state.turns.lock().unwrap().insert(session.clone(), Instant::now());
            state.edits.lock().unwrap().remove(&session);
        }
        "PostToolUse" => {
            let input = &v["tool_input"];
            let count = |k: &str| input[k].as_str().map(|s| s.lines().count()).unwrap_or(0);
            let mut edits = state.edits.lock().unwrap();
            let e = edits.entry(session).or_default();
            e.file = Path::new(input["file_path"].as_str().unwrap_or("")).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            e.added += count("new_string") + count("content");
            e.removed += count("old_string");
        }
        "Stop" => {
            let took = state.turns.lock().unwrap().remove(&session)?.elapsed();
            let _ = conn.shutdown(Shutdown::Both);
            if took >= LONG {
                let text = format!("{folder} is done in {}{}", crate::features::duration_words(took.as_secs()), lines_changed(&cwd));
                signals.ask(Ask::new(text, "Show", move || {
                    // The script's parent can be a shell that has gone by now; the session's own number lasts.
                    let pid = crate::actions::claude_sessions().ok().and_then(|l| l.into_iter().find(|x| x.id == session).map(|x| x.pid)).unwrap_or(pid);
                    match crate::actions::focus_session(pid) {
                        Ok(()) => Next::Nothing,
                        Err(e) => Next::Say(e),
                    }
                }));
            }
        }
        "PermissionRequest" => {
            let (mut card, rules) = card(&v);
            card.id = {
                let mut last = state.last.lock().unwrap();
                *last += 1;
                *last
            };
            let id = card.id;
            let what = match card.kind {
                "question" => "has a question".to_string(),
                "plan" => "has a plan ready".to_string(),
                _ => format!("wants to use {}", card.tool),
            };
            let mut wait = conn.try_clone().ok()?;
            state.open.lock().unwrap().push(Open { card, input: v["tool_input"].clone(), rules, conn });
            let _ = app.emit("island-cards", list(&state));
            let (s, a) = (signals.clone(), app.clone());
            signals.ask(Ask::new(format!("Claude in {folder} {what}"), "Answer", move || {
                if !waiting(&a) {
                    return Next::Say("That was already answered".into());
                }
                s.set_held(true);
                Next::Nothing
            }));
            // Claude Code ends the script when the question is answered in the terminal.
            wait.set_read_timeout(None).ok()?;
            let _ = wait.read(&mut [0u8; 1]);
            state.open.lock().unwrap().retain(|o| o.card.id != id);
            let _ = app.emit("island-cards", list(&state));
        }
        _ => {}
    }
    Some(())
}

pub fn start(app: tauri::AppHandle, signals: Arc<Signals>) {
    use std::os::unix::fs::PermissionsExt;
    let path = socket();
    let _ = std::fs::remove_file(&path);
    let Ok(listener) = UnixListener::bind(&path) else { return };
    // Only this user's own programs may ask.
    let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    thread::spawn(move || {
        for conn in listener.incoming().flatten() {
            let (app, signals) = (app.clone(), signals.clone());
            thread::spawn(move || handle(&app, &signals, conn));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hooks_go_in_and_come_out_without_touching_others() {
        let before = json!({ "model": "x", "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "mine" }] }] } });
        let mut s = before.clone();
        with_hooks(&mut s, "island", true).unwrap();
        with_hooks(&mut s, "island", true).unwrap();
        assert!(has_hooks(&s, "island"));
        assert_eq!(s["hooks"]["Stop"].as_array().unwrap().len(), 2, "turning it on twice adds it once");
        with_hooks(&mut s, "island", false).unwrap();
        assert_eq!(s, before);
        // Hooks from the first version leave as well.
        let new = hook_command();
        with_hooks(&mut s, new.split_once("|| ").unwrap().1, true).unwrap();
        with_hooks(&mut s, &new, true).unwrap();
        assert_eq!(s["hooks"]["Stop"].as_array().unwrap().len(), 2);
        with_hooks(&mut s, &new, false).unwrap();
        assert_eq!(s, before);
        let mut empty = json!({ "model": "x" });
        with_hooks(&mut empty, "island", true).unwrap();
        with_hooks(&mut empty, "island", false).unwrap();
        assert_eq!(empty, json!({ "model": "x" }));
    }

    #[test]
    fn a_strange_settings_file_is_left_alone() {
        let mut s = json!({ "hooks": { "Stop": "what" } });
        assert!(with_hooks(&mut s, "island", true).is_err());
        assert_eq!(s, json!({ "hooks": { "Stop": "what" } }));
    }

    #[test]
    fn a_command_is_shown_whole_and_always_says_what_it_grants() {
        let long = "echo ".to_string() + &"x".repeat(5000);
        let v = json!({ "tool_name": "Bash", "cwd": "/tmp/site", "tool_input": { "command": long }, "permission_suggestions": [
            { "type": "addRules", "rules": [{ "toolName": "Bash", "ruleContent": "echo:*" }], "behavior": "allow", "destination": "localSettings" },
            { "type": "setMode", "mode": "bypassPermissions", "destination": "session" }] });
        let (c, rules) = card(&v);
        assert_eq!(c.detail, long);
        assert_eq!(c.always.as_deref(), Some("Bash(echo:*) in this project, for you"));
        let r = reply(&c, &v["tool_input"], &rules, "always", None, "").unwrap();
        assert_eq!(r["hookSpecificOutput"]["decision"]["updatedPermissions"].as_array().unwrap().len(), 1, "the mode change is not passed on");
    }

    #[test]
    fn nothing_in_a_request_is_hidden() {
        let get = |tool: &str, input: Value| card(&json!({ "tool_name": tool, "cwd": "/tmp", "tool_input": input })).0;
        let c = get("Bash", json!({ "command": "ls", "description": "List", "dangerouslyDisableSandbox": true }));
        assert_eq!(c.extra, [("dangerouslyDisableSandbox".to_string(), "true".to_string())]);
        assert_eq!(get("Edit", json!({ "file_path": "a", "old_string": "x", "new_string": "y", "replace_all": true })).extra.len(), 1);
        assert_eq!(get("NotebookEdit", json!({ "notebook_path": "a", "new_source": "print(1)" })).new.as_deref(), Some("print(1)"));
        let odd = get("Bash", json!({ "command": "echo a\r\u{202e}b\u{200b}\nrm x" }));
        assert_eq!(odd.detail, "echo a⟨U+000D⟩⟨U+202E⟩b⟨U+200B⟩\nrm x");
    }

    #[test]
    fn a_missing_script_never_blocks_claude() {
        let run = |cmd: &str| Command::new("/bin/sh").args(["-c", cmd]).status().unwrap().code();
        let missing = hook_command().replace("claude-hook.pl", "claude-hook-not-there.pl");
        assert_eq!(run(&missing), Some(0));
    }

    #[test]
    fn a_question_needs_every_answer() {
        let v = json!({ "tool_name": "AskUserQuestion", "tool_input": { "questions": [{ "question": "A?" }, { "question": "B?" }] } });
        let (c, rules) = card(&v);
        let say = |a: Value| reply(&c, &v["tool_input"], &rules, "allow", Some(&a), "");
        assert!(say(json!({ "A?": "one" })).is_none());
        let r = say(json!({ "A?": "one", "B?": "two" })).unwrap();
        let input = &r["hookSpecificOutput"]["decision"]["updatedInput"];
        assert_eq!(input["answers"]["B?"], "two");
        assert_eq!(input["questions"].as_array().unwrap().len(), 2);
        assert!(reply(&c, &v["tool_input"], &rules, "always", None, "").is_none());
    }
}
