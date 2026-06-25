# Startup Manager — Design

**Date:** 2026-06-24
**Status:** Designed, not started
**Author:** sagerobot + Claude
**Parent:** `2026-06-17-startup-loading-bar-overview.md`

---

## Goal

A **Startup Manager** in the Control Center that lists every detected autostart
entry and lets you, per entry:

- **Rename** the label shown in the loading bar (the explicit ask — detected
  names are often long or have extra junk).
- **Hide** the entry from the loading bar (still starts in Windows; just not
  shown).
- **Enable / disable** the entry in Windows itself (the reversible Task-Manager
  mechanism), with anti-cheat and admin-only entries shown but locked.

## The core need

"I want to manage my startup apps from the app — and especially rename the entry
shown in the loading bar, because the detected names are sometimes long or have
extra stuff."

---

## Non-goals (this build)

- Adding or removing autostart entries (only toggling existing ones).
- Reordering the bar.
- Toggling all-users (HKLM) or scheduled-task entries (would need elevation).
- A separate window/page — the manager is a card in the existing Control Center.

---

## Architecture

Five units. The detector already reads autostart entries and parses the
`StartupApproved` enable/disable flag; we add a manager-specific enumeration (that
keeps disabled entries and the toggle key), the `StartupApproved` *write*, two
config overrides, the commands, and the UI.

### 1. Enable/disable mechanism — `StartupApproved` flags

"Disable" writes the same reversible flag Task Manager's Startup tab uses: a
12-byte `REG_BINARY` under
`HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\{Run|Run32|StartupFolder}`,
value name = the Run value name (Run/Run32) or the `.lnk` filename (StartupFolder).
First byte `0x02` = enabled, `0x03` = disabled (remaining 11 bytes zero — Windows
stores a disable timestamp there but it isn't required for the flag to take
effect). The detector already *parses* this (`registry.rs::startup_approved_disabled`,
even = enabled / odd = disabled); we add the write.

Why this mechanism: non-destructive, reversible, non-elevated for user-scope
entries, and identical to what Windows itself does — so our state and Task
Manager's stay in sync. (Rejected: deleting/recreating the Run value — destructive
and lossy; Task Scheduler API — needs elevation.)

### 2. Safety model — toggle classes + protected override

Each entry is classified **server-side** into a toggle class:

- **`user`** — HKCU Run / Run32 / per-user Startup folder, not anti-cheat →
  toggleable (we can write its `StartupApproved` flag without elevation).
- **`admin`** — HKLM/all-users Run, common Startup folder, or scheduled logon task
  → locked, reason "needs admin" (toggling needs elevation we don't take).
- **`protected`** — the exe name or path matches an anti-cheat denylist
  (`vanguard`, `vgtray`, `vgc`, `riot`, `easyanticheat`, `eac`, `battleye`,
  `beservice`, `faceit`) → locked, reason "protected".

**Classification precedence:** `admin` first (if the entry isn't user-scope it
can't be toggled non-elevated regardless, so that wins), then `protected` (a
user-scope anti-cheat entry), then `user`. I.e. `toggle_class(source, protected)`
= `admin` when `source` is HKLM/all-users/scheduled; else `protected` when the
anti-cheat match hits; else `user`.

**Protected override switch.** The manager has an *"Allow toggling protected
entries"* switch:
- **Off by default**, and **session-only** — it is frontend UI state that resets
  every time the Control Center window is (re)created. Nothing risky is persisted.
- With it on, `protected` rows become interactive, but **disabling** one first
  shows a confirmation spelling out the risk ("…is an anti-cheat entry. Disabling
  it may stop games launching and could risk a ban. Disable anyway?").

**Server-side guard (defense in depth).** `set_startup_enabled(id, on, force)`
re-derives the entry's class itself (never trusts the client) and:
- `user` → allowed (force ignored).
- `protected` → allowed only when `force == true`.
- `admin` → **never** allowed (the override lifts the *safety* lock, not the
  *needs-admin* technical limit) — returns an error.
- unknown id / not found → error.

The UI lock is convenience; the command is the real gate.

### 3. Rename + hide — config overrides

`Config` gains:

```rust
#[serde(default)]
pub name_overrides: HashMap<String, String>, // stableId -> custom label
#[serde(default)]
pub hidden_apps: Vec<String>,                 // stableIds hidden from the bar
```

(Struct-level `#[serde(default)]` already makes these load as empty on old config
files; the manual `impl Default` initializes them.)

Commands: `set_startup_name(id, name)` (empty name → remove the override),
`set_startup_hidden(id, hidden)`.

The bar's existing `commands::get_startup_apps` is the only consumer that changes:
after building the `AppView` list it (a) replaces `name` with
`name_overrides[id]` when present, and (b) drops any `AppView` whose id is in
`hidden_apps`. So renames/hides show on the **real loading bar** at next boot with
**no monitor changes** — and disabled-in-Windows entries are already excluded by
the detector, so they never reach the bar.

### 4. Manager enumeration

A new `src-tauri/src/startup_manager.rs` enumerates the manageable entries —
Run/Run32 (HKCU + HKLM), Startup folders (user + common), scheduled logon tasks —
**including disabled ones** (unlike `read_run_keys`, which skips them), reusing the
detector's helpers (`exe_from_command`, `stable_id`, `display_name`, the
`StartupApproved` read, the Squirrel resolver). Each entry:

```rust
struct StartupEntry {
    id: String,            // stable id (normalized exe path) — same identity the bar uses
    detected_name: String, // the name the detector resolved
    override_name: Option<String>, // current rename, if any
    exe_path: String,
    source_label: String,  // e.g. "Run (HKCU)", "Startup folder", "Scheduled task"
    enabled: bool,         // from StartupApproved (true if no flag / even byte)
    toggle_class: String,  // "user" | "admin" | "protected"
    hidden: bool,          // in Config.hidden_apps
}
```

Mutating commands take the **id** and re-enumerate to find the matching entry's
real `StartupApproved` subkey + value name + class — the client never supplies a
raw registry key, and the class is always re-checked at write time.

Edge: two entries can share a stable id (same exe via two sources). The toggle
command toggles every `user`-class entry matching the id (so "disable Spotify"
disables all of Spotify's user-scope autostart points); rename/hide key on the id
and naturally cover all.

### 5. UI — Startup Manager card

A "Startup Manager" card in `control.html`, below the existing Startup deep-link
buttons (which stay). It renders a scrollable list from `list_startup_entries()`,
one row per entry:

- **Name:** an inline text field showing the override (or detected) name; commit
  on blur/Enter → `set_startup_name`. A small "reset" affordance clears it.
- **Hide/Show** toggle → `set_startup_hidden`.
- **Enable/disable** checkbox: interactive for `user` (and `protected` when the
  override is on); greyed with the reason text for locked rows. Disabling a
  `protected` entry routes through the confirm dialog.
- The **"Allow toggling protected entries"** switch sits at the top of the card
  (session-only).

After any toggle the row's `enabled`/state is refreshed from a fresh
`list_startup_entries()` so the UI reflects the real registry.

### Data flow

```
Control Center ─ list_startup_entries ─▶ rows
  Rename  ─ set_startup_name(id, name) ─▶ Config.name_overrides
  Hide    ─ set_startup_hidden(id, on) ─▶ Config.hidden_apps
  Toggle  ─ set_startup_enabled(id, on, force) ─▶ (guarded) StartupApproved write
Loading bar (boot + get_startup_apps) ─ reads name_overrides + hidden_apps
```

---

## Error handling

- `set_startup_enabled` returns an error string for: unknown id, `admin` class,
  `protected` without `force`, or a registry write failure. The UI surfaces it and
  re-reads the list (so the checkbox snaps back to the true state).
- Registry/folder enumeration is best-effort: an unreadable key/folder is skipped,
  never panics (matches the detector's existing tolerance).
- Renaming to an empty/whitespace name removes the override (falls back to the
  detected name). Names are stored verbatim; no length cap (the bar already
  truncates long names visually).
- Old config without the new fields loads with empty maps/lists (serde default).
- The protected override is never persisted, so a crash/restart always returns to
  the safe (protected) state.

---

## Testing strategy

- **Pure unit (Rust):**
  - `startup_approved_blob(on: bool) -> [u8; 12]` — `0x02…` / `0x03…`. Pairs with
    the existing `startup_approved_disabled` (round-trip: blob(true) parses
    enabled, blob(false) parses disabled).
  - `toggle_class(source, protected) -> &str` — user/admin/protected mapping for
    each `StartupSource` variant.
  - `is_protected(name, exe_path) -> bool` — matches each anti-cheat token,
    case-insensitive; rejects innocent names.
  - `apply_overrides(apps, name_overrides, hidden) -> apps` — pure helper used by
    `get_startup_apps`: renames present, hidden filtered, others untouched.
- **Integration (Rust):** the `StartupApproved` *write* round-trips against a
  **scratch HKCU subkey** the test creates and deletes (e.g.
  `…\StartupApproved\__slb_test__`), never the real Run key — write disabled, read
  back disabled, write enabled, read back enabled, clean up. `list_startup_entries`
  doesn't panic and every row has a non-empty id + a valid class.
- **Config (Rust):** round-trip with populated `name_overrides`/`hidden_apps`; old
  config loads empty.
- **Manual:** rename an app → bar shows the custom label; hide an app → gone from
  the bar; disable a benign user app → Task Manager Startup tab shows it disabled,
  re-enable restores it; confirm `admin` and `protected` rows are locked with the
  right reason; flip the override → a protected row becomes toggleable and the
  confirm dialog appears; reopen the Control Center → override is back off.

---

## Done =

From the Control Center the user sees their real startup entries, types a clean
name that then appears on the loading bar, hides the noisy ones, and disables a
user app for real (reflected in Task Manager) — while Vanguard and other anti-cheat
entries sit locked behind a deliberate, non-persisted override with a ban-risk
confirmation.
