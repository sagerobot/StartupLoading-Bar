// @vitest-environment happy-dom
import { describe, it, expect, beforeEach } from "vitest";
import { applyChrome, resolveChrome, DEFAULT_CHROME } from "./chrome";
import { synthwave } from "../themes/synthwave";
import type { ThemeManifest } from "../themes/types";

beforeEach(() => {
  document.documentElement.removeAttribute("style");
});

describe("resolveChrome", () => {
  it("returns the theme's chrome when present", () => {
    expect(resolveChrome(synthwave)).toEqual(synthwave.chrome);
  });
  it("falls back to DEFAULT_CHROME when a theme has no chrome", () => {
    const bare = { id: "bare", name: "Bare", params: [] } as ThemeManifest;
    expect(resolveChrome(bare)).toEqual(DEFAULT_CHROME);
  });
});

describe("applyChrome", () => {
  it("writes the theme's palette to the --cc-* variables", () => {
    applyChrome("synthwave");
    const root = document.documentElement.style;
    expect(root.getPropertyValue("--cc-bg")).toBe(synthwave.chrome!.bg);
    expect(root.getPropertyValue("--cc-accent")).toBe(synthwave.chrome!.accent);
  });
  it("falls back to the default theme's palette for an unknown id", () => {
    applyChrome("does-not-exist");
    // getTheme falls back to Glass (the default theme), whose chrome == DEFAULT_CHROME.
    expect(document.documentElement.style.getPropertyValue("--cc-bg")).toBe(DEFAULT_CHROME.bg);
  });
});
