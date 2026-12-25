---
title: "Island must survive a panic instead of aborting, because the panel's web process can restart mid-answer"
author: Mitchell
date: 2026-12-24
branch: halo-features
cost: { minutes: 242, tokens: 2711383 }
id: l-e4c52857
scope: repo
status: active
src: agent
touches:
  - src-tauri/Cargo.toml
  - README.md
  - src-tauri/Info.plist
  - src-tauri/build.rs
  - src-tauri/native/AppGrid.swift
  - src-tauri/native/Bridge.swift
  - src-tauri/native/Clipboard.swift
  - src-tauri/native/Dictation.swift
  - src-tauri/native/MenuPanel.swift
  - src-tauri/native/Notices.swift
---

## Decided
Release builds unwind on panic instead of aborting. When macOS restarts the panel's web process while the app is still answering one of its requests, the web view library panics. With abort, that closed the whole app. With unwind, the app keeps running and the panel comes back.
Mitchell opened the version with many new features and said it looked just like the old one. He then chose to have all the visible ones on in his copy: the song line, lyrics, the face, the menu bar icon, and music, network and weather tiles on the first screen.

The new tiles are now the default for everyone. The other switches still start off for new users; only his own settings were changed.
Every tile and tab except Home has a remove badge, and every change goes through one history, so Undo covers removing, moving, sizing and Reset itself. Mitchell asked for this: what he adds must be easy to delete.
A removed tab still opens while something needs it (a file drop, a link, a tile), and leaves the row again after. Sending people to Home instead looked like a broken button.
Each view names the extra panel height it needs and the largest wins.
Other Macs are asked over SSH for their Claude session list, so it works for anyone and nothing is installed there. Mitchell asked that other people can set it up too. The Mac Mini's own dashboard is not used: it is switched off and only exists there.
Without a notch (lid closed, desktop Mac) Island draws one and follows the pointer between monitors. It hides under a full-screen window.
Window snapping goes through District by a distributed notification, and downloads through Shipyard's existing folder. Both apps keep doing their own work, so their permissions and undo hold.
Mitchell asked to ship District inside Island instead of having the tile talk to it. This replaces the earlier choice to send District a message: one app, one Accessibility permission, nothing to keep in step. District's whole engine came over: snapping, shortcuts, dragging, old size back, side by side groups.
Shortcuts and dragging start off for new users, because they need Accessibility and clash with apps like Rectangle.
Shipyard moved into Island the same way District did. It keeps Shipyard's record in the same place, so the undo list carries over. While the Shipyard app is open, Island leaves the sorting to it: two at once would overwrite each other's undo list.
Sorting starts off, because macOS asks about Downloads the first time.
Messages float over the bottom edge. A line in the layout made every tile hop, which Mitchell noticed on Keep Awake.

## Tried and ruled out
Keeping abort for the smaller binary: in the test VM the app died after 53 forced restarts of the panel's web process. With unwind it survived 94.
Shipping them switched off with the old first screen: the update looked like nothing had changed.
Turning on everything except lyrics and weather, so nothing goes online: offered, not picked.
Restyling the panel: offered, not picked.
One shared "extra height" number that each view set and reset. The view that leaves resets it after the new view has asked, so tiles were cut off.
A stronger glass tint for readability. It changed nothing over a white window, so the open panel has a dark layer in the page itself.
Sending District's keyboard shortcuts from Island: Island would need Accessibility itself, and an ad-hoc build loses that at every rebuild.
SSH connection sharing: the socket path under Library/Caches is too long for macOS, and a fresh connection takes 0.26 s.
Asking a running District over a notification. The installed copy was older and never answered, so the tile did nothing.

## Watch out
Older builds have the same weakness, so an Island that vanishes without a clear cause may be this.
Sign test builds ad hoc. Signing with another app's certificate made macOS ask repeatedly for a keychain key. Ad-hoc signing means macOS may ask for permissions again after a rebuild.

In the code: `panic = "unwind"` under the release profile in `src-tauri/Cargo.toml`; the panic was in wry's `url_scheme_handler` ("panic in a function that cannot unwind").
Features that need a macOS permission or change Claude Code's settings still start off.
Weather stays blank until a city is typed in.

In the code: `usual` in `src/panel/Tiles.tsx`; defaults in `PrefsData` in `src-tauri/src/features.rs`.
In the test VM, macOS permission pop-ups sit over the panel and take the clicks. A button that seems dead there may only be covered: take a picture first.

In the code: src/panel/layout.ts (rules and tests/layout.test.ts), change/undo in src/App.tsx, grow(px, who), .island::before in src/App.css, Signals.shut in src-tauri/src/lib.rs, saved under localStorage island.setup.
A click low on a tall Home can lead to a shorter view. The pointer is then outside the panel, which closed it. The old height now counts until the pointer is back inside.
Testing with a fake claude on the same machine also feeds Island's own session list.

In the code: src-tauri/src/macs.rs, native/Windows.swift, screen::geom and reach in src-tauri/src/lib.rs, src/panel/Links.tsx; District branch island-link in ~/Developer/.wt/district-link.
District's shortcut handler answered every hot key in the app. Inside Island that would have swallowed Island's own shortcuts, so it only takes keys with its own signature.
macOS sends no launch message for menu bar apps. Island follows the list of running apps to step aside while District is open.
The content and the glass must move on the same curve, or the panel looks choppy. Change the spring in Rust and the curve in the CSS together.
Scripted key presses do not reach shortcuts in the test VM; send them through its VNC keyboard.
Home has early exits for its detail pages, so hooks must come before them.

In the code: src-tauri/native/Windows.swift, HotKeys.swift, WindowMover.swift; --spring in src/App.css; OPEN_RESPONSE in src-tauri/src/lib.rs.
Sorting runs on its own queue. A move can wait on a macOS permission question, and on the main thread that froze the panel.
Every rebuild without a fixed signing key invalidates the Accessibility permission, and macOS does not ask again until the old entry is cleared.

In the code: src-tauri/native/YardDesk.swift, src-tauri/src/filing.rs, .notice in src/App.css; tccutil reset Accessibility com.mitchell.island-rs.
