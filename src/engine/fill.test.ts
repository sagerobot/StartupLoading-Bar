import { describe, it, expect } from "vitest";
import { stepFill, sweepDurationMs } from "./fill";

describe("sweepDurationMs", () => {
  it("snappy is quicker than balanced is quicker than smooth", () => {
    expect(sweepDurationMs("snappy")).toBeLessThan(sweepDurationMs("balanced"));
    expect(sweepDurationMs("balanced")).toBeLessThan(sweepDurationMs("smooth"));
  });
  it("unknown feel falls back to balanced", () => {
    expect(sweepDurationMs("bogus")).toBe(sweepDurationMs("balanced"));
  });
});

describe("stepFill", () => {
  it("returns target exactly when already there", () => {
    expect(stepFill(0.4, 0.4, "balanced", 16)).toBe(0.4);
  });

  it("advances toward the target without overshooting", () => {
    const next = stepFill(0, 1, "balanced", 16);
    expect(next).toBeGreaterThan(0);
    expect(next).toBeLessThan(1);
  });

  it("snaps to target when the eased step would overshoot", () => {
    // Tiny remaining distance + a long frame → clamp to target, no overshoot.
    expect(stepFill(0.99, 1, "smooth", 1000)).toBe(1);
  });

  it("caps burst speed: snappy advances faster than smooth over one frame", () => {
    const snappy = stepFill(0, 1, "snappy", 16);
    const smooth = stepFill(0, 1, "smooth", 16);
    expect(snappy).toBeGreaterThan(smooth);
  });

  it("respects the max-speed cap (one 16ms frame never crosses the whole bar)", () => {
    expect(stepFill(0, 1, "snappy", 16)).toBeLessThan(0.2); // maxSpeed 6/s * 0.016 ≈ 0.096
  });

  it("unknown feel falls back to balanced", () => {
    expect(stepFill(0, 1, "bogus", 16)).toBe(stepFill(0, 1, "balanced", 16));
  });
});
