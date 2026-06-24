import type { ThemeManifest } from "./types";
import { glass } from "./glass";
import { minimal } from "./minimal";

export const DEFAULT_THEME = "glass";

const REGISTRY: Record<string, ThemeManifest> = {
  [glass.id]: glass,
  [minimal.id]: minimal,
};

/** Look up a theme manifest by id, falling back to the default theme for an
 *  unknown id so a stale/typo'd `Config.theme` never leaves the bar unstyled. */
export function getTheme(id: string): ThemeManifest {
  return REGISTRY[id] ?? REGISTRY[DEFAULT_THEME];
}

/** Ordered list of selectable themes (id + display name) for UI listing —
 *  e.g. the Control Center's theme buttons. */
export const THEME_LIST: ReadonlyArray<{ id: string; name: string }> = [
  { id: glass.id, name: glass.name },
  { id: minimal.id, name: minimal.name },
];
