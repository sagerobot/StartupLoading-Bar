import { describe, it, expect } from "vitest";
import { parseColor, formatColor } from "./color";

describe("parseColor", () => {
  it("parses 6-digit hex (lowercased), opaque", () => {
    expect(parseColor("#1A0B2E")).toEqual({ hex: "#1a0b2e", alpha: 1 });
  });
  it("expands 3-digit hex", () => {
    expect(parseColor("#063")).toEqual({ hex: "#006633", alpha: 1 });
  });
  it("parses rgba with no-leading-zero alpha", () => {
    expect(parseColor("rgba(26,11,46,.82)")).toEqual({ hex: "#1a0b2e", alpha: 0.82 });
  });
  it("parses rgba with spaces", () => {
    expect(parseColor("rgba(255, 43, 214, 0.7)")).toEqual({ hex: "#ff2bd6", alpha: 0.7 });
  });
  it("parses rgb (no alpha) as opaque", () => {
    expect(parseColor("rgb(255,43,214)")).toEqual({ hex: "#ff2bd6", alpha: 1 });
  });
  it("falls back to black/opaque on garbage", () => {
    expect(parseColor("nope")).toEqual({ hex: "#000000", alpha: 1 });
  });
});

describe("formatColor", () => {
  it("returns hex when fully opaque", () => {
    expect(formatColor("#ff2bd6", 1)).toBe("#ff2bd6");
  });
  it("returns rgba when translucent", () => {
    expect(formatColor("#1a0b2e", 0.82)).toBe("rgba(26,11,46,0.82)");
  });
  it("round-trips through parseColor", () => {
    expect(parseColor(formatColor("#1a0b2e", 0.82))).toEqual({ hex: "#1a0b2e", alpha: 0.82 });
  });
});
