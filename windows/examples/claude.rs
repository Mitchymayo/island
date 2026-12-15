//! A stand-in for Claude Code, used only by verify/drive.py. It answers the few commands the
//! Agency tab sends, with no login and no network. Build: cargo build --example claude

use serde_json::{json, Value};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

fn main() {
    let home = PathBuf::from(std::env::var_os("USERPROFILE").or(std::env::var_os("HOME")).unwrap());
    let file = home.join("stand-in-claude.json");
    let mut list: Vec<Value> = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cwd = std::env::current_dir().unwrap().display().to_string();
    if let Ok(mut log) = std::fs::OpenOptions::new().create(true).append(true).open(home.join("stand-in-claude.log")) {
        let _ = writeln!(log, "{}", json!({ "cwd": cwd, "args": args }));
    }
    let save = |list: &Vec<Value>| std::fs::write(&file, serde_json::to_vec(list).unwrap()).unwrap();
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_millis() as u64;
    let first = args.first().map(String::as_str).unwrap_or("");

    if first == "agents" {
        for s in &mut list {
            let age = now - s["startedAt"].as_u64().unwrap();
            let name = s["name"].as_str().unwrap().to_string();
            if s["state"] == "working" && age > 5_000 && name.ends_with('2') {
                (s["state"], s["status"], s["waitingFor"]) = (json!("blocked"), json!("waiting"), json!("permission prompt"));
            } else if s["state"] == "working" && age > 5_000 && name.ends_with('3') {
                (s["state"], s["status"]) = (json!("done"), json!("idle"));
            }
        }
        println!("{}", Value::Array(list));
    } else if first == "--bg" {
        if cwd.contains("untrusted") {
            println!("Workspace not trusted. Run `claude` in {cwd} once and accept the trust prompt.");
            std::process::exit(1);
        }
        let name = &args[args.iter().position(|a| a == "--name").unwrap() + 1];
        let id = format!("{:08x}", now as u32);
        list.push(json!({ "id": id, "pid": 1000 + list.len(), "cwd": cwd, "kind": "background", "startedAt": now, "name": name, "status": "busy", "state": "working" }));
        save(&list);
        println!("backgrounded · {id}");
    } else if first == "stop" {
        list.iter_mut().filter(|s| s["id"] == args[1].as_str()).for_each(|s| (s["state"], s["status"]) = (json!("stopped"), json!("")));
        save(&list);
    } else if first == "rm" {
        list.retain(|s| s["id"] != args[1].as_str());
        save(&list);
    } else if first == "-p" {
        let mut prompt = String::new();
        std::io::stdin().read_to_string(&mut prompt).unwrap();
        println!("Goal: make the app in the current folder faster.\n\n1. Measure first.\n2. Change one thing.\n3. Measure again.");
    } else {
        println!("stand-in claude, {first}");
        std::thread::sleep(std::time::Duration::from_secs(20));
    }
}
