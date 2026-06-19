import "./glass/glass.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWindow } from "@tauri-apps/api/window";
import { GlassRenderer, AppView } from "./glass/render";

interface Config { enabled: boolean; theme: string; confirmation_linger_secs: number; run_at_login: boolean; compression_mode: string; }

type MonitorEvent =
  | { kind: "app-launched"; id: string }
  | { kind: "progress"; done: number; total: number }
  | { kind: "settling"; cpu: number; disk_bps: number }
  | { kind: "ready"; elapsed_secs: number };

async function main() {
  const bar = document.getElementById("bar")!;
  const renderer = new GlassRenderer(bar);

  let appsReady = false;
  const buffered: string[] = [];

  const cfg = await invoke<Config>("get_config");

  // Register the listener first so app-launched events fired during the (slow)
  // get_startup_apps call aren't missed. But never let a listen failure block
  // loading/rendering the apps — wrap it so we always proceed to invoke.
  try {
    await listen<MonitorEvent>("monitor-event", (e) => {
      const ev = e.payload;
      if (ev.kind === "app-launched") {
        if (appsReady) renderer.markLaunched(ev.id);
        else buffered.push(ev.id);
      } else if (ev.kind === "ready") {
        renderer.showReady(ev.elapsed_secs, cfg.confirmation_linger_secs, () => {
          getCurrentWindow().close();
        });
      }
    });
  } catch (err) {
    console.error("[overlay] event listen failed:", err);
  }

  const apps = await invoke<AppView[]>("get_startup_apps");
  renderer.setApps(apps);
  appsReady = true;
  for (const id of buffered) renderer.markLaunched(id);
  buffered.length = 0;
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
