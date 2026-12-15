---
title: "Agency hands one prompt to several Claude sessions from a tab inside Island, and Island no longer shows the volume"
author: Mitchell
date: 2026-12-15
branch: switchyard
cost: { minutes: 1, tokens: 1123 }
id: l-0cfe7e1c
scope: repo
status: active
src: agent
touches:
  - src-tauri/src/lib.rs
  - src/App.tsx
  - src-tauri/src/extras.rs
  - src-tauri/src/features.rs
---

## Decided
One prompt goes to 1 to 8 Claude Code background sessions, and the Agency tab in Island shows each one as a pixel worker. Mitchell asked for it inside Island, first as a window, then as a tab because a separate pop-up was not wanted (2026-12-15). It was called Switchyard, too close to Shipyard. Work sessions each get their own project copy; research sessions each get their own report file. Nothing is sent until Launch is pressed.

## Tried and ruled out
- Pixel Agents (browser and VS Code): it needs hooks in the user's Claude settings and a browser page. The background sessions give the same states with neither.
- Reading a session's folder from the session list when clearing it: after Claude refuses to remove a session, the list gives the main project instead of the copy. The refusal text names the copy, so that is used.

## Watch out
- Claude refuses a background session in a folder that was never trusted. The window says so and offers to open Claude there once.
- Copies start from the last push by default. Agency asks for the latest local commit instead.
- A rewritten Work prompt must not hold the project's full path, or a session in a copy is sent back to the original.
- The code-map hook writes a graft folder in every copy, so an unchanged copy looks changed. Clear moves that folder to the Trash and asks again.

In the code:
- `src-tauri/src/agency.rs` (`agency_launch`, `agency_clear`, `named_copy`), `src/agency/Agency.tsx`, `skills/handoff/SKILL.md` (also copied to ~/.claude/skills/handoff).
- `src-tauri/src/lib.rs` registers the commands and calls `agency::*`; `src/App.tsx` holds the tab.
- Real-session test: `AGENCY_DIR=<trusted git project> cargo test real_sessions -- --ignored`. It uses Max plan usage.

## Also decided
The volume line and the "Hide macOS volume" switch were removed the same day: macOS shows its own volume display, so two always appeared. macOS gives no way to hide its own except catching the volume keys, which was that switch; do not bring it back. Removed from `src-tauri/src/extras.rs` and `src-tauri/src/features.rs`.
