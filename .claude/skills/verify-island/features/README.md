# Island verification map

This directory is the maintained source for verifying what an Island user sees and does. Read the index, then use the matching feature file as the recipe. Every command is literal and runs from the skill folder (`.claude/skills/verify-island/`).

## Baseline preconditions

- `scripts/island.sh doctor` shows exactly one Island pid, Accessibility and Screen Recording `granted`, and an installed build at or after the commit under test. If the build is older, say so in the report.
- `export RUN_ID=<name>` before a run, so all evidence lands in `~/.verify-island/runs/$RUN_ID/`.
- Bridge recipes: `scripts/island.sh web-up` then `scripts/island.sh web-open bridge`. The panel starts closed.
- Native recipes drive the Island that is already running. Never start a second Island next to it. Restarting it wipes the Clip history and timers, so ask Mitchell first.

## Driving conventions

- Bridge actions go through `scripts/island.sh ab …`, a muted headless agent-browser session named `verify-island`.
- Prefer accessible names (`find role button click --name "…"`) and the `data-*` state attributes listed in `SKILL.md` over coordinates.
- Tile names carry live values (`SSD free › 412G`). Read the exact name from `ab snapshot -i` before clicking.
- Replay Rust events with `__island.emit(name, payload)`, using the payload shapes from `src-tauri/src` that each feature file gives.
- Native pointer moves only through `scripts/island.sh native-hover` or `agent-desktop mouse-move --headed`. Always put the pointer back.

## Proof and skip reporting

- Capture the action and the result (a before shot and an after shot), not only the final screen.
- A click's side effect is the command call: save `__island.callsOf("<cmd>")` output with the screenshots.
- Label every artifact `native` or `bridge`. A bridge proof never counts as a native proof of the same entry point.
- The Force Touch deep press has no native driver. Report it as `synthetic (bridge)` and leave the native check to Mitchell.
- Report an entry point you could not reach with the command you tried and the precondition that was missing. Do not count it as verified through a different path.

## Feature entry contract

Each feature file starts with an H1 title and one paragraph on the behavior a user sees, then four H2 sections in this order: `Sub-features`, `How to get to it (user POV)`, `Driving it with island.sh`, `Gotchas`. The driving section starts with `Preconditions:` and pairs each user action with an exact command and the result you should see.

## Features

- [Hover opens the panel](./hover-open.md) covers rest-on-notch, click-on-notch and the keyboard shortcut opening the panel, and closing when the pointer leaves. Proven native.
- [Deep press holds the panel](./deep-press-hold.md) covers holding the panel open with Force Touch and letting go by deep press, Escape or a click outside.
- [Storage list](./storage-list.md) covers the `SSD free` tile, the folder list with its scan progress, Rescan, and Show in Finder.
- [Memory and disk tiles](./memory-disk-tiles.md) covers the CPU, MEM and SSD tiles with live values and the MEM breakdown list.
- [Download line](./download-line.md) covers the thin progress line under the closed notch while a browser downloads.
