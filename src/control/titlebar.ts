import { getCurrentWindow } from "@tauri-apps/api/window";

/** Wire the floating window controls and keep the maximize glyph in sync.
 *  Close goes through the window's CloseRequested handler (tray/onboarding),
 *  so it is NOT a force-quit. */
export function mountTitlebar(): void {
  const win = getCurrentWindow();
  const min = document.getElementById("win-min");
  const max = document.getElementById("win-max");
  const close = document.getElementById("win-close");
  if (!min || !max || !close) return;

  min.addEventListener("click", () => { void win.minimize(); });
  max.addEventListener("click", () => { void win.toggleMaximize(); });
  close.addEventListener("click", () => { void win.close(); });

  const syncMaxState = async () => {
    try {
      const m = await win.isMaximized();
      max.classList.toggle("is-max", m);
      max.title = m ? "Restore" : "Maximize";
    } catch (e) {
      console.error("[titlebar] isMaximized failed:", e);
    }
  };
  void syncMaxState();
  void win.onResized(() => { void syncMaxState(); });
}
