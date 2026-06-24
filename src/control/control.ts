import "./control.css";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

// Wire each Startup button to the Rust command that opens the Windows setting.
document.querySelectorAll<HTMLButtonElement>("button[data-target]").forEach((btn) => {
  btn.addEventListener("click", () => {
    const key = btn.dataset.target!;
    invoke("open_system_target", { key }).catch((e) =>
      console.error("[control] open_system_target failed:", e)
    );
  });
});

// Appearance: spawn the real overlay in demo mode to preview the look.
document.getElementById("preview-bar")!.addEventListener("click", () => {
  invoke("preview_overlay").catch((e) =>
    console.error("[control] preview_overlay failed:", e)
  );
});

// First-run onboarding: Rust emits this when the window is closed before the
// user has chosen how the app should behave.
const overlay = document.getElementById("onboarding")!;
listen("show-onboarding", () => overlay.classList.add("show"));

document.getElementById("ob-confirm")!.addEventListener("click", () => {
  const postBoot = (document.querySelector('input[name="post_boot"]:checked') as HTMLInputElement).value;
  const closeAction = (document.querySelector('input[name="close_action"]:checked') as HTMLInputElement).value;
  // Rust persists the choice and then performs the close (hide or quit).
  invoke("complete_onboarding", { postBoot, closeAction })
    .then(() => overlay.classList.remove("show"))
    .catch((e) =>
      console.error("[control] complete_onboarding failed:", e)
    );
});
