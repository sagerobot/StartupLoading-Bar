import "./control.css";
import { invoke } from "@tauri-apps/api/core";

// Wire each Startup button to the Rust command that opens the Windows setting.
document.querySelectorAll<HTMLButtonElement>("button[data-target]").forEach((btn) => {
  btn.addEventListener("click", () => {
    const key = btn.dataset.target!;
    invoke("open_system_target", { key }).catch((e) =>
      console.error("[control] open_system_target failed:", e)
    );
  });
});
