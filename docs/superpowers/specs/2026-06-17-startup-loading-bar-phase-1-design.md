# Phase 1 — Core (Detect, Monitor, Render, Launch)

**Date:** 2026-06-17
**Status:** Design approved, ready for implementation planning
**Parent:** `2026-06-17-startup-loading-bar-overview.md`

---

## Goal

A fully usable app that, on login, appears top-center and shows a sleek animated
segmented bar of your startup programs coming online, then signals "✓ Ready" when
the system has settled — using **one flagship theme**, with minimal config.

This phase proves the magic end-to-end. Theme *switching* and a settings UI are
out of scope (Phase 2), but the frontend is structured so a theme is already a
self-contained bundle (so Phase 2 is additive, not a rewrite).

---

## In scope

- Startup Detector (full expected-app enumeration + icon/name resolution)
- Readiness Monitor (live process detection + system-settling detection)
- Overlay window (transparent, always-on-top, click-through, top-center ~50px)
- One flagship theme: **"Glass"** (premium segmented pill, fill + shimmer)
- Width/compression logic (cap at ⅓ monitor; default compression mode)
- Completion flow (completion animation → fade → "✓ Ready (took Ns)")
- Auto-launch at logon via scheduled task
- Minimal persisted config (see §7)

## Out of scope (later phases)

- Multiple themes / theme picker / per-theme customization UI (Phase 2)
- Plugin/full-template themes, sharing (Phase 3)
- Multi-monitor (primary monitor only in Phase 1)
- Installer polish (a basic setup is fine; full distribution later)

---

## Components & responsibilities

### 1. Startup Detector (Rust)
**What it does:** Produces the list of apps we expect to start at login.

- **Sources enumerated:**
  - Registry `Run` + `RunOnce` under both `HKCU` and `HKLM`
    (incl. `WOW6432Node` for 32-bit entries).
  - Startup folders: per-user (`%AppData%\…\Start Menu\Programs\Startup`) and
    common (`%ProgramData%\…\Startup`).
  - Task Scheduler tasks with a **logon trigger** (enabled, non-system where
    practical).
- **Filtering:** show user-facing apps; best-effort exclude pure background
  services / updater stubs. Heuristic, refined with real data. (Exact rules are
  an open question — start permissive, log what's found.)
- **Per entry resolves:** target `.exe` path, display name, and **icon extracted
  from the `.exe`** (cached). Falls back to a generic icon if extraction fails.
- **Output:** `Vec<ExpectedApp { id, name, exe_path, icon, source }>`.

### 2. Readiness Monitor (Rust)
**What it does:** Emits state as startup progresses.

- **Live process detection:** detect when each expected app's process appears.
  - Mechanism options (decide during planning): ETW process events (lowest
    latency), WMI `Win32_ProcessStartTrace` subscription, or short-interval
    polling of the process list. **Tentative pick: WMI subscription** for a
    balance of latency, simplicity, and low overhead; fall back to polling if
    problematic. Document the final choice.
  - **Reconcile at startup:** mark apps already running when we launch as
    "already done" (the §"first to open" guarantee).
  - Match process → expected app by exe path (with sensible normalization).
- **System-settling detection (signal B):**
  - Sample CPU utilization and disk activity (throughput and/or queue length).
  - "Settled" = both below tunable thresholds for a continuous **stability
    window** (e.g., ~5s). Thresholds need real-machine tuning.
- **Events emitted to frontend:** `app-launched {id}`, `progress {done,total}`,
  `settling {cpu,disk}`, `ready {elapsed_secs}`.
- **Ready decision:** primarily B (system settled). App checklist (A) is shown
  and contributes, but the headline "ready" is the settle signal. (If all apps
  are detected but the system hasn't settled, keep showing "settling…".)

### 3. Overlay Window (Tauri)
- Transparent, borderless, always-on-top, **click-through** (so it never blocks
  the desktop), no taskbar entry.
- Positioned **top-center of primary monitor, ~50px from top.**
- **Shown instantly** on process start; heavy init (icon extraction, monitor
  setup) runs async and streams in.
- Auto-sizes to the bar's computed width (§5).

### 4. Theme Engine (frontend) — minimal Phase 1 form
- A theme is a self-contained bundle: render logic + styles + a manifest
  declaring customizable params (even though Phase 1 ships just one and exposes
  little). This structure is what makes Phase 2 additive.
- Phase 1 ships the **"Glass"** flagship theme only.
- Consumes Monitor events; renders segments and animations.

### 5. Config & Settings (minimal)
- A single config file (e.g., TOML/JSON in `%AppData%\StartupLoadingBar\`).
- Phase 1 fields: enabled, theme = "glass", compression_mode (default
  `current-keeps-name`), confirmation_linger_secs. No UI yet — file-editable.

---

## 5. Width & compression logic

- Each segment has an **ideal width** `W_ideal` (enough for icon + typical name,
  e.g. ~130px).
- `bar_width = min(n * W_ideal, monitor_width / 3)`  (hard cap = ⅓ monitor).
- If `n * W_ideal > monitor_width / 3`, each segment compresses equally to
  `(monitor_width / 3) / n`.
- **Compression display (Phase 1 default = `current-keeps-name`):**
  - Wide enough: icon + full name.
  - Narrower: name truncates with ellipsis.
  - Too narrow: icon only — **except** the actively-loading segment, which stays
    wide enough to show its name.
- A sensible **minimum bar width** so a 1–2 app setup still looks intentional.

---

## 6. Flagship theme — "Glass"

- Rounded **pill** outer ends; glassy translucent background (subtle blur),
  thin light border, soft drop shadow.
- **Fill** sweeps left→right as apps come online: teal→green gradient, soft outer
  glow, **flat leading edge** (rounding only via the container clip — fixes the
  earlier pill-within-a-pill bug), with a **moving shimmer** over the filled area
  to sell "actively loading."
- Segments: icon + name; completed segments lit, pending dim, active one
  highlighted/pulsing.
- **Completion:** a satisfying "all done" flourish (e.g., full-bar glow pulse),
  then fade to the **"✓ Ready (took Ns)"** confirmation chip; auto-dismiss after
  `confirmation_linger_secs`, also click-to-dismiss.

---

## 7. Launch mechanism

- Install a **logon scheduled task** (Task Scheduler, "at log on" trigger) that
  launches the app. Chosen over a `Run` key for earlier, more reliable firing.
- App must self-register/unregister this task (first run / uninstall / a config
  toggle).
- Single-instance guard so a manual launch doesn't double up with the task.

---

## 8. Testing strategy

- **Startup Detector:** unit-test source parsing with fixture registry/folder
  data; verify name/exe resolution; icon extraction tested against a few real
  exes. Verify dedup across sources.
- **Readiness Monitor:** unit-test the settle-decision state machine with
  synthetic CPU/disk sample streams (rising spike → settle). Test
  process-match/normalization logic with fixtures. Test
  already-running reconciliation.
- **Width/compression:** pure-function unit tests across app counts and monitor
  widths (1 app, cap boundary, far past cap).
- **Frontend/theme:** render-from-event tests (feed a scripted event sequence,
  assert segment states + completion flow). Visual check by running the app.
- **End-to-end:** manual login cycles on a real machine; tune thresholds; confirm
  "appears near-first" and "✓ Ready" timing feels right.

---

## 9. Phase 1 done = 

You log in, the Glass bar appears top-center almost immediately, segments tick
off live (including any app that launched before us), the system-settle signal
drives a "✓ Ready (took Ns)" confirmation that then fades, and it auto-starts on
every login — all in a small, low-overhead binary.
