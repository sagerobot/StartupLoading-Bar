# Dynamic Bar Reordering — Launched Apps Slide Left ("true loading bar feel")

**Date:** 2026-06-22
**Status:** Designed, approved — ready for implementation plan
**Parent:** `2026-06-17-startup-loading-bar-overview.md`

---

## Goal

Today the overlay renders startup apps in a **fixed preset order**. As apps
launch in whatever order they actually start, their "done" segments light up *in
place*, leaving gaps (done / pending / pending / done). It doesn't feel like a
loading bar.

Make launched apps **slide left into a gap-free completed cluster**, so the fill
line marches rightward like a real progress bar. Additionally, **learn each
app's typical launch order** from boot history and start the bar in that order,
so apps only nudge a little instead of leaping across the bar by chance.

---

## Behavior (agreed)

- **All segments stay visible.** The bar keeps its width; nothing falls away
  mid-run. (Pending/never-launched apps are swept into the cluster at the end.)
- **Completed apps pack left, gap-free; pending wait on the right.** Render order
  is `launchedOrder ++ remainingPending`.
- **Locked once landed.** A completed app locks into place in launch order and
  never moves again. Only not-yet-launched (pending) apps reflow. This avoids
  jitter from already-done items shuffling.
- **"Current" = leftmost pending** (the actively-loading boundary segment).
- **History-informed initial order.** The bar starts in predicted launch order so
  travel is minimal; it gets calmer over the first few boots as ranks are learned
  (same learning curve completion has).

### Visual model

```
NOW (fixed slots, gaps):
[✓ Steam][  Discord ][ Battle.net][✓ Claude ][ LM Studio]
   done     pending     pending      done       pending      ← scattered

TARGET (launched pack left, fill grows rightward):
[✓ Steam][✓ Claude][▸ Discord][ Battle.net][ LM Studio]
  └──── done, no gaps ────┘  ▲ current     └── pending ──┘
```

---

## Architecture

The feature splits cleanly into a **backend "learn + serve order"** part (Rust)
and a **frontend "reflow + animate"** part (TypeScript). They communicate only
through the existing interfaces: `get_startup_apps` returns apps already in
predicted order; `monitor-event` `app-launched` events drive the slide. No new
IPC surface.

### 1. Backend — learn launch order

**`monitor/mod.rs`**
- `RunOutcome` gains `order: Vec<String>` — candidate ids in the order they were
  first observed launched. The monitor already detects launches tick-by-tick
  (`detect_launched`); accumulate a `Vec` of first-seen ids alongside the
  existing `launched` set. Within a single tick, preserve detection order.

**`history.rs`**
- `EntryHistory` gains `launch_ranks: Vec<u32>` — a rolling window (cap `WINDOW`,
  the existing constant) of this app's launch **rank** (0-based position in that
  boot's `order`) for boots in which it launched. Boots where it didn't launch
  add nothing to this vec.
- `record_boot` signature changes from `(candidate_ids, launched: &HashSet)` to
  `(candidate_ids, order: &[String])`, where `order` is the launched ids in
  first-seen sequence. Launched-membership is derived from `order` (so existing
  `recent: Vec<bool>` recording is preserved), and each launched app's rank (its
  index in `order`) is appended to `launch_ranks`, capping the window.
- New method `predicted_order(&self, candidate_ids: &[String]) -> Vec<String>`:
  - For each id, `avg_rank = mean(launch_ranks)` if non-empty, else "unknown".
  - Sort: ids **with** history by `avg_rank` ascending; ids **without** history
    after them, preserving the input (enumeration) order. Ties preserve input
    order (stable sort).

**`lib.rs`**
- Update the `record_boot` call to pass the new ordered launches from
  `RunOutcome`.

### 2. Backend — serve pre-sorted

**`commands.rs`**
- `get_startup_apps` loads `BootHistory`, computes `predicted_order(ids)`, and
  returns `AppView`s in that order. `AppView` shape is unchanged (the frontend
  just receives a better initial order). Classification (confirmed/provisional)
  is unchanged.

### 3. Frontend — reflow + animate

**`render.ts`** (`GlassRenderer`)
- Replace the `paint()` `innerHTML = ""` rebuild with **stable per-app nodes**:
  create one element per app id on `setApps`, keep them in a `Map<id, HTMLElement>`,
  and on each update only (a) recompute each node's position and (b) toggle state
  classes. Destroying/recreating nodes every update is what prevents animation.
- Track `launchedOrder: string[]` (append-only; `markLaunched` pushes the id the
  first time it's seen).
- **Render order** = `launchedOrder` followed by the remaining ids in the given
  (predicted) order. Compute each id's index in this sequence.
- Position each node absolutely at `transform: translateX(index * segmentWidth)`.
  A CSS `transition: transform` animates the slide when an index changes.
- "Current" class → the first pending id (leftmost pending).
- `showReady` marks all done; remaining pending append to `launchedOrder` (in
  their current pending order) so they slide into the cluster, then the existing
  pulse/fade/chip sequence runs.

**`glass.css`**
- Bar (`#bar`) becomes the positioning context (`position: relative`); segments
  become `position: absolute` with fixed width = `segmentWidth` and
  `transition: transform 250ms ease-out`.
- Wrap the transition in `@media (prefers-reduced-motion: reduce) { transition:
  none; }` so reduced-motion users get instant repositioning.

---

## Data flow

```
boot:
  enumerate_candidates ──ids──> BootHistory.predicted_order ──> get_startup_apps
        └─> AppView[] (predicted order) ──> renderer.setApps (stable nodes)

run (monitor thread):
  detect_launched (per tick) ──app-launched events──> renderer.markLaunched(id)
        └─> launchedOrder.push(id) ──> recompute indices ──> translateX (CSS slide)
  RunOutcome { launched, order, elapsed } ──> history.record_boot ──> save
        └─> learns launch_ranks for next boot's predicted_order
```

---

## Testing strategy

**Rust (unit):**
- `predicted_order`: apps with history sort by average rank ascending; no-history
  apps sort last in enumeration order; ties are stable.
- `record_boot`: launched apps get their correct rank appended; the window caps
  at `WINDOW`; apps that didn't launch get no rank entry; `recent` bools still
  recorded as before.

**TypeScript (unit):**
- A pure `renderOrder(givenOrder: string[], launchedOrder: string[]): string[]`:
  - launched ids come first, in launch order; pending preserve given order; no
    gaps; an already-launched id keeps its index when a later app launches
    (locked-once-landed).

**Manual:** reboot and watch — segments slide left smoothly, completed cluster is
gap-free, no jitter on landed items; calmer ordering after a few boots.

---

## Out of scope

- Variable-width segments / FLIP (segments stay uniform width).
- Any change to completion logic, launch mechanism, or theming.
- Time-based (vs rank-based) ordering.

## Done =

On boot the overlay appears, segments slide left into a gap-free completed
cluster as each app launches (the fill line marching right), already-completed
apps stay put, and after a few boots apps start near their eventual positions so
motion is minimal. Reduced-motion users get instant repositioning.
