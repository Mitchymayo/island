---
title: A click on the line under the notch must not take the keyboard from the app being used
author: Mitchell
date: 2026-12-15
branch: main
cost: { minutes: 90, tokens: 528319 }
id: l-243b10e4
scope: repo
status: active
src: agent
touches:
  - README.md
  - src-tauri/src/ask.rs
  - src-tauri/src/extras.rs
  - src-tauri/src/features.rs
  - src-tauri/src/filing.rs
  - src-tauri/src/lib.rs
  - src-tauri/src/mic.rs
  - src/App.css
  - src/App.tsx
  - skills/handoff/SKILL.md
---

## Decided
- The line with a button stops its window from becoming the active app, only while the pointer is on the line. The open panel still can, because its text fields need the keyboard.
- Shipyard does every file move. Island only leaves a request, so Shipyard's checks and undo list hold.

## Tried and ruled out
- Giving focus back to the previous app after the click: both public macOS calls ran and Island still stayed in front.
- A web-style link to trigger filing: any web page could call it.
- System-wide notifications for the offers: every app could read the file names.
- A second Shipyard process to do the move: it would overwrite the running one's undo list.

## Watch out
- Island takes focus once, the first time it shows anything after a launch. Builds before this line did it too, so do not blame the line when testing. Click twice, or bring another app forward first.
- The call that prevents activation is private. It is checked for and skipped if macOS drops it.

In the code: `keep_focus_away` in `src-tauri/src/lib.rs`, `ask.rs`, `filing.rs`. Check the front app with `lsappinfo front`; `NSWorkspace.frontmostApplication` goes stale in a command line tool.
