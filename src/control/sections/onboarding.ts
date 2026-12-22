import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";

export function mountOnboarding() {
  // First-run onboarding: Rust emits this when the window is closed before the
  // user has chosen how the app should behave.
  const overlay = document.getElementById("onboarding")!;
  listen("show-onboarding", () => {
    overlay.classList.add("show");
    // Don't ask for something that is already on.
    invoke<{ kind: string }>("get_autostart_status")
      .then((st) => { if (st.kind === "early") showEarlyEnabled(); })
      .catch((e) => console.error("[control] get_autostart_status failed:", e));
  });

  const earlyBtn = document.getElementById("ob-enable-early") as HTMLButtonElement;
  const earlyState = document.getElementById("ob-early-state")!;
  earlyBtn.addEventListener("click", () => {
    earlyBtn.disabled = true;
    earlyState.textContent = "Waiting for Windows permission…";
    invoke("set_autostart", { enable: true })
      .then(() => pollEarlyState())
      .catch((e) => {
        console.error("[control] set_autostart failed:", e);
        earlyBtn.disabled = false;
        earlyState.textContent = "";
      });
  });

  function showEarlyEnabled() {
    earlyState.textContent = "✓ Early launch enabled";
    earlyBtn.hidden = true;
  }

  async function pollEarlyState() {
    for (let i = 0; i < 6; i++) {
      await new Promise((r) => setTimeout(r, 800));
      let st: { kind: string };
      try {
        st = await invoke<{ kind: string }>("get_autostart_status");
      } catch (e) {
        console.error("[control] get_autostart_status failed:", e);
        break;
      }
      if (st.kind === "early") {
        showEarlyEnabled();
        return;
      }
    }
    // Declined or still pending: let them retry.
    earlyBtn.disabled = false;
    earlyState.textContent = "Not enabled — the bar will start late.";
  }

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
}
