/** Parse a CSS color (`#rgb`, `#rrggbb`, or `rgb(a)(...)`) into a lowercase
 *  `#rrggbb` hex + alpha in [0,1]. Unparseable input → black, fully opaque.
 *  Never throws. */
export function parseColor(css: string): { hex: string; alpha: number } {
  const s = css.trim().toLowerCase();
  const fallback = { hex: "#000000", alpha: 1 };
  if (s.startsWith("#")) {
    const h = s.slice(1);
    if (/^[0-9a-f]{3}$/.test(h)) {
      return { hex: "#" + h.split("").map((c) => c + c).join(""), alpha: 1 };
    }
    if (/^[0-9a-f]{6}$/.test(h)) return { hex: "#" + h, alpha: 1 };
    return fallback;
  }
  const m = s.match(/^rgba?\(([^)]+)\)$/);
  if (m) {
    const parts = m[1].split(",").map((p) => p.trim());
    if (parts.length >= 3) {
      const r = clampByte(parseFloat(parts[0]));
      const g = clampByte(parseFloat(parts[1]));
      const b = clampByte(parseFloat(parts[2]));
      const a = parts.length >= 4 ? clampUnit(parseFloat(parts[3])) : 1;
      if (![r, g, b, a].some((n) => Number.isNaN(n))) {
        return { hex: rgbToHex(r, g, b), alpha: a };
      }
    }
  }
  return fallback;
}

/** Format a `#rrggbb` hex + alpha back to CSS: `#rrggbb` when opaque, else
 *  `rgba(r,g,b,a)` (alpha rounded to 2 decimals). */
export function formatColor(hex: string, alpha: number): string {
  if (alpha >= 1) return hex.toLowerCase();
  const { r, g, b } = hexToRgb(hex);
  const a = Math.round(clampUnit(alpha) * 100) / 100;
  return `rgba(${r},${g},${b},${a})`;
}

function clampByte(n: number): number {
  return Number.isNaN(n) ? NaN : Math.max(0, Math.min(255, Math.round(n)));
}
function clampUnit(n: number): number {
  return Number.isNaN(n) ? NaN : Math.max(0, Math.min(1, n));
}
function rgbToHex(r: number, g: number, b: number): string {
  return "#" + [r, g, b].map((x) => x.toString(16).padStart(2, "0")).join("");
}
function hexToRgb(hex: string): { r: number; g: number; b: number } {
  const h = hex.replace("#", "");
  return {
    r: parseInt(h.slice(0, 2), 16),
    g: parseInt(h.slice(2, 4), 16),
    b: parseInt(h.slice(4, 6), 16),
  };
}
