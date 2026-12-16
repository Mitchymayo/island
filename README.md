# Island

A macOS app that turns the MacBook notch into a small control panel. Rest the pointer on the notch, click it, or press Control-Option-Space, and a glass panel drops down. On a Force Touch trackpad, press harder on the top of the panel to hold it open; press harder again, click outside it or press Escape to let it go.

Built with Rust and [Tauri](https://tauri.app), with a React panel drawn over Apple's glass material.

## What it does

- **Info:** clock, battery, CPU, memory and free disk, the next calendar event with a Join button, and a timer. Click the CPU tile to see the busiest apps, the memory tile to see what is using memory, and the disk tile to see which folders take up the most space.
- **Dev:** pick a project folder, then open Terminal or Claude Code in it. Control-Option-L starts Claude Code in that folder from anywhere, without opening the panel. Shows running Claude Code sessions and usage limits, listening ports, git status and the latest CI run.
- **Agency:** write one prompt, have it rewritten for research or work if you like, and hand it to 1 to 8 Claude Code sessions at once. Each session shows as a small worker, and the one that needs you waves. Work sessions each get their own copy of the project. Stopped sessions stay listed until you clear them, one at a time or all at once.
- **Boardwalk:** a switch at the bottom of the Agency tab, off until you turn it on. The same sessions then live on your Dock as little workers, up to 8, each in his own colour. They sit at their desks while Claude works, stroll when it is idle and wave when it is waiting for you. Clicks go straight through them.
- **Clip:** the last 30 things you copied. History stays in memory, and anything a password manager marks as hidden is skipped.
- **Music:** controls for Spotify or Music, and a picker for which speakers or headphones play.
- **Shelf:** drag files to the notch to hold them, then drag them out anywhere.
- **More:** quick note, grab text or a QR code from the screen, speed test, prompter, keep awake, start at login, and a view to hide or reorder tabs.

While the panel is closed, short lines appear under the notch: a finished timer, a command that finished, a Claude Code session that is waiting, an event starting in 5 minutes. While a browser downloads into Downloads, a thin line under the notch fills as the file arrives.

Two of those lines have a button, and nothing happens unless you click it:

- **Keep the Mac's mic:** when Bluetooth headphones take over the microphone, the line says "Mic switched to AirPods" with **Use Mac mic**. Sound stays in the headphones, which sound better when their own mic is off. Undo puts it back.
- **File a download:** with [Shipyard](https://github.com/Mitchymayo/shipyard) running, a finished download shows its suggested name and folder with **File it**. An exact copy of a file you already have shows **Trash it**. Shipyard does the move, and Undo puts the file back.

Each has a switch under More, Settings.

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

- **Automation:** music controls, and bringing a Terminal tab to the front.
- **Calendars:** the next event row. Press Allow in the panel to be asked.
- **Screen Recording:** Grab Text and Screenshot.

Nothing is sent anywhere. The speed test uses the `networkQuality` tool that ships with macOS.

## Optional settings that change files

Three switches under More, Settings edit files outside the app, and each makes a backup first (`<file>.island-backup`):

- **Start at login** adds a LaunchAgent.
- **Command pings** adds one line to `~/.zshrc` so long shell commands show a line when they finish.
- **Claude usage** adds a status line to `~/.claude/settings.json`, only if you do not already have one.

## Status

A personal project, shared as is. Tested on one MacBook Pro. Not tested with a second display.

Boardwalk finds the Dock with a private macOS call and reads Claude Code's own status files in `~/.claude/sessions` (status, process number and session name only). An update to either can break it. Its code is in `boardwalk/` and also builds as an app of its own.

## Credits

- Glass controls adapted from the liquid-glass components by Bilal Abdullah Gürşen (MIT, license in `src/components/liquid-glass`).
- Drag-out uses [tauri-plugin-dragout](https://crates.io/crates/tauri-plugin-dragout) (MIT).

## License

MIT. See `LICENSE`.
