// @vitest-environment happy-dom
import { describe, it, expect, beforeEach, vi } from "vitest";
import { BarRenderer } from "./render";

beforeEach(() => {
  document.body.innerHTML = "";
  // Force reduced-motion so the fill jumps to target synchronously (no rAF).
  vi.stubGlobal("matchMedia", (q: string) => ({ matches: true, media: q, addEventListener() {}, removeEventListener() {} }));
});

function mkBar() {
  const bar = document.createElement("div");
  document.body.appendChild(bar);
  return bar;
}
const apps = (n: number) => Array.from({ length: n }, (_, i) => ({ id: `a${i}`, name: `A${i}`, provisional: false }));

describe("BarRenderer continuous fill", () => {
  it("inserts a .bar-fill layer as the first child of the bar", () => {
    const bar = mkBar();
    const r = new BarRenderer(bar);
    r.setApps(apps(4));
    expect(bar.firstElementChild?.classList.contains("bar-fill")).toBe(true);
  });

  it("fill width tracks launched/total (reduced motion: jumps to target)", () => {
    const bar = mkBar();
    const r = new BarRenderer(bar);
    r.setApps(apps(4));
    const fill = bar.querySelector<HTMLElement>(".bar-fill")!;
    expect(fill.style.width).toBe("0%");
    r.markLaunched("a0");
    expect(fill.style.width).toBe("25%");
    r.markLaunched("a1");
    expect(fill.style.width).toBe("50%");
  });

  it("setApps resets the fill to 0%", () => {
    const bar = mkBar();
    const r = new BarRenderer(bar);
    r.setApps(apps(2));
    r.markLaunched("a0");
    r.setApps(apps(3));
    expect(bar.querySelector<HTMLElement>(".bar-fill")!.style.width).toBe("0%");
  });
});
