export interface LayoutInput {
  appCount: number;
  monitorWidth: number;
  idealSegmentWidth?: number; // default 130
  minBarWidth?: number;       // default 220
}
export interface LayoutResult {
  barWidth: number;
  segmentWidth: number;
}
export function computeLayout(input: LayoutInput): LayoutResult {
  const ideal = input.idealSegmentWidth ?? 130;
  const minBar = input.minBarWidth ?? 220;
  // Cap the bar at two-thirds of the monitor width. Wide/ultrawide displays
  // look better with a longer bar (was one-third originally).
  const cap = Math.floor((input.monitorWidth * 2) / 3);
  const n = Math.max(input.appCount, 1);

  let barWidth = Math.min(n * ideal, cap);
  barWidth = Math.max(barWidth, minBar);
  // Don't exceed the cap even after applying the minimum.
  barWidth = Math.min(barWidth, Math.max(cap, minBar));

  const segmentWidth = barWidth / n;
  return { barWidth, segmentWidth };
}
