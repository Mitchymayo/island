---
title: "Boardwalk's code is copied into Island instead of getting its own GitHub repo"
author: Mitchell
date: 2026-12-16
branch: main
cost: { minutes: 39, tokens: 378055 }
id: l-4e4aa1d6
scope: repo
status: active
src: agent
touches:
  - src-tauri/Cargo.toml
---

## Decided
- Island is public and Boardwalk is not published on its own, so Island carries a copy. Anyone who clones Island can then build it.
- The switch is off by default, so people choose whether to have workers on the Dock.

## Tried and ruled out
- Pointing at a folder next to Island: it only built on one Mac.

## Watch out
- There are two copies. Make changes in the standalone project first, then copy them here.

In the code: `boardwalk/`, `boardwalk = { path = "../boardwalk" }` in `src-tauri/Cargo.toml`, the source is `~/Developer/boardwalk`.
