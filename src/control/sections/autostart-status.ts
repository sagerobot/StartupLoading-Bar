export type AutostartKind = "early" | "late" | "off";

export interface StatusLine {
  text: string;
  warn: boolean;
  showEnable: boolean;
}

/** UI copy + affordances for each live autostart level. The "late" wording must
 *  make the degraded experience unmistakable — the bar starts last and misses
 *  most of the boot it exists to show. */
export function statusLine(kind: AutostartKind): StatusLine {
  switch (kind) {
    case "early":
      return { text: "✓ Starts early — first thing at boot.", warn: false, showEnable: false };
    case "late":
      return {
        text:
          "⚠ Starting LATE — Windows delays this until after your other startup apps, so the bar misses most of your boot.",
        warn: true,
        showEnable: true,
      };
    case "off":
      return {
        text: "The bar can't track startup unless it launches with Windows.",
        warn: false,
        showEnable: false,
      };
  }
}
