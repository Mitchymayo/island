# Deep press holds the panel

On a Force Touch trackpad, pressing harder on the top strip of the open panel (the notch and the row of tabs) holds the panel open wherever the pointer goes. A short white mark under the notch widens with the pressure and stays lit while held. Another deep press, Escape, Control-Option-Space or a click outside the panel lets it go.

## Sub-features

- `hold-pressure` widens the mark under the notch with the pressure (`--press` 0 to 1) before the press lands.
- `hold-on` holds the panel open after a deep press in the top zone (the window's top 46 pt below the notch height), but not on a button, tab, field or the tour.
- `hold-off-press` lets the panel go on a second deep press.
- `hold-off-escape` lets it go when Escape is pressed.
- `hold-off-outside` lets it go when the user clicks anywhere outside the panel (Rust, `lib.rs`).
- `hold-off-shortcut` lets it go when Control-Option-Space is pressed.

## How to get to it (user POV)

- Open the panel, then press firmly on the tab row or the notch area until it clicks a second time.
- Release: deep press again, press Escape, press Control-Option-Space, or click outside the panel.

## Driving it with island.sh

Preconditions:

- The bridge is up: `scripts/island.sh web-up` and `scripts/island.sh web-open bridge`.
- The panel is open: `scripts/island.sh ab eval '__island.emit("island-expanded", true)'`.

- **Pressure mark (bridge, synthetic).** Dispatch a force change in the top zone. Run `scripts/island.sh ab eval '(()=>{const el=document.querySelector(".island"),r=el.getBoundingClientRect(),t=document.elementFromPoint(r.x+30,40),e=new MouseEvent("webkitmouseforcechanged",{bubbles:true,clientX:r.x+30,clientY:40});Object.defineProperty(e,"webkitForce",{value:1.6});t.dispatchEvent(e);return el.style.getPropertyValue("--press")})()'`. Returns `0.6…`.
- **Deep press sends set_held (bridge, synthetic).** Run the same with type `webkitmouseforcedown` and force `2`, then `scripts/island.sh ab eval 'JSON.stringify(__island.callsOf("set_held"))'`. Ends with `{"on":true}`.
- **Panel shows held (bridge).** Replay Rust's answer: `scripts/island.sh ab eval '__island.emit("island-held", true)'`. Then `.island` has `data-held="true"`, a status `Panel held open` is in the snapshot, and `.hold-mark` opacity is `0.9`. Save `scripts/island.sh web-shot held-1-on`.
- **Not on a tab (bridge, synthetic).** Dispatch `webkitmouseforcedown` on `.island [role=radio]`. `__island.callsOf("set_held").length` does not change.
- **Escape releases (bridge).** Run `scripts/island.sh ab press Escape`. `callsOf("set_held")` ends with `{"on":false}` (and `set_pinned` `{"on":false}`). Emit `island-held` `false`: `data-held="false"` and the status is gone. Save `web-shot held-2-released`.
- **Real deep press (native).** No tool can make trackpad pressure. Ask Mitchell to deep-press the tab row, then run `scripts/island.sh native-shot held-native` while the pointer is away from the panel. The panel should still be open.
- **Click outside releases (native).** With the panel held, run `agent-desktop mouse-click --headed --xy 200,500` (a spot on the desktop, outside the panel), then `native-shot`. The panel closes. This is a real click on whatever sits there, so pick an empty spot and ask first.

## Gotchas

- Chrome never fires `webkitmouseforce*` events. Every bridge press is a synthetic event with a patched `webkitForce`. Report it as synthetic.
- `ab eval` shares one global scope: wrap the code in `(()=>{…})()`, or a second `const t` throws `Identifier 't' has already been declared`.
- The page only asks to hold (`set_held`). Rust owns the held state and echoes it back as `island-held`. In the bridge you must emit that echo yourself, or `data-held` never changes.
- A deep press with no Force Touch trackpad (an external mouse) does nothing. That is expected.
