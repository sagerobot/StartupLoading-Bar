# Startup Manager v2 — Friendly Redesign + Per-App Time & Impact (design)

_Date: 2026-06-25. Builds on shipped Startup Manager v1 (rename / hide / Windows
enable-disable with anti-cheat guard). Roadmap source of truth:
`2026-06-17-startup-loading-bar-overview.md`. Backlog entry: item 1 of
`2026-06-25-backlog-and-next-steps.md`._

## Goal

Make the Startup Manager friendly for "normies" and give every app two new,
honest data points: **when it starts** (relative to boot) and **how heavy it is**
(relative impact). Primary user job is **both, leaning A**: A = clean up what
launches with Windows (the on/off toggle is the star); B = tidy the loading bar
(hide/rename, secondary).

This single spec covers all three pieces brainstormed: **(A) per-app startup
TIME**, **(B) per-app resource IMPACT** (approximate, relative), and **(C) the
friendly UI redesign**.

## Non-goals

- Exact/absolute resource numbers. Impact is **relative and approximate** — a
  ballpark, presented as a bar + Low/Med/High, never a precise wattage/percentage.
- "How long an app takes to finish loading." We measure **when a process
  appears**, not when it is done initializing (unmeasurable reliably).
- New autostart sources, multi-monitor, or anything in backlog items 2–5.
- Persisting the anti-cheat override (stays session-only, as in v1).

---

## UX design (approved via visual companion)

One row per app, **inline** layout (everything visible at a glance), with the two
"off" actions made unmistakable by giving them **different shapes**:

```
[icon] Name  ✏️      0:38   [▰▰▱▱] MED    👁          (◉ )
                                          on bar      at startup
```

Per row, left → right:

1. **App icon** — from the existing icon extraction (`icons_for`), keyed by id.
2. **Friendly name** — resolved from the exe, not the registry value name (see
   Name resolution). A **rename pencil** (✏️) appears on row hover; clicking turns
   the name into an inline text input with a ✓ commit (deliberate edit, not an
   always-on textbox). Commit calls the existing `set_startup_name`.
3. **Startup time** — `0:38`, the average "started N s into boot" over recent
   boots. **Hover tooltip** reveals the last up-to-5 raw values
   (e.g. `41 · 36 · 39 · 38 · 36 s`). Absent when we have no timing yet.
4. **Impact** — a small **bar** (fraction of the heaviest app this view) **plus a
   Low / Med / High label**. Tooltip: "Estimated from CPU + disk activity during
   startup. Relative to your other startup apps." Absent when we have no sample.
5. **Show-on-bar control** — an **eye** icon (`👁` shown / `🚫` hidden) with a tiny
   `on bar` / `hidden` caption. Cosmetic: toggles `set_startup_hidden`. Works on
   every row, including locked ones.
6. **Starts-with-Windows control** — the primary **switch** with an `at startup`
   caption. This is the only control that actually stops an app launching; calls
   `set_startup_enabled`. For locked rows (admin/protected) the switch is greyed
   with a `🔒 protected` (or `needs admin`) caption.

**Panel header:** title "Startup Manager", subtitle "Clean up what launches with
Windows, and tidy what shows on your loading bar." A **sort control** (chips:
*Name (A–Z)* / *Startup time* / *Impact (heaviest first)*). Default **Name (A–Z)**;
the last-used choice is **persisted** and restored.

**Advanced reveal:** the anti-cheat override moves out of the always-visible top
into a collapsed **"Advanced"** disclosure, reworded from "Allow toggling protected
(anti-cheat) entries" to plain language, e.g.:
> **Let me change protected apps** — Anti-cheat helpers (like Riot Vanguard) are
> locked by default. Turning these off can stop games launching — or get you
> banned. Only flip this if you know what you're doing.
Behavior is unchanged: session-only, defaults off, re-renders rows on change.

**Dropped:** the raw `source_label` ("Run (HKCU)", etc.) is removed from the normal
row (jargon). The lock reason ("protected" / "needs admin") still shows as the
switch caption. (Source detail may live in a tooltip later; out of scope here.)

---

## Backend architecture

### Measurement — reuse the monitor loop

The readiness monitor (`monitor/mod.rs`) already runs on a background thread and
refreshes **all** processes via `sysinfo` every 500 ms across the boot window. We
piggyback per-app measurement onto that existing scan — no new polling loop.

For each tracked app (matched exactly as today in `detect_launched`), capture:

- **Start offset (TIME).** `process.start_time()` (seconds since UNIX epoch) minus
  `System::boot_time()` (seconds since UNIX epoch) → whole seconds after boot the
  process was created. This is the process's own creation time, so it is correct
  even for apps already running on our first tick (which we currently fold in as
  "first-tick launches"). Clamp negatives to 0.
- **Impact score (IMPACT).** A single scalar per app for this boot, combining CPU
  time and disk bytes used during the window. Concretely:
  `impact = cpu_ms + (disk_bytes / DISK_BYTES_PER_MS)` where `disk_bytes` =
  read+write bytes accumulated over the window and `DISK_BYTES_PER_MS` is a tuning
  constant that puts disk I/O on a comparable scale to CPU milliseconds. Exact
  `sysinfo` accessors (`disk_usage()`, cumulative CPU) are pinned during
  implementation against the locked `sysinfo` version; if an accessor is
  unavailable the term degrades to 0 rather than failing the boot.

These are gathered into the existing `RunOutcome`, which gains:
```rust
pub start_offsets: HashMap<String, u32>,   // id -> seconds after boot
pub impact_scores: HashMap<String, f64>,   // id -> raw impact score (this boot)
```
Apps we cannot probe (elevated, already exited) are simply absent from the maps.

### Persistence — extend `EntryHistory`

`history.rs::EntryHistory` gains two rolling windows (same `WINDOW = 5`, oldest
first), both `#[serde(default)]` so existing `history.json` upgrades cleanly:
```rust
#[serde(default)] pub start_offsets: Vec<u32>,   // recent "N s after boot"
#[serde(default)] pub impact_scores: Vec<f64>,   // recent raw impact scores
```
`record_boot` takes the new per-id maps and, for each candidate present this boot,
pushes its value and trims to `WINDOW` (mirroring how `launch_ranks` is handled).
Apps absent from a boot's maps don't get a push that boot (the windows track
*samples*, not boots).

### Display — extend `list_startup_entries`

`startup_manager.rs::list_startup_entries` loads `BootHistory` and attaches, per
`StartupEntry`:
```rust
pub avg_start_offset: Option<u32>,     // averaged seconds after boot
pub recent_start_offsets: Vec<u32>,    // last up-to-5 raw, for the tooltip
pub avg_impact: Option<f64>,           // averaged raw impact score
```
Bucketing to bar-fraction + Low/Med/High is **relative across the returned set**
and computed **frontend-side** (so it recomputes if rows are filtered): each row's
fraction = `avg_impact / max(avg_impact across rows)`; Low `< 1/3`, Med `< 2/3`,
High otherwise. Rows with `avg_impact = None` render with no impact chip. Same for
time: `avg_start_offset = None` → no time shown.

Icons are fetched as today via the existing `get_icons` command (id → exe_path),
called from the manager section after the list loads, so icon extraction never
blocks the row list.

### Name resolution

New `naming::friendly_name(exe_path, value_name) -> String`:
1. Prefer the **exe file stem** (`WowUp.exe` → "WowUp") — already beats the
   registry value name and fixes reverse-DNS junk like `io.wowupcf.jliddev`.
2. Fall back to a cleaned `value_name` only when there is no usable exe path.

`registry.rs` switches `detected_name` to use this resolver instead of preferring
the raw value name. (True PE `ProductName` via Win32 `GetFileVersionInfo` is a
documented future enhancement, not in this spec.) The user's explicit
`override_name` (from rename) always wins over the resolved name, unchanged.

### Config

`config.rs::Config` gains `#[serde(default)] manager_sort: String` (default
`"name"`; values `"name" | "time" | "impact"`). Read on mount to restore the sort
chip; a tiny command (`set_manager_sort`, or the existing config-write path)
persists changes. Default-on-missing keeps old configs valid.

---

## Data flow

```
boot → monitor thread (existing)
  every 500ms: sysinfo refresh
    detect_launched → also record start_offset + accumulate impact per id
  on Ready: RunOutcome { launched, order, elapsed, start_offsets, impact_scores }
  → BootHistory.record_boot(ids, order, start_offsets, impact_scores) → save

Control Center → Startup Manager section
  invoke list_startup_entries → rows incl. avg/recent time + avg impact
  invoke get_icons(id→path) → icons
  read Config.manager_sort → restore sort chip
  render rows (compute relative impact buckets client-side, sorted)
  rename ✏️ → set_startup_name   eye 👁 → set_startup_hidden
  switch → set_startup_enabled   sort chip → persist manager_sort
```

## Error handling

- **Unprobeable process** (elevated path hidden, already exited): no
  timing/impact recorded; row renders without those chips. Never guess.
- **Negative/garbage start offset** (clock skew): clamp to 0.
- **Missing `sysinfo` accessor** on the pinned version: that impact term is 0;
  boot recording continues.
- **Old `history.json` / `config.json`**: new fields default; no migration step.
- **Empty history** (first boot, fresh install): rows show name/icon/controls with
  no time or impact yet — the manager is still fully usable.

## Testing

- `naming::friendly_name`: exe stem wins over value name; reverse-DNS value name is
  not shown when an exe path exists; empty exe falls back to cleaned value name.
- Start-offset math: `start_time − boot_time`, including the clamp-to-0 case.
- Impact bucketing: fraction → Low/Med/High thresholds at 1/3, 2/3; single-app set
  (max == self) → High; all-zero set → no chips.
- `EntryHistory` round-trip with the new windows; window caps at `WINDOW`; old
  JSON without the fields loads via `#[serde(default)]`.
- `record_boot` pushes time/impact only for ids present in the boot's maps.
- `Config` round-trips `manager_sort`; missing field defaults to `"name"`.
- Frontend: sort ordering per chip; rows with `None` time/impact omit chips;
  rename commit path; eye vs switch call the right commands; locked row disables
  the switch but not the eye.

## Sequencing (for the implementation plan)

Measurement-first, then UI:
1. `naming::friendly_name` + `registry.rs` switch (friendly names everywhere).
2. `EntryHistory`/`record_boot`/`RunOutcome` + monitor capture (persist time+impact).
3. `list_startup_entries` enrichment + `Config.manager_sort`.
4. Frontend redesign: inline rows, eye/switch disambiguation, hover rename,
   time tooltip, relative impact buckets, sort chips, Advanced reveal.

## Open questions / risks

- **Impact weighting** (`DISK_BYTES_PER_MS`) is a guess until tuned on a real
  machine; the relative presentation tolerates a rough constant. Flagged for
  real-machine tuning (overview §9).
- **`sysinfo` cumulative-CPU/disk accessors**: confirm exact method names against
  the pinned version during step 2; degrade terms to 0 if missing.
