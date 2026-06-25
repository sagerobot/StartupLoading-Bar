import { describe, it, expect } from "vitest";
import { showName } from "./compression";

describe("showName", () => {
  it("current-keeps-name: hides non-current names when narrow, keeps the current one", () => {
    expect(showName("current-keeps-name", 40, false)).toBe(false); // narrow, not current
    expect(showName("current-keeps-name", 40, true)).toBe(true);   // narrow, current keeps name
    expect(showName("current-keeps-name", 120, false)).toBe(true); // wide enough
  });

  it("truncate-then-hide-all: hides every name when narrow, including the current", () => {
    expect(showName("truncate-then-hide-all", 40, true)).toBe(false);
    expect(showName("truncate-then-hide-all", 120, false)).toBe(true);
  });

  it("always-icon-only: names only when not compressed", () => {
    expect(showName("always-icon-only", 120, true)).toBe(true);  // not compressed
    expect(showName("always-icon-only", 80, true)).toBe(false);  // compressed → icon only
  });

  it("unknown mode falls back to current-keeps-name behavior", () => {
    expect(showName("bogus" as any, 40, true)).toBe(true);
    expect(showName("bogus" as any, 40, false)).toBe(false);
  });
});
