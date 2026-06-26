import { describe, it, expect } from "vitest";
import { formatOffset, bucketImpacts, sortEntries } from "./startup-manager-util";

describe("formatOffset", () => {
  it("formats seconds as m:ss", () => {
    expect(formatOffset(38)).toBe("0:38");
    expect(formatOffset(72)).toBe("1:12");
    expect(formatOffset(5)).toBe("0:05");
  });
});

describe("bucketImpacts", () => {
  it("buckets relative to the max, thirds = low/med/high", () => {
    const out = bucketImpacts([10, 50, 90]); // max 90 -> .11/.56/1.0
    expect(out[0]).toEqual({ fraction: 10 / 90, label: "low" });
    expect(out[1]).toEqual({ fraction: 50 / 90, label: "med" });
    expect(out[2]).toEqual({ fraction: 1, label: "high" });
  });
  it("nulls stay null and don't affect the max", () => {
    const out = bucketImpacts([null, 20]);
    expect(out[0]).toBeNull();
    expect(out[1]).toEqual({ fraction: 1, label: "high" });
  });
  it("all-null or all-zero yields all null", () => {
    expect(bucketImpacts([null, null])).toEqual([null, null]);
    expect(bucketImpacts([0, 0])).toEqual([null, null]);
  });
});

describe("sortEntries", () => {
  const rows = [
    { name: "Beta", time: 50, impact: 10 },
    { name: "alpha", time: 10, impact: 90 },
    { name: "Gamma", time: null as number | null, impact: null as number | null },
  ];
  const key = (r: typeof rows[0]) => ({ name: r.name, time: r.time, impact: r.impact });

  it("name sorts case-insensitively A-Z", () => {
    expect(sortEntries(rows, "name", key).map((r) => r.name)).toEqual(["alpha", "Beta", "Gamma"]);
  });
  it("time sorts ascending, nulls last", () => {
    expect(sortEntries(rows, "time", key).map((r) => r.name)).toEqual(["alpha", "Beta", "Gamma"]);
  });
  it("impact sorts heaviest first, nulls last", () => {
    expect(sortEntries(rows, "impact", key).map((r) => r.name)).toEqual(["alpha", "Beta", "Gamma"]);
  });
});
