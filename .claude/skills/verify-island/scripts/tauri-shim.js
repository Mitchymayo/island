// verify-island: a stand-in for the Tauri bridge, for driving the Island panel in a plain
// (muted, headless) browser. Loaded with `agent-browser --init-script` BEFORE the first
// navigation, so App.tsx sees `__TAURI_INTERNALS__` and takes its real Tauri code path:
// it listens for the real event names and calls the real command names.
//
// What it gives the agent, from `agent-browser eval`:
//   __island.emit(event, payload)   fire a Rust-side event (island-expanded, island-held,
//                                   island-download, island-stats, island-peek, ...)
//   __island.calls                  every command the page invoked: [{cmd, args, t}]
//   __island.callsOf(cmd)           the args of each call to one command
//   __island.set(cmd, value|fn)     override what a command returns (fn gets args)
//   __island.listeners()            event names the page subscribed to
//
// Nothing here touches the network or the Mac. Commands with side effects in the real
// app (quit_app, storage_reveal, stop_port, ...) are only recorded.
(() => {
  const callbacks = new Map();
  const listeners = new Map(); // event -> [callback id]
  const calls = [];
  let nextId = 1;

  const GB_FOLDERS = [
    ["~/Developer", "/Users/verify/Developer", 142.3],
    ["~/Movies", "/Users/verify/Movies", 58.6],
    ["Applications", "/Applications", 41.2],
    ["Library/Application Support", "/Users/verify/Library/Application Support", 33.9],
    ["~/.ollama", "/Users/verify/.ollama", 24.1],
    ["Library/Caches", "/Users/verify/Library/Caches", 18.7],
  ].map(([name, path, gb]) => ({ name, path, gb }));

  const returns = {
    layout: { notch_w: 190, notch_h: 32, peek_w: 300, wing: 64 },
    is_expanded: false,
    tour_demo: false,
    timer_remaining: null,
    next_event: { access: "ok", title: "Verify planning call", start: Date.now() / 1000 + 2400, has_link: true },
    top_apps: [{ pid: 21, name: "Sample App", cpu: 84.2, mem_mb: 1220 }, { pid: 22, name: "Browser Helper", cpu: 31.5, mem_mb: 640 }],
    top_memory: {
      used_gb: 17.6, total_gb: 36, swap_gb: 0.4,
      apps: [["Browser Helper", 5210, 14], ["Sample App", 2840, 1], ["Code Helper", 1930, 9], ["WindowServer", 880, 1]]
        .map(([name, mem_mb, count], i) => ({ pid: 40 + i, name, mem_mb, count })),
    },
    storage_use: { total_gb: 994, free_gb: 599, other_gb: 61, done: GB_FOLDERS.length, todo: GB_FOLDERS.length, folders: GB_FOLDERS },
    // Mirrors storage.rs: only a path from the last scan may be revealed.
    storage_reveal: (args) => {
      if (!GB_FOLDERS.some((f) => f.path === args.path)) throw "That folder is no longer in the list.";
      return null;
    },
    projects: [], claude_sessions: [], claude_usage: null, ports: { lights: [], ports: [] }, git_state: null,
    media_state: null, cards: [], agent_edits: {}, day_events: [], batteries: [], lyrics: [], notes_read: "", convert_targets: ["pdf"],
    // Commands of the Swift part, by name. __island.set("native", fn) replaces them.
    native: (a) => ({ "clip.list": [], "sound.apps": [], "sound.mac": { level: 0.5, muted: false, device: "Speakers" }, "mic.state": { muted: false, secs: 65 } })[a.name] ?? null, audio_outputs: [], shelf_list: [], keep_awake_on: false,
    switches: { login: false, shell_ping: false, usage: false, song: false, answers: false },
  };

  function run(id, data) {
    const cb = callbacks.get(id);
    if (cb) cb(data);
  }

  async function invoke(cmd, args = {}) {
    if (cmd === "plugin:event|listen") {
      if (!listeners.has(args.event)) listeners.set(args.event, []);
      listeners.get(args.event).push(args.handler);
      return args.handler;
    }
    if (cmd === "plugin:event|unlisten") {
      const ids = listeners.get(args.event) || [];
      const i = ids.indexOf(args.eventId);
      if (i >= 0) ids.splice(i, 1);
      return null;
    }
    calls.push({ cmd, args: JSON.parse(JSON.stringify(args ?? {})), t: Date.now() });
    const r = returns[cmd];
    return typeof r === "function" ? r(args) : r ?? null;
  }

  window.__TAURI_INTERNALS__ = {
    invoke,
    transformCallback(cb, once = false) {
      const id = nextId++;
      callbacks.set(id, (data) => { if (once) callbacks.delete(id); return cb && cb(data); });
      return id;
    },
    unregisterCallback: (id) => callbacks.delete(id),
    runCallback: run,
    callbacks,
    convertFileSrc: (p) => p,
    metadata: { currentWindow: { label: "main" }, currentWebview: { windowLabel: "main", label: "main" } },
  };
  window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener: (_event, id) => callbacks.delete(id) };

  window.__island = {
    calls,
    callsOf: (cmd) => calls.filter((c) => c.cmd === cmd).map((c) => c.args),
    set: (cmd, value) => { returns[cmd] = value; },
    listeners: () => [...listeners.keys()],
    emit(event, payload) {
      const ids = listeners.get(event) || [];
      for (const id of [...ids]) run(id, { event, id, payload });
      return ids.length;
    },
  };

  // The real window is transparent over a dark menu bar; white text on a white page would
  // be unreadable in a screenshot. Harness styling only.
  try { localStorage.setItem("island.tour", "1"); } catch {}
  document.addEventListener("DOMContentLoaded", () => {
    document.documentElement.style.background = "#2b2b2b";
  });
})();
