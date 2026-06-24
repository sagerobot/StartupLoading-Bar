import type { ThemeManifest } from "./types";

/** Resolve a manifest's params against optional user overrides into ordered
 *  [cssVar, value] pairs. Pure (no DOM). Overrides are keyed by param `key`;
 *  missing keys fall back to the param default and unknown keys are ignored. */
export function resolveParams(
  manifest: ThemeManifest,
  overrides: Record<string, string> = {}
): Array<[string, string]> {
  return manifest.params.map((p) => [p.cssVar, overrides[p.key] ?? p.default]);
}
