# Download line

While Brave, Chrome or Safari downloads a file into `~/Downloads`, a thin line under the closed notch fills as the file arrives. A one-line `Downloading <name>` shows once the browser has named the file, and `Downloaded <name>` shows when it finishes. Island learns about downloads from the progress macOS publishes on the Downloads folder (`NSProgress` file subscription), so no browser extension is involved.

## Sub-features

- `dl-known` fills a line to the downloaded fraction (`scaleX(f)`) when the size is known.
- `dl-unknown` pulses the full line while the size is unknown (`fraction < 0`).
- `dl-peek-wins` hides the line while a one-line peek (`Downloading …` or `Downloaded …`) is showing.
- `dl-open-hides` hides the line while the panel is open.
- `dl-end` fades the line out when the download ends (`island-download` `null`).
- `dl-window` keeps the window on screen while a download runs, even with the panel closed (Rust).

## How to get to it (user POV)

- Download a file in Brave, Chrome or Safari into `~/Downloads`, with Island's panel closed.

## Driving it with island.sh

Preconditions:

- The bridge is up with the panel closed (the state right after `web-open bridge`).
- Payload shape (from `downloads.rs`): `{name: string, fraction: number (0..1, or -1 unknown), count: number}`, or `null` when nothing is downloading.

- **Known progress.** Run `scripts/island.sh ab eval '__island.emit("island-download", {name:"big-file.dmg", fraction:0.4, count:1})'` and wait 0.8 s. Then run `ab eval 'const d=document.querySelector(".download"); JSON.stringify({show:d.dataset.show, known:d.dataset.known, inner:d.firstElementChild.style.transform, opacity:getComputedStyle(d).opacity})'`. It returns `show "true"`, `known "true"`, `scaleX(0.4)`, opacity `1`. Save `scripts/island.sh web-shot download-1-running`: a 114 px line under the notch, 40% white.
- **Unknown size.** Emit the same with `fraction:-1`. `data-known` is `"false"`.
- **Peek wins.** Run `scripts/island.sh ab eval '__island.emit("island-peek", ["Downloading big-file.dmg", null])'`. `.download` `data-show` is `"false"` and `.peek` reads `Downloading big-file.dmg`. Emit `island-peek` `null` to clear it.
- **Open hides it.** Emit `island-expanded` `true`. `data-show` is `"false"`. Emit `false` again.
- **End.** Emit `island-download` `null` and wait 0.8 s. `data-show` is `"false"` and the computed opacity is `0`. Save `web-shot download-2-ended`.
- **Real download (native, not yet run).** This needs a real browser download into `~/Downloads`, which goes over the network. Ask Mitchell first. A local alternative is `python3 -m http.server` on 127.0.0.1 serving a large file, with Brave downloading it. Then run `scripts/island.sh native-shot dl-native` during the download. The line sits about 2 pt under the notch, about 111 pt wide.

## Gotchas

- The attention mark sits in the same place and is about half as wide (about 55 pt). It means a Claude session is waiting, not a download.
- Rust only emits a new `island-download` when the fraction moves by 0.5% or more, so a stalled download sends nothing.
- A download into any folder other than `~/Downloads` is invisible to Island.
- Chrome and Brave call the file `Unconfirmed …` until it is accepted. Island shows no name (and no peek) until then, but the line still shows.
