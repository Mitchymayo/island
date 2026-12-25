# Storage list

Clicking the `SSD free` tile on the Info tab shows which folders use the most disk: the home folder's folders (hidden ones too), Library's Caches, Application Support and Developer folders, and Applications. Each row has a size bar and a Show button that reveals the folder in Finder. While folders are still being measured, the header reads `measuring N of M…`. Rescan measures again. A row for "System and everything else" appears once the scan is done.

## Sub-features

- `storage-open` opens the list from the `SSD free › NG` tile, and the panel grows to fit it.
- `storage-progress` shows `X free of Y · measuring N of M…` and asks again every second until the scan is done.
- `storage-rows` lists up to 14 folders, largest first, with bars scaled to the largest.
- `storage-other` adds a `System and everything else` row only after the scan finishes.
- `storage-show` reveals a folder in Finder (`storage_reveal`). Only paths from the last scan are allowed.
- `storage-rescan` starts a fresh scan (`storage_use {rescan:true}`).
- `storage-back` returns to the tiles.

## How to get to it (user POV)

- Open the panel, Info tab, click `SSD free ›`.

## Driving it with island.sh

Preconditions:

- The bridge is up and the panel is open: `scripts/island.sh ab eval '__island.emit("island-expanded", true); __island.emit("island-stats", {cpu:23, mem:61, disk_free_gb:412.4, battery_pct:80, battery_state:"battery"})'`.
- The shim's `storage_use` returns a finished scan of 6 folders. For the progress state, start from a fresh `web-open bridge` and run `scripts/island.sh ab eval '__island.set("storage_use", {total_gb:994, free_gb:599, other_gb:null, done:2, todo:48, folders:[{name:"~/Developer", path:"/Users/verify/Developer", gb:142.3}]})'` **before the first click on the tile**. The Info tab keeps the last scan it got, so once it has a finished scan it stops asking.

- **Open the list.** Run `scripts/island.sh ab find role button click --name "SSD free › 412G"`. `__island.callsOf("storage_use")` is `[{"rescan":false}]`. `callsOf("set_panel_extra")` ends with a non-zero `px`. The rows read `~/Developer | 142 GB | Show`, `~/Movies | 58.6 GB | Show`, and so on, ending with `System and everything else | 61.0 GB`. Save `scripts/island.sh web-shot storage-1-list`.
- **Progress (optional).** With the progress override set before the first open, open the tile and wait about 2 s. The header reads `599 GB free of 994 GB · measuring 2 of 48…`, there is no `Measure again` button, there is no `System and everything else` row, and `callsOf("storage_use").length` goes up by one each second.
- **Show in Finder.** Click a row's Show: `scripts/island.sh ab find role button click --name "Show ~/Movies in Finder"`. `callsOf("storage_reveal")` is `[{"path":"/Users/verify/Movies"}]`.
- **Show on the largest row: currently FAILS.** `scripts/island.sh ab find role button click --name "Show ~/Developer in Finder"` returns `Element … is covered by <span.absolute.inset-y-0 …>`, and `storage_reveal` is not called. Hit-test every row: `scripts/island.sh ab eval 'JSON.stringify([...document.querySelectorAll(".island li button")].map(b=>{const r=b.getBoundingClientRect(),h=document.elementFromPoint(r.x+r.width/2,r.y+r.height/2);return [b.getAttribute("aria-label"),b.contains(h)?"clickable":"covered"]}))'`.
- **Rescan.** Run `scripts/island.sh ab find role button click --name "Measure again"` and wait about 1.3 s. `callsOf("storage_use")` ends with `{"rescan":true}`.
- **Back.** Click `Back`. The three tiles return.
- **Real scan and Finder (native).** Hover the notch open (`native-hover` leaves it closed, so do it by hand or with `agent-desktop mouse-move --headed --xy <notch>`), then `agent-desktop mouse-click --headed` on the tile. The tile is not in the accessibility tree, so you need coordinates from a `native-shot`. Finder opening is the side effect. Not yet scripted.

## Gotchas

- **Known bug (SEV 3).** On the largest row, the size bar is scaled to 100%. It is a positioned `span` with no `pointer-events: none`, and it sits above the Show pill, which is not positioned. So the pill cannot be clicked on the biggest folder, which is the one a user most wants. Any row whose bar is wide enough to reach its pill has the same problem. The MEM list has the same layout: its top app's `Quit` is covered when that app has only one process. This is a failure. Do not click it by keyboard or `eval` to make the journey pass.
- The tile name includes the live free space (`SSD free › 412G`). Take it from the snapshot.
- The list header uses `storage_use`'s `free_gb`, and the tile uses `island-stats`' `disk_free_gb`. They can differ in the bridge because they are separate mocks.
- A real scan runs `du` over the whole home folder at `nice 15`. The first open can take minutes, and a finished scan is reused for 10 minutes.
- The real `storage_reveal` rejects any path that is not in the last scan. The shim does the same.
