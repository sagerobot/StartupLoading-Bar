// @vitest-environment happy-dom
import { describe, it, expect, afterEach } from "vitest";
import { confirmModal } from "./confirm-modal";

afterEach(() => {
  document.body.innerHTML = "";
});

describe("confirmModal", () => {
  it("resolves true when confirm is clicked and removes the overlay", async () => {
    const p = confirmModal({ title: "T", body: "B", confirmLabel: "Yes", cancelLabel: "No" });
    expect(document.querySelector(".cm-overlay")).not.toBeNull();
    document.querySelector<HTMLButtonElement>(".cm-confirm")!.click();
    await expect(p).resolves.toBe(true);
    expect(document.querySelector(".cm-overlay")).toBeNull();
  });

  it("resolves false when cancel is clicked", async () => {
    const p = confirmModal({ title: "T", body: "B" });
    document.querySelector<HTMLButtonElement>(".cm-cancel")!.click();
    await expect(p).resolves.toBe(false);
    expect(document.querySelector(".cm-overlay")).toBeNull();
  });

  it("resolves false on Escape", async () => {
    const p = confirmModal({ title: "T", body: "B" });
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    await expect(p).resolves.toBe(false);
  });
});
