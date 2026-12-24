# Island

A macOS app that turns the MacBook notch into a small control panel. Rest the pointer on the notch, click it, or press Control-Option-Space, and a glass panel drops down. On a Force Touch trackpad, press harder on the top of the panel to hold it open; press harder again, click outside it or press Escape to let it go.

Built with Rust and [Tauri](https://tauri.app), with a React panel drawn over Apple's glass material.

## What it does

- **Info:** clock, battery, CPU, memory and free disk, the next calendar event with a Join button, and a timer for focus, a break or any length up to 3 hours. Click the event to see today and tomorrow. Edit swaps, adds and reorders the tiles: network, batteries, Claude limits, weather, a second clock and music. Click the CPU tile to see the busiest apps, the memory tile to see what is using memory, and the disk tile to see which folders take up the most space.
- **Dev:** pick a project folder, then open Terminal or Claude Code in it. Control-Option-L starts Claude Code in that folder from anywhere, without opening the panel. Shows running Claude Code sessions and usage limits, listening ports, git status and the latest CI run.
- **Agency:** write one prompt, have it rewritten for research or work if you like, and hand it to 1 to 8 Claude Code sessions at once. Each session shows as a small worker, and the one that needs you waves. Work sessions each get their own copy of the project. Stopped sessions stay listed until you clear them, one at a time or all at once.
- **Boardwalk:** a switch at the bottom of the Agency tab, off until you turn it on. The same sessions then live on your Dock as little workers, up to 8, each in his own colour. They sit at their desks while Claude works, stroll when it is idle and wave when it is waiting for you. Clicks go straight through them.
- **Clip:** what you copied: text, links, colors, pictures and files, with search, pins and filters. Notes is one page that saves itself. History stays in memory, and anything a password manager marks as hidden is skipped.
- **Music:** what is playing in any app or browser, with a position bar, synced lyrics, and a picker for which speakers or headphones play. Volume has a slider for the Mac, the screen's brightness and each app that plays sound, up to 200%.
- **Shelf:** drag files to the notch to hold them, then drag them out anywhere, AirDrop them, or convert pictures and documents. Finished downloads and new screenshots can land there by themselves.
- **More:** a camera mirror, a grid of every app (Shift-Command-Space), quick note, grab text or a QR code from the screen, speed test, prompter, keep awake, start at login, and a view to hide or reorder tabs.

While the panel is closed, short lines appear under the notch: a finished timer, a command that finished, a Claude Code session that is waiting, an event starting in 5 minutes. While a browser downloads into Downloads, a thin line under the notch fills as the file arrives.

Lines also show charging, a low battery, headphones, a nearly full disk, and, if you turn them on, song changes, lyrics and other apps' notifications. A running timer, a call's length, keep awake and working Claude sessions show beside the notch.

Option-click the notch and Island steps aside for a minute.

**Answer Claude Code from the notch** (off until you turn it on): when Claude wants to run something, asks a question or has a plan, a line appears with **Answer**. The panel shows the whole command, edit, question or plan, with Allow, Always and Deny. Claude's own prompt stays in the terminal, and whichever you answer first counts. When a turn of a minute or more ends, a line says so.

Two more lines have a button, and nothing happens unless you click it:

- **Keep the Mac's mic:** when Bluetooth headphones take over the microphone, the line says "Mic switched to AirPods" with **Use Mac mic**. Sound stays in the headphones, which sound better when their own mic is off. Undo puts it back.
- **File a download:** with [Shipyard](https://github.com/Mitchymayo/shipyard) running, a finished download shows its suggested name and folder with **File it**. An exact copy of a file you already have shows **Trash it**. Shipyard does the move, and Undo puts the file back.

Each has a switch under More, Settings.

**Dictation** (off until you turn it on): hold Fn or the right Option key, talk, and let go. The text is typed where you were. macOS turns speech into text on the Mac itself.

**Links** for Shortcuts and scripts: `island://timer?minutes=25`, `island://awake?on=1`, `island://tab?name=music`, `island://say?text=Done`, `island://apps`. The clipboard tab does not open from a link. Web pages can open links too, so they only do harmless things.

The window is click-through until it opens, except on a line with a button while the pointer is on it, so anything under the notch stays usable.

## Requirements

- A Mac with a notch, on macOS 26 or later (it uses the system glass view).
- [Rust](https://www.rust-lang.org/tools/install) and a recent [Node.js](https://nodejs.org).
- Xcode Command Line Tools: `xcode-select --install`.

## Build and run

```sh
npm install
npm run tauri build
open src-tauri/target/release/bundle/macos/Island.app
```

The app is not signed or notarized, so build it yourself rather than downloading a copy. macOS may ask for permissions again after each rebuild.

## Permissions

Island asks only when you use the feature that needs it:

- **Automation:** bringing a Terminal tab to the front.
- **Calendars:** the next event row. Press Allow in the panel to be asked.
- **Screen Recording:** Grab Text and Screenshot.
- **System audio:** the volume of one app. Nothing is recorded.
- **Accessibility:** other apps' notifications, and typing what you dictate.
- **Microphone and Speech Recognition:** dictation.
- **Camera:** the mirror.
- **Desktop and Downloads folders:** catching new files for the shelf.

Two features ask a website, and only once you use them: lyrics send the song's title, artist and length to [LRCLIB](https://lrclib.net), and the weather tile sends the city you typed and its position to [Open-Meteo](https://open-meteo.com). Nothing else is sent anywhere. The speed test uses the `networkQuality` tool that ships with macOS.

## Optional settings that change files

Four switches under More, Settings edit files outside the app, and each makes a backup first (`<file>.island-backup`):

- **Start at login** adds a LaunchAgent.
- **Command pings** adds one line to `~/.zshrc` so long shell commands show a line when they finish.
- **Claude usage** adds a status line to `~/.claude/settings.json`, only if you do not already have one.
- **Answer from the notch** adds hooks to `~/.claude/settings.json` and leaves your own hooks alone. Turning it off takes them out again. Allow stays off until you have seen the whole request.

## Status

A personal project, shared as is. Tested on one MacBook Pro. Not tested with a second display.

What is playing, brightness and closing notifications use parts of macOS that Apple does not document, so an update can break them.

Boardwalk finds the Dock with a private macOS call and reads Claude Code's own status files in `~/.claude/sessions` (status, process number and session name only). An update to either can break it. Its code is in `boardwalk/` and also builds as an app of its own.

## Credits

- Glass controls adapted from the liquid-glass components by Bilal Abdullah Gürşen (MIT, license in `src/components/liquid-glass`).
- Drag-out uses [tauri-plugin-dragout](https://crates.io/crates/tauri-plugin-dragout) (MIT).

## License

MIT. See `LICENSE`.
