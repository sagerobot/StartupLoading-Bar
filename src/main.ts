import "./overlay.css";
import "./engine/bar.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { BarRenderer, AppView, Config } from "./engine/render";
import { applyTheme } from "./themes/params";
import { demoApps } from "./demo/preview";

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
  | ReadyEvent;
type ReadyEvent = { kind: "ready"; elapsed_secs: number; usual_secs: number | null };

/** Mirror of the Rust `MonitorSnapshot`. */
interface MonitorSnapshot { launched: string[]; ready: ReadyEvent | null }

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

  // Until the apps are on screen, events are only collected: setApps() resets
  // the renderer, so a Ready shown before it would be cancelled and the bar
  // would never leave the screen.
  let appsReady = false;
  let finished = false;
  let lingerSecs = 5;
  const buffered: string[] = [];
  let bufferedReady: ReadyEvent | null = null;

  const onLaunched = (id: string) => {
    if (appsReady) renderer.markLaunched(id);
    else buffered.push(id);
  };
  const onReady = (ev: ReadyEvent) => {
    if (finished) return;
    if (!appsReady) { bufferedReady = ev; return; }
    finished = true;
    renderer.showReady(ev.elapsed_secs, lingerSecs, () => {
      // Hand off to Rust: become the resident tray app instead of closing
      // (closing the only window would exit the process).
      invoke("finish_overlay").catch((e) =>
        console.error("[overlay] finish_overlay failed:", e)
      );
    }, ev.usual_secs);
  };

  // Register the listener FIRST, then catch up on what the monitor reported
  // while this page was still loading (duplicates are harmless). A failure here
  // must not block loading/rendering the apps, so it's wrapped.
  try {
    await listen<MonitorEvent>("monitor-event", (e) => {
      const ev = e.payload;
      if (ev.kind === "app-launched") onLaunched(ev.id);
      else if (ev.kind === "ready") onReady(ev);
    });
    const missed = await invoke<MonitorSnapshot>("get_monitor_state");
    missed.launched.forEach(onLaunched);
    if (missed.ready) onReady(missed.ready);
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
  renderer.setFeel(cfg.fill_feel);
  renderer.setApps(apps);
  appsReady = true;
  for (const id of buffered) renderer.markLaunched(id);
  buffered.length = 0;
  if (bufferedReady) onReady(bufferedReady);

  // Icons load after first paint so the bar appears immediately.
  invoke<Record<string, string>>("get_icons", { ids: apps.map((a) => a.id) })
    .then((icons) => renderer.applyIcons(icons))
    .catch((e) => console.error("[overlay] icon load failed:", e));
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
  renderer.setFeel(cfg.fill_feel);
  renderer.setApps(apps);

  // Icons load after first paint (canned apps have none — the lookup just
  // returns nothing for them).
  invoke<Record<string, string>>("get_icons", { ids: apps.map((a) => a.id) })
    .then((icons) => renderer.applyIcons(icons))
    .catch((e) => console.error("[demo] icon load failed:", e));

  // One continuous fill sweep paced by the saved feel (a demo, not real events),
  // then the completion chip, then close the preview window.
  renderer.playFillSweep(() => {
    renderer.showReady(8, cfg.confirmation_linger_secs, () => {
      getCurrentWindow()
        .close()
        .catch((e) => console.error("[demo] window close failed:", e));
    });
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
