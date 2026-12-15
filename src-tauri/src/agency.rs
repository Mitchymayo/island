//! Agency: hands one prompt to several Claude Code sessions at once and shows every
//! session as a small worker in the Agency tab. Sessions are Claude Code's own background
//! sessions (`claude --bg`), read through `claude agents --json`; nothing here touches
//! transcripts, credentials or Claude's settings.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::actions::{checked_dir, claude_bin, home};

const MAX_SESSIONS: u8 = 8;
/// Windows takes at most 32,767 characters for a whole command.
const MAX_PROMPT: usize = if cfg!(windows) { 28_000 } else { 60_000 };
/// The same text as the `handoff` skill, so the button and the skill cannot drift apart.
const HANDOFF: &str = include_str!("../../skills/handoff/SKILL.md");
/// The page tells this error apart to offer opening the folder once.
const UNTRUSTED: &str = "untrusted";

#[derive(Clone, Copy, PartialEq, Debug, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    Research,
    Work,
}

#[derive(serde::Serialize)]
pub struct Worker {
    /// Empty for a session somebody opened in a terminal.
    id: String,
    pid: u32,
    name: String,
    folder: String,
    /// working, waiting, done, failed, stopped or resting.
    state: &'static str,
    waiting_for: String,
    started_at: u64,
}

/// Runs `claude` through a login shell. An app started from Finder has a bare PATH, and the
/// sessions would inherit it and not find the user's tools. Arguments are passed on as they
/// are, never as shell text.
#[cfg(unix)]
fn claude(dir: &Path) -> Result<Command, String> {
    let bin = claude_bin().ok_or(MISSING)?;
    let mut cmd = Command::new("/bin/zsh");
    cmd.args(["-lc", "exec \"$0\" \"$@\""]).arg(bin).current_dir(dir);
    Ok(cmd)
}

/// Windows gives every app the user's whole PATH, so Claude is started directly.
#[cfg(windows)]
fn claude(dir: &Path) -> Result<Command, String> {
    let mut cmd = crate::actions::quiet(claude_bin().ok_or(MISSING)?);
    cmd.current_dir(dir);
    Ok(cmd)
}

const MISSING: &str = "Claude Code was not found. Install it, then try again.";

/// A small helper command, without a console window on Windows.
fn plain(program: impl AsRef<std::ffi::OsStr>) -> Command {
    #[cfg(windows)]
    return crate::actions::quiet(program);
    #[cfg(unix)]
    Command::new(program)
}

/// Runs a command to its end, or stops it after `secs`, so a stuck `claude` cannot freeze the
/// tab. Gives whether it worked and what it printed, errors after the normal output.
fn run(mut cmd: Command, input: Option<String>, secs: u64) -> Result<(bool, String), String> {
    let mut child = cmd
        .stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| e.to_string())?;
    if let (Some(mut pipe), Some(text)) = (child.stdin.take(), input) {
        std::thread::spawn(move || pipe.write_all(text.as_bytes()));
    }
    fn collect(mut pipe: impl Read + Send + 'static) -> std::sync::mpsc::Receiver<String> {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.read_to_end(&mut bytes);
            let _ = tx.send(String::from_utf8_lossy(&bytes).into_owned());
        });
        rx
    }
    let out = collect(child.stdout.take().ok_or("No answer.")?);
    let err = collect(child.stderr.take().ok_or("No answer.")?);
    let end = Instant::now() + Duration::from_secs(secs);
    let ok = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(status) => break status.success(),
            None if Instant::now() > end => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("Claude Code did not answer within {secs} seconds."));
            }
            None => std::thread::sleep(Duration::from_millis(30)),
        }
    };
    let wait = Duration::from_secs(5);
    Ok((ok, out.recv_timeout(wait).unwrap_or_default() + &err.recv_timeout(wait).unwrap_or_default()))
}

/// One word for what a session is doing, from the two fields Claude Code reports.
fn state_of(state: &str, status: &str) -> &'static str {
    match (state, status) {
        ("blocked", _) | (_, "waiting") => "waiting",
        ("failed", _) => "failed",
        ("stopped", _) => "stopped",
        ("done", _) => "done",
        ("working", _) | (_, "busy") => "working",
        _ => "resting",
    }
}

fn read_workers(json: &[u8]) -> Option<Vec<Worker>> {
    // Only the list itself: a warning may follow it.
    let list = serde_json::Deserializer::from_slice(json).into_iter::<serde_json::Value>().next()?.ok()?;
    let text = |v: &serde_json::Value, key: &str| v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string();
    let number = |v: &serde_json::Value, key: &str| v.get(key).and_then(|x| x.as_u64()).unwrap_or(0);
    let mut found: Vec<Worker> = list
        .as_array()?
        .iter()
        .map(|s| Worker {
            id: if text(s, "kind") == "background" { text(s, "id") } else { String::new() },
            pid: number(s, "pid") as u32,
            name: text(s, "name"),
            folder: project_name(&text(s, "cwd")),
            state: state_of(&text(s, "state"), &text(s, "status")),
            waiting_for: text(s, "waitingFor"),
            started_at: number(s, "startedAt"),
        })
        .collect();
    found.sort_by(|a, b| a.started_at.cmp(&b.started_at).then_with(|| a.name.cmp(&b.name)));
    Some(found)
}

/// The project a session works in, also when it sits in a copy under `.claude/worktrees`.
fn project_name(cwd: &str) -> String {
    let cwd = if cfg!(windows) { cwd.replace('\\', "/") } else { cwd.to_string() };
    let project = cwd.split("/.claude/worktrees/").next().unwrap_or(&cwd);
    project.trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string()
}

fn workers() -> Result<Vec<Worker>, String> {
    let mut cmd = plain(claude_bin().ok_or(MISSING)?);
    cmd.args(["agents", "--json", "--all"]);
    read_workers(run(cmd, None, 20)?.1.as_bytes()).ok_or_else(|| "Claude Code gave no session list.".to_string())
}

#[tauri::command(async)]
pub fn agency_workers() -> Result<Vec<Worker>, String> {
    workers()
}

/// Names of the sessions that wait for an answer. The Mac has its own watcher for this.
#[cfg(windows)]
pub fn waiting_names() -> Vec<String> {
    let waiting = workers().unwrap_or_default().into_iter().filter(|w| w.state == "waiting");
    waiting.map(|w| if w.name.is_empty() { w.folder } else { w.name }).collect()
}

/// The first words of the prompt, for the names under the workers.
fn title(prompt: &str) -> String {
    let words: Vec<String> = prompt
        .split_whitespace()
        .map(|w| w.chars().filter(|c| c.is_alphanumeric() || "-_.'".contains(*c)).collect::<String>())
        .filter(|w| !w.is_empty())
        .take(5)
        .collect();
    let title: String = words.join(" ").chars().take(32).collect();
    if title.is_empty() { "Session".into() } else { title.trim_end().to_string() }
}

/// What one session is told. Work sessions all get exactly the same text. Research sessions
/// get one line more, so each saves to a file of its own.
fn prompt_for(prompt: &str, report: Option<&Path>) -> String {
    match report {
        Some(file) => format!("{}\n\nSave your full report to {} and to no other file.", prompt.trim(), file.display()),
        None => prompt.trim().to_string(),
    }
}

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = plain(if cfg!(windows) { "git" } else { "/usr/bin/git" }).arg("-C").arg(dir).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

#[derive(serde::Serialize)]
pub struct Check {
    /// Why Work cannot run here, if it cannot.
    blocked: Option<String>,
    /// Files changed since the last commit. The copies will not have those changes.
    uncommitted: usize,
}

/// Whether a folder can be used for Work, where every session gets a copy of the project.
#[tauri::command(async)]
pub fn agency_check(dir: Option<String>) -> Result<Check, String> {
    let dir = checked_dir(dir)?;
    let blocked = if git(&dir, &["rev-parse", "--verify", "HEAD"]).is_none() {
        Some("Work needs a git project with at least one commit, so each session can have its own copy.".to_string())
    } else {
        None
    };
    let uncommitted = git(&dir, &["status", "--porcelain", "--untracked-files=no"]).map_or(0, |s| s.lines().count());
    Ok(Check { blocked, uncommitted })
}

#[derive(serde::Serialize)]
pub struct Launched {
    started: u8,
    /// Where the research reports go.
    reports: Option<String>,
    /// Why it stopped early, if it did.
    error: Option<String>,
}

/// Starts `count` sessions with the same prompt, one after the other: making a project copy
/// locks the repository for a moment.
#[tauri::command(async)]
pub fn agency_launch(prompt: String, count: u8, mode: Mode, dir: Option<String>) -> Result<Launched, String> {
    if prompt.trim().is_empty() {
        return Err("Write a prompt first.".into());
    }
    if prompt.len() > MAX_PROMPT {
        return Err("That prompt is too long to hand over. Put the long part in a file and name the file.".into());
    }
    if !(1..=MAX_SESSIONS).contains(&count) {
        return Err(format!("Choose 1 to {MAX_SESSIONS} sessions."));
    }
    let given = dir.clone();
    let dir = checked_dir(dir)?;
    if mode == Mode::Work {
        if let Some(why) = agency_check(given)?.blocked {
            return Err(why);
        }
    }
    let stamp = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
    let name = title(&prompt);
    let reports = (mode == Mode::Research).then(|| home().join(if cfg!(windows) { "agency-reports" } else { "Developer/agency-reports" }).join(format!("{stamp}-{}", name.to_lowercase().replace([' ', '.', '\''], "-"))));
    if let Some(folder) = &reports {
        std::fs::create_dir_all(folder).map_err(|e| format!("Could not make the reports folder: {e}"))?;
    }

    let mut started = 0;
    let mut error = None;
    for n in 1..=count {
        let file = reports.as_ref().map(|f| f.join(format!("session-{n}.md")));
        // From here on an error ends the loop instead of the call, so sessions that did start
        // are always reported.
        let mut cmd = match claude(&dir) {
            Ok(cmd) => cmd,
            Err(e) => {
                error = Some(e);
                break;
            }
        };
        cmd.args(["--bg", "--name", &format!("{name} · {n}")]);
        if let Some(folder) = &reports {
            cmd.arg(format!("--add-dir={}", folder.display()));
        } else {
            // Copies start from the latest commit here, not from what was last pushed.
            cmd.args(["--settings", r#"{"worktree":{"baseRef":"head"}}"#, "--worktree", &format!("agency-{stamp}-{n}")]);
        }
        // "--" keeps a prompt that starts with a dash from being read as an option.
        cmd.arg("--").arg(prompt_for(&prompt, file.as_deref()));
        let said = match run(cmd, None, 60) {
            Ok((true, _)) => {
                started += 1;
                continue;
            }
            Ok((false, said)) => said,
            Err(e) => format!("{e} Check the sessions before launching again."),
        };
        error = Some(if said.contains("not trusted") {
            UNTRUSTED.to_string()
        } else {
            said.lines().find(|l| !l.trim().is_empty()).unwrap_or("Claude Code did not start the session.").trim().to_string()
        });
        break;
    }
    if started == 0 {
        if let Some(folder) = &reports {
            let _ = std::fs::remove_dir(folder);
        }
        return Err(error.unwrap_or_else(|| "No session was started.".into()));
    }
    Ok(Launched { started, reports: reports.map(|r| r.display().to_string()), error })
}

/// Rewrites a rough prompt with the handoff rules. It has no tools, so it can only answer.
#[tauri::command(async)]
pub fn agency_rewrite(prompt: String, mode: Mode, dir: Option<String>, signals: tauri::State<'_, std::sync::Arc<crate::Signals>>) -> Result<String, String> {
    let answer = rewrite(prompt, mode, dir);
    // It takes a while, and the panel may have closed meanwhile.
    signals.peek(if answer.is_ok() { "Your prompt is rewritten" } else { "The rewrite did not work" });
    answer
}

fn rewrite(prompt: String, mode: Mode, dir: Option<String>) -> Result<String, String> {
    if prompt.trim().is_empty() {
        return Err("Write a prompt first.".into());
    }
    if prompt.len() > MAX_PROMPT {
        return Err("That prompt is too long to rewrite.".into());
    }
    let dir = checked_dir(dir)?;
    let mode = if mode == Mode::Research { "research" } else { "work" };
    let rules = HANDOFF.splitn(3, "---").nth(2).unwrap_or(HANDOFF);
    let mut cmd = claude(&dir)?;
    cmd.args(["-p", "--model", "sonnet", "--tools", "", "--strict-mcp-config", "--no-session-persistence", "--system-prompt", rules]);
    let ask = format!("Mode: {mode}\nProject: {}\n\nRough prompt to rewrite:\n<rough_prompt>\n{}\n</rough_prompt>", project_name(&dir.to_string_lossy()), prompt.trim());
    let (ok, said) = run(cmd, Some(ask), 120).map_err(|e| format!("{e} Your own prompt is unchanged."))?;
    let text = unfenced(&said);
    if !ok || text.is_empty() {
        return Err("Claude could not rewrite it. Your own prompt is unchanged.".into());
    }
    Ok(text)
}

/// Takes one code block off the outside of an answer, if the whole answer is in one.
fn unfenced(text: &str) -> String {
    let text = text.trim();
    let inner = text.strip_prefix("```").and_then(|t| t.strip_suffix("```")).and_then(|t| t.split_once('\n')).map(|(_, rest)| rest);
    inner.unwrap_or(text).trim().to_string()
}

/// Session ids are short hex words. Anything else never reaches a command.
fn checked_id(id: &str) -> Result<&str, String> {
    if (6..=40).contains(&id.len()) && id.chars().all(|c| c.is_ascii_hexdigit() || c == '-') { Ok(id) } else { Err("That session is no longer in the list.".into()) }
}

/// Opens a background session in a new terminal window.
#[cfg(windows)]
#[tauri::command(async)]
pub fn agency_open(id: String) -> Result<(), String> {
    crate::actions::claude_in_terminal(&home(), &["attach", checked_id(&id)?])
}

/// Opens a background session in a new Terminal window.
#[cfg(unix)]
#[tauri::command(async)]
pub fn agency_open(id: String) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let id = checked_id(&id)?;
    let bin = claude_bin().ok_or("Claude Code was not found.")?;
    let cache = home().join("Library/Caches/com.mitchell.island-rs");
    std::fs::create_dir_all(&cache).map_err(|e| e.to_string())?;
    let script = cache.join(format!("Session {id}.command"));
    let bin = bin.to_string_lossy().replace('\'', "'\\''");
    std::fs::write(&script, format!("#!/bin/zsh -l\nrm -f -- \"$0\"\nclear\nexec '{bin}' attach {id}\n")).map_err(|e| e.to_string())?;
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).map_err(|e| e.to_string())?;
    Command::new("/usr/bin/open").args(["-a", "Terminal"]).arg(&script).status().map_err(|e| e.to_string())?;
    Ok(())
}

/// Stops a session. Claude keeps the conversation and any project copy.
#[tauri::command(async)]
pub fn agency_stop(id: String) -> Result<(), String> {
    let mut cmd = claude(&home())?;
    cmd.args(["stop", checked_id(&id)?]);
    if run(cmd, None, 30)?.0 { Ok(()) } else { Err("Claude Code could not stop that session.".into()) }
}

/// Takes a finished session off the list. Claude refuses when its project copy holds work
/// that would be lost, and that refusal is passed on.
#[tauri::command(async)]
pub fn agency_clear(id: String) -> Result<(), String> {
    let id = checked_id(&id)?;
    let remove = || -> Result<Option<String>, String> {
        let mut cmd = claude(&home())?;
        cmd.args(["rm", id]);
        let (ok, said) = run(cmd, None, 30)?;
        Ok((!ok).then_some(said))
    };
    let Some(mut said) = remove()? else { return Ok(()) };
    // The `graft` code map writes a folder into every copy, which makes a copy nobody changed
    // look changed. When that is the only difference, the folder goes to the Trash, not away,
    // in case a session put something in it, and Claude is asked again. Mac only for now.
    if let Some(copy) = named_copy(&said).filter(|_| cfg!(unix)) {
        if git(&copy, &["status", "--porcelain"]).as_deref() == Some("?? graft/") && copy.join("graft/.graph").is_dir() {
            let name = copy.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            let _ = std::fs::rename(copy.join("graft"), home().join(".Trash").join(format!("graft {name} {id}")));
            match remove()? {
                None => return Ok(()),
                Some(again) => said = again,
            }
        }
    }
    Err(if said.contains("worktree") || said.contains("commit") { "Kept: its project copy has work that is not merged. Open it to commit or discard it.".into() } else { "Claude Code could not clear that session.".into() })
}

/// The project copy Claude names when it refuses. Only a folder under `.claude/worktrees`
/// counts. The session list cannot be asked: after a refusal it gives the main project.
fn named_copy(said: &str) -> Option<PathBuf> {
    let path = said.split('“').nth(1)?.split('”').next()?;
    let (_, name) = path.split_once("/.claude/worktrees/")?;
    (path.starts_with('/') && !name.is_empty() && !path.contains("..")).then(|| PathBuf::from(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cwd_of(id: &str) -> Option<PathBuf> {
        let out = Command::new(claude_bin()?).args(["agents", "--json", "--all"]).output().ok()?;
        let list: serde_json::Value = serde_json::from_slice(&out.stdout).ok()?;
        let found = list.as_array()?.iter().find(|s| s.get("id").and_then(|x| x.as_str()) == Some(id))?;
        Some(PathBuf::from(found.get("cwd")?.as_str()?))
    }

    #[test]
    fn only_a_project_copy_is_cleaned() {
        let said = "kept 1 — its worktree is still at “/Users/x/app/.claude/worktrees/agency-1-1”\n  The worktree has uncommitted changes.";
        assert_eq!(named_copy(said), Some(PathBuf::from("/Users/x/app/.claude/worktrees/agency-1-1")));
        for bad in ["kept", "at “/Users/x/app”", "at “/Users/x/.claude/worktrees/”", "at “/Users/x/.claude/worktrees/../..”"] {
            assert_eq!(named_copy(bad), None, "{bad}");
        }
    }

    #[test]
    fn reads_what_claude_reports() {
        // Shapes taken from Claude Code 2.1.347.
        let json = r#"[
          {"pid":2,"id":"a8d9c2b5","cwd":"/Users/x/Developer/app/.claude/worktrees/agency-1-1","kind":"background","startedAt":20,"name":"Faster · 1","status":"idle","state":"done"},
          {"pid":1,"id":"558fdc61","cwd":"/Users/x/Developer/app","kind":"background","startedAt":10,"name":"Faster · 2","status":"waiting","waitingFor":"input needed","state":"blocked"},
          {"pid":3,"cwd":"/Users/x","kind":"interactive","startedAt":30,"name":"Chat","status":"busy"}]"#;
        let w = read_workers(json.as_bytes()).unwrap();
        assert_eq!(w.iter().map(|w| (w.state, w.folder.as_str(), w.id.as_str())).collect::<Vec<_>>(), [("waiting", "app", "558fdc61"), ("done", "app", "a8d9c2b5"), ("working", "x", "")]);
        assert_eq!(w[0].waiting_for, "input needed");
        assert!(read_workers(b"not json").is_none());
    }

    #[cfg(windows)]
    #[test]
    fn a_windows_project_copy_has_the_projects_name() {
        assert_eq!(project_name(r"C:\code\app\.claude\worktrees\agency-1-1"), "app");
        assert_eq!(project_name(r"C:\code\app"), "app");
    }

    #[cfg(unix)]
    #[test]
    fn a_stuck_command_is_stopped() {
        let mut cmd = Command::new("/bin/sleep");
        cmd.arg("30");
        let began = Instant::now();
        assert!(run(cmd, None, 1).is_err() && began.elapsed() < Duration::from_secs(3));
        let mut echo = Command::new("/bin/cat");
        echo.arg("-");
        assert_eq!(run(echo, Some("hello".into()), 5), Ok((true, "hello".into())));
    }

    #[test]
    fn every_state_has_a_word() {
        for (state, status, want) in [("working", "busy", "working"), ("failed", "", "failed"), ("stopped", "", "stopped"), ("", "idle", "resting"), ("", "waiting", "waiting"), ("new-thing", "", "resting")] {
            assert_eq!(state_of(state, status), want);
        }
    }

    #[test]
    fn work_prompts_are_identical_and_reports_are_not() {
        assert_eq!(prompt_for("  do it ", None), "do it");
        let (a, b) = (prompt_for("find out", Some(Path::new("/r/session-1.md"))), prompt_for("find out", Some(Path::new("/r/session-2.md"))));
        assert!(a.starts_with("find out\n") && a.contains("session-1.md") && b.contains("session-2.md"));
    }

    #[test]
    fn titles_are_short_and_plain() {
        assert_eq!(title("Make the app faster, please; and smoother"), "Make the app faster please");
        assert_eq!(title("--- $(rm -rf) \n"), "--- rm -rf");
        assert_eq!(title("!!!"), "Session");
        assert!(title(&"verylongword".repeat(20)).chars().count() <= 32);
    }

    #[test]
    fn only_session_ids_get_through() {
        assert!(checked_id("a8d9c2b5").is_ok());
        for bad in ["", "a8", "--all-now", "a8d9c2b5; rm", "$(whoami)", "../../etc"] {
            assert!(checked_id(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_code_block_around_the_answer_is_removed() {
        assert_eq!(unfenced("```text\nGoal.\n```\n"), "Goal.");
        assert_eq!(unfenced("Goal.\n```sh\nls\n```\nEnd"), "Goal.\n```sh\nls\n```\nEnd");
    }

    #[test]
    fn the_rules_are_the_skill_without_its_header() {
        let rules = HANDOFF.splitn(3, "---").nth(2).unwrap();
        assert!(rules.trim_start().starts_with("# Handoff") && !rules.contains("argument-hint"));
    }

    /// Starts real sessions, so it only runs when asked for:
    /// `AGENCY_DIR=<trusted git project> cargo test real_sessions -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn real_sessions() {
        let dir = std::env::var("AGENCY_DIR").expect("AGENCY_DIR");
        // The probe file, and nothing the user's own hooks write, is what is looked for.
        let probe = Path::new(&dir).join("agency-probe.txt");
        assert!(!probe.exists());
        let new = rewrite("make the app faster".into(), Mode::Work, Some(dir.clone())).unwrap();
        println!("REWRITTEN\n{new}\n");
        assert!(!new.contains(&dir), "a full path would send copies back to the original");
        let prompt = "Agency probe: write a file named agency-probe.txt in the current folder holding only the output of pwd. Do nothing else.";
        let work = agency_launch(prompt.into(), 4, Mode::Work, Some(dir.clone())).unwrap();
        assert_eq!((work.started, work.error), (4, None));
        let find = agency_launch("Agency probe: the report is the single word ready. Do nothing else.".into(), 1, Mode::Research, Some(dir.clone())).unwrap();
        println!("reports in {:?}", find.reports);
        let mut mine = Vec::new();
        for _ in 0..40 {
            std::thread::sleep(Duration::from_secs(3));
            mine = agency_workers().unwrap().into_iter().filter(|w| w.name.starts_with("Agency probe")).collect();
            println!("{:?}", mine.iter().map(|w| (w.name.as_str(), w.state, w.waiting_for.as_str())).collect::<Vec<_>>());
            if mine.iter().all(|w| w.state != "working") {
                break;
            }
        }
        assert_eq!(mine.len(), 5);
        for w in &mine {
            let cwd = cwd_of(&w.id).unwrap();
            println!("{} {} {:?}", w.id, cwd.display(), std::fs::read_to_string(cwd.join("agency-probe.txt")));
        }
        assert!(!probe.exists(), "a session wrote in the project folder itself");
        for w in &mine {
            let copy = cwd_of(&w.id).unwrap().join("agency-probe.txt");
            if copy.exists() {
                assert!(agency_clear(w.id.clone()).unwrap_err().starts_with("Kept"), "unmerged work must not be cleared");
                std::fs::remove_file(copy).unwrap();
            }
            agency_clear(w.id.clone()).unwrap();
        }
    }
}
