# Phase 2A — Theme Contract Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Make the overlay render through a small **theme contract** — themeable values are CSS custom properties resolved from a per-theme manifest — and prove the seam by shipping a second built-in theme (Minimal) that restyles the bar with **zero renderer or structural-CSS changes**.

**Architecture:** Split today's `src/glass/` into (1) a theme-agnostic **engine** (`src/engine/`: the renderer + layout/order math + one structural stylesheet whose every themeable value is a `var(--x, <glass-default>)`) and (2) **themes** (`src/themes/`: tiny param manifests — no per-theme CSS for 2A's skin-only scope). A pure `resolveParams(manifest, overrides)` maps a manifest to `[cssVar, value]` pairs; `applyTheme(id)` writes them onto `:root` after config loads, selecting the theme from the existing `Config.theme`. No settings UI (that is 2B).

**Tech Stack:** Vanilla TypeScript + Vite (multi-page), Vitest, Tauri v2 (unchanged — no Rust work in 2A).

## Global Constraints

- **No Rust changes.** `Config.theme: String` already exists and defaults to `"glass"` (`src-tauri/src/config.rs`). 2A only *reads* it. Do not touch `src-tauri/`.
- **No new dependencies** (npm or cargo).
- **Default (glass) look must be pixel-identical** to the current overlay. Every `var()` in the engine stylesheet carries a fallback equal to the Glass default, so the bar is correct even before JS runs.
- **Skin-only scope (Level 1).** Themes are param manifests, not code/CSS bundles. The single structural stylesheet is shared by every theme. Per-theme CSS/JS is 2B/Phase 3 — do not add it.
- **Renderer stays theme-agnostic.** The renderer emits structural classes (`seg`, `done`, `current`, `pending`, `provisional`, `alldone`, `fading`, `compressed`, `#chip`) only — never colors. Keep it that way.
- TS tests: `npm test` (Vitest). One test file: `npx vitest run <path>`.
- Typecheck + bundle: `npm run build` (`tsc && vite build`).
- Release / final check: `npm run tauri build` — **kill any running resident instance first** (it locks `target/release/startup-loading-bar.exe` → "Access is denied"). `... | tail` masks the exit code; read the real exit status.

---

### Task 1: Extract the theme-agnostic engine (move + rename, no behavior change)

Pure relocation: `src/glass/` → `src/engine/`, `GlassRenderer` → `BarRenderer`. The existing layout/order unit tests are the safety net; the app must look and behave identically afterward.

**Files:**
- Move: `src/glass/render.ts` → `src/engine/render.ts` (rename the class)
- Move: `src/glass/layout.ts` → `src/engine/layout.ts`
- Move: `src/glass/layout.test.ts` → `src/engine/layout.test.ts`
- Move: `src/glass/order.ts` → `src/engine/order.ts`
- Move: `src/glass/order.test.ts` → `src/engine/order.test.ts`
- Move: `src/glass/glass.css` → `src/engine/bar.css` (content unchanged this task)
- Modify: `src/main.ts` (import paths + class name)
- Delete: `src/glass/` (now empty)

**Interfaces:**
- Consumes: nothing new.
- Produces: `class BarRenderer` in `src/engine/render.ts` with the **same public API** as the old `GlassRenderer` (`constructor(bar: HTMLElement)`, `setApps(apps: AppView[])`, `markLaunched(id: string)`, `applyIcons(icons: Record<string,string>)`, `showReady(elapsedSecs: number, lingerSecs: number, onDismiss: () => void)`); plus the re-exported `interface AppView` and `interface Config`. `src/engine/bar.css` (structural stylesheet, side-effect import).

- [ ] **Step 1: Move the files with git (preserves history; relative imports between render/layout/order stay valid because they move together)**

```bash
git mv src/glass/render.ts src/engine/render.ts
git mv src/glass/layout.ts src/engine/layout.ts
git mv src/glass/layout.test.ts src/engine/layout.test.ts
git mv src/glass/order.ts src/engine/order.ts
git mv src/glass/order.test.ts src/engine/order.test.ts
git mv src/glass/glass.css src/engine/bar.css
```

- [ ] **Step 2: Rename the class in `src/engine/render.ts`**

Change the class declaration only (no internal references to the name exist):

```typescript
export class BarRenderer {
```

(Everything else in the file — `AppView`, `Config`, the methods, the `./layout` / `./order` imports — stays exactly as-is.)

- [ ] **Step 3: Update `src/main.ts` imports and construction**

Replace the two glass imports at the top:

```typescript
import "./engine/bar.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { BarRenderer, AppView, Config } from "./engine/render";
```

And the construction line inside `main()`:

```typescript
  const renderer = new BarRenderer(bar);
```

- [ ] **Step 4: Confirm the old folder is gone**

Run: `ls src/glass 2>/dev/null && echo "STILL EXISTS — remove it" || echo "removed (ok)"`
Expected: `removed (ok)`. (`git mv` empties the dir; if an empty `src/glass/` lingers, delete it.)

- [ ] **Step 5: Run the unit tests (the refactor safety net)**

Run: `npm test`
Expected: PASS — the same layout/order tests as before, now under `src/engine/`. No count change.

- [ ] **Step 6: Typecheck + build**

Run: `npm run build`
Expected: `tsc` reports no errors and `vite build` emits `dist/index.html` + `dist/control.html`. (A failure here is almost always a missed import path in `main.ts`.)

- [ ] **Step 7: Commit**

```bash
git add -A
git commit -m "refactor(theme): extract theme-agnostic engine (glass/ -> engine/, BarRenderer)"
```

---

### Task 2: Theme contract types + manifests + `resolveParams` (TDD)

Introduce the contract: a manifest type, the pure `resolveParams`, and the Glass + Minimal manifests. No wiring yet — this task adds only new files and changes no runtime behavior.

**Files:**
- Create: `src/themes/types.ts`
- Create: `src/themes/params.ts`
- Create: `src/themes/params.test.ts`
- Create: `src/themes/glass.ts`
- Create: `src/themes/minimal.ts`

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `interface ThemeParam { key: string; label: string; type: "color" | "length" | "number"; cssVar: string; default: string }`
  - `interface ThemeManifest { id: string; name: string; params: ThemeParam[] }`
  - `function resolveParams(manifest: ThemeManifest, overrides?: Record<string,string>): Array<[string, string]>`
  - `const glass: ThemeManifest`, `const minimal: ThemeManifest`

- [ ] **Step 1: Create `src/themes/types.ts`**

```typescript
/** One customizable theme value, surfaced to the renderer as a CSS variable.
 *  2A uses only `cssVar` + `default`; `type` is advisory now and selects the
 *  2B settings-UI control later. `label` is for that 2B UI. */
export interface ThemeParam {
  key: string; // stable id, unique within a theme; how overrides address it
  label: string; // human-readable name (for the 2B settings UI)
  type: "color" | "length" | "number"; // advisory in 2A; no behavior yet
  cssVar: string; // CSS custom property this writes, e.g. "--bar-bg"
  default: string; // default value as a literal CSS value
}

/** A theme = identity + its customizable params. For 2A (skins) the params
 *  fully define the theme; there is no per-theme CSS or JS bundle yet. */
export interface ThemeManifest {
  id: string; // matches Config.theme
  name: string; // display name
  params: ThemeParam[];
}
```

- [ ] **Step 2: Write the failing test `src/themes/params.test.ts`**

```typescript
import { describe, it, expect } from "vitest";
import { resolveParams } from "./params";
import type { ThemeManifest } from "./types";

const FIXTURE: ThemeManifest = {
  id: "fix",
  name: "Fixture",
  params: [
    { key: "bg", label: "Background", type: "color", cssVar: "--bar-bg", default: "#000" },
    { key: "accent", label: "Accent", type: "color", cssVar: "--accent", default: "#0f0" },
  ],
};

describe("resolveParams", () => {
  it("uses defaults when no overrides are given", () => {
    expect(resolveParams(FIXTURE)).toEqual([
      ["--bar-bg", "#000"],
      ["--accent", "#0f0"],
    ]);
  });

  it("applies overrides by param key, leaving others at default", () => {
    expect(resolveParams(FIXTURE, { accent: "#ff0" })).toEqual([
      ["--bar-bg", "#000"],
      ["--accent", "#ff0"],
    ]);
  });

  it("ignores override keys that are not params", () => {
    expect(resolveParams(FIXTURE, { nope: "x" })).toEqual([
      ["--bar-bg", "#000"],
      ["--accent", "#0f0"],
    ]);
  });
});
```

- [ ] **Step 3: Run the test to verify it fails**

Run: `npx vitest run src/themes/params.test.ts`
Expected: FAIL — cannot resolve `./params` (module does not exist yet).

- [ ] **Step 4: Implement `src/themes/params.ts`**

```typescript
import type { ThemeManifest } from "./types";

/** Resolve a manifest's params against optional user overrides into ordered
 *  [cssVar, value] pairs. Pure (no DOM). Overrides are keyed by param `key`;
 *  missing keys fall back to the param default and unknown keys are ignored. */
export function resolveParams(
  manifest: ThemeManifest,
  overrides: Record<string, string> = {}
): Array<[string, string]> {
  return manifest.params.map((p) => [p.cssVar, overrides[p.key] ?? p.default]);
}
```

- [ ] **Step 5: Run the test to verify it passes**

Run: `npx vitest run src/themes/params.test.ts`
Expected: PASS (3 tests).

- [ ] **Step 6: Create `src/themes/glass.ts` (defaults reproduce the original Glass look exactly)**

```typescript
import type { ThemeManifest } from "./types";

/** Flagship frosted-glass skin. Defaults are lifted verbatim from the original
 *  Phase 1 hard-coded glass.css so the default overlay is unchanged. */
export const glass: ThemeManifest = {
  id: "glass",
  name: "Glass",
  params: [
    { key: "bar-bg",          label: "Bar background", type: "color",  cssVar: "--bar-bg",          default: "rgba(17,21,28,.72)" },
    { key: "bar-border",      label: "Bar border",     type: "color",  cssVar: "--bar-border",      default: "rgba(255,255,255,.16)" },
    { key: "bar-radius",      label: "Corner radius",  type: "length", cssVar: "--bar-radius",      default: "16px" },
    { key: "bar-blur",        label: "Backdrop blur",  type: "length", cssVar: "--bar-blur",        default: "10px" },
    { key: "seg-text",        label: "Segment text",   type: "color",  cssVar: "--seg-text",        default: "#cbd4e0" },
    { key: "fill-start",      label: "Fill start",     type: "color",  cssVar: "--fill-start",      default: "#4ef0b0" },
    { key: "fill-end",        label: "Fill end",       type: "color",  cssVar: "--fill-end",        default: "#18c98b" },
    { key: "done-text",       label: "Done text",      type: "color",  cssVar: "--done-text",       default: "#06301f" },
    { key: "current-text",    label: "Current text",   type: "color",  cssVar: "--current-text",    default: "#063" },
    { key: "shimmer-opacity", label: "Shimmer",        type: "number", cssVar: "--shimmer-opacity", default: "1" },
  ],
};
```

- [ ] **Step 7: Create `src/themes/minimal.ts` (same keys, a deliberately different flat skin)**

```typescript
import type { ThemeManifest } from "./types";

/** Flat, opaque skin: no blur, square-ish corners, single blue accent, shimmer
 *  off. Same param keys as Glass with different values — switching to it must
 *  restyle the bar with no renderer or structural-CSS change. */
export const minimal: ThemeManifest = {
  id: "minimal",
  name: "Minimal",
  params: [
    { key: "bar-bg",          label: "Bar background", type: "color",  cssVar: "--bar-bg",          default: "#1c222c" },
    { key: "bar-border",      label: "Bar border",     type: "color",  cssVar: "--bar-border",      default: "rgba(255,255,255,.10)" },
    { key: "bar-radius",      label: "Corner radius",  type: "length", cssVar: "--bar-radius",      default: "8px" },
    { key: "bar-blur",        label: "Backdrop blur",  type: "length", cssVar: "--bar-blur",        default: "0px" },
    { key: "seg-text",        label: "Segment text",   type: "color",  cssVar: "--seg-text",        default: "#9aa6b6" },
    { key: "fill-start",      label: "Fill start",     type: "color",  cssVar: "--fill-start",      default: "#5b8cff" },
    { key: "fill-end",        label: "Fill end",       type: "color",  cssVar: "--fill-end",        default: "#3a6dff" },
    { key: "done-text",       label: "Done text",      type: "color",  cssVar: "--done-text",       default: "#ffffff" },
    { key: "current-text",    label: "Current text",   type: "color",  cssVar: "--current-text",    default: "#cfe0ff" },
    { key: "shimmer-opacity", label: "Shimmer",        type: "number", cssVar: "--shimmer-opacity", default: "0" },
  ],
};
```

- [ ] **Step 8: Typecheck (manifests conform to the contract)**

Run: `npm run build`
Expected: `tsc` clean, `vite build` succeeds. Then `npm test` → all tests pass (the 3 new `resolveParams` tests + the unchanged engine tests).

- [ ] **Step 9: Commit**

```bash
git add src/themes/types.ts src/themes/params.ts src/themes/params.test.ts src/themes/glass.ts src/themes/minimal.ts
git commit -m "feat(theme): theme contract types, resolveParams, and Glass + Minimal manifests"
```

---

### Task 3: Lift the stylesheet to CSS variables + wire `applyTheme` into boot

Replace the literal colors in `src/engine/bar.css` with `var(--x, <glass-default>)`, add the registry, and apply the configured theme's params at boot. After this task the Glass overlay is rendered *through* the contract and looks identical.

**Files:**
- Modify: `src/engine/bar.css` (literals → CSS variables with Glass-default fallbacks)
- Create: `src/themes/registry.ts`
- Modify: `src/themes/params.ts` (add `applyTheme`)
- Modify: `src/main.ts` (apply the theme after config loads)

**Interfaces:**
- Consumes: `resolveParams` (Task 2), `glass`/`minimal` manifests (Task 2), `Config.theme` (existing).
- Produces:
  - `const DEFAULT_THEME = "glass"`
  - `function getTheme(id: string): ThemeManifest` (unknown id → default theme)
  - `function applyTheme(id: string, overrides?: Record<string,string>): void` (writes resolved params onto `document.documentElement`)

- [ ] **Step 1: Rewrite `src/engine/bar.css` with variables (fallbacks = Glass defaults)**

Replace the entire file with:

```css
:root { background: transparent; }
html, body { margin: 0; background: transparent; overflow: hidden; }

#bar {
  position: absolute; top: 50px; left: 50%; transform: translateX(-50%);
  height: 68px; border-radius: var(--bar-radius, 16px); overflow: hidden;
  background: var(--bar-bg, rgba(17,21,28,.72));
  border: 1px solid var(--bar-border, rgba(255,255,255,.16));
  backdrop-filter: blur(var(--bar-blur, 10px));
  box-shadow: 0 10px 30px rgba(0,0,0,.5), inset 0 1px 0 rgba(255,255,255,.08);
  font-family: "Segoe UI", system-ui, sans-serif;
}

/* Each segment is absolutely positioned and slides via a transform transition,
   so launched apps animate left into the completed cluster. Width is set per
   node from the computed segment width; box-sizing keeps it exact. */
.seg {
  position: absolute; top: 0; left: 0; height: 100%; box-sizing: border-box;
  display: flex; flex-direction: column; align-items: center; justify-content: center;
  gap: 4px; padding: 6px 6px; color: var(--seg-text, #cbd4e0); text-align: center;
  border-right: 1px solid rgba(0,0,0,.22);
  transition: transform .25s ease-out, color .3s ease;
}
@media (prefers-reduced-motion: reduce) {
  .seg { transition: color .3s ease; }
}
.seg img { width: 28px; height: 28px; flex: none; opacity: .5; transition: opacity .3s; }
.seg .nm {
  font-size: 11px; font-weight: 600; line-height: 1.15; max-width: 100%;
  white-space: normal; word-break: break-word; overflow: hidden;
  display: -webkit-box; -webkit-line-clamp: 2; -webkit-box-orient: vertical;
}

.seg.done { color: var(--done-text, #06301f); background: linear-gradient(180deg, var(--fill-start, #4ef0b0), var(--fill-end, #18c98b)); }
.seg.done img { opacity: 1; }
.seg.current { color: var(--current-text, #063); }
.seg.current img { opacity: 1; }
.seg.current::after {
  content: ""; position: absolute; inset: 0; opacity: var(--shimmer-opacity, 1);
  background: linear-gradient(100deg, transparent 35%, rgba(255,255,255,.4) 50%, transparent 65%);
  background-size: 200% 100%; mix-blend-mode: screen;
  animation: shimmer 1.4s linear infinite;
}
@keyframes shimmer { 0% { background-position: 120% 0; } 100% { background-position: -120% 0; } }

/* Compressed (many apps): tighten spacing and shrink slightly, but keep names
   visible (they wrap to two lines) rather than hiding them. */
#bar.compressed .seg { padding: 4px 3px; gap: 2px; }
#bar.compressed .seg img { width: 22px; height: 22px; }
#bar.compressed .seg .nm { font-size: 10px; }

#bar.alldone { animation: donepulse .8s ease; }
@keyframes donepulse { 50% { box-shadow: 0 0 26px 4px rgba(78,240,176,.7); } }

#bar.fading { opacity: 0; transition: opacity .6s ease; }

#chip {
  position: absolute; top: 50px; left: 50%; transform: translateX(-50%);
  display: none; align-items: center; gap: 8px; height: 40px; padding: 0 18px;
  border-radius: 20px; color: var(--done-text, #06301f);
  background: linear-gradient(180deg, var(--fill-start, #4ef0b0), var(--fill-end, #18c98b));
  box-shadow: 0 8px 24px rgba(0,0,0,.45), 0 0 18px rgba(78,240,176,.5);
  font: 700 14px "Segoe UI", system-ui, sans-serif; cursor: pointer;
}
#chip.show { display: inline-flex; animation: chipin .4s ease; }
#chip.fading { opacity: 0; transition: opacity .5s ease; }
@keyframes chipin { from { transform: translate(-50%,-8px); opacity: 0; } to { transform: translate(-50%,0); opacity: 1; } }

/* New/unconfirmed apps: subtle dashed outline until learned. */
.seg.provisional { outline: 1px dashed rgba(255,255,255,.25); outline-offset: -3px; }
```

(Only colors/radius/blur/shimmer became variables. `box-shadow`, the `donepulse` glow, and the shimmer gradient stay literal in 2A — making them themeable is a 2B refinement.)

- [ ] **Step 2: Create `src/themes/registry.ts`**

```typescript
import type { ThemeManifest } from "./types";
import { glass } from "./glass";
import { minimal } from "./minimal";

export const DEFAULT_THEME = "glass";

const REGISTRY: Record<string, ThemeManifest> = {
  [glass.id]: glass,
  [minimal.id]: minimal,
};

/** Look up a theme manifest by id, falling back to the default theme for an
 *  unknown id so a stale/typo'd `Config.theme` never leaves the bar unstyled. */
export function getTheme(id: string): ThemeManifest {
  return REGISTRY[id] ?? REGISTRY[DEFAULT_THEME];
}
```

- [ ] **Step 3: Add `applyTheme` to `src/themes/params.ts`**

Append below `resolveParams` (and add the `getTheme` import at the top):

```typescript
import { getTheme } from "./registry";
```

```typescript
/** Resolve theme `id` (with optional overrides) and write its params as CSS
 *  custom properties on :root, so the static engine stylesheet renders in that
 *  theme. `overrides` is for 2B's per-theme customization; 2A passes none. */
export function applyTheme(id: string, overrides: Record<string, string> = {}): void {
  const root = document.documentElement;
  for (const [cssVar, value] of resolveParams(getTheme(id), overrides)) {
    root.style.setProperty(cssVar, value);
  }
}
```

- [ ] **Step 4: Apply the configured theme at boot in `src/main.ts`**

Add the import near the other imports:

```typescript
import { applyTheme } from "./themes/params";
```

Then, inside `main()`, apply the theme **before the first paint** — immediately after `lingerSecs` is set from config and before `renderer.setApps(apps)`:

```typescript
  lingerSecs = cfg.confirmation_linger_secs;
  applyTheme(cfg.theme);

  renderer.setApps(apps);
```

(The engine stylesheet is still statically imported, so its Glass-default fallbacks paint instantly; `applyTheme` then sets the resolved vars. For the default Glass theme the values equal the fallbacks, so there is no visible change.)

- [ ] **Step 5: Typecheck, build, and run tests**

Run: `npm run build` → `tsc` clean + `vite build` succeeds.
Run: `npm test` → all tests pass (no test changes this task; this confirms no regressions).

- [ ] **Step 6: Manual check — Glass is unchanged**

Run: `npm run tauri dev`. The overlay window paints the bar from `get_startup_apps` (pending segments) immediately — confirm it looks identical to before (frosted dark glass, rounded, green active shimmer). Close the dev window.

- [ ] **Step 7: Commit**

```bash
git add src/engine/bar.css src/themes/registry.ts src/themes/params.ts src/main.ts
git commit -m "feat(theme): render the bar through CSS-variable params (applyTheme at boot)"
```

---

### Task 4: Prove the seam — second-theme regression test + two-theme verification

Lock in the contract with a regression test (both themes expose the same CSS-var surface but resolve to different values), then verify visually that switching the configured theme restyles the bar with no code change.

**Files:**
- Create: `src/themes/registry.test.ts`
- Modify: `docs/superpowers/specs/2026-06-17-startup-loading-bar-overview.md` (tick 2A status)

**Interfaces:**
- Consumes: `getTheme`, `DEFAULT_THEME` (Task 3), `resolveParams` (Task 2).
- Produces: a regression test guarding the theme seam.

- [ ] **Step 1: Write the regression test `src/themes/registry.test.ts`**

```typescript
import { describe, it, expect } from "vitest";
import { getTheme, DEFAULT_THEME } from "./registry";
import { resolveParams } from "./params";

describe("theme registry", () => {
  it("returns the requested theme by id", () => {
    expect(getTheme("glass").id).toBe("glass");
    expect(getTheme("minimal").id).toBe("minimal");
  });

  it("falls back to the default theme for an unknown id", () => {
    expect(getTheme("does-not-exist").id).toBe(DEFAULT_THEME);
  });

  it("glass and minimal share the cssVar surface but differ in values", () => {
    const g = new Map(resolveParams(getTheme("glass")));
    const m = new Map(resolveParams(getTheme("minimal")));
    // Identical contract surface (same CSS variables defined)...
    expect([...g.keys()].sort()).toEqual([...m.keys()].sort());
    // ...but a genuinely different skin.
    expect(g.get("--bar-bg")).not.toBe(m.get("--bar-bg"));
    expect(g.get("--shimmer-opacity")).toBe("1");
    expect(m.get("--shimmer-opacity")).toBe("0");
  });
});
```

- [ ] **Step 2: Run it (regression guard over the now-built contract)**

Run: `npx vitest run src/themes/registry.test.ts`
Expected: PASS (3 tests). This characterizes the seam; if a future change makes the two themes diverge in their var surface or collapse to identical values, it fails.

- [ ] **Step 3: Manual two-theme verification**

Temporarily force Minimal to confirm the seam end-to-end. In `src/main.ts` change `applyTheme(cfg.theme);` to `applyTheme("minimal");`, then run `npm run tauri dev`.
Expected: the same bar renders **flat** — opaque dark `#1c222c` background, no blur, less-rounded corners, blue fill on completed/active segments, **no shimmer** on the active segment. The structure (segments, icons, names, sliding) is unchanged.
Then **revert** the line back to `applyTheme(cfg.theme);` and confirm `git diff src/main.ts` is empty.

> Alternative (no code edit): set `theme = "minimal"` in the user config TOML (path comes from `config.rs::config_path`) and relaunch; revert afterward. The temporary-edit method above is the deterministic one.

- [ ] **Step 4: Full release build**

Kill any running resident instance first (it locks the exe), then:

Run: `npm run tauri build`
Expected: exits 0 (read the real exit code, not a piped `tail`); `src-tauri/target/release/startup-loading-bar.exe` (~5 MB) plus installers; both `index.html` and `control.html` bundled. `npm test` → all green.

- [ ] **Step 5: Tick the 2A status in the overview roadmap**

In `docs/superpowers/specs/2026-06-17-startup-loading-bar-overview.md`, update the Phase 2A row in the §8 table to mark it done:

```markdown
| **2A — Theme contract** ✅ done | L1 + a 2nd theme | The load-bearing slice: overlay renders purely from data (params injected as CSS custom properties), Glass extracted into a manifest, and **Minimal** added as the validating second theme. Selected via `Config.theme`; no settings UI yet (that is 2B). |
```

- [ ] **Step 6: Commit**

```bash
git add src/themes/registry.test.ts docs/superpowers/specs/2026-06-17-startup-loading-bar-overview.md
git commit -m "test(theme): regression-guard the Glass/Minimal seam; mark 2A done"
```

---

## Self-Review

**Spec coverage (against `phase-2-design.md` §0 — 2A scope):**
- *Data-driven render; params as CSS variables; no styling hard-coded in render logic* → Task 3 (bar.css → vars, `applyTheme` at boot). Renderer was already color-free (structural classes only); Task 1 keeps it that way. ✅
- *Glass as a manifest-shaped bundle* → Task 2 (`glass` manifest, defaults lifted verbatim) + Task 1 (engine/theme separation). ✅
- *A second built-in theme that forces the seam to be real* → Task 2 (`minimal` manifest) + Task 4 (regression test + manual two-theme check). ✅
- *Regression: Phase 1 event/render tests run against both themes* → render/layout/order are theme-agnostic (no per-theme branch), so "both themes" reduces to: layout/order tests unchanged (Task 1) **plus** the registry test asserting both themes resolve a complete, distinct var set (Task 4). Noted explicitly so the absence of a per-theme render test is intentional, not a gap. ✅
- *2A done = overlay renders through the contract; switching the configured theme changes the bar with no renderer code change; defaults come from each manifest* → Task 3 (boot wiring) + Task 4 (verification + status tick). ✅
- *No settings UI (2B)* → out of scope; not present. ✅

**Placeholder scan:** none — every code step contains complete file content or exact edits; every command has an expected result.

**Type consistency:** `ThemeParam`/`ThemeManifest` field names identical across `types.ts`, `glass.ts`, `minimal.ts`, `params.ts`, `registry.ts`. `resolveParams(manifest, overrides?) => Array<[string,string]>` consistent between definition (Task 2), its test (Task 2), and callers (`applyTheme` Task 3, `registry.test.ts` Task 4). `getTheme(id) => ThemeManifest` and `DEFAULT_THEME` consistent between `registry.ts` (Task 3) and `registry.test.ts` (Task 4). `applyTheme(id, overrides?)` matches its `main.ts` call site. `BarRenderer` public API matches every `main.ts` call (`setApps`/`markLaunched`/`applyIcons`/`showReady`). The 10 param `key`/`cssVar` pairs in `glass.ts` and `minimal.ts` are identical sets (required by the Task 4 surface-equality assertion) and every `cssVar` used appears in `bar.css`.
