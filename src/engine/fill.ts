export type FillFeel = "snappy" | "balanced" | "smooth";

/** Per-feel controller bounds, in fill-fraction per second.
 *  - responsiveness: proportional speed = distance * responsiveness
 *  - minSpeed: floor so single completions still finish promptly (not laggy)
 *  - maxSpeed: cap so a burst catches up smoothly, never an instant jump */
const PRESETS: Record<FillFeel, { responsiveness: number; minSpeed: number; maxSpeed: number }> = {
  snappy:   { responsiveness: 8, minSpeed: 2.0, maxSpeed: 6.0 },
  balanced: { responsiveness: 5, minSpeed: 1.2, maxSpeed: 3.5 },
  smooth:   { responsiveness: 3, minSpeed: 0.7, maxSpeed: 2.0 },
};

/** Ease `displayed` toward `target` (both 0..1) over `dtMs`, bounded by the
 *  feel's min/max speed; never overshoots. Pure. Unknown feel → balanced. */
export function stepFill(displayed: number, target: number, feel: FillFeel | string, dtMs: number): number {
  const p = PRESETS[feel as FillFeel] ?? PRESETS.balanced;
  const dist = target - displayed;
  if (Math.abs(dist) < 1e-4) return target;
  const speed = Math.min(Math.max(Math.abs(dist) * p.responsiveness, p.minSpeed), p.maxSpeed); // frac/sec
  const step = speed * (dtMs / 1000);
  if (step >= Math.abs(dist)) return target; // clamp, no overshoot
  return displayed + Math.sign(dist) * step;
}

/** How long the demo/preview fill sweep takes to glide 0→100% for each feel (ms).
 *  Snappy is quick, Smooth is leisurely. Used ONLY for the scripted demo/preview
 *  (no real launch events); the real boot bar is event-driven via the PRESETS
 *  catch-up bounds above. Unknown feel → balanced. */
const SWEEP_MS: Record<FillFeel, number> = { snappy: 2000, balanced: 3200, smooth: 4800 };

export function sweepDurationMs(feel: FillFeel | string): number {
  return SWEEP_MS[feel as FillFeel] ?? SWEEP_MS.balanced;
}
