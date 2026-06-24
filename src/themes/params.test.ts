import { describe, it, expect } from "vitest";
import { resolveParams } from "./params";
import type { ThemeManifest } from "./types";

const FIXTURE: ThemeManifest = {
  id: "fix",
  name: "Fixture",
  params: [
    { key: "bg", label: "Background", type: "color", cssVar: "--bar-bg", default: "#000" },
    { key: "accent", label: "Accent", type: "color", cssVar: "--accent", default: "#0f0" },
  ],
};

describe("resolveParams", () => {
  it("uses defaults when no overrides are given", () => {
    expect(resolveParams(FIXTURE)).toEqual([
      ["--bar-bg", "#000"],
      ["--accent", "#0f0"],
    ]);
  });

  it("applies overrides by param key, leaving others at default", () => {
    expect(resolveParams(FIXTURE, { accent: "#ff0" })).toEqual([
      ["--bar-bg", "#000"],
      ["--accent", "#ff0"],
    ]);
  });

  it("ignores override keys that are not params", () => {
    expect(resolveParams(FIXTURE, { nope: "x" })).toEqual([
      ["--bar-bg", "#000"],
      ["--accent", "#0f0"],
    ]);
  });
});
