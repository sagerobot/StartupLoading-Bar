import "./engine/bar.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { BarRenderer, AppView, Config } from "./engine/render";
import { applyTheme } from "./themes/params";
import { demoApps, runPreview, CANNED_APPS } from "./demo/preview";
import { paintRepresentative } from "./demo/live";

/** Apply the bar's in-window vertical placement (anchor + offset) from config.
 *  The Rust side positions the WINDOW to the right monitor edge; this positions
 *  the BAR within that window. */
function applyPlacement(cfg: Config) {
  document.documentElement.style.setProperty("--bar-offset", `${cfg.bar_offset_px}px`);
  document.body.classList.toggle("anchor-bottom", cfg.bar_anchor === "bottom");
}

type MonitorEvent =
  | { kind: "app-launched"; id: string }
  | { kind: "progress"; done: number; total: number }
  | { kind: "ready"; elapsed_secs: number };

async function main() {
  const bar = document.getElementById("bar")!;
  const renderer = new BarRenderer(bar);

  // Demo/preview mode: the Control Center opened this overlay with ?demo=1.
  // Play a simulated cycle instead of listening for real monitor events, and
  // close our own window at the end (never finish_overlay → resident handoff).
  if (new URLSearchParams(location.search).has("demo")) {
    await runDemo(renderer);
    return;
  }

  // Live customization preview: the Customize panel opened this overlay with
  // ?preview=live. Paint a representative static bar and apply theme params
  // streamed from the panel. Never self-closes (the panel closes it).
  if (new URLSearchParams(location.search).get("preview") === "live") {
    await runLive(renderer);
    return;
  }

  // ----- existing boot path below, unchanged -----

  let appsReady = false;
  const buffered: string[] = [];
  // Default linger; overwritten once config loads. The `ready` event fires only
  // after the settle window (many seconds in), so config is always loaded by
  // the time this is read.
  let lingerSecs = 5;

  // Register the listener FIRST so app-launched events fired during the (slow)
  // get_startup_apps call aren't missed. A listen failure must not block
  // loading/rendering the apps, so it's wrapped.
  try {
    await listen<MonitorEvent>("monitor-event", (e) => {
      const ev = e.payload;
      if (ev.kind === "app-launched") {
        if (appsReady) renderer.markLaunched(ev.id);
        else buffered.push(ev.id);
      } else if (ev.kind === "ready") {
        renderer.showReady(ev.elapsed_secs, lingerSecs, () => {
          // Hand off to Rust: become the resident tray app instead of closing
          // (closing the only window would exit the process).
          invoke("finish_overlay").catch((e) =>
            console.error("[overlay] finish_overlay failed:", e)
          );
        });
      }
    });
  } catch (err) {
    console.error("[overlay] event listen failed:", err);
  }

  // Fetch apps and config in parallel (both after the listener is registered).
  const [apps, cfg] = await Promise.all([
    invoke<AppView[]>("get_startup_apps"),
    invoke<Config>("get_config"),
  ]);
  lingerSecs = cfg.confirmation_linger_secs;
  applyTheme(cfg.theme, cfg.theme_overrides?.[cfg.theme] ?? {});
  applyPlacement(cfg);

  renderer.setCompressionMode(cfg.compression_mode);
  renderer.setApps(apps);
  appsReady = true;
  for (const id of buffered) renderer.markLaunched(id);
  buffered.length = 0;

  // Icons load after first paint so the bar appears immediately.
  invoke<Record<string, string>>("get_icons", { ids: apps.map((a) => a.id) })
    .then((icons) => renderer.applyIcons(icons))
    .catch((e) => console.error("[overlay] icon load failed:", e));
}

/** Live preview mode: paint a representative bar in the saved theme, then apply
 *  param overrides streamed from the Customize panel via `preview-params`. */
async function runLive(renderer: BarRenderer) {
  const [real, cfg] = await Promise.all([
    invoke<AppView[]>("get_startup_apps").catch(() => [] as AppView[]),
    invoke<Config>("get_config"),
  ]);
  const apps = real.length >= 3 ? real : CANNED_APPS;
  applyTheme(cfg.theme, cfg.theme_overrides?.[cfg.theme] ?? {});
  applyPlacement(cfg);
  renderer.setCompressionMode(cfg.compression_mode);
  paintRepresentative(renderer, apps);

  invoke<Record<string, string>>("get_icons", { ids: apps.map((a) => a.id) })
    .then((icons) => renderer.applyIcons(icons))
    .catch((e) => console.error("[live] icon load failed:", e));

  listen<{ theme: string; overrides: Record<string, string> }>("preview-params", (e) => {
    applyTheme(e.payload.theme, e.payload.overrides);
  }).catch((e) => console.error("[live] listen failed:", e));
}

/** Demo mode: load the real apps + theme, paint, and play a simulated startup
 *  cycle, then close this preview window. Falls back to a canned app set when
 *  no startup apps are detected. */
async function runDemo(renderer: BarRenderer) {
  const [real, cfg] = await Promise.all([
    invoke<AppView[]>("get_startup_apps").catch(() => [] as AppView[]),
    invoke<Config>("get_config"),
  ]);
  applyTheme(cfg.theme, cfg.theme_overrides?.[cfg.theme] ?? {});
  applyPlacement(cfg);

  const apps = demoApps(real);
  renderer.setCompressionMode(cfg.compression_mode);
  renderer.setApps(apps);

  // Icons load after first paint (canned apps have none — the lookup just
  // returns nothing for them).
  invoke<Record<string, string>>("get_icons", { ids: apps.map((a) => a.id) })
    .then((icons) => renderer.applyIcons(icons))
    .catch((e) => console.error("[demo] icon load failed:", e));

  runPreview(renderer, apps, cfg, () => {
    getCurrentWindow()
      .close()
      .catch((e) => console.error("[demo] window close failed:", e));
  });
}

main().catch((err) => {
  // The overlay has no visible devtools, so surface fatal errors on-screen.
  const bar = document.getElementById("bar");
  if (bar) {
    bar.style.width = "420px";
    bar.style.color = "#fff";
    bar.style.alignItems = "center";
    bar.style.justifyContent = "center";
    bar.style.fontSize = "13px";
    bar.textContent = "overlay error: " + (err?.message ?? String(err));
  }
  console.error("[overlay] startup failed:", err);
});
