# Hover opens the panel

Resting the pointer on the notch, or clicking it, grows the glass panel out of the notch. It closes again about 300 ms after the pointer leaves the panel. Until it opens, the window ignores clicks, so whatever is under the notch stays usable.

## Sub-features

- `hover-rest` opens the panel once the pointer rests on the notch (about 140 ms at rest, 400 ms at most).
- `hover-pass` keeps the panel closed when the pointer only passes across the menu bar.
- `hover-click` opens the panel at once when the notch is clicked.
- `hover-close` closes the panel 300 ms after the pointer leaves it (20 pt margin), and reopens it at once if the pointer comes back within 280 ms.
- `hover-shortcut` opens the panel with Control-Option-Space and keeps it open for the keyboard. Pressing it again, or Escape, lets it close.
- `hover-clickthrough` lets clicks under the closed notch reach the app beneath.

## How to get to it (user POV)

- Move the pointer to the notch and rest it there.
- Click the notch.
- Press Control-Option-Space anywhere.

## Driving it with island.sh

Preconditions:

- `scripts/island.sh doctor` shows one running Island and Screen Recording `granted`.
- Nothing is pinning the panel open: no tour, no focused text field, no deep-press hold.

- **Rest on notch (native).** Run `scripts/island.sh native-hover`. You get `hover-0-closed.png` (no panel, only the menu bar and any under-notch mark), then `hover-1-open.png` (the glass panel with the `Info Dev Clip Music Shelf More` tabs, the clock, and the CPU, MEM and SSD free tiles with live numbers), then `hover-2-closed-again.png` (panel gone). The command prints `pointer restored to x,y`. `hover-move.json` shows `"delivery":"delivered_verified"` at the notch point.
- **Passing across (native).** Run `agent-desktop mouse-move --headed --xy 300,6`, then `agent-desktop mouse-move --headed --xy 1200,6` straight after, then `scripts/island.sh native-shot hover-pass`. No panel shows in the shot. Put the pointer back afterwards.
- **Shortcut (native).** Not scripted. `agent-desktop press ctrl+alt+space` sends a key to the focused app, and Island's global hotkey may or may not see it. If you try, capture `native-shot` before and after, and press it again to release. Report the result either way.
- **Panel reacts to open and close (bridge).** Run `scripts/island.sh ab eval '__island.emit("island-expanded", true)'`. Then `ab eval 'document.querySelector(".island").dataset.open'` returns `"true"` and `ab snapshot -i` lists the `Info` radio and the three tile buttons. Emit `false`: `data-open` is `"false"` and the panel is `inert`.
- **Proof.** The three `hover-*.png` files together show closed, open with live stats, and closed again.

## Gotchas

- A thin white bar under the closed notch in `hover-0-closed.png` is usually the attention mark (about 55 pt wide: a Claude Code session is waiting), not a download line (about 111 pt). Neither one counts as "open".
- The 1.2 s wait in `native-hover` covers the dwell plus the spring. If you shoot sooner, you can catch the glass halfway open.
- Native shots include Mitchell's screen behind the notch. Keep them local.
- If two Islands run, both panels open and the shot shows doubled glass. Run `doctor` first.
- The bridge cannot test the dwell, the pass-through or the click-through. Those live in `lib.rs`'s hover thread. Only the native harness proves them.
- With Reduce Motion on, the glass jumps instead of growing. That is expected.
