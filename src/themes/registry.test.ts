import { describe, it, expect } from "vitest";
import { getTheme, DEFAULT_THEME, THEME_LIST } from "./registry";
import { resolveParams } from "./params";

describe("theme registry", () => {
  it("returns the requested theme by id", () => {
    expect(getTheme("glass").id).toBe("glass");
    expect(getTheme("minimal").id).toBe("minimal");
    expect(getTheme("synthwave").id).toBe("synthwave");
  });

  it("falls back to the default theme for an unknown id", () => {
    expect(getTheme("does-not-exist").id).toBe(DEFAULT_THEME);
  });

  it("all skins share one cssVar surface but differ in values", () => {
    const g = new Map(resolveParams(getTheme("glass")));
    const m = new Map(resolveParams(getTheme("minimal")));
    const s = new Map(resolveParams(getTheme("synthwave")));
    const surface = [...g.keys()].sort();
    // Identical contract surface (same CSS variables defined) across every skin...
    expect([...m.keys()].sort()).toEqual(surface);
    expect([...s.keys()].sort()).toEqual(surface);
    // ...but genuinely different skins (backgrounds all distinct).
    expect(new Set([g, m, s].map((x) => x.get("--bar-bg"))).size).toBe(3);
    // Glass shimmers, Minimal is flat — these are the literal CSS-var values
    // (strings written to `opacity`), not booleans.
    expect(g.get("--shimmer-opacity")).toBe("1");
    expect(m.get("--shimmer-opacity")).toBe("0");
  });

  it("THEME_LIST exposes every registered theme with a non-empty name", () => {
    const listed = THEME_LIST.map((t) => t.id).sort();
    expect(listed).toEqual(["glass", "minimal", "synthwave"]);
    expect(THEME_LIST.every((t) => getTheme(t.id).id === t.id)).toBe(true);
    expect(THEME_LIST.every((t) => t.name !== "")).toBe(true);
  });
});
