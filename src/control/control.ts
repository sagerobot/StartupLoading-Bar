import "./control.css";
import { invoke } from "@tauri-apps/api/core";
import { listen, emit } from "@tauri-apps/api/event";
import { THEME_LIST } from "../themes/registry";
import { getTheme } from "../themes/registry";
import type { ThemeParam } from "../themes/types";
import { parseColor, formatColor } from "../themes/color";
import type { Config } from "../engine/render";

// Wire each Startup button to the Rust command that opens the Windows setting.
document.querySelectorAll<HTMLButtonElement>("button[data-target]").forEach((btn) => {
  btn.addEventListener("click", () => {
    const key = btn.dataset.target!;
    invoke("open_system_target", { key }).catch((e) =>
      console.error("[control] open_system_target failed:", e)
    );
  });
});

// Appearance: spawn the real overlay in demo mode to preview the look.
document.getElementById("preview-bar")!.addEventListener("click", () => {
  invoke("preview_overlay").catch((e) =>
    console.error("[control] preview_overlay failed:", e)
  );
});

// Appearance: one button per theme. Clicking persists the theme and previews it.
const themeButtons = document.getElementById("theme-buttons")!;
let activeTheme = "";

// Per-theme saved overrides; populated from get_config on load.
let savedOverrides: Record<string, Record<string, string>> = {};

function renderThemeButtons() {
  themeButtons.innerHTML = "";
  for (const t of THEME_LIST) {
    const btn = document.createElement("button");
    btn.textContent = t.name;
    btn.dataset.theme = t.id;
    btn.classList.toggle("active", t.id === activeTheme);
    btn.addEventListener("click", () => selectTheme(t.id));
    themeButtons.appendChild(btn);
  }
}

function selectTheme(id: string) {
  activeTheme = id;
  renderThemeButtons();
  const persisted = invoke("set_theme", { theme: id }).catch((e) =>
    console.error("[control] set_theme failed:", e)
  );
  if (!panel.hidden) {
    // Customizing: retarget the live overlay to the new theme.
    draft = { ...(savedOverrides[id] ?? {}) };
    buildControls();
    onParamChange();
  } else {
    // Not customizing: persist first, THEN play a one-shot demo, so the demo
    // overlay reads the new theme from config (avoids a set_theme/preview race).
    persisted
      .then(() => invoke("preview_overlay"))
      .catch((e) => console.error("[control] preview_overlay failed:", e));
  }
}

// Highlight the currently-saved theme on load; also capture saved overrides.
invoke<Config>("get_config")
  .then((cfg) => {
    activeTheme = cfg.theme;
    savedOverrides = cfg.theme_overrides ?? {};
    renderThemeButtons();
  })
  .catch(() => renderThemeButtons());

// First-run onboarding: Rust emits this when the window is closed before the
// user has chosen how the app should behave.
const overlay = document.getElementById("onboarding")!;
listen("show-onboarding", () => overlay.classList.add("show"));

document.getElementById("ob-confirm")!.addEventListener("click", () => {
  const postBoot = (document.querySelector('input[name="post_boot"]:checked') as HTMLInputElement).value;
  const closeAction = (document.querySelector('input[name="close_action"]:checked') as HTMLInputElement).value;
  // Rust persists the choice and then performs the close (hide or quit).
  invoke("complete_onboarding", { postBoot, closeAction })
    .then(() => overlay.classList.remove("show"))
    .catch((e) =>
      console.error("[control] complete_onboarding failed:", e)
    );
});

// ---- Customize panel ----------------------------------------------------
// `draft` holds the in-progress edits for the active theme (a copy of saved +
// live edits). `savedOverrides` is declared above near `activeTheme`.
let draft: Record<string, string> = {};

const panel = document.getElementById("customize")!;
const controlsEl = document.getElementById("customize-controls")!;

/** Current value of a param: a draft edit, else the theme default. */
function paramValue(p: ThemeParam): string {
  return draft[p.key] ?? p.default;
}

/** (Re)build the controls for the active theme from its manifest + draft. */
function buildControls() {
  controlsEl.innerHTML = "";
  for (const p of getTheme(activeTheme).params) {
    const row = document.createElement("div");
    row.className = "cust-row";
    const label = document.createElement("label");
    label.textContent = p.label;
    row.appendChild(label);
    row.appendChild(controlFor(p));
    controlsEl.appendChild(row);
  }
}

function controlFor(p: ThemeParam): HTMLElement {
  const wrap = document.createElement("div");
  wrap.className = "cust-control";
  const value = paramValue(p);

  if (p.type === "color") {
    const { hex, alpha } = parseColor(value);
    const swatch = document.createElement("input");
    swatch.type = "color";
    swatch.value = hex;
    const a = document.createElement("input");
    a.type = "range";
    a.min = "0"; a.max = "1"; a.step = "0.01"; a.value = String(alpha);
    const onEdit = () => {
      draft[p.key] = formatColor(swatch.value, parseFloat(a.value));
      onParamChange();
    };
    swatch.addEventListener("input", onEdit);
    a.addEventListener("input", onEdit);
    wrap.append(swatch, a);
  } else if (p.type === "length") {
    const range = document.createElement("input");
    range.type = "range";
    range.min = String(p.min ?? 0); range.max = String(p.max ?? 100);
    range.step = String(p.step ?? 1);
    range.value = String(parseFloat(value));
    const out = document.createElement("span");
    out.className = "cust-out";
    out.textContent = `${range.value}${p.unit ?? ""}`;
    range.addEventListener("input", () => {
      draft[p.key] = `${range.value}${p.unit ?? ""}`;
      out.textContent = `${range.value}${p.unit ?? ""}`;
      onParamChange();
    });
    wrap.append(range, out);
  } else {
    // number with a 0..1 range → toggle
    const cb = document.createElement("input");
    cb.type = "checkbox";
    cb.checked = value !== "0";
    cb.addEventListener("change", () => {
      draft[p.key] = cb.checked ? "1" : "0";
      onParamChange();
    });
    wrap.appendChild(cb);
  }
  return wrap;
}

let emitTimer: number | undefined;
/** Push the current draft to the live overlay (debounced ~60ms). */
function onParamChange() {
  window.clearTimeout(emitTimer);
  emitTimer = window.setTimeout(() => {
    emit("preview-params", { theme: activeTheme, overrides: draft }).catch((e) =>
      console.error("[control] preview-params emit failed:", e)
    );
  }, 60);
}

function openCustomize() {
  draft = { ...(savedOverrides[activeTheme] ?? {}) };
  buildControls();
  panel.hidden = false;
  invoke("open_live_preview").catch((e) =>
    console.error("[control] open_live_preview failed:", e)
  );
  onParamChange(); // push the current (saved) values once the overlay is up
}

function closeCustomize() {
  panel.hidden = true;
  invoke("close_live_preview").catch((e) =>
    console.error("[control] close_live_preview failed:", e)
  );
}

document.getElementById("customize-toggle")!.addEventListener("click", () => {
  if (panel.hidden) openCustomize();
  else closeCustomize();
});

document.getElementById("cust-save")!.addEventListener("click", () => {
  invoke("set_theme_overrides", { theme: activeTheme, overrides: draft })
    .then(() => { savedOverrides[activeTheme] = { ...draft }; })
    .catch((e) => console.error("[control] set_theme_overrides failed:", e));
});

document.getElementById("cust-reset")!.addEventListener("click", () => {
  draft = {};
  buildControls();
  invoke("set_theme_overrides", { theme: activeTheme, overrides: {} })
    .then(() => { delete savedOverrides[activeTheme]; })
    .catch((e) => console.error("[control] reset overrides failed:", e));
  onParamChange();
});

document.getElementById("cust-close")!.addEventListener("click", closeCustomize);
