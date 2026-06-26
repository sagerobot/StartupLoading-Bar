# Animated Themeable Fill Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the per-segment fill + infinite shimmer with one continuous fill that sweeps the whole bar, driven by a smooth bounded controller, with a themeable leading edge and a user-selectable sweep feel.

**Architecture:** A single `.bar-fill` layer inside `#bar` whose width (a % of the bar) is eased toward `launchedCount/total` by a `requestAnimationFrame` loop wrapping a pure `stepFill` function; the segments become transparent content slots on top. The bright leading edge is a themeable element (color + intensity params) rendered through an isolated seam. The feel (snappy/balanced/smooth) is a config field selected in Appearance. Shared `BarRenderer` → both the real overlay and the inline preview.

**Tech Stack:** Tauri v2 (Rust + WebView2), vanilla TypeScript + Vite, Vitest (happy-dom env) + `cargo test`.

## Global Constraints

- **No new dependencies** (Rust or npm).
- **Lightweight / boot-safe:** the rAF loop runs ONLY while animating and stops when parked (displayed == target). The edge is PURE CSS (gradient + box-shadow). NO WebGL / particle systems on the real bar — it runs during the logon storm.
- **Shared renderer:** the change lives in `BarRenderer` + `bar.css` + theme params, so it affects BOTH the real overlay and the inline preview. The renderer rework is the main risk — keep the segment reorder/`translateX` logic intact and verify the REAL overlay (an actual login), not just the preview.
- **Theme contract:** add params `--fill-edge` (color) + `--fill-edge-intensity` (length-typed slider, unitless); REMOVE `--shimmer-opacity`. Old `theme_overrides` referencing removed params are harmlessly ignored. The Customize panel auto-generates from `manifest.params`.
- **Config back-compat:** `Config` has struct-level `#[serde(default)]`; the manual `impl Default` must init `fill_feel`; old configs still load. Unknown `fill_feel` → `"balanced"`.
- **Fill width is a percentage of `#bar`** (`displayedFraction * 100 + "%"`), so it's resolution-independent and needs no px math.
- **Reduced motion:** `prefers-reduced-motion: reduce` → set displayed = target immediately (no rAF easing).
- Rust build/tests: `cargo build --manifest-path "src-tauri/Cargo.toml"` / `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`. TS: `npm run build` / `npm test`.
- Release / final check: `npm run tauri build` — **kill any running resident instance first** (`taskkill /F /IM startup-loading-bar.exe`); it locks the exe. Don't pipe the build through `tail`. If `src-tauri/Cargo.toml` shows modified after a build (CRLF artifact), `git checkout -- src-tauri/Cargo.toml`; never stage it.

---

### Task 1: Theme params — swap `shimmer-opacity` → `fill-edge` + `fill-edge-intensity`

**Files:**
- Modify: `src/themes/glass.ts`, `src/themes/minimal.ts`, `src/themes/synthwave.ts`
- Modify: `src/themes/registry.test.ts` (the `--shimmer-opacity` assertions)

**Interfaces:**
- Produces: every built-in manifest declares `fill-edge` (color → `--fill-edge`) and `fill-edge-intensity` (length, unitless → `--fill-edge-intensity`) and no longer declares `shimmer-opacity`.

- [ ] **Step 1: Glass (`glass.ts`)**

Replace the `shimmer-opacity` param line with the two edge params (keep the `glow` line after):

```ts
    { key: "fill-edge",           label: "Leading edge",   type: "color",  cssVar: "--fill-edge",           default: "#d8fff0" },
    { key: "fill-edge-intensity", label: "Edge intensity", type: "length", cssVar: "--fill-edge-intensity", default: "1", min: 0, max: 2, step: 0.1 },
```

- [ ] **Step 2: Minimal (`minimal.ts`)** — subtle edge

Replace its `shimmer-opacity` param line with:

```ts
    { key: "fill-edge",           label: "Leading edge",   type: "color",  cssVar: "--fill-edge",           default: "#cfe0ff" },
    { key: "fill-edge-intensity", label: "Edge intensity", type: "length", cssVar: "--fill-edge-intensity", default: "0.6", min: 0, max: 2, step: 0.1 },
```

- [ ] **Step 3: Synthwave (`synthwave.ts`)** — dramatic cyan edge

Replace its `shimmer-opacity` param line with:

```ts
    { key: "fill-edge",           label: "Leading edge",   type: "color",  cssVar: "--fill-edge",           default: "#9bf6ff" },
    { key: "fill-edge-intensity", label: "Edge intensity", type: "length", cssVar: "--fill-edge-intensity", default: "1.4", min: 0, max: 2, step: 0.1 },
```

- [ ] **Step 4: Update the registry test (`registry.test.ts`)**

The test asserts the removed param. Replace the two `--shimmer-opacity` assertions (currently `expect(g.get("--shimmer-opacity")).toBe("1");` and `expect(m.get("--shimmer-opacity")).toBe("0");`) with assertions on the new edge param:

```ts
    expect(g.get("--fill-edge")).toBe("#d8fff0");
    expect(m.get("--fill-edge")).toBe("#cfe0ff");
```

- [ ] **Step 5: Build + test**

Run: `npm test -- themes/registry` → PASS. `npm test` → green (no other test references `shimmer-opacity`). `npm run build` → clean.

- [ ] **Step 6: Commit**

```bash
git add src/themes/glass.ts src/themes/minimal.ts src/themes/synthwave.ts src/themes/registry.test.ts
git commit -m "feat(themes): themeable fill leading-edge params (retire shimmer-opacity)"
```

---

### Task 2: Pure fill controller math — `stepFill` (TDD)

**Files:**
- Create: `src/engine/fill.ts`
- Create: `src/engine/fill.test.ts`

**Interfaces:**
- Produces: `type FillFeel = "snappy" | "balanced" | "smooth"`; `stepFill(displayed: number, target: number, feel: FillFeel | string, dtMs: number): number` — returns the next displayed fraction (0..1), eased toward target, bounded by the feel's min/max speed, never overshooting; unknown feel → balanced.

- [ ] **Step 1: Write the failing test (`src/engine/fill.test.ts`)**

```ts
import { describe, it, expect } from "vitest";
import { stepFill } from "./fill";

describe("stepFill", () => {
  it("returns target exactly when already there", () => {
    expect(stepFill(0.4, 0.4, "balanced", 16)).toBe(0.4);
  });

  it("advances toward the target without overshooting", () => {
    const next = stepFill(0, 1, "balanced", 16);
    expect(next).toBeGreaterThan(0);
    expect(next).toBeLessThan(1);
  });

  it("snaps to target when the eased step would overshoot", () => {
    // Tiny remaining distance + a long frame → clamp to target, no overshoot.
    expect(stepFill(0.99, 1, "smooth", 1000)).toBe(1);
  });

  it("caps burst speed: snappy advances faster than smooth over one frame", () => {
    const snappy = stepFill(0, 1, "snappy", 16);
    const smooth = stepFill(0, 1, "smooth", 16);
    expect(snappy).toBeGreaterThan(smooth);
  });

  it("respects the max-speed cap (one 16ms frame never crosses the whole bar)", () => {
    expect(stepFill(0, 1, "snappy", 16)).toBeLessThan(0.2); // maxSpeed 6/s * 0.016 ≈ 0.096
  });

  it("unknown feel falls back to balanced", () => {
    expect(stepFill(0, 1, "bogus", 16)).toBe(stepFill(0, 1, "balanced", 16));
  });
});
```

- [ ] **Step 2: Run to verify it fails**

Run: `npm test -- engine/fill`
Expected: FAIL — `./fill` / `stepFill` not found.

- [ ] **Step 3: Implement `src/engine/fill.ts`**

```ts
export type FillFeel = "snappy" | "balanced" | "smooth";

/** Per-feel controller bounds, in fill-fraction per second.
 *  - responsiveness: proportional speed = distance * responsiveness
 *  - minSpeed: floor so single completions still finish promptly (not laggy)
 *  - maxSpeed: cap so a burst catches up smoothly, never an instant jump */
const PRESETS: Record<FillFeel, { responsiveness: number; minSpeed: number; maxSpeed: number }> = {
  snappy:   { responsiveness: 8, minSpeed: 2.0, maxSpeed: 6.0 },
  balanced: { responsiveness: 5, minSpeed: 1.2, maxSpeed: 3.5 },
  smooth:   { responsiveness: 3, minSpeed: 0.7, maxSpeed: 2.0 },
};

/** Ease `displayed` toward `target` (both 0..1) over `dtMs`, bounded by the
 *  feel's min/max speed; never overshoots. Pure. Unknown feel → balanced. */
export function stepFill(displayed: number, target: number, feel: FillFeel | string, dtMs: number): number {
  const p = PRESETS[feel as FillFeel] ?? PRESETS.balanced;
  const dist = target - displayed;
  if (Math.abs(dist) < 1e-4) return target;
  const speed = Math.min(Math.max(Math.abs(dist) * p.responsiveness, p.minSpeed), p.maxSpeed); // frac/sec
  const step = speed * (dtMs / 1000);
  if (step >= Math.abs(dist)) return target; // clamp, no overshoot
  return displayed + Math.sign(dist) * step;
}
```

- [ ] **Step 4: Run to verify it passes**

Run: `npm test -- engine/fill`
Expected: PASS (6 assertions).

- [ ] **Step 5: Commit**

```bash
git add src/engine/fill.ts src/engine/fill.test.ts
git commit -m "feat(engine): pure stepFill controller (eased, bounded sweep)"
```

---

### Task 3: Continuous fill layer + controller in the renderer (the core)

**Files:**
- Modify: `src/engine/render.ts` (fill element, controller, rAF loop; markLaunched/setApps/showReady/buildNodes)
- Modify: `src/engine/bar.css` (`.bar-fill` + leading edge; remove `.seg.done` background + `.seg.current::after` shimmer)
- Modify: `src/engine/render.ts` test surface via a new `src/engine/render.test.ts`

**Interfaces:**
- Consumes: `stepFill`, `FillFeel` (Task 2); the `--fill-edge`/`--fill-edge-intensity` vars (Task 1).
- Produces: `BarRenderer.setFeel(feel: string): void`; a `.bar-fill` layer whose width tracks `launched/total`. `markLaunched`/`setApps`/`showReady` now drive the fill target.

- [ ] **Step 1: Write the failing test (`src/engine/render.test.ts`)**

This tests the reduced-motion (synchronous) path — the rAF easing is verified manually.

```ts
// @vitest-environment happy-dom
import { describe, it, expect, beforeEach, vi } from "vitest";
import { BarRenderer } from "./render";

beforeEach(() => {
  document.body.innerHTML = "";
  // Force reduced-motion so the fill jumps to target synchronously (no rAF).
  vi.stubGlobal("matchMedia", (q: string) => ({ matches: true, media: q, addEventListener() {}, removeEventListener() {} }));
});

function mkBar() {
  const bar = document.createElement("div");
  document.body.appendChild(bar);
  return bar;
}
const apps = (n: number) => Array.from({ length: n }, (_, i) => ({ id: `a${i}`, name: `A${i}`, provisional: false }));

describe("BarRenderer continuous fill", () => {
  it("inserts a .bar-fill layer as the first child of the bar", () => {
    const bar = mkBar();
    const r = new BarRenderer(bar);
    r.setApps(apps(4));
    expect(bar.firstElementChild?.classList.contains("bar-fill")).toBe(true);
  });

  it("fill width tracks launched/total (reduced motion: jumps to target)", () => {
    const bar = mkBar();
    const r = new BarRenderer(bar);
    r.setApps(apps(4));
    const fill = bar.querySelector<HTMLElement>(".bar-fill")!;
    expect(fill.style.width).toBe("0%");
    r.markLaunched("a0");
    expect(fill.style.width).toBe("25%");
    r.markLaunched("a1");
    expect(fill.style.width).toBe("50%");
  });

  it("setApps resets the fill to 0%", () => {
    const bar = mkBar();
    const r = new BarRenderer(bar);
    r.setApps(apps(2));
    r.markLaunched("a0");
    r.setApps(apps(3));
    expect(bar.querySelector<HTMLElement>(".bar-fill")!.style.width).toBe("0%");
  });
});
```

- [ ] **Step 2: Run to verify it fails**

Run: `npm test -- engine/render`
Expected: FAIL — no `.bar-fill` element exists.

- [ ] **Step 3: Implement the renderer changes (`render.ts`)**

Add the import at the top:

```ts
import { stepFill, type FillFeel } from "./fill";
```

Add fields to `BarRenderer` (with the other private fields):

```ts
  private fill!: HTMLElement;
  private fillEdge!: HTMLElement;
  private displayed = 0; // rendered fill fraction 0..1
  private target = 0;    // desired fill fraction 0..1
  private feel: FillFeel = "balanced";
  private rafId = 0;
  private lastTs = 0;
  private reducedMotion =
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-reduced-motion: reduce)").matches
      : false;
```

Add the public setter (near `setCompressionMode`):

```ts
  setFeel(feel: string) { this.feel = (feel as FillFeel); }
```

Add the fill helpers (private methods on the class):

```ts
  /** Create the fill layer + leading edge once; (re)attach as the bar's first child. */
  private ensureFill() {
    if (!this.fill) {
      this.fill = document.createElement("div");
      this.fill.className = "bar-fill";
      this.fillEdge = document.createElement("div");
      this.fillEdge.className = "bar-fill-edge";
      this.fill.appendChild(this.fillEdge);
    }
    this.bar.insertBefore(this.fill, this.bar.firstChild);
    this.writeFill();
  }

  private writeFill() { this.fill.style.width = `${this.displayed * 100}%`; }

  private targetFraction(): number {
    return this.apps.length ? this.launched.size / this.apps.length : 0;
  }

  /** Point the controller at the current launched ratio; animate (or jump, under
   *  reduced motion / no apps) the fill toward it. */
  private updateFillTarget() {
    this.target = this.targetFraction();
    if (this.reducedMotion) { this.displayed = this.target; this.writeFill(); return; }
    this.startFillLoop();
  }

  private startFillLoop() {
    if (this.rafId) return;
    this.lastTs = 0;
    const tick = (ts: number) => {
      if (!this.lastTs) this.lastTs = ts;
      const dt = ts - this.lastTs;
      this.lastTs = ts;
      this.displayed = stepFill(this.displayed, this.target, this.feel, dt);
      this.writeFill();
      if (Math.abs(this.displayed - this.target) < 1e-4) { this.rafId = 0; return; }
      this.rafId = requestAnimationFrame(tick);
    };
    this.rafId = requestAnimationFrame(tick);
  }
```

In `buildNodes`, after `this.bar.innerHTML = ""` and `this.nodes.clear()`, re-attach the fill BEFORE building segments so it stays the first child (behind the segments):

```ts
  private buildNodes() {
    this.bar.innerHTML = "";
    this.nodes.clear();
    this.ensureFill();
    for (const app of this.apps) {
      // …existing segment-building loop, unchanged…
    }
  }
```

In `setApps`, reset the fill (add right before/after the existing `this.relayout()` / `this.buildNodes()` / `this.paint()` — set the controller state and stop any running loop):

```ts
  setApps(apps: AppView[]) {
    this.apps = apps;
    this.given = apps.map((a) => a.id);
    this.launchedOrder = [];
    this.launched = new Set();
    this.icons.clear();
    this.displayed = 0;
    this.target = 0;
    if (this.rafId) { cancelAnimationFrame(this.rafId); this.rafId = 0; }
    this.relayout();
    this.buildNodes();   // ensureFill() runs here; writeFill() shows 0%
    this.paint();
  }
```

In `markLaunched`, drive the fill after painting:

```ts
  markLaunched(id: string) {
    if (!this.nodes.has(id) || this.launched.has(id)) return;
    this.launched.add(id);
    this.launchedOrder.push(id);
    this.paint();
    this.updateFillTarget();
  }
```

In `showReady`, drive the fill to full right after marking all launched + painting (insert `this.updateFillTarget();` immediately after the existing `this.paint();` and before `this.bar.classList.add("alldone");`):

```ts
    this.paint();
    this.updateFillTarget();
    this.bar.classList.add("alldone");
```

- [ ] **Step 4: Run to verify it passes**

Run: `npm test -- engine/render`
Expected: PASS (3 tests, via the reduced-motion synchronous path).

- [ ] **Step 5: Update `bar.css` — fill layer + edge, remove shimmer**

Add the fill layer + leading edge styles (place after the `#bar` rules, before `.seg`):

```css
/* Continuous fill layer: width is the animated fill fraction (% of the bar),
   painted with the theme gradient. Sits behind the segment content. */
.bar-fill {
  position: absolute; left: 0; top: 0; height: 100%; width: 0;
  background: linear-gradient(180deg, var(--fill-start, #4ef0b0), var(--fill-end, #18c98b));
}
/* Bright themeable leading edge: gently breathes while parked, glides as the
   fill width advances. This is the isolated seam a future Theme-FX effect swaps. */
.bar-fill-edge {
  position: absolute; right: 0; top: 0; height: 100%; width: 3px;
  background: var(--fill-edge, #d8fff0);
  box-shadow: 0 0 calc(10px * var(--fill-edge-intensity, 1)) calc(2px * var(--fill-edge-intensity, 1)) var(--fill-edge, #d8fff0);
  animation: edgepulse 1.6s ease-in-out infinite;
}
@keyframes edgepulse { 0%, 100% { opacity: 1; } 50% { opacity: 0.55; } }
@media (prefers-reduced-motion: reduce) { .bar-fill-edge { animation: none; } }
```

Remove the per-segment background + shimmer. Change the `.seg.done` rule to drop `background` (keep the text color), and DELETE the `.seg.current::after { … }` block and the `@keyframes shimmer { … }`:

```css
.seg.done { color: var(--done-text, #06301f); }
.seg.done img { opacity: 1; }
.seg.current { color: var(--current-text, #063); }
.seg.current img { opacity: 1; }
```

(Delete the old `.seg.current::after` rule and `@keyframes shimmer`. The segments now render their icon/name over the continuous fill.)

- [ ] **Step 6: Build + full test**

Run: `npm test` → green (the `--shimmer-opacity` references were removed in Task 1; no test reads it now). `npm run build` → clean. `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → unaffected/green.

- [ ] **Step 7: Commit**

```bash
git add src/engine/render.ts src/engine/render.test.ts src/engine/bar.css
git commit -m "feat(engine): continuous fill layer + eased controller; remove per-seg shimmer"
```

---

### Task 4: Config `fill_feel` + `set_fill_feel` command

**Files:**
- Modify: `src-tauri/src/config.rs` (field + Default + test)
- Modify: `src-tauri/src/commands.rs` (`set_fill_feel`)
- Modify: `src-tauri/src/lib.rs` (register)
- Modify: `src/engine/render.ts` (TS `Config` interface gains `fill_feel`)

**Interfaces:**
- Produces: `Config.fill_feel: String` (default `"balanced"`); `#[tauri::command] set_fill_feel(feel: String) -> Result<(), String>` (normalizes unknown → `"balanced"`).

- [ ] **Step 1: Add the config field (`config.rs`)**

Add to `struct Config` (after `bar_bounds`):

```rust
    /// Loading-bar fill sweep feel: "snappy" | "balanced" | "smooth".
    pub fill_feel: String,
```

Init in `impl Default` (after `bar_bounds: "work-area".to_string(),`):

```rust
            fill_feel: "balanced".to_string(),
```

Add tests to the `tests` module:

```rust
    #[test]
    fn fill_feel_defaults_to_balanced() {
        assert_eq!(Config::default().fill_feel, "balanced");
    }

    #[test]
    fn old_config_loads_with_fill_feel_default() {
        let back: Config = toml::from_str("theme = \"glass\"").unwrap();
        assert_eq!(back.fill_feel, "balanced");
    }
```

- [ ] **Step 2: Add the command (`commands.rs`)**

Add near `set_theme` (Config is already imported):

```rust
/// Persist the loading-bar fill sweep feel. Unknown values normalize to "balanced".
#[tauri::command]
pub fn set_fill_feel(feel: String) -> Result<(), String> {
    let feel = match feel.as_str() {
        "snappy" | "balanced" | "smooth" => feel,
        _ => "balanced".to_string(),
    };
    let mut cfg = Config::load();
    cfg.fill_feel = feel;
    cfg.save().map_err(|e| e.to_string())
}
```

- [ ] **Step 3: Register the command (`lib.rs`)**

Add `commands::set_fill_feel,` to `generate_handler!` (e.g. after `commands::set_theme,`).

- [ ] **Step 4: Extend the TS `Config` interface (`render.ts`)**

Add to the `Config` interface (after `close_action`):

```ts
  fill_feel: string;
```

- [ ] **Step 5: Build + test**

Run: `cargo test --manifest-path "src-tauri/Cargo.toml" --lib config` → PASS. Full `--lib` → green. `cargo build` → clean. `npm run build` → clean.

- [ ] **Step 6: Commit**

```bash
git add src-tauri/src/config.rs src-tauri/src/commands.rs src-tauri/src/lib.rs src/engine/render.ts
git commit -m "feat(config): fill_feel field + set_fill_feel command"
```

---

### Task 5: Appearance feel selector + wire to preview & boot + end-to-end

**Files:**
- Modify: `src/control/preview.ts` (`PreviewHandle.setFeel`; pass feel to its renderer)
- Modify: `src/control/sections/appearance.ts` (feel selector UI + persist + feed preview + init)
- Modify: `src/control/control.css` (selector styling — reuse `.tp-seg`/`.tp-segbtn`)
- Modify: `src/main.ts` (apply `cfg.fill_feel` to the boot + demo renderers)

**Interfaces:**
- Consumes: `set_fill_feel` (Task 4), `BarRenderer.setFeel` (Task 3), `Config.fill_feel` (Task 4).
- Produces: `PreviewHandle.setFeel(feel: string): void`.

- [ ] **Step 1: Expose `setFeel` on the preview handle (`preview.ts`)**

In `PreviewHandle`, add the method to the interface:

```ts
export interface PreviewHandle {
  applyTheme(themeId: string, overrides: Record<string, string>): void;
  setFeel(feel: string): void;
}
```

In `mountPreview`, after `const renderer = new BarRenderer(bar);`, the returned object gains `setFeel`:

```ts
  return {
    applyTheme: apply,
    setFeel: (feel: string) => renderer.setFeel(feel),
  };
```

- [ ] **Step 2: Add the feel selector to Appearance (`appearance.ts`)**

Add the selector markup to the panel `innerHTML`, right after the `#theme-preview` container line:

```html
    <div class="actions theme-row">
      <span class="row-label">Sweep:</span>
      <div class="tp-seg" id="feel-seg">
        <button class="tp-segbtn" data-feel="snappy">Snappy</button>
        <button class="tp-segbtn" data-feel="balanced">Balanced</button>
        <button class="tp-segbtn" data-feel="smooth">Smooth</button>
      </div>
    </div>
```

After `const preview = mountPreview(...)`, wire the selector:

```ts
  const feelSeg = document.getElementById("feel-seg")!;
  function setFeel(feel: string, persist: boolean) {
    feelSeg.querySelectorAll<HTMLElement>(".tp-segbtn").forEach((b) =>
      b.classList.toggle("active", b.dataset.feel === feel)
    );
    preview.setFeel(feel);
    if (persist) {
      invoke("set_fill_feel", { feel }).catch((e) =>
        console.error("[control] set_fill_feel failed:", e)
      );
    }
  }
  feelSeg.querySelectorAll<HTMLElement>(".tp-segbtn").forEach((b) =>
    b.addEventListener("click", () => setFeel(b.dataset.feel!, true))
  );
```

In the `get_config` bootstrap, initialize the selector from config (after `preview.applyTheme(...)`):

```ts
      setFeel(cfg.fill_feel ?? "balanced", false);
```

- [ ] **Step 3: Apply the feel to the boot + demo renderers (`main.ts`)**

In `main.ts`, the boot path and `runDemo` create a `BarRenderer` and fetch `cfg`. Immediately after the existing `renderer.setCompressionMode(cfg.compression_mode)` line in both `main()` and `runDemo`, add:

```ts
  renderer.setFeel(cfg.fill_feel);
```

- [ ] **Step 4: Style the selector (`control.css`)**

The `.tp-seg`/`.tp-segbtn` rules already exist (from the preview player) and style this selector. No new CSS needed; verify the `theme-row` layout reads well. If the `Sweep:` row needs spacing, append:

```css
#feel-seg { margin-left: 4px; }
```

- [ ] **Step 5: Build + test**

Run: `npm run build` → tsc + vite clean. `npm test` → green. `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → green.

- [ ] **Step 6: Release build**

Kill any resident instance first: `taskkill /F /IM startup-loading-bar.exe` (ignore "not found"). Then `npm run tauri build` → exit 0; exe produced. If `src-tauri/Cargo.toml` shows modified afterward, `git checkout -- src-tauri/Cargo.toml`.

- [ ] **Step 7: Manual end-to-end** (`& "src-tauri/target/release/startup-loading-bar.exe" --control`)

- **Appearance preview:** the bar fills with one continuous sweep; a bright leading edge **gently pulses while parked** and **glides forward** as segments complete — no per-segment shimmer, no restart/jitter.
- **Sweep selector:** Snappy / Balanced / Smooth visibly change the character live in the preview; the choice persists (reopen the Control Center → the same one is active).
- **Themes:** each theme colors the leading edge distinctly (Glass mint-white, Minimal subtle blue, Synthwave bright cyan); the **Customize** panel now has **Leading edge** (color) + **Edge intensity** (slider) controls, and editing them updates the preview live.
- **Burst smoothness:** with Autoplay on, the fill stays smooth and bounded — never an instant jump, never a long drag.
- **Real overlay (important):** trigger the actual loading bar (the "Show the real loading bar" button, and ideally a real login/reboot) and confirm the continuous fill + edge render correctly during a real boot, and that completion still pulses + shows the ✓ chip.

- [ ] **Step 8: Commit**

```bash
git add src/control/preview.ts src/control/sections/appearance.ts src/control/control.css src/main.ts
git commit -m "feat(control): sweep-feel selector wired to preview + boot bar"
```

---

## Self-Review

**Spec coverage (against `2026-06-25-animated-themeable-fill-design.md`):**
- §A continuous fill layer behind segments, segments as content slots, fill width = launched fraction → Task 3 (render.ts `.bar-fill` + buildNodes + width %); per-segment background/shimmer removed → Task 3 (bar.css).
- §B rAF controller eased toward target, bounded, idle-stop, reduced-motion jump, pure `stepFill` → Task 2 (`stepFill`) + Task 3 (loop + reduced-motion).
- §C themeable leading edge via isolated `.bar-fill-edge` seam; `--fill-edge` + `--fill-edge-intensity` params; `--shimmer-opacity` retired → Task 1 (params) + Task 3 (edge element/CSS).
- §D `fill_feel` config + `set_fill_feel` + Appearance 3-way selector + live preview → Task 4 (config/command) + Task 5 (UI/wiring).
- §E both bars (shared renderer; boot + demo get `setFeel`) → Task 3 + Task 5 (main.ts).
- §F lightweight: rAF only while animating + pure-CSS edge → Task 3 (idle-stop loop; CSS edge).
- §G testing: `stepFill` unit (Task 2), reduced-motion fill-width DOM test (Task 3), registry param test (Task 1), config round-trip (Task 4), manual e2e incl. real overlay (Task 5).
- §H out of scope (Theme FX, per-theme default feel) → correctly absent; captured in the Phase-3 roadmap doc.

**Placeholder scan:** none — every step has concrete code/commands. Step 3 of Task 5 was de-ambiguated to the direct `renderer.setFeel(cfg.fill_feel)` form.

**Type consistency:** `stepFill(displayed, target, feel, dtMs): number` and `FillFeel` (Task 2) are consumed by `BarRenderer` (Task 3) and the `setFeel` chain (Tasks 3/5). `BarRenderer.setFeel(feel: string)` (Task 3) matches `PreviewHandle.setFeel` (Task 5) and the `main.ts` calls (Task 5). The new params `--fill-edge`/`--fill-edge-intensity` (Task 1) are read by `.bar-fill-edge` CSS (Task 3). `Config.fill_feel` (Rust Task 4) ↔ TS `Config.fill_feel` (Task 4) ↔ `set_fill_feel` command arg `feel` (Task 4) ↔ the `invoke("set_fill_feel", { feel })` call (Task 5) all agree. `set_fill_feel` is registered (Task 4) and called (Task 5). The `.bar-fill`/`.bar-fill-edge` class names match between `render.ts` (Task 3) and `bar.css` (Task 3).
