---
name: verify-island
description: Drive and prove Island, Mitchell's macOS notch app (Tauri 2, Rust core in src-tauri/, React panel in src/), the way a user does. The real notch window is driven with agent-desktop plus screencapture. The panel is driven in a muted headless browser with a Tauri bridge shim that fires the real events (island-held, island-download, island-stats...) and records the real commands (set_held, storage_use, storage_reveal...). Use it to confirm an Island change works, to screenshot the panel, or to check hover-open, deep-press hold, the storage list, the download line, or the memory and disk tiles.
---

# verify-island

Island is a non-activating, click-through window at level 25 over the notch. It has no Dock icon, no menu and no window in `list-windows`. A user touches it in three ways: they rest or click the pointer on the notch, they press Control-Option-Space, or they deep-press (Force Touch). Everything else happens inside a WKWebView panel. So there are two harnesses:

| Harness | Proves | Cannot prove |
|---|---|---|
| **Native**: the running Island, driven by `agent-desktop --headed` pointer moves and checked with `screencapture` | Hover-open and close, real stats, the real glass, placement over the notch | Anything that needs a DOM handle. A deep press: no tool can make Force Touch pressure. |
| **Bridge**: `src/` on Vite, in a muted headless `agent-browser`, with `scripts/tauri-shim.js` loaded first | Panel UI states and which commands, with which args, a click sends. Events from Rust are replayed with their real names and payloads. | Rust behaviour (hover timing, click-outside release, `du` scans, Finder reveal). The shim only records those calls. |

The bridge works because `App.tsx` checks `"__TAURI_INTERNALS__" in window` once, at module load. The shim defines it before the first navigation, so the page takes its real Tauri code path: it subscribes to `island-*` events and invokes real command names. The app's own `?demo` page and the plain page (no shim) use built-in sample data with no events. Use them for layout checks only.

Everything runs through one helper: `scripts/island.sh` (run it with no arguments for usage). Paths below are relative to this skill folder.

## Launch

**Bridge (default, no effect on Mitchell's running Island):**

```sh
export RUN_ID=$(date +%Y%m%d-%H%M%S)   # names the evidence folder
scripts/island.sh web-up               # Vite on 127.0.0.1:1431 (not 1420: that is `tauri dev`'s port)
scripts/island.sh web-open bridge      # fresh muted headless session "verify-island" with the shim
```

The page is ready when `web-open` prints `opened bridge in session verify-island`. It waits for `.island`, and `scripts/island.sh ab eval '__island.listeners()'` lists `island-expanded … island-held … island-download`. The panel starts **closed**, just like the real one. Open it with `scripts/island.sh ab eval '__island.emit("island-expanded", true)'`.

**Native: use the Island that is already running.** It is the release bundle `src-tauri/target/release/bundle/macos/Island.app`, started at login by `~/Library/LaunchAgents/com.mitchell.island-rs.plist` (written by More › Settings › Start at login). `doctor` shows its pid. Do not start a second copy next to it. Two Islands both sit over the notch, both open on hover and both claim Control-Option-Space.

**Native with a fresh build (unverified, read first):** `npm run tauri build` overwrites the binary the running Island was started from. The running process keeps the old code until it restarts. `scripts/island.sh restart-installed` quits it gracefully through `agent-desktop close-app Island` (an Apple Event, never a kill by name) and reopens the bundle with `open`. **A restart wipes Island's in-memory state:** the Clip history (the last 30 copies), a running timer, keep-awake and a held panel. Ask Mitchell before you restart. For `npm run tauri dev` (debug build, Vite on 1420), quit the installed one first with `agent-desktop close-app Island`, and confirm with `doctor` that no pid is left. Then run `npm run tauri dev` from the repo, and reopen the bundle with `open` when you are done. Neither path has been run by this skill yet.

Testing env vars the app reads (they apply only to an instance you start yourself): `ISLAND_FORCE_OPEN=1` holds the panel open without the pointer. `ISLAND_TOUR=1` plays the walkthrough. `ISLAND_GLASS=clear` and `ISLAND_TINT=0..1` change the glass.

## Doctor

```sh
scripts/island.sh doctor
```

This is read-only. It reports repo HEAD, the installed build time, running Island pid(s) by bundle id `com.mitchell.island-rs` (warns if there are 2 or more), the launchd job, agent-desktop Accessibility and Screen Recording, the harness Vite pid and port owner, and the evidence root. Worth driving natively means: one Island pid, both permissions `granted`, and a build time after the commit you want to verify. If the build is older than HEAD, the native proof covers old code. Say so, or rebuild and restart with Mitchell's OK.

## Drive

Bridge: `scripts/island.sh ab <agent-browser args>`. This is `agent-browser --session verify-island`, always muted, with no outbound version check. Useful handles, all real:

- Accessible names: tab buttons `Home` `Dev` `Music` `Clip` `Shelf` (`Shelf, items: N`), then `Search` `Customize` `Settings`. Dev holds `Claude` `Agency` `Ports` `Git`. Tiles have titles such as `Show what is using memory`. While editing: `Remove <name>`, `Add <name>`, `Undo the last change`, `Put Home and the tabs back as they came`, `Done`. Settings is its own window (`?settings=<page>`). The status `Panel held open` appears while held.
- Click: `scripts/island.sh ab find role button click --name "SSD free › 412G"` (the name includes the live value; read it from `ab snapshot -i` first).
- DOM state: `.island[data-open]`, `.island[data-held]`, `.download[data-show][data-known]` with child `style.transform = scaleX(f)`, `.peek[data-show]`, `.attention[data-show]`, `.hold-mark`.
- Shim API (`ab eval`): `__island.emit(event, payload)`, `__island.callsOf("storage_use")`, `__island.calls`, `__island.set(cmd, valueOrFn)`, `__island.listeners()`. Each `ab eval` shares one global scope: wrap code in `(()=>{ … })()` if it declares `const`.

Native: `scripts/island.sh native-hover` does the whole hover journey. It moves the real pointer below the panel, shoots the notch, moves onto the notch (`mouse-move --headed`), waits 1.2 s, shoots, moves away, shoots, and puts the pointer back. `scripts/island.sh native-shot <name>` captures the 520×330 pt notch area at any time. Physical pointer moves are allowed here only because Mitchell's brief for this skill asked for hover to be driven. Keep them to these short, restored moves. Never type or click into his other apps.

## Evidence

Everything goes to `~/.verify-island/runs/$RUN_ID/` (override with `ISLAND_EVIDENCE`). `web-shot <name>` writes `<name>.png` and `<name>.aria.txt`. `native-shot` writes `<name>.png`. Save the output of `__island.callsOf(...)` next to them when a command call is the side effect.

Proof standards:

- Capture the action and the result: a before shot, the action, an after shot. Do not capture only the final screen.
- A click's side effect is the command it sent, with its args (`__island.callsOf`). Rust's reaction is native-only. Say which half you proved.
- Bridge proofs replay Rust events. They prove the panel reacts correctly to `island-held` or `island-download`, not that Rust emits them. Label them `bridge`, never `native`.
- The deep press has no native driver. The bridge dispatches a synthetic `webkitmouseforcedown`. Report it as synthetic.
- Native screenshots show whatever is behind the notch (Mitchell's browser tabs). They stay on this Mac. Never upload or share them.

## Cleanup

```sh
scripts/island.sh down
```

This closes the `verify-island` browser session and stops the Vite process (children first) from `~/.verify-island/state/vite.pid`. It never touches Island, other agent-browser sessions (for example `payday-verify`) or the evidence. If you ran `restart-installed` or stopped Island for a dev build, reopen it with `open src-tauri/target/release/bundle/macos/Island.app` and check `doctor` shows exactly one pid.

## Helpers

- `scripts/island.sh`: all the commands above. It is executable. Run it with no arguments for usage.
- `scripts/tauri-shim.js`: the bridge. Add a return value in its `returns` map when a feature calls a command it does not know yet (unknown commands return `null`).

## Feature map

`features/README.md` lists the mapped features and the rules for each recipe. Drive from those files. If the app changed, fix the map instead of working around it.
