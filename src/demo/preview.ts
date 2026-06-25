import type { BarRenderer, AppView, Config } from "../engine/render";

/** Milliseconds between each simulated app "launching". */
const STEP_MS = 400;

/** Shown when the machine has no detected startup apps (and reused by the live
 *  customization preview to guarantee enough segments). Generic names, no icons. */
export const CANNED_APPS: AppView[] = [
  { id: "demo-browser", name: "Browser", provisional: false },
  { id: "demo-chat", name: "Chat", provisional: false },
  { id: "demo-music", name: "Music", provisional: false },
  { id: "demo-cloud", name: "Cloud", provisional: false },
];

/** The real startup apps if any were detected, else the canned set. Pure. */
export function demoApps(real: AppView[]): AppView[] {
  return real.length > 0 ? real : CANNED_APPS;
}

/** Drive the renderer through a simulated startup cycle: each app ticks off
 *  STEP_MS apart, then the completion sequence plays. `onDone` fires when the
 *  user dismisses the "Ready" chip or its linger elapses. Assumes the caller
 *  already called `renderer.setApps(apps)`. */
export function runPreview(
  renderer: BarRenderer,
  apps: AppView[],
  cfg: Config,
  onDone: () => void,
): void {
  apps.forEach((app, i) => {
    window.setTimeout(() => renderer.markLaunched(app.id), (i + 1) * STEP_MS);
  });
  // `readyAt` (ms) is both when the completion sequence fires and the
  // simulated "took Ns" elapsed shown on the chip (readyAt / 1000 seconds) —
  // this is a preview, so the elapsed is synthetic, not wall-clock.
  const readyAt = (apps.length + 1) * STEP_MS;
  window.setTimeout(
    () => renderer.showReady(readyAt / 1000, cfg.confirmation_linger_secs, onDone),
    readyAt,
  );
}
