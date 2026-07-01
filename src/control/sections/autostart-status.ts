export type AutostartKind = "early" | "late" | "off";

export interface StatusLine {
  text: string;
  warn: boolean;
  showEnable: boolean;
}

/** UI copy + affordances for each live autostart level. The copy is benefit-first
 *  for the good state and makes the degraded states (late / off) unmistakable —
 *  the bar starts last and misses most of the startup it exists to show. */
export function statusLine(kind: AutostartKind): StatusLine {
  switch (kind) {
    case "early":
      return {
        text:
          "✓ On — the bar is ready the moment your PC starts, so it can show your whole startup. This is how the app is meant to run.",
        warn: false,
        showEnable: false,
      };
    case "late":
      return {
        text:
          "⚠ Running, but starting LATE. Windows holds it back until after your other apps, so the bar misses most of your startup. Click “Enable early launch” to fix it.",
        warn: true,
        showEnable: true,
      };
    case "off":
      return {
        text:
          "⚠ Off — the bar can't show your startup at all. Only leave this off if you're OK with a much worse experience.",
        warn: true,
        showEnable: false,
      };
  }
}

/** The toggle is "on" whenever the app is registered to start at all — early
 *  (onlogon task) or late (Run-key). Only "off" means no autostart. Live
 *  registration, not persisted intent, is the source of truth for the toggle. */
export function isAutostartOn(kind: AutostartKind): boolean {
  return kind !== "off";
}
