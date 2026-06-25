# Inline Theme Preview Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Replace the spawn-the-overlay-on-every-theme-swap behavior with an inline preview bar in the Appearance tab that reuses the real renderer, animates the full themed cycle (incl. the ✓ Ready chip), and can hold either end-state static.

**Architecture:** A new `src/control/preview.ts` mounts an in-page `BarRenderer` inside the Appearance panel and applies themes via the existing `applyTheme` (which targets `:root`). The renderer is generalized so the ✓ chip renders inside the preview container instead of `document.body`. The theme-swap auto-demo and the entire live-overlay mechanism (`open_live_preview`/`close_live_preview`/`?preview=live`/`preview-params`) are retired; the explicit "Show the real loading bar" button stays.

**Tech Stack:** Tauri v2 (Rust + WebView2), vanilla TypeScript + Vite, Vitest (happy-dom env + fake timers for DOM/animation tests) + `cargo test`.

## Global Constraints

- **No new dependencies** (Rust or npm). happy-dom is already a devDependency.
- **Reuse the real renderer/styles** — the inline preview uses `BarRenderer` (`src/engine/render.ts`) + `bar.css` + `applyTheme` (`src/themes/params.ts`), not a mock, so it is pixel-identical and inherits future params.
- **Scope is the Control Center Appearance tab + the renderer generalization.** Do NOT change the real boot overlay behavior, placement, compression, or `tauri.conf.json`.
- **The renderer chip generalization must be behavior-preserving for the overlay** — appending the chip to the bar's parent (which IS the body in the overlay) must not change the overlay's appearance.
- **Keep the "Show the real loading bar" button** (`invoke("preview_overlay")`, the `?demo=1` overlay) working and unchanged.
- `applyTheme(id, overrides = {})` writes `--bar-*`/`--seg-*`/`--fill-*` to `document.documentElement`; the inline bar reads them.
- Rust build/tests: `cargo build --manifest-path "src-tauri/Cargo.toml"` / `cargo test --manifest-path "src-tauri/Cargo.toml" --lib`. TS: `npm run build` / `npm test`.
- Release / final check: `npm run tauri build` — **kill any running resident instance first** (`taskkill /F /IM startup-loading-bar.exe`); it locks the exe. Don't pipe the build through `tail`. If `src-tauri/Cargo.toml` shows modified after a build (CRLF artifact), `git checkout -- src-tauri/Cargo.toml`; never stage it.

---

### Task 1: Generalize the ✓ chip to render inside the bar's container

**Files:**
- Modify: `src/engine/render.ts` (`ensureChip`)
- Create: `src/engine/chip.test.ts`

**Interfaces:**
- Produces: `BarRenderer.showReady` now appends the `#chip` to `this.bar.parentElement ?? document.body` (was hardcoded `document.body`).

- [ ] **Step 1: Write the failing test (`src/engine/chip.test.ts`)**

```ts
// @vitest-environment happy-dom
import { describe, it, expect, beforeEach, vi, afterEach } from "vitest";
import { BarRenderer } from "./render";

beforeEach(() => { vi.useFakeTimers(); document.body.innerHTML = ""; });
afterEach(() => { vi.useRealTimers(); });

describe("showReady chip placement", () => {
  it("appends the chip to the bar's parent element, not document.body", () => {
    const container = document.createElement("div");
    const bar = document.createElement("div");
    bar.id = "bar";
    container.appendChild(bar);
    document.body.appendChild(container);

    const r = new BarRenderer(bar);
    r.setApps([{ id: "a", name: "A", provisional: false }]);
    r.showReady(3, 1, () => {});
    vi.advanceTimersByTime(1500); // past the 1400ms chip-show timeout

    const chip = document.getElementById("chip")!;
    expect(chip).not.toBeNull();
    expect(chip.parentElement).toBe(container); // not document.body
  });
});
```

- [ ] **Step 2: Run it to verify it fails**

Run: `npm test -- engine/chip`
Expected: FAIL — chip's parent is `document.body`, not `container`.

- [ ] **Step 3: Implement the generalization (`render.ts`)**

In `ensureChip`, change the append target:

```ts
  private ensureChip(elapsedSecs: number): HTMLElement {
    let chip = document.getElementById("chip");
    if (!chip) {
      chip = document.createElement("div");
      chip.id = "chip";
      (this.bar.parentElement ?? document.body).appendChild(chip);
    }
    chip.textContent = `✓ Ready (took ${Math.round(elapsedSecs)}s)`;
    return chip;
  }
```

- [ ] **Step 4: Run it to verify it passes**

Run: `npm test -- engine/chip`
Expected: PASS. Then `npm test` → full suite green (the overlay's bar parent is the body, so existing behavior is unchanged).

- [ ] **Step 5: Commit**

```bash
git add src/engine/render.ts src/engine/chip.test.ts
git commit -m "refactor(engine): render the Ready chip inside the bar's container"
```

---

### Task 2: Inline preview component (static) + replace the theme-swap auto-demo

**Files:**
- Create: `src/control/preview.ts`
- Create: `src/control/preview.test.ts`
- Modify: `src/control/sections/appearance.ts` (mount the preview; theme swap + load feed it instead of `preview_overlay`)
- Modify: `src/control/control.css` (scoped preview styling)

**Interfaces:**
- Consumes: `BarRenderer` (`src/engine/render.ts`), `applyTheme` (`src/themes/params.ts`), `AppView` (`src/engine/render.ts`).
- Produces: `mountPreview(container: HTMLElement): PreviewHandle`; `interface PreviewHandle { applyTheme(themeId: string, overrides: Record<string, string>): void; }`.

- [ ] **Step 1: Write the failing test (`src/control/preview.test.ts`)**

```ts
// @vitest-environment happy-dom
import { describe, it, expect, beforeEach } from "vitest";
import { mountPreview } from "./preview";

beforeEach(() => { document.documentElement.removeAttribute("style"); document.body.innerHTML = ""; });

describe("mountPreview (static)", () => {
  it("renders a representative bar: some done, one current, the rest pending", () => {
    const c = document.createElement("div");
    document.body.appendChild(c);
    mountPreview(c);
    expect(c.querySelectorAll(".seg").length).toBe(5);
    expect(c.querySelectorAll(".seg.done").length).toBe(2);
    expect(c.querySelectorAll(".seg.current").length).toBe(1);
  });

  it("applyTheme writes the theme params to :root (the inline bar reads them)", () => {
    const c = document.createElement("div");
    document.body.appendChild(c);
    const h = mountPreview(c);
    h.applyTheme("synthwave", {});
    // synthwave sets --bar-bg via applyTheme; assert a --bar-* var is now set.
    expect(document.documentElement.style.getPropertyValue("--bar-bg").length).toBeGreaterThan(0);
  });
});
```

- [ ] **Step 2: Run it to verify it fails**

Run: `npm test -- control/preview`
Expected: FAIL — `./preview` module / `mountPreview` not found.

- [ ] **Step 3: Implement `src/control/preview.ts`**

```ts
import "../engine/bar.css";
import { BarRenderer, type AppView } from "../engine/render";
import { applyTheme } from "../themes/params";

/** Generic segments for the preview — about the visual style, not real data. */
const PREVIEW_APPS: AppView[] = [
  { id: "p1", name: "Browser", provisional: false },
  { id: "p2", name: "Chat", provisional: false },
  { id: "p3", name: "Music", provisional: false },
  { id: "p4", name: "Cloud", provisional: false },
  { id: "p5", name: "Notes", provisional: false },
];

export interface PreviewHandle {
  /** Re-skin the inline bar with a theme + optional draft overrides. */
  applyTheme(themeId: string, overrides: Record<string, string>): void;
}

export function mountPreview(container: HTMLElement): PreviewHandle {
  container.classList.add("theme-preview");
  container.innerHTML = `<div class="tp-stage"><div id="bar"></div></div>`;
  const bar = container.querySelector<HTMLElement>("#bar")!;
  const renderer = new BarRenderer(bar);

  let themeId = "glass";
  let overrides: Record<string, string> = {};

  /** Static representative frame: first two done, third current, rest pending. */
  function renderStaticBar() {
    renderer.setApps(PREVIEW_APPS);
    renderer.markLaunched("p1");
    renderer.markLaunched("p2");
  }

  function apply(id: string, ov: Record<string, string>) {
    themeId = id;
    overrides = ov;
    applyTheme(id, ov);
  }

  renderStaticBar();
  apply(themeId, overrides);

  return { applyTheme: apply };
}
```

- [ ] **Step 4: Run it to verify it passes**

Run: `npm test -- control/preview`
Expected: PASS (2 tests).

- [ ] **Step 5: Add scoped preview styling (`control.css`)**

Append (the override makes the overlay-positioned `#bar` sit in-flow, centered, within the preview stage):

```css
.theme-preview { margin: 6px 0 14px; }
.theme-preview .tp-stage {
  position: relative; display: flex; align-items: center; justify-content: center;
  min-height: 96px; padding: 10px 0; overflow: hidden;
  background: var(--cc-surface); border: 1px solid var(--cc-border); border-radius: 12px;
}
.theme-preview #bar {
  position: relative; top: auto; left: auto; transform: none; margin: 0 auto;
}
.theme-preview #chip { position: relative; top: auto; left: auto; transform: none; }
```

- [ ] **Step 6: Mount the preview + feed it on load and theme swap (`appearance.ts`)**

In `appearance.ts`, add the import:

```ts
import { mountPreview } from "../preview";
```

Add a preview container to the panel markup — insert it right after the `theme-row` block and before the `<div class="actions"><button id="preview-bar">…` block:

```html
    <div id="theme-preview"></div>
```

After the panel `innerHTML` is set (near where `themeButtons` is grabbed), mount the preview:

```ts
  const preview = mountPreview(document.getElementById("theme-preview")!);
```

In the `get_config` bootstrap, feed the preview after `applyChrome`:

```ts
      activeTheme = cfg.theme;
      savedOverrides = cfg.theme_overrides ?? {};
      applyChrome(cfg.theme);
      preview.applyTheme(cfg.theme, savedOverrides[cfg.theme] ?? {});
      renderThemeButtons();
```

In `selectTheme(id)`, replace the `else` branch's `preview_overlay` demo with the inline preview. The function becomes:

```ts
  function selectTheme(id: string) {
    activeTheme = id;
    applyChrome(id);
    preview.applyTheme(id, savedOverrides[id] ?? {});
    renderThemeButtons();
    invoke("set_theme", { theme: id }).catch((e) =>
      console.error("[control] set_theme failed:", e)
    );
    if (!customizePanel.hidden) {
      // Customizing: retarget controls to the new theme (preview updates via the
      // customize draft handler in Task 4).
      draft = { ...(savedOverrides[id] ?? {}) };
      buildControls();
      onParamChange();
    }
  }
```

(The `preview-bar` button still calls `invoke("preview_overlay")` — leave it. The customize live-overlay calls are removed in Task 4; `onParamChange` still emits for now.)

- [ ] **Step 7: Build + test**

Run: `npm test` → green (incl. preview). `npm run build` → tsc + vite clean (the preview now imports `bar.css` into the control bundle).

- [ ] **Step 8: Commit**

```bash
git add src/control/preview.ts src/control/preview.test.ts src/control/sections/appearance.ts src/control/control.css
git commit -m "feat(control): inline theme preview bar; theme swap stops spawning the overlay"
```

---

### Task 3: The preview player — Play/Pause, Autoplay, Bar/Ready toggle

**Files:**
- Modify: `src/control/preview.ts` (controls + animation loop + static Ready frame)
- Modify: `src/control/preview.test.ts` (player tests)
- Modify: `src/control/control.css` (control cluster styling)

**Interfaces:**
- Consumes: `BarRenderer.showReady(elapsedSecs, lingerSecs, onDismiss)`, `BarRenderer.markLaunched`, `BarRenderer.setApps` (Task 1 chip generalization makes the chip render in the stage).
- Produces: the preview now builds a control cluster (`▶/⏸` `#tp-play`, `☑` `#tp-autoplay`, segmented `#tp-bar`/`#tp-ready`); `PreviewHandle` is unchanged (controls are internal). Autoplay persists in `localStorage` key `slb-preview-autoplay`.

- [ ] **Step 1: Write the failing player tests (`preview.test.ts` additions)**

Add to `preview.test.ts`:

```ts
import { vi, afterEach } from "vitest";

describe("preview player", () => {
  afterEach(() => { vi.useRealTimers(); try { localStorage.clear(); } catch {} });

  it("Bar/Ready toggle: Ready shows the chip, Bar shows the bar", () => {
    const c = document.createElement("div");
    document.body.appendChild(c);
    mountPreview(c);
    (c.querySelector("#tp-ready") as HTMLElement).click();
    expect(c.querySelector("#chip")?.classList.contains("show")).toBe(true);
    (c.querySelector("#tp-bar") as HTMLElement).click();
    expect(c.querySelector(".seg")).not.toBeNull();
    expect((c.querySelector("#bar") as HTMLElement).style.display).not.toBe("none");
  });

  it("autoplay preference persists to localStorage", () => {
    const c = document.createElement("div");
    document.body.appendChild(c);
    mountPreview(c);
    const cb = c.querySelector("#tp-autoplay") as HTMLInputElement;
    cb.checked = true;
    cb.dispatchEvent(new Event("change"));
    expect(localStorage.getItem("slb-preview-autoplay")).toBe("1");
  });
});
```

- [ ] **Step 2: Run to verify it fails**

Run: `npm test -- control/preview`
Expected: FAIL — `#tp-ready`/`#tp-autoplay` controls don't exist yet.

- [ ] **Step 3: Extend `preview.ts` with controls + loop**

Replace the body of `mountPreview` (keep the imports + `PREVIEW_APPS` + `PreviewHandle`) with:

```ts
const AUTOPLAY_KEY = "slb-preview-autoplay";
const STEP_MS = 350;
const PREVIEW_LINGER_SECS = 1.6;

export function mountPreview(container: HTMLElement): PreviewHandle {
  container.classList.add("theme-preview");
  container.innerHTML = `
    <div class="tp-stage"><div id="bar"></div></div>
    <div class="tp-controls">
      <button id="tp-play" class="tp-btn" title="Play">▶</button>
      <label class="tp-autoplay"><input type="checkbox" id="tp-autoplay" /> Autoplay</label>
      <div class="tp-seg">
        <button id="tp-bar" class="tp-segbtn active">Bar</button>
        <button id="tp-ready" class="tp-segbtn">Ready</button>
      </div>
    </div>`;
  const stage = container.querySelector<HTMLElement>(".tp-stage")!;
  const bar = container.querySelector<HTMLElement>("#bar")!;
  const playBtn = container.querySelector<HTMLElement>("#tp-play")!;
  const autoplayCb = container.querySelector<HTMLInputElement>("#tp-autoplay")!;
  const barBtn = container.querySelector<HTMLElement>("#tp-bar")!;
  const readyBtn = container.querySelector<HTMLElement>("#tp-ready")!;
  const renderer = new BarRenderer(bar);

  let themeId = "glass";
  let overrides: Record<string, string> = {};
  let playing = false;
  const timers: number[] = [];

  function clearTimers() { for (const t of timers) window.clearTimeout(t); timers.length = 0; }
  function removeChip() { stage.querySelector("#chip")?.remove(); }

  /** Static representative frame: first two done, third current, rest pending. */
  function renderStaticBar() {
    clearTimers(); removeChip();
    bar.style.display = ""; bar.classList.remove("alldone", "fading");
    renderer.setApps(PREVIEW_APPS);
    renderer.markLaunched("p1");
    renderer.markLaunched("p2");
  }

  /** Static end-state: hide the bar, show the themed ✓ chip immediately. */
  function showReadyStatic() {
    clearTimers();
    bar.style.display = "none";
    let chip = stage.querySelector<HTMLElement>("#chip");
    if (!chip) { chip = document.createElement("div"); chip.id = "chip"; stage.appendChild(chip); }
    chip.textContent = "✓ Ready (took 12s)";
    chip.classList.add("show");
  }

  function selectStatic(which: "bar" | "ready") {
    barBtn.classList.toggle("active", which === "bar");
    readyBtn.classList.toggle("active", which === "ready");
    if (which === "bar") renderStaticBar(); else showReadyStatic();
  }

  function playCycle() {
    clearTimers(); removeChip();
    bar.style.display = ""; bar.classList.remove("alldone", "fading");
    renderer.setApps(PREVIEW_APPS); // reset all to pending
    PREVIEW_APPS.forEach((a, i) => {
      timers.push(window.setTimeout(() => renderer.markLaunched(a.id), (i + 1) * STEP_MS));
    });
    const readyAt = (PREVIEW_APPS.length + 1) * STEP_MS;
    timers.push(window.setTimeout(() => {
      renderer.showReady(readyAt / 1000, PREVIEW_LINGER_SECS, () => { if (playing) playCycle(); });
    }, readyAt));
  }

  function setPlaying(on: boolean) {
    playing = on;
    playBtn.textContent = on ? "⏸" : "▶";
    playBtn.title = on ? "Pause" : "Play";
    if (on) playCycle(); else { clearTimers(); }
  }

  function apply(id: string, ov: Record<string, string>) {
    themeId = id; overrides = ov;
    applyTheme(id, ov);
  }

  playBtn.addEventListener("click", () => setPlaying(!playing));
  barBtn.addEventListener("click", () => { setPlaying(false); selectStatic("bar"); });
  readyBtn.addEventListener("click", () => { setPlaying(false); selectStatic("ready"); });
  autoplayCb.addEventListener("change", () => {
    try { localStorage.setItem(AUTOPLAY_KEY, autoplayCb.checked ? "1" : "0"); } catch { /* no storage */ }
    setPlaying(autoplayCb.checked);
  });

  // Initial state: static bar frame; honor a saved autoplay preference.
  let autoplay = false;
  try { autoplay = localStorage.getItem(AUTOPLAY_KEY) === "1"; } catch { /* no storage */ }
  autoplayCb.checked = autoplay;
  apply(themeId, overrides);
  selectStatic("bar");
  if (autoplay) setPlaying(true);

  return { applyTheme: apply };
}
```

(`themeId`/`overrides` are retained for future use by the player; `apply` updates them and re-skins. The animation reuses `showReady`, whose chip now lands in `.tp-stage` thanks to Task 1.)

- [ ] **Step 4: Run to verify it passes**

Run: `npm test -- control/preview`
Expected: PASS (player tests + the Task-2 static tests still green).

- [ ] **Step 5: Style the control cluster (`control.css`)**

Append:

```css
.theme-preview .tp-controls { display: flex; align-items: center; gap: 12px; margin-top: 8px; }
.tp-btn { width: 34px; height: 30px; padding: 0; display: inline-flex; align-items: center; justify-content: center; }
.tp-autoplay { display: inline-flex; align-items: center; gap: 6px; color: var(--cc-muted); font-size: 13px; }
.tp-seg { display: inline-flex; border: 1px solid var(--cc-border); border-radius: 8px; overflow: hidden; }
.tp-segbtn { border: none; border-radius: 0; padding: 7px 12px; background: transparent; color: var(--cc-muted); }
.tp-segbtn.active { background: var(--cc-surface); color: var(--cc-text); }
.tp-segbtn:hover { background: var(--cc-surface); }
```

- [ ] **Step 6: Build + test**

Run: `npm test` → green. `npm run build` → clean.

- [ ] **Step 7: Commit**

```bash
git add src/control/preview.ts src/control/preview.test.ts src/control/control.css
git commit -m "feat(control): preview player (play/pause, autoplay, Bar/Ready toggle)"
```

---

### Task 4: Customize feeds the inline preview (retire the live-overlay calls in appearance)

**Files:**
- Modify: `src/control/sections/appearance.ts` (customize draft → `preview.applyTheme`; remove `preview-params` emit + `open_live_preview`/`close_live_preview` invokes)

**Interfaces:**
- Consumes: `preview.applyTheme` (Task 2/3).
- Produces: the customize panel no longer touches the overlay; `open_live_preview`/`close_live_preview`/`preview-params` have no frontend callers after this task (removed from the backend in Task 5).

- [ ] **Step 1: Point the draft handler at the inline preview**

In `appearance.ts`, replace the `onParamChange` function (the debounced `emit("preview-params", …)`) with a direct preview update:

```ts
  /** Push the current draft to the inline preview. */
  function onParamChange() {
    preview.applyTheme(activeTheme, draft);
  }
```

(The `import { emit } from "@tauri-apps/api/event";` line becomes unused — remove it.)

- [ ] **Step 2: Stop spawning/closing the live overlay in customize**

Replace `openCustomize` and `closeCustomize` so they only toggle the panel (the inline preview is always present):

```ts
  function openCustomize() {
    draft = { ...(savedOverrides[activeTheme] ?? {}) };
    buildControls();
    customizePanel.hidden = false;
    onParamChange(); // reflect the current (saved) values in the inline preview
  }

  function closeCustomize() {
    customizePanel.hidden = true;
    // Restore the inline preview to the saved look for the active theme.
    preview.applyTheme(activeTheme, savedOverrides[activeTheme] ?? {});
  }
```

- [ ] **Step 3: Build + test**

Run: `npm run build` → clean (no unused `emit` import, no remaining `open_live_preview`/`close_live_preview`/`preview-params` references in `appearance.ts` — verify with: `grep -n "open_live_preview\|close_live_preview\|preview-params\|emit(" src/control/sections/appearance.ts` → no matches). `npm test` → green.

- [ ] **Step 4: Commit**

```bash
git add src/control/sections/appearance.ts
git commit -m "feat(control): customize edits update the inline preview (no live overlay)"
```

---

### Task 5: Remove the retired live-overlay machinery + end-to-end

**Files:**
- Modify: `src/main.ts` (remove the `?preview=live` branch, `runLive`, the `paintRepresentative` import)
- Delete: `src/demo/live.ts`
- Modify: `src-tauri/src/commands.rs` (remove `open_live_preview`/`close_live_preview`)
- Modify: `src-tauri/src/lib.rs` (unregister the two commands)

**Interfaces:**
- Consumes: nothing new. This is dead-code removal after Task 4 left these with no callers.

- [ ] **Step 1: Confirm `src/demo/live.ts` is now unused, then delete it**

Run: `grep -rn "demo/live\|paintRepresentative" src/` → the only matches should be in `src/main.ts` (the import + the `runLive` call). Delete the file:

```bash
git rm src/demo/live.ts
```

- [ ] **Step 2: Remove the live branch from `main.ts`**

Remove the `paintRepresentative` import (line ~8) and the whole `runLive` function (the `async function runLive(renderer) { … }` block) and the `?preview=live` dispatch in `main()`:

Delete this block in `main()`:

```ts
  // Live customization preview: the Customize panel opened this overlay with
  // ?preview=live. Paint a representative static bar and apply theme params
  // streamed from the panel. Never self-closes (the panel closes it).
  if (new URLSearchParams(location.search).get("preview") === "live") {
    await runLive(renderer);
    return;
  }
```

Delete the `import { paintRepresentative } from "./demo/live";` line, and delete the entire `runLive` function definition. Leave `runDemo` and the boot path intact. (`CANNED_APPS`/`demoApps`/`runPreview` are still used by `runDemo` — keep that import.)

- [ ] **Step 3: Remove the two Tauri commands (`commands.rs`)**

Delete the `#[tauri::command] pub fn open_live_preview(…) { … }` and `#[tauri::command] pub fn close_live_preview(…) { … }` functions (around lines 234–260, including their doc comments).

- [ ] **Step 4: Unregister them (`lib.rs`)**

Remove these two lines from the `generate_handler!` macro:

```rust
            commands::open_live_preview,
            commands::close_live_preview,
```

- [ ] **Step 5: Build + test**

Run: `cargo build --manifest-path "src-tauri/Cargo.toml"` → clean (no unused-fn warnings; the commands are gone). `cargo test --manifest-path "src-tauri/Cargo.toml" --lib` → green.
Run: `npm run build` → clean. `npm test` → green.
Run: `grep -rn "open_live_preview\|close_live_preview\|preview=live\|preview-params\|paintRepresentative\|runLive" src/ src-tauri/src/` → no matches (all retired).

- [ ] **Step 6: Release build**

Kill any resident instance first: `taskkill /F /IM startup-loading-bar.exe` (ignore "not found"). Then `npm run tauri build` → exit 0; exe produced. If `src-tauri/Cargo.toml` shows modified afterward, `git checkout -- src-tauri/Cargo.toml`.

- [ ] **Step 7: Manual end-to-end** (`& "src-tauri/target/release/startup-loading-bar.exe" --control`)

- Open **Appearance**: an inline preview bar sits under the theme buttons with **▶ · ☑ Autoplay · [ Bar | Ready ]** controls.
- **Switch themes**: the window AND the inline bar reskin instantly; **no overlay window appears**.
- **Play**: the preview animates the full cycle (fill → shimmer → glow → fade → **✓ Ready chip**, themed) and loops; **Pause** freezes it; **Autoplay** on persists across reopening the Control Center.
- **Bar/Ready toggle**: holds the loading frame or the ✓ chip static for inspection.
- **Customize**: dragging colors/sliders updates the inline bar live; **no overlay spawns**; Save/Reset persist; closing customize restores the saved look.
- **"Show the real loading bar"** button still opens the actual overlay demo.
- A normal app launch still shows the real boot overlay (the live-preview removal didn't touch the boot/demo paths).

- [ ] **Step 8: Commit**

```bash
git add src/main.ts src-tauri/src/commands.rs src-tauri/src/lib.rs
git commit -m "chore: retire the live-overlay preview machinery (replaced by inline preview)"
```

---

## Self-Review

**Spec coverage (against `2026-06-25-inline-theme-preview-design.md`):**
- §A inline preview reusing BarRenderer + bar.css + applyTheme, scoped positioning, chip-in-container → Tasks 1 (chip), 2 (component + scoped CSS).
- §B representative frame, Play/Pause, Autoplay (persisted), Bar/Ready toggle, full cycle incl. chip → Tasks 2 (static frame) + 3 (player).
- §C theme swap feeds preview (no `preview_overlay`) → Task 2; customize feeds preview (no `preview-params`) → Task 4.
- §D removed: auto-demo on swap (Task 2), `open_live_preview`/`close_live_preview` + `runLive`/`?preview=live` + `preview-params` + `demo/live.ts` (Tasks 4–5); kept: "Show the real loading bar" button + `?demo=1`/`runDemo` (untouched).
- §E isolation: `preview.ts` (own file), one renderer generalization, appearance wiring, main.ts/lib.rs simplification.
- §F testing: chip placement (Task 1), static frame + applyTheme (Task 2), player state + autoplay persistence (Task 3), customize wiring verified by grep (Task 4), removal verified by grep + manual e2e (Task 5).
- Out of scope (segment shapes, Startup Manager v2, boot behavior, gallery) → correctly absent.

**Placeholder scan:** none — every step has concrete code/commands. The grep checks are concrete verification, not placeholders.

**Type consistency:** `mountPreview(container: HTMLElement): PreviewHandle` and `PreviewHandle.applyTheme(themeId: string, overrides: Record<string,string>): void` are defined in Task 2 and consumed unchanged in Tasks 2–4 (appearance's `preview.applyTheme(...)` calls match). `BarRenderer.showReady(elapsedSecs, lingerSecs, onDismiss)` / `markLaunched` / `setApps` signatures match their existing definitions and the Task 1 chip change. `PREVIEW_APPS` ids (`p1..p5`) are consistent across `renderStaticBar`/`playCycle`. The `localStorage` keys (`slb-preview-autoplay`) and control ids (`tp-play`/`tp-autoplay`/`tp-bar`/`tp-ready`) match between the markup, the wiring, and the tests. The removed command names (`open_live_preview`/`close_live_preview`) match across `commands.rs`, `lib.rs`, and the Task-4 frontend removal.
