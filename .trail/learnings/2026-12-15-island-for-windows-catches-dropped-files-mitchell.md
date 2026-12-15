---
title: "Island for Windows catches dropped files in a window of its own, not through the web view"
author: Mitchell
date: 2026-12-15
branch: windows
cost: { minutes: 60, tokens: 476195 }
id: l-1936b834
scope: repo
status: active
src: agent
touches:
  - windows/verify/drive.py
  - src/App.tsx
  - windows/src/drops.rs
  - windows/src/main.rs
  - windows/tauri.conf.json
  - ".github/workflows/windows.yml"
  - README.md
  - windows/FIRST-RUN.md
  - windows/verify/scale.py
  - src/App.css
---

## Decided
The Windows version shares the panel and Agency with the Mac and has its own small program around them. While something is dragged in, a nearly see-through window lies over the panel and takes the files. The bar at the top opens only after a longer rest than on the Mac, never after a click or while a window is being dragged, because browser tabs and title bars sit right behind it.

## Tried and ruled out
The web view's own file drop. On some launches its inner windows are not registered as drop targets and files are ignored without any error. It passed some runs and failed others, which first looked like the test moving the mouse too fast.

## Watch out
Windows builds cannot run on the Mac; GitHub runs them with a real mouse at 100% and 150% scaling. Repeat that run before trusting a drag result. `claude.cmd` from npm cannot take a prompt with line breaks, so only the real `claude.exe` is used.

In the code: windows/src/drops.rs, windows/src/main.rs (hover), windows/verify/drive.py, windows/verify/real-claude.ps1.
