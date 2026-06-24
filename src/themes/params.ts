import type { ThemeManifest } from "./types";
import { getTheme } from "./registry";

/** Resolve a manifest's params against optional user overrides into ordered
 *  [cssVar, value] pairs. Pure (no DOM). Overrides are keyed by param `key`;
 *  missing keys fall back to the param default and unknown keys are ignored. */
export function resolveParams(
  manifest: ThemeManifest,
  overrides: Record<string, string> = {}
): Array<[string, string]> {
  return manifest.params.map((p) => [p.cssVar, overrides[p.key] ?? p.default]);
}

/** Resolve theme `id` (with optional overrides) and write its params as CSS
 *  custom properties on :root, so the static engine stylesheet renders in that
 *  theme. `overrides` is for 2B's per-theme customization; 2A passes none. */
export function applyTheme(id: string, overrides: Record<string, string> = {}): void {
  const root = document.documentElement;
  for (const [cssVar, value] of resolveParams(getTheme(id), overrides)) {
    root.style.setProperty(cssVar, value);
  }
}
