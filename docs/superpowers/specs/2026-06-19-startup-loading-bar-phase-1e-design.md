# Phase 1E — Make It First: Early Launch, Accurate Readiness & Relevance

**Date:** 2026-06-19
**Status:** Design approved (brainstorming), pre-implementation
**Parent:** `2026-06-17-startup-loading-bar-overview.md`
**Author:** sagerobot + Claude

---

## 1. Why this phase

A real reboot test of the Phase 1 MVP exposed three problems that make the
overlay nearly useless in practice:

1. **It appears last.** Registered via the HKCU `Run` key (no elevation), it
   fires mid/late in the unordered `Run` batch; on top of that, Tauri/WebView2
   has a ~1–3s cold-start, so its window paints after everything else.
2. **It then sits for ~120s.** The "settled" heuristic (CPU/disk idle) is the
   wrong signal and too strict on a busy post-boot machine, so it never settled
   and waited out the `max_wait` cap.
3. **It shows boring entries.** Background/OS plumbing (services, print spooler,
   audio/GPU helpers) isn't what the user cares about — they want the apps that
   actually end up on their screen or in their tray (Raider.io, TSM, a VPN…).

Phase 1E fixes the **"Now"** slice of this. The richer UI for curation/management
is explicitly **deferred to the Phase 2 Control Center** (see §9).

### Goals
- Appear **near the front** of startup (opt-in, one elevated step).
- Know startup is done **the instant the last expected app launches** — no
  trailing timer wait on normal boots.
- Show **only meaningful, currently-installed apps** — no OS noise, **no ghost
  icons** from removed programs.
- Shave our own cold-start where it's cheap to do so.

### Non-goals (Phase 2)
- Toggle/override UI, startup-order management, settings screen, theme picker,
  the polished "Enable early launch" button, richer learning/visualization.

---

## 2. The three workstreams

- **A. Early launch** — opt-in high-priority logon Scheduled Task via one
  elevation; `Run` key stays the zero-admin default.
- **B. Cursory speed wins** — release-profile flags + decouple icon extraction
  from first paint.
- **C. Accurate readiness & relevance** — the core: relevance filtering, a
  learned "confirmed" set, and **instant** completion. (Largest part.)

---

## 3. Workstream C — Relevance & instant readiness (core)

### 3.1 Principle
The displayed set is **always recomputed from live reality each boot**; boot
**history only annotates** those live entries (it never adds them). "Done" fires
the **instant the last *confirmed* app launches**, because the expected set is
known in advance from history.

### 3.2 Per-boot candidate set (ghost-free)
Each boot, build the candidate list fresh:
1. **Enumerate** autostart entries (existing detector: Run/RunOnce, Startup
   folders, logon scheduled tasks).
2. **Default filter:**
   - Exclude any exe under `%SystemRoot%` (`C:\Windows\…` — System32, SysWOW64,
     DriverStore, etc.). Removes OS plumbing.
   - Require **GUI subsystem** (PE optional-header `Subsystem ==
     IMAGE_SUBSYSTEM_WINDOWS_GUI`). This keeps windowed *and* tray apps and drops
     console/service-style helpers. If the subsystem can't be read, **include**
     (fail open — don't hide a real app).
   - A *small, conservative* name-pattern denylist is permitted but kept minimal
     to avoid false hides (real curation is the Phase 2 toggle list).
3. **Validate on disk:** the target exe must exist. An uninstalled program that
   left a stale `Run` entry is dropped here. **This is what prevents ghosts.**

The result is the **candidate set**: currently installed, registered, on-disk,
user-facing apps.

### 3.3 History annotation (learning)
A small persisted store (`%AppData%\StartupLoadingBar\history.json`) records, per
candidate (keyed by `stable_id` = normalized exe path), a rolling window of
recent boots: did it launch, and roughly how long it took.

- **Confirmed** = launched in the most recent boot it was present for **OR** in
  ≥2 of the last 5 boots. These are what **instant-done** waits on.
- **Provisional** = a candidate with no/insufficient history (e.g. a newly
  installed app). **Shown** in the bar, but does **not** block "done." Observed
  this boot; promoted to confirmed once it launches in a boot.
- **First boot / no history:** all candidates are provisional → there is no
  confirmed set → instant-done can't apply → fall back to §3.5. That boot
  crystallizes history; boot #2 onward is instant.
- **Pruning:** history entries no longer in the current candidate set (uninstalled
  / filtered / missing on disk) are removed, so history can't accumulate ghosts.

### 3.4 First-boot static prediction
Even with no history, the candidate set (§3.2) is a usable first-boot bar — not a
throwaway. GUI-subsystem + on-disk + filter is a decent static guess of "what
will meaningfully start." We **cannot** reliably predict launch *order* statically
(Windows doesn't guarantee it) and don't need to — the bar fills in real order.

### 3.5 Completion ("done") logic
Priority order, per boot:
1. **Instant (normal path):** the moment **every confirmed candidate has
   launched**, emit `Ready`. No waiting.
2. **Quiet-period fallback (first boot / unconfirmed):** if there is no confirmed
   set (first boot) or a confirmed app legitimately didn't start, emit `Ready`
   when **no new candidate has launched for ~10–15s** (launch wave ended).
3. **Backstop:** a reduced `max_wait` (≈60s, down from 120) as a final safety net
   so the overlay always dismisses. Rare path.

"Launched" = the candidate's process appears (existing `match_running` incl. the
directory-subtree matcher). Works for tray and windowed apps alike.

### 3.6 Recording the boot
On `Ready` (and best-effort on exit), write this boot's results to history: which
candidates launched + their elapsed time; bump the boot counter; prune (§3.3).

---

## 4. Workstream A — Early launch

- **Mechanism:** a **logon Scheduled Task** (`/sc onlogon`, `/rl highest`, no
  delay) pointing at the current exe. This fires ahead of `Run`-key entries.
- **Elevation:** creating the task needs admin (confirmed). The app self-elevates
  on demand: `ShellExecuteW(verb = "runas", <self-exe> --install-early-launch)`
  triggers one UAC prompt; the elevated instance creates the task and exits.
  A matching `--uninstall-early-launch` removes it.
- **Coexistence with the `Run` key:** when the task is active, remove the HKCU
  `Run` value to avoid double-launch (single-instance already guards, but keep it
  clean). When early launch is disabled, fall back to the `Run` key per
  `run_at_login`. `launch::is_registered()` already checks both.
- **Minimal trigger (now):** CLI flags `--install-early-launch` /
  `--uninstall-early-launch`, plus a convenience `scripts/enable-early-launch.cmd`
  (and a disable script) that invoke the flag (which self-elevates). The
  **polished in-app toggle lives in the Phase 2 Control Center.**
- Honest expectation: this gets us **near the front of user-session autostart**,
  not literally first (services/shell load before any user app). Combined with
  Workstream B, the window should appear ahead of most apps. Whether a native
  instant-splash is also needed is decided *after* measuring (per prior
  discussion).

---

## 5. Workstream B — Cursory speed wins

1. **Release profile** in `src-tauri/Cargo.toml`:
   ```toml
   [profile.release]
   opt-level = 3
   lto = true
   codegen-units = 1
   strip = true
   panic = "abort"
   ```
   Smaller, faster-loading binary. (Verify Tauri builds cleanly with
   `panic = "abort"`; drop it if it conflicts.)
2. **Decouple icon extraction from first paint.** Today `get_startup_apps`
   extracts ~33 icons synchronously before returning, and the frontend awaits it
   before painting — so icons gate the bar's appearance.
   - `get_startup_apps` returns the candidate set **without icons** (fast:
     enumerate + filter + validate + annotate). The bar paints immediately.
   - Icons are fetched separately via a `get_icons(ids)` command that extracts in
     **parallel** (rayon; already a transitive dep) and returns an id→data-URL
     map; the frontend fills them in after first paint.
   - (Optional later: stream per-icon events for progressive fill.)

---

## 6. Architecture & components

New/changed (Rust, under `src-tauri/src/`):
- `detector/pe.rs` *(new)* — read a PE file's subsystem; `is_gui_subsystem(path)
  -> bool` (manual PE parse or a tiny crate). Pure-ish (file read).
- `detector/relevance.rs` *(new)* — the default filter (system-path exclusion,
  GUI-subsystem, on-disk validation, minimal name denylist). Pure predicates +
  one `enumerate_candidates()` that composes detector + filter.
- `history.rs` *(new)* — load/save `history.json`; confirmed/provisional
  classification; `record_boot()`; pruning. Pure logic over an injectable store
  for testing.
- `monitor/` — `run()` gains a **completion policy**: instant (confirmed
  complete) → quiet-period → reduced `max_wait`. Takes the confirmed/provisional
  partition as input. Settle/CPU-idle logic is **removed** as the primary signal
  (kept out; launch-based is the signal now).
- `launch.rs` — add `install_early_launch()` / `uninstall_early_launch()`
  (scheduled task via elevated self-invoke) + the existing Run-key path.
- `commands.rs` — `get_startup_apps` (no icons) + `get_icons`.
- `icons.rs` — parallel batch extraction helper.
- `lib.rs` / `main.rs` — parse CLI flags (`--install-early-launch`, etc.) early
  and short-circuit; on `Ready`, persist boot history.

Frontend (`src/`):
- `main.ts` — paint from the no-icon list, then `get_icons` → apply; consume the
  new completion (`ready`) unchanged.
- `glass/render.ts` — apply icons after initial paint; show provisional vs
  confirmed if useful (optional visual).

### Data flow
```
enumerate_candidates (enumerate → filter → on-disk validate → history annotate)
        │  confirmed / provisional partition
        ▼
frontend paints bar immediately (names, no icons)  ──▶ get_icons (parallel) ──▶ icons fill in
        │
        ▼
monitor watches process launches (match_running) → marks each candidate launched
        │
        ▼
done = instant when all CONFIRMED launched  (else quiet-period; else max_wait)
        ▼
completion flow (pulse → fade → "✓ Ready (took Ns)") → record boot history + prune → exit
```

---

## 7. Persistence

`%AppData%\StartupLoadingBar\history.json` (next to `config.toml`):
```json
{
  "boot_counter": 12,
  "entries": {
    "c:\\users\\u\\appdata\\local\\discord\\update.exe": {
      "recent": [true, true, false, true, true],
      "last_present_boot": 12,
      "avg_launch_secs": 9
    }
  }
}
```
Corrupt/missing → treated as first boot (all provisional). `recent` is a rolling
window (length 5). `avg_launch_secs` is informational for now (Phase 2 may
visualize predicted pacing).

---

## 8. Error handling
- PE subsystem unreadable → include the app (fail open).
- Exe missing on disk → exclude (this is the ghost guard).
- History unreadable/corrupt → start fresh (first-boot behavior); never crash.
- Elevated task registration declined/fails → report; remain on the `Run` key.
- All schtasks/registry/file I/O stays **off the main thread** (already the case).

---

## 9. Testing strategy
- **Relevance (pure):** filter predicates (system path, GUI-subsystem flag,
  name denylist); `is_gui_subsystem` against known GUI vs console test exes
  (e.g. a Windows GUI exe vs a console one); on-disk validation.
- **History (pure):** confirmed/provisional classification from fixture windows;
  `record_boot` updates + rolling-window truncation; pruning of absent entries;
  corrupt-file → defaults.
- **Completion state machine (pure):** given a confirmed set + a sequence of
  launch events → fires instantly on confirmed-complete; falls back to
  quiet-period when a confirmed app never launches; backstop on total stall.
- **Commands/icons:** `get_startup_apps` returns no icons + well-formed;
  `get_icons` parallel extraction returns a map; round-trips.
- **Early launch:** register/unregister are elevation-gated → verified manually
  (documented steps); pure parts (flag parsing, task XML/args) unit-tested.
- **Manual reboot tests:** first boot (prediction + crystallize), second boot
  (instant-done timing), after installing a new app (provisional → confirmed),
  after uninstalling (no ghost). Tune the quiet-period / backstop / confirmed
  thresholds from observed data.

---

## 10. Deferred to Phase 2 (Control Center companion app)
The Phase 2 spec should be expanded to make this app a headline deliverable:
- **Startup-program manager:** list every detected autostart entry; enable/disable;
  reorder; our own surfacing of what Windows buries.
- **Relevance override (toggle list):** force-include (e.g. tray apps), force-hide;
  persisted; overrides heuristics + learning.
- **Settings screen** + **theme picker/customization** (existing Phase 2 scope).
- **Polished "Enable early launch" (UAC) toggle** (replaces the Phase 1E scripts).
- **Richer learning/visualization:** predicted pacing from `avg_launch_secs`, etc.

---

## 11. Open questions / tuning (resolve with real boot data)
- Confirmed rule thresholds (window length, ≥2/5 vs last-boot).
- Quiet-period length (~10–15s) and reduced `max_wait` (~60s).
- Name-pattern denylist contents (keep minimal).
- Whether to remove the `Run` key when the task is active (proposed: yes).
- Scheduled-task priority beyond `/rl highest` (XML `<Priority>`) — only if
  measurement shows we still land too late.
