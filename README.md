# Startup Loading Bar

A loading bar for Windows startup. It ticks off your startup apps as they launch and says **Ready** the moment the last one is up, so you know when your PC has stopped thrashing and is actually usable. Themeable, with a small startup manager built in.

![The bar in the Synthwave theme, mid-startup](docs/images/bar.webp)

## Why

When I turn on my PC it takes a while, and I want to know when everything has opened and I can use it without it being sluggish. Windows has no single event that means "startup is finished", so I built one.

It has to be light, too: a tool that reports on startup shouldn't be a heavy startup program itself. That's why it's Tauri (a small Rust core on the WebView2 that Windows 11 already has) and not Electron, and why it drops itself to below-normal priority while the desktop comes up.

## What it does

- **Segmented bar.** One segment per startup app, with its icon and name. A glowing edge sweeps across as apps launch. The overlay is frameless, always on top, click-through and stays out of the taskbar.
- **A "Ready" moment.** When the last expected app has launched, the bar plays a completion animation and leaves a small "Ready (took Ns)" confirmation that disappears after a few seconds (you choose how long).
- **Only real apps.** OS plumbing under the Windows folder and console-style helpers are filtered out, and uninstalled programs don't show up as ghosts: the list is rebuilt from what's actually on disk at every boot.
- **Themes.** Glass, Minimal and Synthwave, each with editable colors, corner radius, blur, edge intensity and more, saved per theme. Three sweep feels (Snappy, Balanced, Smooth) and a live preview in the settings.
- **Placement.** Top or bottom of the screen with an offset, clear of the taskbar or using the full monitor edge, and three ways to shrink segment names once the bar reaches its width cap (two-thirds of the monitor).
- **Startup manager.** Lists what starts with Windows: its icon, how many seconds after boot it appeared, and a Low / Med / High impact bar. Each row has a switch for starting with Windows and a separate eye for showing it on the bar, plus rename and sorting by name, time or impact.
- **Protected apps.** Anti-cheat components such as Riot Vanguard are locked by default, because turning them off can stop games launching. You can only switch them after ticking a warned checkbox under Advanced.
- **Lives in the tray.** After the bar finishes it stays as a tray icon with a Control Center window. A first-run dialog asks what to do after each boot and what the close button does.

![The Startup Manager, sorted by impact (sample apps and timings)](docs/images/startup-manager.webp)

## How it works

```
detector -> expected apps
    |
    v
monitor (process launches) -> app-launched / ready events
    |
    v
theme engine (CSS custom properties) -> segmented bar
```

- **Detector** (Rust). Lists the expected startup apps from the Run keys, the Startup folders and logon scheduled tasks, then filters them and checks each one on disk.
- **Monitor** (Rust). Watches for those processes to appear and sends each launch to the front end, which ticks off the segment.
- **"Done" comes from boot history, not a timer.** Every boot is recorded, and an app counts as *confirmed* if it launched last time or in at least 2 of the last 5 boots. The bar finishes the instant every confirmed app is up. A newly installed app still shows on the bar but doesn't hold up the finish. On a first boot, or if a confirmed app never starts, a quiet-period fallback and a final backstop end it, so the bar always goes away.
- **Impact.** While it watches, the monitor also samples each app's start time, CPU time and disk activity. The startup manager shows those as time and a relative impact: an approximation, not a precise measurement.
- **Themes are data.** The overlay applies a theme's parameters as CSS custom properties, so a new theme is a manifest rather than new rendering code. The front end is plain TypeScript, with a demo mode (`?demo=1`) that plays a simulated startup.

![Appearance: theme picker, live preview and per-theme controls](docs/images/appearance.webp)

## Build and install

Windows 11 only. There is no packaged download yet, so you build it from source. You need [Node.js](https://nodejs.org/) and the [Rust toolchain](https://rustup.rs/) (see Tauri's [prerequisites](https://v2.tauri.app/start/prerequisites/)).

```sh
npm install
npm run tauri dev     # run it in development
npm run tauri build   # build the release app and installer
```

Then open the Control Center (tray icon) and, under **Behavior**, turn on **Start with Windows**. For the bar to catch your whole startup, click **Enable early launch**: it registers a logon task so the bar starts with your session (Windows asks for permission once). Without it, Windows delays the app until after your other startup programs, and the Control Center tells you it's running late.

To see the overlay without rebooting, run `scripts/show-overlay.cmd` after a debug build (`npm run tauri build -- --debug`).

## Tests

```sh
npm test                          # front end (Vitest)
cd src-tauri && cargo test        # Rust core
```

## Limits

- It currently targets one monitor (the primary).
- Appearing first isn't guaranteed. Services and the shell load before any user app, so the bar can only aim for the front of the queue.
- The "done" thresholds were tuned on my own machine, and the first boot after installing is less precise until it has some history.
- Impact figures are relative and approximate.

## Project layout

| Path | What's there |
| --- | --- |
| `src-tauri/src/` | Rust core: `detector`, `monitor`, `history`, `launch` (autostart and early launch), `startup_manager`, `config`, `icons` |
| `src/engine/`, `src/themes/` | The bar renderer and the theme manifests |
| `src/control/` | The Control Center (settings, startup manager, onboarding) |
| `src/demo/` | The simulated startup used by previews and `?demo=1` |
| `docs/superpowers/` | Design specs and implementation plans, phase by phase |
