import { describe, it, expect } from "vitest";
import { computeLayout } from "./layout";

describe("computeLayout", () => {
  it("grows with app count below the cap", () => {
    const r = computeLayout({ appCount: 3, monitorWidth: 1920 });
    expect(r.barWidth).toBe(3 * 130); // 390, under 640 cap
    expect(r.segmentWidth).toBe(130);
  });

  it("caps bar width at one third of the monitor", () => {
    const r = computeLayout({ appCount: 20, monitorWidth: 1920 });
    expect(r.barWidth).toBe(640); // 1920/3
    expect(r.segmentWidth).toBe(640 / 20); // compressed
  });

  it("never shrinks below the minimum bar width", () => {
    const r = computeLayout({ appCount: 1, monitorWidth: 1920 });
    expect(r.barWidth).toBe(220); // minBarWidth, since 130 < 220
    expect(r.segmentWidth).toBe(220); // 1 segment fills the min width
  });

  it("compresses segments equally past the cap", () => {
    const r = computeLayout({ appCount: 10, monitorWidth: 900 });
    expect(r.barWidth).toBe(300); // 900/3
    expect(r.segmentWidth).toBe(30);
  });
});
