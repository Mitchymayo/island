# Island

A macOS app that turns the MacBook notch into a small control panel. Rest the pointer on the notch, click it, or press Control-Option-Space, and a glass panel drops down. On a Force Touch trackpad, press harder on the top of the panel to hold it open; press harder again, click outside it or press Escape to let it go.

Built with Rust and [Tauri](https://tauri.app), with a React panel drawn over Apple's glass material.

## What it does

- **Home:** small tiles you arrange yourself. The Mac's numbers, music, the next event with a Join button, a timer up to 3 hours, weather, clocks, Claude limits and tools: quick note, grab text or a QR code from the screen, screenshot, speed test, prompter, camera mirror, keep awake, light and dark, and a grid of every app. Click CPU, Memory or Storage to see what is using it.
- **Dev:** pick a project folder, then open Terminal or Claude Code in it. Control-Option-L starts Claude Code in that folder from anywhere, without opening the panel. Shows running Claude Code sessions and usage limits, listening ports, git status and the latest CI run.
- **Agency,** inside Dev: write one prompt, have it rewritten for research or work if you like, and hand it to 1 to 8 Claude Code sessions at once. Each session shows as a small worker, and the one that needs you waves. Work sessions each get their own copy of the project. Stopped sessions stay listed until you clear them, one at a time or all at once.
- **Boardwalk:** a switch at the bottom of Agency, off until you turn it on. The same sessions then live on your Dock as little workers, up to 8, each in his own colour. They sit at their desks while Claude works, stroll when it is idle and wave when it is waiting for you. Clicks go straight through them.
- **Clip:** what you copied: text, links, colors, pictures and files, with pins and search. Type "link" or "image" to see only those. Notes is one page that saves itself. History stays in memory, and anything a password manager marks as hidden is skipped.
- **Music:** what is playing in any app or browser, with a position bar and the Mac's volume. Lyrics opens synced words. Each App opens a slider for every app that plays sound, up to 200%, the screen's brightness, and a picker for which speakers or headphones play.
- **Shelf:** drag files to the notch to hold them, then drag them out anywhere, AirDrop them, or convert pictures and documents. Finished downloads and new screenshots can land there by themselves. Drop on the middle of the panel to AirDrop, or on the right to open a folder in Claude Code.
- **Other Macs:** a tile that shows Claude Code sessions on your other Macs, with a line when one needs you. See the setup below.
- **Windows:** a tile that snaps the window you were using into halves, corners, thirds or the next screen, and lays similar windows side by side. Shortcuts (Control-Option and a key, the same as Rectangle) and dragging to a screen edge are switches in Settings, Windows. This was a separate app, [District](https://github.com/Mitchymayo/district); if it is running, Island leaves the shortcuts and dragging to it.
- **Shipyard:** a tile, and a part of the Shelf tab, for your Downloads folder. It suggests a clear name and a folder for each document, and offers to trash extra copies and installers you are done with. Everything else can be kept by kind or trashed. Nothing moves until you click, and each move can be undone. Files are read on this Mac only. This was a separate app, [Shipyard](https://github.com/Mitchymayo/shipyard); while it is open, Island leaves the sorting to it.
- **Search:** the magnifying glass, or Command-F, finds any tab, tile, tool or setting.

The panel opens on what is happening: a waiting Claude session opens Dev, music opens the player, anything else opens Home. A switch in Settings turns that off.

## Make it yours

Press the pencil, or right-click any tile.

- **Move:** drag a tile, or use the arrow keys.
- **Size:** drag the corner of a tile, from 1 by 1 up to 4 by 4. Bigger tiles show more: graphs, lists, buttons. With the keyboard, Shift and the arrow keys.
- **Remove:** press − on any tile or tab, or select it and press Delete. Only the Home tab stays.
- **Add:** everything that is not showing is listed below with a +.
- **Undo** steps back through every change, and **Reset** puts everything back as it came. Undo works on Reset too.

Removing something from the Shelf has an Undo as well, and never touches the file itself.

## Other Macs

Island asks each Mac over SSH, so nothing gets installed there except Claude Code itself.

1. On the other Mac, turn on Remote Login: System Settings, General, Sharing.
2. On this Mac, run `ssh-copy-id user@address` in Terminal once. No key yet? Run `ssh-keygen` first.
3. In Island, click **Other Macs** on Home and type the same `user@address`. Names from your `~/.ssh/config` are offered as buttons.

If something is missing, the tile says what to do. Island never asks for or stores a password, never trusts a new Mac by itself, and only reads the session list. × takes a Mac off the list, and Undo puts it back. Away from home, use an address that works there too, such as one from Tailscale.

## Without a notch

On another monitor, a desktop Mac, or a MacBook with the lid closed, Island draws a small notch at the top of the screen and works the same. With more than one monitor it follows the pointer. It hides while a window fills the whole screen. A switch in Settings turns the drawn notch off; the middle of the menu bar still opens the panel.

## Under the notch

While the panel is closed, short lines appear under the notch: a finished timer, a command that finished, a Claude Code session that is waiting, an event starting in 5 minutes. While a browser downloads into Downloads, a thin line under the notch fills as the file arrives.

Lines also show charging, a low battery, headphones, a nearly full disk, and, if you turn them on, song changes, lyrics and other apps' notifications. A running timer, a call's length, keep awake and working Claude sessions show beside the notch.

Option-click the notch and Island steps aside for a minute.

**Answer Claude Code from the notch** (off until you turn it on): when Claude wants to run something, asks a question or has a plan, a line appears with **Answer**. The panel shows the whole command, edit, question or plan, with Allow, Always and Deny. Claude's own prompt stays in the terminal, and whichever you answer first counts. When a turn of a minute or more ends, a line says so.

Two more lines have a button, and nothing happens unless you click it:

- **Keep the Mac's mic:** when Bluetooth headphones take over the microphone, the line says "Mic switched to AirPods" with **Use Mac mic**. Sound stays in the headphones, which sound better when their own mic is off. Undo puts it back.
- **File a download:** with Shipyard on, a finished download shows its suggested name and folder with **File it**. An exact copy of a file you already have shows **Trash it**. Shipyard does the move, and Undo puts the file back.

Each has a switch in Settings.

**Dictation** (off until you turn it on): hold Fn or the right Option key, talk, and let go. The text is typed where you were. macOS turns speech into text on the Mac itself.

**Links** for Shortcuts and scripts: `island://timer?minutes=25`, `island://awake?on=1`, `island://tab?name=music`, `island://say?text=Done`, `island://apps`. The clipboard tab does not open from a link. Web pages can open links too, so they only do harmless things.

The window is click-through until it opens, except on a line with a button while the pointer is on it, so anything under the notch stays usable.

## Requirements

- A Mac on macOS 26 or later (it uses the system glass view). A notch is not needed.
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

Four switches in Settings edit files outside the app, and each makes a backup first (`<file>.island-backup`):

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
