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

const LAST_THEME_KEY = "slb-last-theme";

/** A theme's chrome palette, or DEFAULT_CHROME when it declares none. Pure. */
export function resolveChrome(theme: ThemeManifest): ChromePalette {
  return theme.chrome ?? DEFAULT_CHROME;
}

/** Apply a theme's Control-Center chrome to the :root --cc-* variables, and
 *  remember the id so the next open can paint the right palette synchronously
 *  (no flash of default Glass before get_config resolves). Unknown ids resolve
 *  to the default theme via getTheme. */
export function applyChrome(themeId: string): void {
  const theme = getTheme(themeId);
  const palette = resolveChrome(theme);
  const root = document.documentElement;
  for (const [key, cssVar] of VAR_MAP) {
    root.style.setProperty(cssVar, palette[key]);
  }
  try { localStorage.setItem(LAST_THEME_KEY, theme.id); } catch { /* private mode / no storage */ }
}

/** Apply the last-used theme's chrome synchronously at startup (before the
 *  async get_config arrives), defaulting to Glass. Eliminates the first-paint
 *  flash for non-Glass users. */
export function applyLastChrome(): void {
  let last = "glass";
  try { last = localStorage.getItem(LAST_THEME_KEY) ?? "glass"; } catch { /* no storage */ }
  applyChrome(last);
}
