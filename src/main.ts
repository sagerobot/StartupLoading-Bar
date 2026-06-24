import "./engine/bar.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { BarRenderer, AppView, Config } from "./engine/render";
import { applyTheme } from "./themes/params";

type MonitorEvent =
  | { kind: "app-launched"; id: string }
  | { kind: "progress"; done: number; total: number }
  | { kind: "ready"; elapsed_secs: number };

async function main() {
  const bar = document.getElementById("bar")!;
  const renderer = new BarRenderer(bar);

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
  applyTheme(cfg.theme);

  renderer.setApps(apps);
  appsReady = true;
  for (const id of buffered) renderer.markLaunched(id);
  buffered.length = 0;

  // Icons load after first paint so the bar appears immediately.
  invoke<Record<string, string>>("get_icons", { ids: apps.map((a) => a.id) })
    .then((icons) => renderer.applyIcons(icons))
    .catch((e) => console.error("[overlay] icon load failed:", e));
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
