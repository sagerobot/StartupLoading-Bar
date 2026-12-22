// @vitest-environment happy-dom
import { describe, it, expect, beforeEach, vi, afterEach } from "vitest";
import { BarRenderer } from "./render";

beforeEach(() => { vi.useFakeTimers(); document.body.innerHTML = ""; });
afterEach(() => { vi.useRealTimers(); });

describe("showReady chip placement", () => {
  it("appends the chip to the bar's parent element, not document.body", () => {
    const container = document.createElement("div");
    const bar = document.createElement("div");
    bar.id = "bar";
    container.appendChild(bar);
    document.body.appendChild(container);

    const r = new BarRenderer(bar);
    r.setApps([{ id: "a", name: "A", provisional: false }]);
    r.showReady(3, 1, () => {});
    vi.advanceTimersByTime(1500); // past the 1400ms chip-show timeout

    const chip = document.getElementById("chip")!;
    expect(chip).not.toBeNull();
    expect(chip.parentElement).toBe(container); // not document.body
  });

  it("compares with the usual time only once one is known", () => {
    const bar = document.createElement("div");
    document.body.appendChild(bar);
    const r = new BarRenderer(bar);
    r.setApps([{ id: "a", name: "A", provisional: false }]);
    r.showReady(42, 1, () => {}, 48);
    vi.advanceTimersByTime(1500);
    expect(document.getElementById("chip")!.textContent).toBe("✓ Ready (took 42s, usually 48s)");
    r.showReady(42, 1, () => {});
    vi.advanceTimersByTime(1500);
    expect(document.getElementById("chip")!.textContent).toBe("✓ Ready (took 42s)");
  });
});
