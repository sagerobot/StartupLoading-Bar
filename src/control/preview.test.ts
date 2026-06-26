// @vitest-environment happy-dom
import { describe, it, expect, beforeEach, vi, afterEach } from "vitest";
import { mountPreview } from "./preview";

beforeEach(() => { document.documentElement.removeAttribute("style"); document.body.innerHTML = ""; });

describe("mountPreview (static)", () => {
  it("renders a representative bar: some done, one current, the rest pending", () => {
    const c = document.createElement("div");
    document.body.appendChild(c);
    mountPreview(c);
    expect(c.querySelectorAll(".seg").length).toBe(5);
    expect(c.querySelectorAll(".seg.done").length).toBe(2);
    expect(c.querySelectorAll(".seg.current").length).toBe(1);
  });

  it("applyTheme writes the theme params to :root (the inline bar reads them)", () => {
    const c = document.createElement("div");
    document.body.appendChild(c);
    const h = mountPreview(c);
    h.applyTheme("synthwave", {});
    // synthwave sets --bar-bg via applyTheme; assert a --bar-* var is now set.
    expect(document.documentElement.style.getPropertyValue("--bar-bg").length).toBeGreaterThan(0);
  });
});

describe("preview player", () => {
  afterEach(() => { vi.useRealTimers(); try { localStorage.clear(); } catch {} });

  it("Bar/Ready toggle: Ready shows the chip, Bar shows the bar", () => {
    const c = document.createElement("div");
    document.body.appendChild(c);
    mountPreview(c);
    (c.querySelector("#tp-ready") as HTMLElement).click();
    expect(c.querySelector("#chip")?.classList.contains("show")).toBe(true);
    (c.querySelector("#tp-bar") as HTMLElement).click();
    expect(c.querySelector(".seg")).not.toBeNull();
    expect((c.querySelector("#bar") as HTMLElement).style.display).not.toBe("none");
  });

  it("autoplay preference persists to localStorage", () => {
    const c = document.createElement("div");
    document.body.appendChild(c);
    mountPreview(c);
    const cb = c.querySelector("#tp-autoplay") as HTMLInputElement;
    cb.checked = true;
    cb.dispatchEvent(new Event("change"));
    expect(localStorage.getItem("slb-preview-autoplay")).toBe("1");
  });
});
