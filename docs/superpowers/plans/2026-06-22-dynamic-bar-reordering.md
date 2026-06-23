# Dynamic Bar Reordering Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Launched apps slide left into a gap-free completed cluster (true loading-bar feel), and the bar starts in each app's learned typical launch order so motion is minimal.

**Architecture:** Backend (Rust) learns each app's launch *rank* per boot and serves `get_startup_apps` pre-sorted by average rank. Frontend (TS) keeps stable per-app DOM nodes and repositions them via `translateX` with a CSS transition; render order is `launchedOrder ++ remainingPending` (locked-once-landed).

**Tech Stack:** Tauri v2, Rust (serde, winreg, sysinfo), vanilla TypeScript + Vite, Vitest.

## Global Constraints

- No new dependencies (Cargo or npm).
- Rust tests: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`
- TS tests: `npx vitest run <file>`
- Production build (what the user reboot-tests): `npm run tauri build` — the onlogon task already points at `src-tauri/target/release/startup-loading-bar.exe`.
- TDD: write the failing test, watch it fail, minimal code, watch it pass, commit.
- Commit after each task.
- Spec: `docs/superpowers/specs/2026-06-22-dynamic-bar-reordering-design.md`.

---

### Task 1: Backend — learn launch rank + predicted order

**Files:**
- Modify: `src-tauri/src/history.rs`

**Interfaces:**
- Consumes: nothing new.
- Produces:
  - `EntryHistory.launch_ranks: Vec<u32>` (rolling window of launch ranks).
  - `BootHistory::record_boot(&mut self, candidate_ids: &[String], order: &[String])` — **signature changed** (was `launched: &HashSet<String>`); `order` is launched ids in first-seen sequence.
  - `BootHistory::predicted_order(&self, candidate_ids: &[String]) -> Vec<String>`.

- [ ] **Step 1: Add the `launch_ranks` field**

In `src-tauri/src/history.rs`, change the `EntryHistory` struct:

```rust
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct EntryHistory {
    /// Rolling window of recent boots (oldest first): did this entry launch?
    pub recent: Vec<bool>,
    pub last_present_boot: u64,
    /// Rolling window of this entry's launch RANK (0-based position in the
    /// boot's launch order), for boots in which it launched. Used to predict
    /// startup order so the bar starts apps near their eventual positions.
    #[serde(default)]
    pub launch_ranks: Vec<u32>,
}
```

(`#[serde(default)]` keeps older `history.json` files loadable.)

- [ ] **Step 2: Write the failing tests**

In the `tests` module of `src-tauri/src/history.rs`, add:

```rust
    #[test]
    fn record_boot_stores_launch_rank() {
        let mut h = BootHistory::default();
        // order [c, a]: c rank 0, a rank 1, b never launched
        h.record_boot(&ids(&["a", "b", "c"]), &ids(&["c", "a"]));
        assert_eq!(h.entries["c"].launch_ranks, vec![0]);
        assert_eq!(h.entries["a"].launch_ranks, vec![1]);
        assert!(h.entries["b"].launch_ranks.is_empty());
    }

    #[test]
    fn launch_ranks_window_caps_at_five() {
        let mut h = BootHistory::default();
        for _ in 0..7 {
            h.record_boot(&ids(&["a"]), &ids(&["a"]));
        }
        assert!(h.entries["a"].launch_ranks.len() <= 5);
    }

    #[test]
    fn predicted_order_sorts_by_average_launch_rank() {
        let mut h = BootHistory::default();
        h.record_boot(&ids(&["a", "b"]), &ids(&["b", "a"])); // b rank0, a rank1
        assert_eq!(h.predicted_order(&ids(&["a", "b"])), ids(&["b", "a"]));
    }

    #[test]
    fn predicted_order_puts_no_history_apps_last_in_input_order() {
        let mut h = BootHistory::default();
        h.record_boot(&ids(&["a", "b"]), &ids(&["a"])); // only a launched
        // a has history -> first; b has none -> after, keeping input order
        assert_eq!(h.predicted_order(&ids(&["b", "a"])), ids(&["a", "b"]));
    }
```

- [ ] **Step 3: Update the existing tests to the new `record_boot` signature**

Still in `src-tauri/src/history.rs` tests, replace the `&set(...)` second argument with an ordered `&ids(...)` slice in these four tests:

```rust
    #[test]
    fn launched_last_boot_is_confirmed() {
        let mut h = BootHistory::default();
        h.record_boot(&ids(&["a", "b"]), &ids(&["a"])); // a launched, b didn't
        let c = h.classify(&ids(&["a", "b"]));
        assert!(c.confirmed.contains("a"));
        assert!(c.provisional.contains("b"));
    }

    #[test]
    fn confirmed_if_two_of_last_five() {
        let mut h = BootHistory::default();
        h.record_boot(&ids(&["a"]), &ids(&["a"]));
        h.record_boot(&ids(&["a"]), &ids(&[]));
        h.record_boot(&ids(&["a"]), &ids(&["a"]));
        h.record_boot(&ids(&["a"]), &ids(&[]));
        let c = h.classify(&ids(&["a"]));
        assert!(c.confirmed.contains("a"));
    }

    #[test]
    fn record_boot_prunes_absent_entries_and_caps_window() {
        let mut h = BootHistory::default();
        for _ in 0..7 { h.record_boot(&ids(&["a"]), &ids(&["a"])); }
        assert!(h.entries["a"].recent.len() <= 5);
        h.record_boot(&ids(&["b"]), &ids(&["b"]));
        assert!(!h.entries.contains_key("a"), "a should be pruned");
        assert!(h.entries.contains_key("b"));
    }

    #[test]
    fn save_load_round_trip() {
        let dir = std::env::temp_dir().join(format!("slb_hist_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.json");
        let mut h = BootHistory::default();
        h.record_boot(&ids(&["a"]), &ids(&["a"]));
        h.save_to(&path).unwrap();
        let back = BootHistory::load_from(&path);
        assert_eq!(back.boot_counter, h.boot_counter);
        assert!(back.entries.contains_key("a"));
        let _ = std::fs::remove_dir_all(&dir);
    }
```

(The `set` helper is still used by the `classify` assertions, so leave it.)

- [ ] **Step 4: Run the tests to verify they fail**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib history`
Expected: compile error / FAIL — `record_boot` still takes a `HashSet`, `launch_ranks`/`predicted_order` referenced but the new signature & method don't exist yet.

- [ ] **Step 5: Rewrite `record_boot` and add `predicted_order`**

In `src-tauri/src/history.rs`, replace the existing `record_boot` with:

```rust
    /// Record this boot's results for the given candidates, bump the boot
    /// counter, and prune history for anything not in `candidate_ids`.
    /// `order` is the launched ids in first-seen sequence; an app's rank is its
    /// index in `order`.
    pub fn record_boot(&mut self, candidate_ids: &[String], order: &[String]) {
        self.boot_counter += 1;
        let rank_of: HashMap<&String, u32> =
            order.iter().enumerate().map(|(i, id)| (id, i as u32)).collect();
        let present: HashSet<&String> = candidate_ids.iter().collect();
        for id in candidate_ids {
            let e = self.entries.entry(id.clone()).or_default();
            e.recent.push(rank_of.contains_key(id));
            if e.recent.len() > WINDOW {
                let excess = e.recent.len() - WINDOW;
                e.recent.drain(0..excess);
            }
            if let Some(&r) = rank_of.get(id) {
                e.launch_ranks.push(r);
                if e.launch_ranks.len() > WINDOW {
                    let excess = e.launch_ranks.len() - WINDOW;
                    e.launch_ranks.drain(0..excess);
                }
            }
            e.last_present_boot = self.boot_counter;
        }
        // Prune entries no longer among the candidates (uninstalled/filtered).
        self.entries.retain(|id, _| present.contains(id));
    }

    /// Candidate ids sorted by predicted launch order: apps with launch-rank
    /// history come first (by ascending average rank), then apps with no history
    /// in their input order. Ties keep input order (stable).
    pub fn predicted_order(&self, candidate_ids: &[String]) -> Vec<String> {
        let mut with_history: Vec<(f64, usize, String)> = Vec::new();
        let mut without: Vec<String> = Vec::new();
        for (i, id) in candidate_ids.iter().enumerate() {
            match self.entries.get(id) {
                Some(e) if !e.launch_ranks.is_empty() => {
                    let sum: u32 = e.launch_ranks.iter().sum();
                    let avg = sum as f64 / e.launch_ranks.len() as f64;
                    with_history.push((avg, i, id.clone()));
                }
                _ => without.push(id.clone()),
            }
        }
        with_history.sort_by(|a, b| {
            a.0.partial_cmp(&b.0)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.1.cmp(&b.1))
        });
        let mut out: Vec<String> = with_history.into_iter().map(|(_, _, id)| id).collect();
        out.extend(without);
        out
    }
```

- [ ] **Step 6: Run the tests to verify they pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib history`
Expected: PASS (all history tests).

- [ ] **Step 7: Commit**

```bash
git add src-tauri/src/history.rs
git commit -m "feat(history): record launch rank and expose predicted_order"
```

---

### Task 2: Backend — monitor records launch order; wire into history

**Files:**
- Modify: `src-tauri/src/monitor/mod.rs`
- Modify: `src-tauri/src/lib.rs`

**Interfaces:**
- Consumes: `BootHistory::record_boot(candidate_ids, order)` from Task 1.
- Produces: `RunOutcome.order: Vec<String>` — launched ids in first-seen sequence.

- [ ] **Step 1: Add `order` to `RunOutcome`**

In `src-tauri/src/monitor/mod.rs`, change the struct:

```rust
/// What actually launched this run (for boot-history recording).
pub struct RunOutcome {
    pub launched: HashSet<String>,
    /// Launched ids in first-seen order (drives learned launch-order ranking).
    pub order: Vec<String>,
    pub elapsed_secs: u64,
}
```

- [ ] **Step 2: Accumulate first-seen order in `run`**

In `src-tauri/src/monitor/mod.rs`, in `run`, add an `order` vec and extend it as launches are seen. Replace the body from the `let mut launched` line through the `RunOutcome { ... }` return with:

```rust
    let mut launched: HashSet<String> = HashSet::new();
    let mut order: Vec<String> = Vec::new();
    let mut tracker = CompletionTracker::new(confirmed, cfg.quiet_ticks, cfg.backstop_ticks);

    let mut sys = System::new_all();
    sys.refresh_all();

    // Reconcile already-running processes as the first tick's launches.
    let mut first = detect_launched(&sys, expected, &mut launched, &mut sink);
    order.extend(first.iter().cloned());
    sink(MonitorEvent::Progress { done: launched.len(), total });

    loop {
        if tracker.update(&std::mem::take(&mut first)) {
            break;
        }
        std::thread::sleep(cfg.interval);
        sys.refresh_processes(sysinfo::ProcessesToUpdate::All, true);

        let newly = detect_launched(&sys, expected, &mut launched, &mut sink);
        if !newly.is_empty() {
            order.extend(newly.iter().cloned());
            sink(MonitorEvent::Progress { done: launched.len(), total });
        }
        if tracker.update(&newly) {
            break;
        }
    }

    let elapsed_secs = start.elapsed().as_secs();
    sink(MonitorEvent::Ready { elapsed_secs });
    RunOutcome { launched, order, elapsed_secs }
```

- [ ] **Step 3: Record the order in `lib.rs`**

In `src-tauri/src/lib.rs`, change the record_boot call:

```rust
                history.record_boot(&ids, &outcome.order);
```

- [ ] **Step 4: Verify it compiles and all tests pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`
Expected: PASS (55+ tests). No new unit test here — `run()` requires live processes and is not unit-tested in this codebase; Task 1's tests cover that `record_boot(order)` produces correct ranks, and this task only feeds it the sequence. Correct first-seen ordering is confirmed in the manual reboot test at the end.

- [ ] **Step 5: Commit**

```bash
git add src-tauri/src/monitor/mod.rs src-tauri/src/lib.rs
git commit -m "feat(monitor): record first-seen launch order for ranking"
```

---

### Task 3: Backend — serve apps in predicted order

**Files:**
- Modify: `src-tauri/src/commands.rs`

**Interfaces:**
- Consumes: `BootHistory::predicted_order` (Task 1), `BootHistory::classify` (existing).
- Produces: `get_startup_apps` returns `Vec<AppView>` in predicted order (shape unchanged).

- [ ] **Step 1: Reorder candidates by predicted order**

In `src-tauri/src/commands.rs`, replace the `get_startup_apps` function body with:

```rust
#[tauri::command]
pub fn get_startup_apps(paths: tauri::State<AppPaths>) -> Vec<AppView> {
    let candidates = enumerate_candidates();
    let ids: Vec<String> = candidates.iter().map(|a| a.id.clone()).collect();
    let history = BootHistory::load();
    let confirmation = history.classify(&ids);
    let predicted = history.predicted_order(&ids);

    *paths.0.lock().unwrap() =
        candidates.iter().map(|a| (a.id.clone(), a.exe_path.clone())).collect();

    // Reorder candidates to the predicted launch order so the bar starts apps
    // near their eventual positions.
    let mut by_id: HashMap<String, crate::detector::types::ExpectedApp> =
        candidates.into_iter().map(|a| (a.id.clone(), a)).collect();

    predicted
        .into_iter()
        .filter_map(|id| {
            by_id.remove(&id).map(|a| AppView {
                provisional: confirmation.provisional.contains(&a.id),
                id: a.id,
                name: a.name,
            })
        })
        .collect()
}
```

(`HashMap` is already imported at the top of `commands.rs`.)

- [ ] **Step 2: Verify it compiles and all tests pass**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`
Expected: PASS. Ordering correctness is covered by Task 1's `predicted_order` tests; this is the thin wiring that applies it. (`get_startup_apps` needs `tauri::State`, so it is verified by build + the manual reboot test, consistent with the rest of `commands.rs`.)

- [ ] **Step 3: Commit**

```bash
git add src-tauri/src/commands.rs
git commit -m "feat(commands): serve startup apps in predicted launch order"
```

---

### Task 4: Frontend — pure render-order function

**Files:**
- Create: `src/glass/order.ts`
- Create: `src/glass/order.test.ts`

**Interfaces:**
- Produces: `renderOrder(givenOrder: string[], launchedOrder: string[]): string[]`.

- [ ] **Step 1: Write the failing tests**

Create `src/glass/order.test.ts`:

```typescript
import { describe, it, expect } from "vitest";
import { renderOrder } from "./order";

describe("renderOrder", () => {
  it("packs launched left in launch order; pending keep given order; no gaps", () => {
    expect(renderOrder(["a", "b", "c", "d", "e"], ["c", "e"]))
      .toEqual(["c", "e", "a", "b", "d"]);
  });

  it("keeps a landed app's index when a later app launches (locked once landed)", () => {
    expect(renderOrder(["a", "b", "c"], ["b"])).toEqual(["b", "a", "c"]);
    expect(renderOrder(["a", "b", "c"], ["b", "c"])).toEqual(["b", "c", "a"]);
  });

  it("preserves launch order within the completed cluster", () => {
    expect(renderOrder(["a", "b", "c"], ["c", "a"])).toEqual(["c", "a", "b"]);
  });

  it("ignores launched ids not in the given set", () => {
    expect(renderOrder(["a", "b"], ["x", "a"])).toEqual(["a", "b"]);
  });

  it("returns the given order when nothing has launched", () => {
    expect(renderOrder(["a", "b", "c"], [])).toEqual(["a", "b", "c"]);
  });
});
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `npx vitest run src/glass/order.test.ts`
Expected: FAIL — cannot resolve `./order` / `renderOrder` not defined.

- [ ] **Step 3: Write the implementation**

Create `src/glass/order.ts`:

```typescript
/**
 * Render order for the bar: completed apps packed left in the order they
 * launched, then not-yet-launched apps in their given (predicted) order. No
 * gaps. Launched ids not present in `givenOrder` are ignored.
 */
export function renderOrder(givenOrder: string[], launchedOrder: string[]): string[] {
  const launchedSet = new Set(launchedOrder);
  const known = new Set(givenOrder);
  const launched = launchedOrder.filter((id) => known.has(id));
  const pending = givenOrder.filter((id) => !launchedSet.has(id));
  return [...launched, ...pending];
}
```

- [ ] **Step 4: Run the tests to verify they pass**

Run: `npx vitest run src/glass/order.test.ts`
Expected: PASS (5 tests).

- [ ] **Step 5: Commit**

```bash
git add src/glass/order.ts src/glass/order.test.ts
git commit -m "feat(glass): pure renderOrder (launched-left, gap-free, locked)"
```

---

### Task 5: Frontend — stable nodes, sliding animation, CSS

**Files:**
- Modify: `src/glass/render.ts`
- Modify: `src/glass/glass.css`

**Interfaces:**
- Consumes: `renderOrder` (Task 4), `computeLayout` (existing).
- Produces: same public `GlassRenderer` API (`setApps`, `markLaunched`, `applyIcons`, `showReady`) — no change for `main.ts`.

- [ ] **Step 1: Rewrite `render.ts` to use stable, repositionable nodes**

Replace the entire contents of `src/glass/render.ts` with:

```typescript
import { computeLayout } from "./layout";
import { renderOrder } from "./order";

export interface AppView { id: string; name: string; provisional: boolean; }

/** App config shape shared with the Rust `get_config` command. */
export interface Config {
  enabled: boolean;
  theme: string;
  confirmation_linger_secs: number;
  run_at_login: boolean;
  compression_mode: string;
}

interface SegNode { el: HTMLElement; img: HTMLImageElement; }

export class GlassRenderer {
  private bar: HTMLElement;
  private apps: AppView[] = [];
  private given: string[] = [];
  private launchedOrder: string[] = [];
  private launched = new Set<string>();
  private nodes = new Map<string, SegNode>();
  private icons = new Map<string, string>();
  private segW = 0;

  constructor(bar: HTMLElement) { this.bar = bar; }

  setApps(apps: AppView[]) {
    this.apps = apps;
    this.given = apps.map((a) => a.id);
    this.launchedOrder = [];
    this.launched = new Set();
    this.relayout();
    this.buildNodes();
    this.paint();
  }

  markLaunched(id: string) {
    if (!this.nodes.has(id) || this.launched.has(id)) return; // unknown or counted
    this.launched.add(id);
    this.launchedOrder.push(id);
    this.paint();
  }

  applyIcons(icons: Record<string, string>) {
    for (const [id, url] of Object.entries(icons)) {
      this.icons.set(id, url);
      const node = this.nodes.get(id);
      if (node) { node.img.src = url; node.img.style.display = "block"; }
    }
  }

  /** Completion sequence: sweep remaining apps into the cluster, pulse, fade the
   *  bar, then show the "Ready" chip which auto-dismisses after `lingerSecs`. */
  showReady(elapsedSecs: number, lingerSecs: number, onDismiss: () => void) {
    for (const id of renderOrder(this.given, this.launchedOrder)) {
      if (!this.launched.has(id)) { this.launched.add(id); this.launchedOrder.push(id); }
    }
    this.paint();
    this.bar.classList.add("alldone");

    window.setTimeout(() => this.bar.classList.add("fading"), 800);

    window.setTimeout(() => {
      this.bar.style.display = "none";
      const chip = this.ensureChip(elapsedSecs);
      chip.classList.add("show");

      // Guard so click + auto-dismiss timeout can't both fire onDismiss.
      let dismissed = false;
      const dismiss = () => {
        if (dismissed) return;
        dismissed = true;
        chip.classList.add("fading");
        window.setTimeout(onDismiss, 500);
      };
      chip.addEventListener("click", dismiss, { once: true });
      window.setTimeout(dismiss, Math.max(lingerSecs, 1) * 1000);
    }, 1400);
  }

  private ensureChip(elapsedSecs: number): HTMLElement {
    let chip = document.getElementById("chip");
    if (!chip) {
      chip = document.createElement("div");
      chip.id = "chip";
      document.body.appendChild(chip);
    }
    chip.textContent = `✓ Ready (took ${Math.round(elapsedSecs)}s)`;
    return chip;
  }

  private relayout() {
    const { barWidth, segmentWidth } = computeLayout({
      appCount: this.apps.length,
      monitorWidth: window.screen.width,
    });
    this.bar.style.width = `${barWidth}px`;
    this.segW = segmentWidth;
    this.bar.classList.toggle("compressed", segmentWidth < 90);
  }

  /** Create one stable node per app (once) so positions can animate. */
  private buildNodes() {
    this.bar.innerHTML = "";
    this.nodes.clear();
    for (const app of this.apps) {
      const el = document.createElement("div");
      el.className = "seg pending";
      const img = document.createElement("img");
      img.alt = "";
      img.style.display = "none";
      const existing = this.icons.get(app.id);
      if (existing) { img.src = existing; img.style.display = "block"; }
      el.appendChild(img);
      const nm = document.createElement("span");
      nm.className = "nm";
      nm.textContent = app.name;
      el.appendChild(nm);
      this.bar.appendChild(el);
      this.nodes.set(app.id, { el, img });
    }
  }

  /** Reposition every node to its slot in the current render order and set its
   *  state class. Completed apps pack left (launch order); the leftmost pending
   *  is "current". Position is driven by CSS transition on `transform`. */
  private paint() {
    const order = renderOrder(this.given, this.launchedOrder);
    const firstPending = order.find((id) => !this.launched.has(id));
    order.forEach((id, idx) => {
      const node = this.nodes.get(id);
      if (!node) return;
      const app = this.apps.find((a) => a.id === id);
      const state = this.launched.has(id)
        ? "done"
        : id === firstPending
          ? "current"
          : "pending";
      node.el.className = `seg ${state}${app?.provisional ? " provisional" : ""}`;
      node.el.style.width = `${this.segW}px`;
      node.el.style.transform = `translateX(${idx * this.segW}px)`;
    });
  }
}
```

- [ ] **Step 2: Update the CSS for absolute, animated segments**

In `src/glass/glass.css`, replace the `.seg` base rule (the block starting `.seg {` through its closing `}`, and the `.seg:last-child` line) with:

```css
/* Each segment is absolutely positioned and slides via a transform transition,
   so launched apps animate left into the completed cluster. Width is set per
   node from the computed segment width; box-sizing keeps it exact. */
.seg {
  position: absolute; top: 0; left: 0; height: 100%; box-sizing: border-box;
  display: flex; flex-direction: column; align-items: center; justify-content: center;
  gap: 4px; padding: 6px 6px; color: #cbd4e0; text-align: center;
  border-right: 1px solid rgba(0,0,0,.22);
  transition: transform .25s ease-out, color .3s ease;
}
@media (prefers-reduced-motion: reduce) {
  .seg { transition: color .3s ease; }
}
```

(Removed `flex: 1 1 0; min-width: 0;` — width is now explicit — and dropped the `.seg:last-child` border removal, which no longer maps to the rightmost segment once nodes reorder. A faint 1px edge inside the rounded, `overflow:hidden` bar is negligible.)

- [ ] **Step 3: Run the frontend tests**

Run: `npx vitest run`
Expected: PASS (layout + order tests; no regressions).

- [ ] **Step 4: Build the production app**

Run: `npm run tauri build`
Expected: build succeeds; `src-tauri/target/release/startup-loading-bar.exe` is ~4–5 MB (the real app, not a stub).

- [ ] **Step 5: Manual verification (reboot test)**

Restart (clean boot). Confirm: the overlay appears first; as each app launches its segment slides left into a gap-free completed cluster; already-completed segments stay put (no jitter); the leftmost pending shows the "current" shimmer. Note that the *first* boot after shipping may still jump a bit until launch ranks are learned, calming over the next few boots.

- [ ] **Step 6: Commit**

```bash
git add src/glass/render.ts src/glass/glass.css
git commit -m "feat(glass): slide launched apps left into a gap-free cluster"
```

---

## Self-Review

**Spec coverage:**
- All segments stay / pack left / locked-once-landed → Task 4 (`renderOrder`) + Task 5 (`paint`).
- "Current" = leftmost pending → Task 5 `paint`.
- History-informed initial order → Task 1 (`predicted_order`, `launch_ranks`) + Task 2 (record order) + Task 3 (serve sorted).
- Animation (absolute + translateX + transition) + reduced-motion → Task 5 CSS.
- Edge: never-launched swept at completion → Task 5 `showReady`; first-boot no-history → covered (predicted_order returns enumeration order; animation still runs).
- Testing strategy (Rust `predicted_order`/`record_boot`; TS `renderOrder`) → Tasks 1 and 4.

**Placeholder scan:** none — every step has concrete code/commands.

**Type consistency:** `record_boot(candidate_ids, order: &[String])` used identically in Tasks 1–3; `RunOutcome.order: Vec<String>` produced in Task 2, consumed in lib.rs; `renderOrder(givenOrder, launchedOrder)` defined in Task 4, used in Task 5; `segW` set in `relayout`, read in `paint`.
