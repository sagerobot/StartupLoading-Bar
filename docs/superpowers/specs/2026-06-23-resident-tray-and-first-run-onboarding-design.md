# Resident Tray + First-Run Onboarding — Design

**Date:** 2026-06-23
**Status:** Designed, not started
**Parent:** `2026-06-17-startup-loading-bar-overview.md`
**Builds on:** the Control Center work (`control-center` branch — tray, `--control`
window, single-instance guard, Start Menu shortcut).

---

## 1. Goal & motivation

Today the boot launch is **ephemeral**: the no-arg process shows the loading bar,
runs the readiness monitor, and on the "Ready" completion the overlay window
closes — which, being the only window, **exits the process**. The Control Center
(tray + dashboard) is a *separate* `--control` mode that only runs when manually
launched. So after a reboot there is no tray icon and no way to reach settings
without finding the Start Menu shortcut. (This is exactly what confused us during
verification: "I don't see a tray icon" — because nothing was resident.)

**Goal:** one process, launched at boot, shows the loading bar and then — once the
bar finishes — settles into a tray-resident Control Center instead of exiting.
The **first** boot after install *shows the dashboard* as a natural onboarding
moment, and closing it asks the user how they want the app to behave from then on.

**Non-negotiable:** the loading bar's hot path stays blazing fast. Everything new
runs **at or after the "Ready" moment** (seconds into boot, well past the
speed-critical window). During the loading phase the process does exactly what it
does today.

---

## 2. Launch modes & lifecycle

The exe keeps two entry behaviors; the no-arg one gains a **resident tail**.

### A. No-arg (boot / Run-key / scheduled task) — "overlay-first"

```
launch → lower_priority → show bar → monitor runs            ← UNCHANGED fast path
  → "Ready" → linger → overlay dismissed
  → invoke finish_overlay():
       not onboarded            → go resident + SHOW dashboard (onboarding)
       onboarded, post_boot=show → go resident + SHOW dashboard
       onboarded, post_boot=tray → go resident, NO window (tray only)
```

"Go resident" = destroy the overlay window, build the tray, and keep the process
alive (see §4). The bar phase is byte-for-byte identical to today; the only new
code path is reached after the bar has already completed.

### B. `--control` (Start Menu shortcut / "open dashboard")

```
if another instance is already resident → signal it to show its dashboard, then exit
else                                    → build dashboard window + tray, go resident
```

This is the on-demand entry: clicking the shortcut either focuses the
already-running instance or starts one with the dashboard shown.

---

## 3. First-run onboarding

A one-time flow keyed off the `onboarded` flag (default `false`).

1. **First boot after install:** bar plays, then the **dashboard window is shown
   automatically** (forced — ignores `post_boot`, which isn't set yet). The user
   can explore the Control Center or just close it.
2. **Closing the dashboard (X) is the onboarding moment.** Instead of immediately
   hiding/exiting, the dashboard shows a short **onboarding dialog** (in-page,
   themed — no native message box, no new dependency) asking two questions:
   - **Q1 — After the loading bar each boot:**
     *Show the dashboard (startup summary)* · *Stay in the tray (open on demand)*
   - **Q2 — When you click X:** *Minimize to tray* · *Close the app*
3. On confirm: save `post_boot` (Q1) and `close_action` (Q2), set
   `onboarded = true`, then perform the chosen close action (hide or exit).

After onboarding, the dialog never appears again; the settings drive behavior and
remain editable later (a proper settings UI is Phase 2 — for now the values are
written by the onboarding dialog and round-trip through config).

> The "startup summary" content for `post_boot:"show"` is a **follow-up spec**
> (see §9). In this spec, `post_boot:"show"` shows the *existing* Control Center
> page; the dashboard simply appears after the bar.

---

## 4. Residency mechanism (staying alive with no window)

Tauri exits when the last window closes. When we go resident with `post_boot:"tray"`
we destroy the overlay and create **no** dashboard window, so the process would
otherwise exit. We prevent that:

- Install a `RunEvent::ExitRequested` handler that calls `api.prevent_exit()`,
  **unless** a real quit was requested (a "quitting" `AtomicBool` set by the tray
  **Quit** item and by the `close_action:"exit"` path).
- The tray icon + Rust event loop keep running with zero windows.

**Lazy dashboard / lightweight idle:** the dashboard webview is created on first
open (tray "Open", shortcut, or the onboarding show). When idle *before* first
open, **no WebView2 is alive** — just the tray icon + Rust, honoring the
"lightweight" constraint. On `close_action:"minimize"` the dashboard window is
**hidden (kept warm)** for instant reopen rather than destroyed.

---

## 5. Settings

Added to `Config` (TOML, `#[serde(default)]` — older config files keep loading).
String-typed to match the existing `theme` / `compression_mode` style.

| Field | Type | Default | Meaning |
|-------|------|---------|---------|
| `onboarded` | `bool` | `false` | First-run dialog has completed. |
| `post_boot` | `String` (`"show"` \| `"tray"`) | `"show"` | After the bar: auto-show dashboard, or tray-only. Set by onboarding Q1. |
| `close_action` | `String` (`"minimize"` \| `"exit"`) | `"minimize"` | Dashboard X-button behavior. Set by onboarding Q2. |

Defaults only matter post-onboarding; the first-run dialog writes both explicitly.
Unknown/garbage string values fall back to the documented default behavior
(`post_boot` → tray-quiet is the safe choice, `close_action` → minimize) so a
hand-edited config never bricks the app.

`run_at_login` (existing) is unchanged and **independent** — "launch at boot" vs.
"how the app behaves once running" are separate concerns (matches Steam/Discord).

The earlier `run_in_tray` master switch is **dropped**: residency is now implied —
the app is simply a tray app, which both `post_boot` options assume. (A future
"don't use the tray at all" mode can be added if ever requested; YAGNI for now.)

### Settings composition

| `post_boot` | `close_action` | Resulting behavior |
|-------------|----------------|--------------------|
| `tray` | `minimize` | Classic always-resident tray app (Discord-style). |
| `tray` | `exit` | Quiet at boot; opening the dashboard and closing it quits. |
| `show` | `minimize` | Dashboard/summary appears each boot; X tucks it back to tray. |
| `show` | `exit` | Summary pops up each boot; closing it quits until next boot/open. |

---

## 6. The onboarding / close handling

The dashboard window's close is intercepted in Rust:

```
CloseRequested → api.prevent_close()
   not onboarded            → emit "show-onboarding" → frontend dialog (Q1 + Q2)
   onboarded, close_action=minimize → hide window
   onboarded, close_action=exit     → set quitting; app.exit(0)
```

The onboarding dialog lives in the dashboard webview (`control.html` /
`control.ts` / `control.css`). On confirm it invokes a command
`complete_onboarding(post_boot, close_action)` that persists all three fields
(`onboarded=true`, `post_boot`, `close_action`) via `Config::save`, then the
frontend triggers the resulting close action (hide vs. quit) through a small
command (`apply_close(action)` or by re-closing now that `close_action` is set).

A standalone `set_close_action` / generic config-setter command is also added so a
future settings UI can change these without the onboarding flow.

---

## 7. Single-instance "show existing"

Now that the boot process is resident, clicking the Start Menu shortcut must
**show the running instance's dashboard**, not silently abort (current `--control`
behavior) and not start a second process.

Mechanism — custom, deliberately **not** `tauri-plugin-single-instance` (the
codebase removed it because on the fast startup path it raced and exited the
process before the overlay rendered; see the comment in `lib.rs`):

- A resident-capable process holds the existing named mutex
  (`Global\StartupLoadingBarControl`) and creates a named **event**
  (e.g. `Global\StartupLoadingBarShow`) plus a small **waiter thread**
  (`WaitForSingleObject(event, INFINITE)` loop).
- A second `--control` launch that finds the mutex already held opens the named
  event, `SetEvent`s it, and exits.
- The resident instance's waiter wakes and (via the Tauri `AppHandle`)
  creates/shows/focuses the dashboard window.

**Boot-vs-shortcut race:** the boot process acquires the mutex and starts the
waiter **at startup** (a cheap `CreateMutexW` — not the plugin, so no
exit-on-second-instance behavior) so it owns "resident" from the first moment. A
shortcut clicked mid-boot signals it; the dashboard is created over/after the bar.

---

## 8. Components / files

- `src-tauri/src/config.rs` — add `onboarded`, `post_boot`, `close_action` (+ tests
  for defaults, round-trip, and unknown-value fallback).
- `src-tauri/src/control.rs` — refactor tray + dashboard setup into a reusable
  `go_resident(app, show_dashboard)` callable from both the boot tail and
  `--control`; close handler implements onboarding / `close_action`; named-event
  waiter thread; lazy dashboard creation; `quitting` flag.
- `src-tauri/src/lib.rs` — boot tail wiring (`finish_overlay` command),
  `RunEvent::ExitRequested` guard, mutex + waiter acquisition at startup for
  resident-capable launches; register new commands.
- `src-tauri/src/commands.rs` — `finish_overlay`, `complete_onboarding`,
  `set_close_action` (or a small generic config setter).
- `src/main.ts` — overlay `onDismiss` → `invoke("finish_overlay")` instead of
  `getCurrentWindow().close()`.
- `src/control/control.ts` — listen for `show-onboarding`; render the dialog;
  invoke `complete_onboarding`; trigger the resulting close action.
- `control.html` / `src/control/control.css` — onboarding dialog markup + styles.

---

## 9. Out of scope (follow-up spec)

- **Rich startup summary (per-program launch times).** Needs the monitor to
  timestamp each app's launch and persist it, plus a summary view. Tracked as a
  separate spec; until then `post_boot:"show"` shows the existing Control Center
  page.
- Full settings UI to edit `post_boot` / `close_action` after onboarding — Phase 2
  (the values are still editable via config and the onboarding writes them).
- A "never use the tray / fully ephemeral" mode — not requested; add only if asked.

---

## 10. Edge cases

- **`post_boot:"show"` + `close_action:"exit"`** → dashboard appears each boot,
  closing it quits; next boot it appears again. Coherent.
- **Tray → Quit** sets `quitting` so `prevent_exit` / `prevent_close` don't block
  the intentional exit.
- **Shortcut clicked while the bar is still loading** → signals the (already
  resident-capable) boot process to create/show the dashboard; allowed.
- **First open of the dashboard** pays one WebView2 cold start; kept warm
  (hidden) afterward on minimize.
- **Older config file** (no new fields) → `#[serde(default)]` supplies them;
  `onboarded=false` re-runs onboarding once, which is acceptable on upgrade.
- **`run_at_login` off** → app isn't auto-launched; when run manually it still
  behaves per `post_boot` / `close_action`.

---

## 11. Testing

- **Rust unit tests** (`config.rs`): `onboarded`/`post_boot`/`close_action`
  defaults, TOML round-trip, unknown-value fallback, and a pure helper mapping
  `close_action → (hide | exit)` and onboarding-choice → persisted config.
- **Window / tray / resident lifecycle and the named-event signal** are
  integration behavior, verified by the build + a manual reboot test (consistent
  with how `control.rs` is already exercised).
- **Manual reboot test:** clean boot → bar plays fast → dashboard shows
  (first run) → close → onboarding dialog → pick options → reboot again → behavior
  matches the chosen `post_boot`; X matches `close_action`; Start Menu shortcut
  focuses the already-running instance; tray → Quit exits.
