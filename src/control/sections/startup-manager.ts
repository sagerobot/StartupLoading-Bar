import { invoke } from "@tauri-apps/api/core";

// ---- Startup Manager ----------------------------------------------------
interface StartupEntry {
  id: string;
  detected_name: string;
  override_name: string | null;
  exe_path: string;
  source_label: string;
  enabled: boolean;
  toggle_class: "user" | "protected" | "admin";
  hidden: boolean;
}

export function mount(panel: HTMLElement) {
  panel.innerHTML = `
    <h2>Startup Manager</h2>
    <p class="muted">Rename or hide entries on the loading bar, or enable/disable them in Windows.</p>
    <label class="sm-override"><input type="checkbox" id="sm-allow-protected" /> Allow toggling protected (anti-cheat) entries</label>
    <div id="sm-list" class="sm-list"></div>`;

  const smList = document.getElementById("sm-list")!;
  const smAllowProtected = document.getElementById("sm-allow-protected") as HTMLInputElement;
  // Session-only: always starts off (never persisted).
  smAllowProtected.checked = false;

  async function loadStartupEntries() {
    let entries: StartupEntry[];
    try {
      entries = await invoke<StartupEntry[]>("list_startup_entries");
    } catch (e) {
      console.error("[control] list_startup_entries failed:", e);
      return;
    }
    smList.innerHTML = "";
    for (const e of entries) smList.appendChild(renderEntry(e));
  }

  function reasonFor(cls: StartupEntry["toggle_class"]): string {
    return cls === "admin" ? "needs admin" : cls === "protected" ? "protected" : "";
  }

  function renderEntry(e: StartupEntry): HTMLElement {
    const row = document.createElement("div");
    row.className = "sm-row";

    const enable = document.createElement("input");
    enable.type = "checkbox";
    enable.checked = e.enabled;
    const locked = e.toggle_class === "admin" || (e.toggle_class === "protected" && !smAllowProtected.checked);
    enable.disabled = locked;
    enable.title = locked ? reasonFor(e.toggle_class) : "";
    enable.addEventListener("change", () => toggleEntry(e, enable));

    const name = document.createElement("input");
    name.type = "text";
    name.className = "sm-name";
    name.value = e.override_name ?? e.detected_name;
    const commitName = () => {
      const value = name.value === e.detected_name ? "" : name.value;
      invoke("set_startup_name", { id: e.id, name: value }).catch((err) =>
        console.error("[control] set_startup_name failed:", err)
      );
    };
    name.addEventListener("blur", commitName);
    name.addEventListener("keydown", (ev) => { if (ev.key === "Enter") name.blur(); });

    const meta = document.createElement("span");
    meta.className = "sm-meta";
    meta.textContent = locked ? `${e.source_label} · ${reasonFor(e.toggle_class)}` : e.source_label;

    const hide = document.createElement("button");
    hide.className = "sm-hide";
    hide.textContent = e.hidden ? "Show" : "Hide";
    hide.addEventListener("click", () => {
      invoke("set_startup_hidden", { id: e.id, hidden: !e.hidden })
        .then(loadStartupEntries)
        .catch((err) => console.error("[control] set_startup_hidden failed:", err));
    });

    row.append(enable, name, meta, hide);
    if (e.hidden) row.classList.add("sm-hidden");
    return row;
  }

  async function toggleEntry(e: StartupEntry, checkbox: HTMLInputElement) {
    const turningOff = !checkbox.checked;
    const force = e.toggle_class === "protected";
    if (force && turningOff) {
      const ok = window.confirm(
        `"${e.override_name ?? e.detected_name}" looks like an anti-cheat entry. ` +
        `Disabling it may stop games launching and could risk a ban. Disable anyway?`
      );
      if (!ok) { checkbox.checked = true; return; }
    }
    try {
      await invoke("set_startup_enabled", { id: e.id, on: checkbox.checked, force });
    } catch (err) {
      console.error("[control] set_startup_enabled failed:", err);
    }
    // Re-read so the checkbox reflects the real registry state.
    loadStartupEntries();
  }

  // Re-render when the protected override flips (locks/unlocks checkboxes).
  smAllowProtected.addEventListener("change", loadStartupEntries);

  loadStartupEntries();
}
