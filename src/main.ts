import "./glass/glass.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { GlassRenderer, AppView } from "./glass/render";

type MonitorEvent =
  | { kind: "app-launched"; id: string }
  | { kind: "progress"; done: number; total: number }
  | { kind: "settling"; cpu: number; disk_bps: number }
  | { kind: "ready"; elapsed_secs: number };

async function main() {
  const bar = document.getElementById("bar")!;
  const renderer = new GlassRenderer(bar);

  const apps = await invoke<AppView[]>("get_startup_apps");
  renderer.setApps(apps);

  await listen<MonitorEvent>("monitor-event", (e) => {
    const ev = e.payload;
    if (ev.kind === "app-launched") renderer.markLaunched(ev.id);
    // progress/settling/ready visuals handled in Phase 1D
  });
}

main();
