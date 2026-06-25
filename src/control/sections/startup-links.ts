import { invoke } from "@tauri-apps/api/core";

export function mount(panel: HTMLElement) {
  panel.innerHTML = `
    <h2>Startup</h2>
    <p class="muted">Manage what runs at startup. These open Windows' own settings.</p>
    <div class="actions">
      <button data-target="startup-apps">Startup Apps</button>
      <button data-target="startup-folder">Startup Folder</button>
      <button data-target="power">Power &amp; Sleep</button>
      <button data-target="power-classic">Classic Power Options</button>
    </div>`;
  panel.querySelectorAll<HTMLButtonElement>("button[data-target]").forEach((btn) => {
    btn.addEventListener("click", () => {
      invoke("open_system_target", { key: btn.dataset.target! }).catch((e) =>
        console.error("[control] open_system_target failed:", e)
      );
    });
  });
}
