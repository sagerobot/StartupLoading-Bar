import { describe, it, expect } from "vitest";
import { glass } from "./glass";
import { minimal } from "./minimal";
import { synthwave } from "./synthwave";
import type { ChromePalette } from "./types";

const KEYS: Array<keyof ChromePalette> = ["bg", "surface", "border", "text", "muted", "accent"];

describe("built-in theme chrome palettes", () => {
  for (const theme of [glass, minimal, synthwave]) {
    it(`${theme.id} declares a complete chrome palette`, () => {
      expect(theme.chrome).toBeDefined();
      for (const k of KEYS) {
        expect(typeof theme.chrome![k]).toBe("string");
        expect(theme.chrome![k].length).toBeGreaterThan(0);
      }
    });
  }
});
