import type { AppView } from "../engine/render";

/** Shown when the machine has no detected startup apps — generic names, no icons.
 *  The demo overlay and inline preview animate these via BarRenderer.playFillSweep. */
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
