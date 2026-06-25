/** One customizable theme value, surfaced to the renderer as a CSS variable.
 *  2A uses only `cssVar` + `default`; `type` is advisory now and selects the
 *  2B settings-UI control later. `label` is for that 2B UI. */
export interface ThemeParam {
  key: string; // stable id, unique within a theme; how overrides address it
  label: string; // human-readable name (for the 2B settings UI)
  type: "color" | "length" | "number"; // advisory in 2A; no behavior yet
  cssVar: string; // CSS custom property this writes, e.g. "--bar-bg"
  default: string; // default value as a literal CSS value
  min?: number; // length/number controls
  max?: number;
  step?: number;
  unit?: string; // appended to a length value, e.g. "px"
}

/** A theme = identity + its customizable params. For 2A (skins) the params
 *  fully define the theme; there is no per-theme CSS or JS bundle yet. */
export interface ThemeManifest {
  id: string; // matches Config.theme
  name: string; // display name
  params: ThemeParam[];
}
