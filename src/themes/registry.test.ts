import { describe, it, expect } from "vitest";
import { getTheme, DEFAULT_THEME, THEME_LIST } from "./registry";
import { resolveParams } from "./params";

describe("theme registry", () => {
  it("returns the requested theme by id", () => {
    expect(getTheme("glass").id).toBe("glass");
    expect(getTheme("minimal").id).toBe("minimal");
  });

  it("falls back to the default theme for an unknown id", () => {
    expect(getTheme("does-not-exist").id).toBe(DEFAULT_THEME);
  });

  it("glass and minimal share the cssVar surface but differ in values", () => {
    const g = new Map(resolveParams(getTheme("glass")));
    const m = new Map(resolveParams(getTheme("minimal")));
    // Identical contract surface (same CSS variables defined)...
    expect([...g.keys()].sort()).toEqual([...m.keys()].sort());
    // ...but a genuinely different skin.
    expect(g.get("--bar-bg")).not.toBe(m.get("--bar-bg"));
    // Glass shimmers, Minimal is flat — these are the literal CSS-var values
    // (strings written to `opacity`), not booleans.
    expect(g.get("--shimmer-opacity")).toBe("1");
    expect(m.get("--shimmer-opacity")).toBe("0");
  });

  it("THEME_LIST exposes every registered theme with a non-empty name", () => {
    const listed = THEME_LIST.map((t) => t.id).sort();
    expect(listed).toEqual(["glass", "minimal"]);
    expect(THEME_LIST.every((t) => getTheme(t.id).id === t.id)).toBe(true);
    expect(THEME_LIST.every((t) => t.name !== "")).toBe(true);
  });
});
