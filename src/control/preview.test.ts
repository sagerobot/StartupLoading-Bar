// @vitest-environment happy-dom
import { describe, it, expect, beforeEach } from "vitest";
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
