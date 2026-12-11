---
title: "Force Touch only works inside the open panel, and the storage scan avoids folders that trigger permission prompts"
author: Mitchell
date: 2026-12-11
branch: fathom-pin
cost: { minutes: 20, tokens: 276230 }
id: l-ac26c39a
scope: repo
status: active
src: agent
touches:
  - README.md
  - src-tauri/src/lib.rs
  - src-tauri/src/storage.rs
  - src/App.css
  - src/App.tsx
---

## Decided
- Deep press (Force Touch) is read in the web panel, not in native code. WebKit hands pressure to the page directly, so no Rust or AppKit is needed.
- Deep press holds the panel open. It is not used to open the panel: pressure only arrives during a click on Island's own window, and the closed notch is click-through. Resting on the notch already opens the panel in about 140 ms, before any press could land.
- Fathom (a pressure strip on a screen edge) was built into Island instead of as a separate app. On its own it had no job; everything worth showing in its drawer already lives in Island.
- Island learns about browser downloads by subscribing to the file progress that browsers publish for ~/Downloads, because that needs no extension, no browser data and no new permission. It is the same progress Finder uses to draw its bar. Tested with Brave; Safari is untested.

## Watch out
- The storage scan leaves out the rest of ~/Library and ~/.Trash on purpose. Other apps' containers prompt for permission (denied by default since macOS 27.0), and Mail, Messages, Safari and the Trash need Full Disk Access. Adding them back brings prompts or silently undercounts.
- The first scan may still ask for access to Documents, Desktop or Downloads. Denying it makes those folders show smaller than they are.

In the code:
- Pressure events: `webkitmouseforcewillbegin` (call preventDefault to stop Look Up), `webkitmouseforcechanged` (`webkitForce` runs from 1 for a click to 2 for a deep press), `webkitmouseforcedown`.
- The hold is the `held` flag in `Signals`, set by the `set_held` command. The hover loop treats it like `pinned`, and a click outside the panel clears it.
- The scan runs `nice -n 15 du -sxk` on 4 threads, reuses the result for 10 minutes, and takes about 5 s on this Mac.
- When a download is first published it often has no file URL, and its total is -1 until the size is known. Otherwise the name would show as blank and the fill as 0%, so the line breathes instead of filling.
- Chrome and Brave name the file "Unconfirmed NNN.crdownload" until the download is accepted. A download left unconfirmed can be thrown away by the browser and never reach 100%, so "Downloaded …" only shows for downloads that really finish.

- `NSProgress addSubscriberForFileURL:withPublishingHandler:` is called on the main thread. Each progress is retained in a list and polled every 400 ms.
- Its properties are read only while the list's lock is held, because otherwise the unpublish handler could free it mid-read.
- Each download leaks one small unpublish block on purpose, because NSProgress copies the returned block.
