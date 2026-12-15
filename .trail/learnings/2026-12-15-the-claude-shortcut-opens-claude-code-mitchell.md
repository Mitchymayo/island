---
title: "The Claude shortcut opens Claude Code in the project picked in the Dev tab, and uses the L key because District owns C"
author: Mitchell
date: 2026-12-15
branch: main
cost: { minutes: 26, tokens: 144776 }
id: l-0bbf80e0
scope: repo
status: active
src: agent
touches:
  - src-tauri/src/lib.rs
  - src/App.tsx
---

## Decided
Mitchell chose (2026-12-14) one global shortcut that starts Claude Code in the folder picked in the Dev tab, or the home folder when none is picked. A short line under the notch confirms which folder was used, or shows the error.

## Tried and ruled out
- A project picker under the notch, one shortcut per project, and a one-line "ask bar" that sends a typed prompt: all offered, he picked the simplest one. They were not rejected for good, only not chosen now.
- Control-Option-C: it is District's "Center" shortcut. District uses Control-Option with arrows, U I J K, D F G, E T, C, Return and Delete, so check that list before adding another Island shortcut.

## Watch out
- The picked folder used to reach Rust only when the Dev tab was opened, so after a restart the shortcut would have opened the home folder. The panel now sends it once at startup as well.
- The real key press was not tested when this was written: it needs a rebuild and a restart of the running Island, which clears Clip history and timers, so ask first.

In the code:
- src-tauri/src/lib.rs: second shortcut (Control-Option-L, `claude_key`) in the global-shortcut handler; calls `actions::launch_claude` on a thread and `signals.peek`.
- src/App.tsx: startup effect calls `set_project` with `localStorage["island.dir"]`.
- State: `dev::ProjectDir`.
