# Demo / Preview Loading Bar — Design

**Date:** 2026-06-24
**Status:** Designed, not started
**Author:** sagerobot + Claude
**Parent:** `2026-06-17-startup-loading-bar-overview.md`

---

## Goal

A button in the Control Center that shows the **real loading bar on the desktop**,
playing a simulated startup cycle in the currently-configured theme, then fading
away — so the user can see the look on demand without rebooting.

Because the overlay renders through `applyTheme(cfg.theme)` (Phase 2A), this demo
doubles as the on-demand **visual check for themes**: preview with Glass, switch
`theme` in config to `minimal`, preview again. It is a minimal, useful slice of
the Phase 2B "live preview" idea, pulled earlier.

## The core need

"I want a demo button I can click from the Control Center that shows me the loading
bar so I can see the look."

---

## Non-goals (this feature)

- Embedded in-window (scaled) live preview — Phase 2B.
- Theme picker UI / live re-render as params change — Phase 2B.
- Any change to the real boot/monitor flow, the tray, or the resident lifecycle.

---

## Architecture

Four pieces, each with a clear boundary. The demo **reuses the existing overlay
render path** (`index.html` → `main.ts` → `BarRenderer`), driven by a simulated
sequence instead of the real `monitor-event` stream.

### 1. Control Center button (frontend)

- `control.html`: a "Preview loading bar" button (in the Startup card or a small
  Appearance area).
- `src/control/control.ts`: on click, `invoke("preview_overlay")` (fire-and-forget;
  log on error, like the existing Startup buttons).

### 2. `preview_overlay` Rust command (`src-tauri/src/commands.rs`)

Recreates the overlay window so the frontend's demo branch can render it.

- **Off the main thread.** Building a WebView2 window on the main thread deadlocks
  (`build()` blocks the loop that drives WebView2 creation — established gotcha).
  The command spawns a worker thread (same pattern as `show_or_create_dashboard`
  from the show-waiter) to build + position + show the window, and returns
  immediately.
- **Reuses the `"overlay"` window label** (already in `capabilities/default.json`,
  so no capability change) loading `WebviewUrl::App("index.html?demo=1")`.
- **Replicates the overlay window properties** declared in `tauri.conf.json`:
  `transparent: true`, `decorations: false`, `always_on_top: true`,
  `skip_taskbar: true`, `shadow: false`, `resizable: false`, `focused: false`,
  `visible: false` (shown after positioning).
- **Positions** the window full-width pinned to the **primary monitor's** top edge
  and sets click-through (`set_ignore_cursor_events(true)`), then shows it — the
  same steps the boot path runs in `lib.rs`. To avoid duplicating that logic, the
  positioning + click-through is extracted into a shared helper
  `crate::commands::position_and_show_overlay(&win)` that both the boot setup and
  the preview command call.
- **Idempotent / restartable:** if an `"overlay"` window already exists (a previous
  preview still on screen), restart the cycle **in place** by reloading the window
  (`win.eval("window.location.reload()")`) rather than destroying and rebuilding —
  this avoids a same-label destroy/build race and is a clean restart. (The actual
  helper is `crate::commands::position_and_show_overlay`.)
- Best-effort: build/positioning errors are logged and swallowed (consistent with
  the other overlay/window paths). Registered in `lib.rs`'s `generate_handler!`.

### 3. Frontend demo mode (`src/main.ts` + `src/demo/preview.ts`)

`main.ts` branches at the very top on `?demo=1` (read from `location.search`):

- **Boot path (no flag):** unchanged — the existing monitor-event listener +
  render flow.
- **Demo path (`?demo=1`):** does NOT register the `monitor-event` listener.
  Instead it loads the real startup apps + config, calls `applyTheme(cfg.theme)`,
  paints the bar, applies icons, then runs the scripted sequence and, on dismissal,
  **closes the preview window** (via `@tauri-apps/api/window`
  `getCurrentWindow().close()` — `core:window:allow-close` is already granted) —
  NOT `finish_overlay` (which would trigger the resident handoff).

The scripted driver lives in `src/demo/preview.ts` so `main.ts` stays thin and the
demo logic is isolated/testable:

- `demoApps(real: AppView[]): AppView[]` — **pure**: returns `real` if non-empty,
  else a small canned set (e.g. Browser / Chat / Music / Cloud, `provisional:
  false`, no icons). Unit-tested.
- `runPreview(renderer, apps, cfg, onDone)` — drives the cycle: `setApps(apps)`,
  then `markLaunched` each app id in order ~400 ms apart, then
  `renderer.showReady(elapsed, cfg.confirmation_linger_secs, onDone)` with a
  plausible `elapsed` (e.g. apps × interval, in seconds). Integration (timers +
  DOM), verified by launching.

### 4. Data flow

```
control.ts ──invoke("preview_overlay")──▶ commands.rs
        │                                     │ (worker thread)
        │                          reload if an "overlay" window exists, else
        │                          build "overlay" (index.html?demo=1),
        │                          position_overlay(), show
        ▼                                     ▼
   (Control window stays open)        main.ts sees ?demo=1
                                              ▼
                          load apps+config → applyTheme(cfg.theme) →
                          src/demo/preview.ts drives BarRenderer through a
                          fake launch cycle → showReady → window self-closes
```

The Control Center window and tray are untouched; the resident process stays alive
throughout (closing the preview leaves the control window open).

---

## Error handling

- `get_startup_apps` fails or returns empty → `demoApps` canned fallback set.
- Second click while a preview is showing → command reloads the existing window
  in place (predictable restart; avoids a same-label destroy/build race).
- Window build/position failure → logged, swallowed (best-effort).
- A `listen`/`invoke` failure in the demo path must not leave a stuck window:
  the close still fires from `onDone`; if rendering throws, the existing `main.ts`
  fatal-error handler surfaces the message in the bar.

---

## Testing strategy

- **Unit (TS):** `demoApps(real)` — empty → canned set; non-empty → the real list
  unchanged. (The only genuinely pure logic.)
- **Integration / manual:** build, launch `--control`, click "Preview loading bar":
  the real overlay appears top-center, segments tick off in the configured theme,
  the "✓ Ready" chip shows and the window fades/closes. Double-click restarts it
  cleanly. With no startup apps, the canned set plays.
- **Theme check (the payoff):** preview with Glass; set `theme = "minimal"` in the
  config TOML; preview again → flat/blue/no-blur/no-shimmer. Confirms the 2A seam
  end-to-end on the real overlay.
- **Regression:** the existing boot path (no `?demo=1`) is unchanged; existing Rust
  + TS suites stay green.

---

## Done =

From the Control Center the user clicks one button and the actual loading bar
animates across the top of their desktop in their current theme, then disappears —
no reboot, no monitor, no change to the real startup flow.
