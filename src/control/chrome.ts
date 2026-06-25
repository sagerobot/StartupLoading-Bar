import { getTheme } from "../themes/registry";
import type { ChromePalette, ThemeManifest } from "../themes/types";

/** Default Control-Center chrome = the original hardcoded control.css :root.
 *  Used for themes that declare no chrome (forward-compat) and as the safe
 *  baseline. Equal to Glass's chrome, so the default look is unchanged. */
export const DEFAULT_CHROME: ChromePalette = {
  bg: "#14181f",
  surface: "#1c222c",
  border: "rgba(255, 255, 255, 0.1)",
  text: "#e6ebf2",
  muted: "#9aa6b6",
  accent: "#18c98b",
};

const VAR_MAP: Array<[keyof ChromePalette, string]> = [
  ["bg", "--cc-bg"],
  ["surface", "--cc-surface"],
  ["border", "--cc-border"],
  ["text", "--cc-text"],
  ["muted", "--cc-muted"],
  ["accent", "--cc-accent"],
];

/** A theme's chrome palette, or DEFAULT_CHROME when it declares none. Pure. */
export function resolveChrome(theme: ThemeManifest): ChromePalette {
  return theme.chrome ?? DEFAULT_CHROME;
}

/** Apply a theme's Control-Center chrome to the :root --cc-* variables.
 *  Unknown ids resolve to the default theme via getTheme. */
export function applyChrome(themeId: string): void {
  const palette = resolveChrome(getTheme(themeId));
  const root = document.documentElement;
  for (const [key, cssVar] of VAR_MAP) {
    root.style.setProperty(cssVar, palette[key]);
  }
}
