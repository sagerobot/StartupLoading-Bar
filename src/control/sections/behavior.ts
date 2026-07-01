import { invoke } from "@tauri-apps/api/core";
import type { Config } from "../../engine/render";
import { statusLine, isAutostartOn, type AutostartKind } from "./autostart-status";
import { confirmModal } from "../confirm-modal";

export function mount(panel: HTMLElement) {
  panel.innerHTML = `
    <h2>Behavior</h2>
    <p class="muted">How the loading bar and app behave. Changes save immediately; click Preview to see placement and compression.</p>
    <div class="card">
      <label class="bh-row"><input type="checkbox" id="bh-enabled" /> <span>Show the loading bar at startup</span></label>
      <label class="bh-row"><input type="checkbox" id="bh-run-at-login" /> <span>Start with Windows</span></label>
      <div class="bh-autostart-desc">Lets the bar be ready the instant your PC starts so it can show your whole startup — the app can't really do its job otherwise.</div>
      <div class="bh-autostart-status" id="bh-autostart-status"></div>
      <button type="button" id="bh-enable-early" class="bh-enable-early" hidden>Enable early launch</button>
    </div>
    <div class="card">
      <div class="bh-field"><span class="bh-label">After the loading bar</span>
        <label><input type="radio" name="bh-post-boot" value="show" /> Show dashboard</label>
        <label><input type="radio" name="bh-post-boot" value="tray" /> Stay in tray</label>
      </div>
      <div class="bh-field"><span class="bh-label">When you click ✕</span>
        <label><input type="radio" name="bh-close" value="minimize" /> Minimize to tray</label>
        <label><input type="radio" name="bh-close" value="exit" /> Close the app</label>
      </div>
      <div class="bh-field"><span class="bh-label">Confirmation linger</span>
        <input type="range" id="bh-linger" min="1" max="15" step="1" />
        <span class="bh-out" id="bh-linger-out"></span>
      </div>
    </div>
    <div class="card">
      <div class="bh-field"><span class="bh-label">Compression</span>
        <select id="bh-compression">
          <option value="current-keeps-name">Current keeps its name</option>
          <option value="truncate-then-hide-all">Truncate then hide all</option>
          <option value="always-icon-only">Always icon-only past the cap</option>
        </select>
      </div>
      <div class="bh-field"><span class="bh-label">Placement</span>
        <select id="bh-anchor"><option value="top">Top</option><option value="bottom">Bottom</option></select>
        <input type="range" id="bh-offset" min="0" max="150" step="1" />
        <span class="bh-out" id="bh-offset-out"></span>
      </div>
      <div class="bh-field"><span class="bh-label">Bounds
          <span class="bh-info" title="Work area keeps the bar clear of the taskbar; full monitor uses the entire screen edge (useful if your taskbar auto-hides).">&#9432;</span>
        </span>
        <select id="bh-bounds"><option value="work-area">Work area</option><option value="full-monitor">Full monitor</option></select>
      </div>
      <div class="actions"><button id="bh-preview">Preview loading bar</button></div>
    </div>`;

  const $ = <T extends HTMLElement>(id: string) => panel.querySelector<T>(`#${id}`)!;
  const enabled = $("bh-enabled") as HTMLInputElement;
  const runAtLogin = $("bh-run-at-login") as HTMLInputElement;
  const linger = $("bh-linger") as HTMLInputElement;
  const lingerOut = $("bh-linger-out");
  const compression = $("bh-compression") as HTMLSelectElement;
  const anchor = $("bh-anchor") as HTMLSelectElement;
  const offset = $("bh-offset") as HTMLInputElement;
  const offsetOut = $("bh-offset-out");
  const bounds = $("bh-bounds") as HTMLSelectElement;

  function current() {
    return {
      enabled: enabled.checked,
      confirmation_linger_secs: parseInt(linger.value, 10),
      compression_mode: compression.value,
      post_boot: (panel.querySelector('input[name="bh-post-boot"]:checked') as HTMLInputElement | null)?.value ?? "show",
      close_action: (panel.querySelector('input[name="bh-close"]:checked') as HTMLInputElement | null)?.value ?? "minimize",
      bar_anchor: anchor.value,
      bar_offset_px: parseInt(offset.value, 10),
      bar_bounds: bounds.value,
    };
  }

  let saveTimer: number | undefined;
  function save() {
    lingerOut.textContent = `${linger.value}s`;
    offsetOut.textContent = `${offset.value}px`;
    window.clearTimeout(saveTimer);
    saveTimer = window.setTimeout(() => {
      invoke("set_behavior_settings", { settings: current() }).catch((e) =>
        console.error("[control] set_behavior_settings failed:", e)
      );
    }, 150);
  }

  // Populate from saved config, then wire change handlers.
  invoke<Config>("get_config").then((cfg) => {
    enabled.checked = cfg.enabled;
    linger.value = String(cfg.confirmation_linger_secs);
    lingerOut.textContent = `${cfg.confirmation_linger_secs}s`;
    compression.value = cfg.compression_mode;
    anchor.value = cfg.bar_anchor;
    offset.value = String(cfg.bar_offset_px);
    offsetOut.textContent = `${cfg.bar_offset_px}px`;
    bounds.value = cfg.bar_bounds;
    const postRadio = panel.querySelector<HTMLInputElement>(`input[name="bh-post-boot"][value="${cfg.post_boot}"]`);
    if (postRadio) postRadio.checked = true;
    const closeRadio = panel.querySelector<HTMLInputElement>(`input[name="bh-close"][value="${cfg.close_action}"]`);
    if (closeRadio) closeRadio.checked = true;
    for (const el of panel.querySelectorAll("input, select")) {
      if (el === runAtLogin) continue;
      el.addEventListener("change", save);
      if (el instanceof HTMLInputElement && el.type === "range") el.addEventListener("input", save);
    }
  }).catch((e) => console.error("[control] get_config failed:", e));

  // --- Autostart ("Start with Windows") -------------------------------------
  interface AutostartStatus { run_at_login: boolean; kind: AutostartKind }
  const statusEl = $("bh-autostart-status");
  const enableBtn = $("bh-enable-early") as HTMLButtonElement;

  function applyStatus(st: AutostartStatus) {
    runAtLogin.checked = isAutostartOn(st.kind); // live registration is the source of truth
    const line = statusLine(st.kind);
    statusEl.textContent = line.text;
    statusEl.classList.toggle("warn", line.warn);
    enableBtn.hidden = !line.showEnable;
  }

  async function refreshStatus() {
    try {
      applyStatus(await invoke<AutostartStatus>("get_autostart_status"));
    } catch (e) {
      console.error("[control] get_autostart_status failed:", e);
    }
  }

  // Poll toward the level the user asked for: "early" when enabling, "off" when
  // disabling. Keying off the *target* avoids terminating on a transient reading
  // (e.g. the task still present on the first poll while the user is still at the
  // UAC prompt during a disable).
  async function pollStatus(target: "early" | "off") {
    for (let i = 0; i < 6; i++) {
      await new Promise((r) => setTimeout(r, 800));
      let st: AutostartStatus;
      try {
        st = await invoke<AutostartStatus>("get_autostart_status");
      } catch (e) {
        console.error("[control] get_autostart_status failed:", e);
        return;
      }
      applyStatus(st);
      if (st.kind === target) return;
    }
  }

  function setAutostart(enable: boolean) {
    invoke("set_autostart", { enable })
      .then(() => pollStatus(enable ? "early" : "off"))
      .catch((e) => console.error("[control] set_autostart failed:", e));
  }

  runAtLogin.addEventListener("change", async () => {
    // Turning it OFF is a deliberate, informed choice — make sure the user
    // understands it significantly degrades the app before we touch autostart.
    if (!runAtLogin.checked) {
      const ok = await confirmModal({
        title: "Turn off Start with Windows?",
        body: "The bar will start after everything else and won't be able to show most of your startup — the app will barely do its job.",
        confirmLabel: "Turn it off",
        cancelLabel: "Keep it on",
        danger: true,
      });
      if (!ok) {
        runAtLogin.checked = true; // snap back on; nothing persisted, no UAC
        return;
      }
    }
    setAutostart(runAtLogin.checked);
  });
  enableBtn.addEventListener("click", () => setAutostart(true));
  refreshStatus();

  $("bh-preview").addEventListener("click", () => {
    invoke("preview_overlay").catch((e) => console.error("[control] preview_overlay failed:", e));
  });
}
