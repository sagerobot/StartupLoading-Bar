// A small themed confirm dialog to replace the native `confirm()` — which
// WebView2 renders with a "tauri.localhost says" title bar and its own
// (off-window) placement. This one is centered on the window and matches the
// Control Center theme. Returns a promise that resolves true (confirmed) or
// false (cancelled / dismissed).

export interface ConfirmOptions {
  title: string;
  body: string;
  confirmLabel?: string;
  cancelLabel?: string;
  /** Style the confirm button as destructive (red). */
  danger?: boolean;
}

export function confirmModal(opts: ConfirmOptions): Promise<boolean> {
  return new Promise((resolve) => {
    const overlay = document.createElement("div");
    overlay.className = "cm-overlay";

    const card = document.createElement("div");
    card.className = "cm-card";
    card.setAttribute("role", "dialog");
    card.setAttribute("aria-modal", "true");

    const title = document.createElement("h3");
    title.className = "cm-title";
    title.textContent = opts.title;

    const body = document.createElement("p");
    body.className = "cm-body";
    body.textContent = opts.body;

    const actions = document.createElement("div");
    actions.className = "cm-actions";

    const cancelBtn = document.createElement("button");
    cancelBtn.className = "cm-cancel";
    cancelBtn.textContent = opts.cancelLabel ?? "Cancel";

    const confirmBtn = document.createElement("button");
    confirmBtn.className = opts.danger ? "cm-confirm cm-danger" : "cm-confirm";
    confirmBtn.textContent = opts.confirmLabel ?? "OK";

    actions.append(cancelBtn, confirmBtn);
    card.append(title, body, actions);
    overlay.append(card);
    document.body.append(overlay);

    function close(result: boolean) {
      overlay.remove();
      document.removeEventListener("keydown", onKey);
      resolve(result);
    }
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") close(false);
    }

    cancelBtn.addEventListener("click", () => close(false));
    confirmBtn.addEventListener("click", () => close(true));
    // Click on the dim backdrop (outside the card) cancels.
    overlay.addEventListener("click", (e) => {
      if (e.target === overlay) close(false);
    });
    document.addEventListener("keydown", onKey);

    // Focus the safe choice by default.
    cancelBtn.focus();
  });
}
