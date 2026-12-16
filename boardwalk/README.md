# Boardwalk

Little workers who live on your Dock, one for each Claude Code session, up to 8, each in his own colour. They
stroll while their session is idle, sit down at their desks and type while it works, and wave when it is waiting
for you.

- **Light.** About 400 KB on disk, 12 MB of memory for one worker and 25 MB for eight, under 1% of one processor core.
- **Out of the way.** Clicks go straight through them, and they hide behind full-screen apps.
- **No permissions, no network.** They read only the status, process number and the number at the end of the name in
  `~/.claude/sessions`, never your prompts, replies or code.

## Build and run

Needs a Mac with macOS 14 or later, and [Rust](https://rustup.rs).

```
./build.sh
open build/Boardwalk.app
```

The walking figure in the menu bar has Pause, Open at login and Quit.

## Use it inside another app

It is also a Rust library with one call, for the main thread: `boardwalk::set(true)` shows the workers and
`boardwalk::set(false)` takes them away, memory included. Island's Agency tab uses it this way.

## Good to know

- With the Dock hidden or at the side, they walk along the bottom of the screen. When the Dock fills the screen,
  the desks stand on top of it.
- With Reduce Motion on, they stay still.
- It finds the Dock with a private macOS call, and Claude Code's session files are not documented. An update to
  either can break it. They then walk along the bottom of the screen, or simply never sit down.

Boardwalk works with Claude Code. It is not made or endorsed by Anthropic. MIT licence.
