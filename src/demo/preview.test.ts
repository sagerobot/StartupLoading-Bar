import { describe, it, expect } from "vitest";
import { demoApps } from "./preview";
import type { AppView } from "../engine/render";

describe("demoApps", () => {
  it("returns the real apps unchanged when some were detected", () => {
    const real: AppView[] = [{ id: "a", name: "A", provisional: false }];
    expect(demoApps(real)).toBe(real);
  });

  it("falls back to a non-empty canned set when none were detected", () => {
    const out = demoApps([]);
    expect(out.length).toBeGreaterThan(0);
    expect(out.every((a) => a.id !== "" && a.name !== "")).toBe(true);
    expect(out.every((a) => !a.provisional)).toBe(true);
  });
});
