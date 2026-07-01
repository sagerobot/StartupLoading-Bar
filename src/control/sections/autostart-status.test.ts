import { describe, it, expect } from "vitest";
import { statusLine, isAutostartOn } from "./autostart-status";

describe("statusLine", () => {
  it("early: reassuring benefit-first copy, no warning, no enable button", () => {
    const s = statusLine("early");
    expect(s.warn).toBe(false);
    expect(s.showEnable).toBe(false);
    expect(s.text).toMatch(/whole startup/i);
  });

  it("late: warns loudly about missing the startup and offers enable", () => {
    const s = statusLine("late");
    expect(s.warn).toBe(true);
    expect(s.showEnable).toBe(true);
    expect(s.text).toMatch(/late/i);
    expect(s.text).toMatch(/miss/i);
  });

  it("off: warns that it's a much worse experience", () => {
    const s = statusLine("off");
    expect(s.warn).toBe(true);
    expect(s.showEnable).toBe(false);
    expect(s.text).toMatch(/worse experience/i);
  });
});

describe("isAutostartOn", () => {
  it("is true for early and late, false only for off", () => {
    expect(isAutostartOn("early")).toBe(true);
    expect(isAutostartOn("late")).toBe(true);
    expect(isAutostartOn("off")).toBe(false);
  });
});
