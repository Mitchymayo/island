#!/bin/zsh
# verify-island helper. Run with no arguments for usage.
# Evidence goes to $ISLAND_EVIDENCE (default ~/.verify-island/runs/<RUN_ID>) and is never
# deleted by `down`. Only processes this script started (pid files) are ever stopped.
set -euo pipefail

REPO=/Users/mitchell/Developer/island-rs
SKILL=$REPO/.claude/skills/verify-island
STATE=$HOME/.verify-island/state
RUN_ID=${RUN_ID:-$(date +%Y%m%d-%H%M%S)}
EVID=${ISLAND_EVIDENCE:-$HOME/.verify-island/runs/$RUN_ID}
WEB_PORT=${ISLAND_WEB_PORT:-1431}          # not 1420: that one belongs to `npm run tauri dev`
AB_SESSION=${ISLAND_AB_SESSION:-verify-island}
BUNDLE=$REPO/src-tauri/target/release/bundle/macos/Island.app
BUNDLE_ID=com.mitchell.island-rs
# Headless browser: always muted, and no outbound version check (nothing leaves the Mac).
export AGENT_BROWSER_ARGS="--mute-audio"
export AGENT_BROWSER_NO_VERSION_CHECK=1
mkdir -p "$STATE"

say() { print -r -- "$*"; }

island_pids() {   # the installed/dev Island processes, by bundle id via agent-desktop (never by name)
  agent-desktop list-apps --app Island 2>/dev/null \
    | python3 -c 'import json,sys
d=json.load(sys.stdin)
for a in d.get("data",{}).get("apps",[]):
    if a.get("bundle_id")=="com.mitchell.island-rs": print(a["pid"])'
}

pointer() {       # current pointer in agent-desktop coordinates (top-left origin), "x,y"
  osascript -l JavaScript -e 'ObjC.import("AppKit");
    const p=$.NSEvent.mouseLocation; const h=$.NSScreen.screens.objectAtIndex(0).frame.size.height;
    Math.round(p.x)+","+Math.round(h-p.y)'
}

notch_xy() {      # a point on the notch of the main display, "x,y"
  agent-desktop list-displays | python3 -c 'import json,sys
d=[x for x in json.load(sys.stdin)["data"] if x.get("is_primary")][0]["bounds"]
print("%d,%d" % (d["x"]+d["width"]/2, d["y"]+6))'
}

notch_region() {  # screencapture -R rectangle around the notch: x,y,w,h (points)
  agent-desktop list-displays | python3 -c 'import json,sys
d=[x for x in json.load(sys.stdin)["data"] if x.get("is_primary")][0]["bounds"]
print("%d,%d,520,330" % (d["x"]+d["width"]/2-260, d["y"]))'
}

cmd_doctor() {
  say "repo HEAD:       $(git -C $REPO log -1 --format='%h %s')"
  say "installed build: $(stat -f '%Sm' $BUNDLE/Contents/MacOS/island-rs 2>/dev/null || echo 'missing')"
  local pids; pids=$(island_pids || true)
  if [[ -n $pids ]]; then
    for p in ${(f)pids}; do say "Island running:  pid $p  $(ps -o lstart= -p $p)  $(ps -o command= -p $p)"; done
    [[ $(print -r -- $pids | wc -l) -gt 1 ]] && say "WARN: more than one Island is running; they fight over the notch."
  else
    say "Island running:  no"
  fi
  local job; job=$(launchctl list | awk -v id="$BUNDLE_ID" 'index($3, id) {print $3}')
  [[ -n $job ]] && say "launchd job:     $job"
  [[ -f $HOME/Library/LaunchAgents/$BUNDLE_ID.plist ]] && say "login agent:     ~/Library/LaunchAgents/$BUNDLE_ID.plist (Start at login is on)"
  local perms; perms=$(agent-desktop permissions 2>/dev/null | python3 -c 'import json,sys
d=json.load(sys.stdin)["data"]; print("accessibility="+d["accessibility"]["state"], "screen_recording="+d["screen_recording"]["state"])' || echo unknown)
  say "agent-desktop:   $perms"
  if [[ -f $STATE/vite.pid ]] && kill -0 $(<$STATE/vite.pid) 2>/dev/null; then
    say "web harness:     vite pid $(<$STATE/vite.pid) on http://localhost:$WEB_PORT/"
  else
    say "web harness:     down"
  fi
  local owner; owner=$(lsof -nP -iTCP:$WEB_PORT -sTCP:LISTEN 2>/dev/null | awk 'NR==2{print $1" pid "$2}')
  [[ -n $owner ]] && say "port $WEB_PORT owner: $owner"
  say "evidence root:   ${ISLAND_EVIDENCE:-$HOME/.verify-island/runs}"
}

cmd_web_up() {
  if [[ -f $STATE/vite.pid ]] && kill -0 $(<$STATE/vite.pid) 2>/dev/null; then say "already up: http://localhost:$WEB_PORT/"; return; fi
  if lsof -nP -iTCP:$WEB_PORT -sTCP:LISTEN >/dev/null 2>&1; then say "port $WEB_PORT is taken by something we did not start; set ISLAND_WEB_PORT"; exit 1; fi
  ( cd $REPO && nohup npx vite --port $WEB_PORT --strictPort --host 127.0.0.1 >"$STATE/vite.log" 2>&1 & print $! >"$STATE/vite.pid" )
  for i in {1..60}; do
    if curl -fsS "http://127.0.0.1:$WEB_PORT/src/App.tsx" >/dev/null 2>&1; then say "web harness up: http://127.0.0.1:$WEB_PORT/ (pid $(<$STATE/vite.pid))"; return; fi
    sleep 0.5
  done
  say "vite did not come up; see $STATE/vite.log"; exit 1
}

# Opens the panel page in a fresh muted headless browser session.
#   mode "bridge" (default): with the Tauri shim, so real event and command names are used.
#   mode "demo":  the app's own ?demo page (drawn notch, sample data, no Tauri at all).
#   mode "plain": no shim, panel forced open on sample data.
cmd_web_open() {
  local mode=${1:-bridge} url="http://127.0.0.1:$WEB_PORT/"
  agent-browser --session $AB_SESSION close >/dev/null 2>&1 || true
  case $mode in
    bridge) agent-browser --session $AB_SESSION --init-script "$SKILL/scripts/tauri-shim.js" open "$url" ;;
    demo)   agent-browser --session $AB_SESSION open "${url}?demo" ;;
    plain)  agent-browser --session $AB_SESSION open "$url" ;;
    *) say "mode: bridge | demo | plain"; exit 1 ;;
  esac
  agent-browser --session $AB_SESSION set viewport 460 700 >/dev/null
  print -r -- $AB_SESSION >"$STATE/ab.session"
  agent-browser --session $AB_SESSION wait ".island" >/dev/null
  say "opened $mode in session $AB_SESSION"
}

cmd_ab() { agent-browser --session $AB_SESSION "$@"; }

cmd_web_shot() {  # web-shot <name>
  mkdir -p "$EVID"
  agent-browser --session $AB_SESSION screenshot "$EVID/$1.png" >/dev/null
  agent-browser --session $AB_SESSION snapshot >"$EVID/$1.aria.txt" 2>&1 || true
  say "$EVID/$1.png"
}

cmd_native_shot() {  # native-shot <name>: the notch area of the real screen
  mkdir -p "$EVID"
  screencapture -x -R "$(notch_region)" "$EVID/$1.png"
  say "$EVID/$1.png"
}

# Hover-open on the real running Island: physical pointer move (agent-desktop --headed),
# captures before/after, puts the pointer back where it was.
cmd_native_hover() {
  [[ -n $(island_pids) ]] || { say "Island is not running"; exit 1; }
  mkdir -p "$EVID"
  local back n nx ny; back=$(pointer); n=$(notch_xy); nx=${n%,*}; ny=${n#*,}
  agent-desktop mouse-move --headed --xy "$nx,$((ny + 420))" >/dev/null   # below the panel area
  sleep 0.8
  cmd_native_shot hover-0-closed
  agent-desktop mouse-move --headed --xy "$nx,$ny" >"$EVID/hover-move.json"
  sleep 1.2   # dwell (140-400 ms) + spring (~340 ms) + margin
  cmd_native_shot hover-1-open
  agent-desktop mouse-move --headed --xy "$((nx + 500)),400" >/dev/null   # leave the panel
  sleep 1.2   # close delay 300 ms + spring
  cmd_native_shot hover-2-closed-again
  agent-desktop mouse-move --headed --xy "$back" >/dev/null
  say "pointer restored to $back"
}

# Quit the installed Island gracefully (Apple Event), then start it again from its bundle.
cmd_restart_installed() {
  local before; before=$(island_pids || true)
  [[ -n $before ]] && agent-desktop close-app Island >/dev/null
  for i in {1..20}; do [[ -z $(island_pids || true) ]] && break; sleep 0.25; done
  [[ -n $(island_pids || true) ]] && { say "Island did not quit gracefully (pid $(island_pids)); stop here and ask Mitchell"; exit 1; }
  open "$BUNDLE"
  for i in {1..20}; do [[ -n $(island_pids || true) ]] && break; sleep 0.25; done
  say "Island restarted: was pid ${before:-none}, now pid $(island_pids)"
}

cmd_down() {
  agent-browser --session $AB_SESSION close >/dev/null 2>&1 || true
  if [[ -f $STATE/vite.pid ]]; then
    local p=$(<$STATE/vite.pid)
    # npx -> node vite: stop the children we started, then the parent.
    pkill -TERM -P $p 2>/dev/null || true; kill -TERM $p 2>/dev/null || true
    rm -f "$STATE/vite.pid"
  fi
  rm -f "$STATE/ab.session"
  say "harness down; evidence kept under ${ISLAND_EVIDENCE:-$HOME/.verify-island/runs}"
}

case ${1:-} in
  doctor) cmd_doctor ;;
  web-up) cmd_web_up ;;
  web-open) shift; cmd_web_open "$@" ;;
  ab) shift; cmd_ab "$@" ;;
  web-shot) cmd_web_shot "$2" ;;
  native-shot) cmd_native_shot "$2" ;;
  native-hover) cmd_native_hover ;;
  restart-installed) cmd_restart_installed ;;
  down) cmd_down ;;
  *) cat <<EOF
usage: island.sh <command>     (RUN_ID=... to name the evidence folder: $EVID)
  doctor              read-only health: running Island pids, build age, permissions, harness state
  web-up              start Vite on 127.0.0.1:$WEB_PORT (pid file in $STATE)
  web-open [mode]     fresh muted headless session: bridge (default, Tauri shim) | demo | plain
  ab <args...>        agent-browser in the harness session (eval, click, snapshot, ...)
  web-shot <name>     screenshot + ARIA snapshot of the harness page into the evidence folder
  native-shot <name>  screencapture of the real notch area into the evidence folder
  native-hover        hover-open proof on the running Island (moves the real pointer, restores it)
  restart-installed   graceful quit of the installed Island, then reopen its bundle
  down                stop what web-up/web-open started; never touches Island or evidence
EOF
  ;;
esac
