// @vitest-environment happy-dom
import { describe, it, expect, beforeEach } from "vitest";
import { mountShell } from "./shell";

beforeEach(() => {
  document.body.innerHTML = `
    <nav id="sidebar"><ul id="nav-list"></ul>
      <div class="nav-foot"><button id="nav-about" class="nav-item"></button></div></nav>
    <div id="content">
      <section class="panel" data-panel="a"></section>
      <section class="panel" data-panel="b"></section>
    </div>`;
});

describe("mountShell", () => {
  it("activates the first section and switches on nav click", () => {
    mountShell([
      { id: "a", label: "A", iconName: "info", mount: (p) => (p.textContent = "A-body") },
      { id: "b", label: "B", iconName: "info", mount: (p) => (p.textContent = "B-body") },
    ]);
    const panelA = document.querySelector<HTMLElement>('[data-panel="a"]')!;
    const panelB = document.querySelector<HTMLElement>('[data-panel="b"]')!;
    expect(panelA.hidden).toBe(false);
    expect(panelB.hidden).toBe(true);

    const btnB = [...document.querySelectorAll<HTMLElement>(".nav-item")].find((b) => b.dataset.section === "b")!;
    btnB.click();
    expect(panelA.hidden).toBe(true);
    expect(panelB.hidden).toBe(false);
    expect(btnB.classList.contains("active")).toBe(true);
  });
});
