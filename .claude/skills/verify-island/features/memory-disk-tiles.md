# Memory and disk tiles

The Info tab shows three tiles with live numbers: CPU use, memory use and free space on the startup disk. They update every 1.5 s while the panel is open (disk and battery every 30 s). Each tile opens a detail list. CPU shows the busiest apps. MEM shows what is using memory, grouped by app with a process count, plus swap. SSD free shows the storage list, which has its own file (`storage-list.md`).

## Sub-features

- `tiles-values` shows `CPU › N%`, `MEM › N%` and `SSD free › NG` from `island-stats`, and `…` before the first reading.
- `tiles-battery` shows the battery level with `charging` or `plugged in` next to the date.
- `mem-list` shows `X of Y GB in use · Z GB swapped to disk` and apps with bars, refreshed every 3 s while shown.
- `mem-quit` puts a two-press `Quit` on apps with exactly one process (`quit_app {pid}`).
- `cpu-list` shows the busiest apps with CPU % and memory, refreshed every 2 s, with a two-press Quit.
- `tiles-back` returns from each list.

## How to get to it (user POV)

- Open the panel. The Info tab shows the tiles. Click a tile to open its list.

## Driving it with island.sh

Preconditions:

- The bridge is up, and `scripts/island.sh ab eval '__island.emit("island-expanded", true)'` has opened the panel.

- **Before stats.** Run `scripts/island.sh ab snapshot -i`. The tiles read `CPU › …`, `MEM › …` and `SSD free › …`.
- **Live values.** Run `scripts/island.sh ab eval '__island.emit("island-stats", {cpu:23, mem:61, disk_free_gb:412.4, battery_pct:80, battery_state:"battery"})'`. The snapshot shows `CPU › 23%`, `MEM › 61%`, `SSD free › 412G`, and the header shows `80%`. Save `scripts/island.sh web-shot info-1-open`.
- **Memory list.** Run `scripts/island.sh ab find role button click --name "MEM › 61%"` and wait about 3.3 s. `__island.callsOf("top_memory").length` is 2 or more, the header reads `17.6 of 36 GB in use · 0.4 GB swapped to disk`, and the rows read `Browser Helper · 14 processes | 5.1 GB`, `Sample App | 2.8 GB | Quit`, and so on. Save `web-shot memory-1-list`.
- **Two-press Quit.** Click `Quit Sample App` once. The header reads `Press Quit again to quit Sample App` and `callsOf("quit_app")` is empty. Click it again within 4 s. `callsOf("quit_app")` is `[{"pid":41}]`. In the bridge this is only recorded. Never press it twice natively on a real app without Mitchell's OK.
- **Back.** Click `Back`. The tiles return.
- **Real values (native).** Run `scripts/island.sh native-hover`. `hover-1-open.png` shows real CPU, MEM and SSD numbers and the battery text.

## Gotchas

- Tile names include their live values, so the name changes every 1.5 s natively. Read it from the snapshot right before you click.
- Real stats are only measured while the panel is open. A closed native panel sends no `island-stats`.
- In the MEM list, an app with more than one process gets an invisible, inert Quit placeholder, not a button.
- The top MEM row's Quit is covered by its full-width bar when that app has one process. This is the same bug as in `storage-list.md` (SEV 3).
