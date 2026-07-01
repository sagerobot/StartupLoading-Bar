import { describe, it, expect } from "vitest";
import { statusLine, isAutostartOn } from "./autostart-status";

describe("statusLine", () => {
  it("early: reassuring, no warning, no enable button", () => {
    const s = statusLine("early");
    expect(s.warn).toBe(false);
    expect(s.showEnable).toBe(false);
    expect(s.text).toMatch(/early/i);
  });

  it("late: warns loudly about missing the boot and offers enable", () => {
    const s = statusLine("late");
    expect(s.warn).toBe(true);
    expect(s.showEnable).toBe(true);
    expect(s.text).toMatch(/late/i);
    expect(s.text).toMatch(/miss/i);
  });

  it("off: explains the bar can't track startup", () => {
    const s = statusLine("off");
    expect(s.warn).toBe(false);
    expect(s.showEnable).toBe(false);
    expect(s.text).toMatch(/track startup/i);
  });
});

describe("isAutostartOn", () => {
  it("is true for early and late, false only for off", () => {
    expect(isAutostartOn("early")).toBe(true);
    expect(isAutostartOn("late")).toBe(true);
    expect(isAutostartOn("off")).toBe(false);
  });
});
