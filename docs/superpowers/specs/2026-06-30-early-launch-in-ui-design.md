# Early Launch in the UI — Design

**Date:** 2026-06-30
**Status:** Approved, ready for implementation plan
**Branch:** `feat/startup-manager-v2`

## Problem

The Startup Loading Bar is a boot-progress overlay. It is only useful if it
launches **before** the apps it visualizes. Clean-baseline testing (recorded in
the `early-launch-must-not-slow-boot` project memory, 2026-06-22) established:

- **HKCU Run-key autostart is throttled by Windows** so it does not slow the
  desktop — which means the overlay shows up *dead last*, after everything else
  has already started. Useless for this app's purpose.
- **A non-elevated `/rl limited` onlogon Scheduled Task bypasses that throttle**
  and fires at logon, so the overlay is the first thing up. Creating the task
  needs **one UAC approval at install**; it then runs non-elevated. The
  earliness comes from the trigger type, not from elevation.

Today the app has both mechanisms, but they are split badly:

- The Behavior panel's **"Run at login"** checkbox writes `run_at_login` and calls
  `launch::sync()`. Because the running app is non-elevated, `sync()`'s attempt to
  create the task fails and it falls back to the **throttled Run-key** — i.e. the
  *bad, late* path. The UI silently gives users the worse experience.
- The **good path (onlogon task)** is only reachable via CLI flags
  (`--request-early-launch`), never exposed in the UI.

The `early-launch-must-not-slow-boot` memory explicitly flags this feature as the
outstanding productization TODO: *"a proper in-app 'enable early launch' action
(UAC → create task), since a fresh install can't create the onlogon task without
elevation."*

## Goal

Make early launch a first-class, default, UI-exposed behavior:

1. A single **"Start with Windows"** toggle in Behavior settings that prefers the
   onlogon task and makes it obvious when the app has fallen back to the inferior
   late path.
2. A first-run **onboarding step** that offers to enable early launch (one UAC),
   with copy that makes the downside of skipping unmistakable.
3. A **settings backup path** so a user who skips or declines onboarding can still
   enable early launch later.

## Non-goals

- No change to the launch timing mechanics themselves (`register`, `sync`,
  `install_early_launch`, `lower_priority`) — those are correct as-is.
- No native/non-Chromium splash ("Path B") — deferred as before.
- No change to what runs *inside* the overlay.

## Design

### 1. Setting semantics — one toggle, two real states

The Behavior panel's `Run at login` checkbox is relabeled **"Start with Windows"**.
Its checked state derives from the **live** registration (`kind !== "off"`, via
`isAutostartOn`) rather than the persisted `run_at_login` field — live state is
the source of truth (see §2). The `run_at_login` config (default `true`) records
intent for boot-time reconciliation, not the checkbox.

Registration has two *real* levels, queried live when the panel renders (not
inferred from config):

- **Early** — the onlogon task `StartupLoadingBar` exists → the good path.
- **Late** — only the HKCU Run-key exists → Windows throttles it; the overlay
  shows up after other startup apps.

A status line beneath the toggle reflects the live state:

| Live state | Status line |
|---|---|
| Task present | `✓ Starts early — first thing at boot.` |
| Run-key only | `⚠ Starting LATE — Windows delays this until after your other startup apps, so the bar misses most of your boot.` + **[Enable early launch]** button |
| Neither (toggle off) | `The bar can't track startup unless it launches with Windows.` |

The warning copy for the Late state must make the degraded experience explicit —
not a neutral "starts late," but a clear statement that the bar will miss most of
the boot it exists to show.

### 2. Enable / disable flows (where UAC happens)

**Enable (off → on):**
1. Persist `run_at_login = true` and call `sync(true)`, which immediately lays
   down the **Run-key baseline** so autostart works even if the user declines UAC.
2. Trigger **one UAC** via `relaunch_elevated("--install-early-launch")`, which
   creates the onlogon task and removes the Run-key (existing
   `install_early_launch` behavior).
3. The frontend polls `get_autostart_status` briefly (a few times over ~5s) and
   updates the status line to "early active" — or leaves it in the Late state
   with the retry button if UAC was declined.

**Disable (on → off):**
1. Trigger **one UAC** via `relaunch_elevated("--uninstall-early-launch")` to
   delete the task (task deletion also requires elevation).
2. Persist `run_at_login = false` and call `sync(false)`, removing the Run-key.
   This persisted write is **optimistic, not authoritative** — live registration
   (the queried `kind`) is the source of truth for what the UI shows, not this
   stored intent.
3. Poll status, keyed off the **target direction** ("off" for disable, "early"
   for enable) rather than "any settled state," so a disable doesn't terminate
   early on the first poll reading "early" while the task hasn't been deleted
   yet (e.g. the user is still at the UAC prompt). Both the toggle's checked
   state and the status line are re-derived from the live `kind` on every poll
   tick via `applyStatus`, never from the persisted `run_at_login` value. If the
   user declined the disable UAC, the task remains, the poll never reaches
   "off," and the UI shows the still-live Early state (see §5). Boot-time
   reconciliation (`lib.rs`) additionally forces `run_at_login` back to `true`
   whenever the onlogon task is still present, so persisted config can never
   drift out of agreement with the live task across a restart.

**"Enable early launch" button** (shown only in the Late state): performs the
enable step's UAC call. This is the settings backup path for users who skipped or
declined onboarding.

### 3. Onboarding step

Add a prominent block to the existing first-run onboarding overlay
(`src/control/sections/onboarding.ts` + the `#onboarding` markup):

- Headline: **"Start early at boot (strongly recommended)"**
- Body: one sentence explaining the bar must launch first to track startup, and
  that Windows will ask permission once.
- Primary **[Enable early launch]** button that fires the enable UAC flow.
- The existing Continue/confirm control still completes onboarding whether or not
  early launch was enabled — declining never blocks completion.
- Skip copy states plainly: skipping means the bar starts last and misses the
  boot.

### 4. Backend changes

**`src-tauri/src/launch.rs`**
- Add `pub fn status() -> AutostartState` returning `{ task: bool, run_key: bool }`,
  reusing the existing private `is_task_registered()` / `is_run_key_registered()`.
- No change to `register` / `sync` / `install_early_launch` / `uninstall_early_launch`.

**`src-tauri/src/commands.rs`**
- `get_autostart_status() -> AutostartState` — the live state for the UI.
- `set_autostart(enable: bool) -> Result<(), String>` — persists `run_at_login`,
  runs `sync()` for the Run-key baseline/removal, and spawns the elevated helper
  (`relaunch_elevated`) on a **worker thread**, never blocking Tauri's STA main
  thread (matches the existing `set_behavior_settings` pattern).
- Register both commands in the `lib.rs` invoke handler.

**`src/control/sections/behavior.ts`**
- Replace the plain `run_at_login` checkbox wiring with: the "Start with Windows"
  toggle, the live status line, the Late-state "Enable early launch" button, and
  the poll-after-UAC refresh.
- `set_autostart` is the **single owner** of `run_at_login` persistence and the
  autostart side effects. Remove `run_at_login` from the `BehaviorSettings`
  payload and from `apply_behavior_settings`, so the toggle flows only through
  `set_autostart` and there is exactly one code path that registers/unregisters
  (no double-registration).

**`src/control/sections/onboarding.ts`** + onboarding markup
- The new early-launch step and button, calling the same enable flow.

### 5. Edge cases

- **UAC declined on enable** → Run-key baseline still provides (late) autostart;
  status shows the warning + retry button. The user is never left with nothing.
- **UAC declined on disable** → task remains; poll never reaches the "off"
  target, so there is no toast — instead the checkbox and status line simply
  re-derive from the live `kind` (still "early"), and the UI self-corrects back
  to the on state on the very next poll tick / `applyStatus` call. The next
  boot's reconciliation step forces persisted `run_at_login` back to `true` to
  match the still-present task, so config never disagrees with reality across
  a restart.
- **Dev vs installed exe** → the task's target is `current_exe()`, so it points at
  whichever exe requested it, matching existing `sync()` behavior. On the
  installed build this is correct.
- **Existing Run-key users upgrading** → `install_early_launch` already removes the
  Run-key after creating the task, so there is no double-launch.

### 6. Testing

- **Rust unit test** for the pure `(task, run_key) → status` mapping. The
  schtasks/elevation calls are side-effecting and elevation-gated, so they stay
  thin and out of unit scope, matching how `launch.rs` is already structured.
- **Manual verification:** toggle off → on (observe the single UAC, confirm via
  `schtasks /query /tn StartupLoadingBar`), toggle on → off, and the decline-UAC
  path (baseline Run-key remains, warning shown).

## Open questions

None outstanding — the disable-needs-UAC behavior and the retry button living in
the Late state were both confirmed during design.

## Related

- Project memory: `early-launch-must-not-slow-boot`
- `docs/superpowers/specs/2026-06-23-resident-tray-and-first-run-onboarding-design.md`
- `docs/superpowers/specs/2026-06-25-backlog-and-next-steps.md`
