import { invoke } from "@tauri-apps/api/core";
import { bucketImpacts, formatOffset, sortEntries, type SortMode } from "./startup-manager-util";
import { confirmModal } from "../confirm-modal";
import { icon as svgIcon } from "../icons";
import { revealItemInDir } from "@tauri-apps/plugin-opener";

interface StartupEntry {
  id: string;
  detected_name: string;
  override_name: string | null;
  exe_path: string;
  source_label: string;
  enabled: boolean;
  toggle_class: "user" | "protected" | "admin";
  hidden: boolean;
  avg_start_offset: number | null;
  recent_start_offsets: number[];
  avg_impact: number | null;
}

const SORTS: { mode: SortMode; label: string }[] = [
  { mode: "name", label: "Name (A–Z)" },
  { mode: "time", label: "Startup time" },
  { mode: "impact", label: "Impact (heaviest first)" },
];

export function mount(panel: HTMLElement) {
  panel.innerHTML = `
    <h2>Startup Manager</h2>
    <p class="muted">Clean up what launches with Windows, and tidy what shows on your loading bar.</p>
    <div class="sm-sort" id="sm-sort"></div>
    <div id="sm-list" class="sm-list"></div>
    <div class="sm-advanced">
      <button type="button" class="sm-adv-toggle" id="sm-adv-toggle" aria-expanded="false">▸ Advanced</button>
      <div class="sm-adv-body" id="sm-adv-body" hidden>
        <label class="sm-override">
          <input type="checkbox" id="sm-allow-protected" />
          <span><b>Let me change protected apps</b><br/>
          Anti-cheat helpers (like Riot Vanguard) are locked by default. Turning these off can
          stop games launching — or get you banned. Only flip this if you know what you're doing.</span>
        </label>
      </div>
    </div>`;

  const smList = document.getElementById("sm-list")!;
  const smSort = document.getElementById("sm-sort")!;
  const smAllowProtected = document.getElementById("sm-allow-protected") as HTMLInputElement;
  smAllowProtected.checked = false; // session-only, never persisted

  const advToggle = document.getElementById("sm-adv-toggle")!;
  const advBody = document.getElementById("sm-adv-body")!;
  advToggle.addEventListener("click", () => {
    const open = advBody.hasAttribute("hidden");
    if (open) advBody.removeAttribute("hidden");
    else advBody.setAttribute("hidden", "");
    advToggle.textContent = (open ? "▾" : "▸") + " Advanced";
    advToggle.setAttribute("aria-expanded", String(open));
  });

  let sortMode: SortMode = "name";
  let entries: StartupEntry[] = [];

  function reasonFor(cls: StartupEntry["toggle_class"]): string {
    return cls === "admin" ? "needs admin" : cls === "protected" ? "protected" : "";
  }
  const nameOf = (e: StartupEntry) => e.override_name ?? e.detected_name;

  function renderSortChips() {
    smSort.innerHTML = `<span class="sm-sort-label">Sort by</span>`;
    for (const s of SORTS) {
      const chip = document.createElement("button");
      chip.type = "button";
      chip.className = "sm-chip" + (s.mode === sortMode ? " sel" : "");
      chip.textContent = s.label;
      chip.addEventListener("click", () => {
        if (sortMode === s.mode) return;
        sortMode = s.mode;
        invoke("set_manager_sort", { sort: sortMode }).catch((err) =>
          console.error("[control] set_manager_sort failed:", err),
        );
        renderSortChips();
        renderList();
      });
      smSort.appendChild(chip);
    }
  }

  function renderList() {
    const sorted = sortEntries(entries, sortMode, (e) => ({
      name: nameOf(e),
      time: e.avg_start_offset,
      impact: e.avg_impact,
    }));
    const buckets = bucketImpacts(sorted.map((e) => e.avg_impact));
    smList.innerHTML = "";
    if (!sorted.length) {
      const empty = document.createElement("p");
      empty.className = "muted";
      empty.textContent = "Nothing is set to start with Windows.";
      smList.appendChild(empty);
      return;
    }
    sorted.forEach((e, i) => smList.appendChild(renderRow(e, buckets[i])));
    loadIcons(sorted);
  }

  async function loadIcons(rendered: StartupEntry[]) {
    try {
      const icons = await invoke<Record<string, string>>("get_manager_icons", {
        ids: rendered.map((e) => e.id),
      });
      for (const [id, url] of Object.entries(icons)) {
        const img = smList.querySelector<HTMLImageElement>(`img.sm-icon[data-id="${cssEscape(id)}"]`);
        if (img) img.src = url;
      }
    } catch (err) {
      console.error("[control] get_manager_icons failed:", err);
    }
  }

  function renderRow(e: StartupEntry, bucket: ReturnType<typeof bucketImpacts>[number]): HTMLElement {
    const row = document.createElement("div");
    row.className = "sm-row";
    if (e.hidden) row.classList.add("sm-hidden");

    const icon = document.createElement("img");
    icon.className = "sm-icon";
    icon.dataset.id = e.id;
    icon.alt = "";

    // Name + hover pencil (rename is a deliberate action).
    const nameWrap = document.createElement("div");
    nameWrap.className = "sm-namewrap";
    const nameText = document.createElement("span");
    nameText.className = "sm-name";
    nameText.textContent = nameOf(e);
    nameText.title = `${e.exe_path}\nStarted by: ${e.source_label}`;
    const pencil = document.createElement("button");
    pencil.type = "button";
    pencil.className = "sm-pencil";
    pencil.title = "Rename";
    pencil.textContent = "✏️";
    pencil.addEventListener("click", () => beginRename(e, nameWrap));
    nameWrap.append(nameText, pencil);

    // Startup time (avg) with last-5 tooltip.
    const time = document.createElement("span");
    time.className = "sm-time";
    if (e.avg_start_offset != null) {
      time.textContent = formatOffset(e.avg_start_offset);
      if (e.recent_start_offsets.length) {
        time.title = "Average time after sign-in. Recent: " + e.recent_start_offsets.map((s) => `${s}s`).join(" · ");
      }
    }

    // Impact bar + label.
    const imp = document.createElement("span");
    imp.className = "sm-impact";
    if (bucket) {
      imp.title = "Estimated from CPU + disk activity during startup, relative to your other startup apps.";
      const bar = document.createElement("span");
      bar.className = "sm-bar";
      const fill = document.createElement("span");
      fill.className = `sm-fill ${bucket.label}`;
      fill.style.width = `${Math.round(bucket.fraction * 100)}%`;
      bar.appendChild(fill);
      const lab = document.createElement("span");
      lab.className = `sm-lab ${bucket.label}`;
      lab.textContent = bucket.label === "med" ? "MED" : bucket.label.toUpperCase();
      imp.append(bar, lab);
    }

    // Folder = "what is this?": show the exe in Explorer.
    const folderCell = document.createElement("div");
    folderCell.className = "sm-cell";
    const folder = document.createElement("button");
    folder.type = "button";
    folder.className = "sm-eye";
    folder.title = `Show in folder\n${e.exe_path}`;
    folder.setAttribute("aria-label", `Show ${nameOf(e)} in its folder`);
    folder.append(svgIcon("folder"));
    const folderCap = document.createElement("span");
    folderCap.className = "sm-cap";
    folderCap.textContent = "folder";
    folder.addEventListener("click", () => {
      revealItemInDir(e.exe_path).catch((err) => {
        console.error("[control] revealItemInDir failed:", err);
        folderCap.textContent = "missing"; // leftover entry of a removed app
        folder.disabled = true;
      });
    });
    folderCell.append(folder, folderCap);

    // Eye = show on bar (cosmetic). Works on every row.
    const eyeCell = document.createElement("div");
    eyeCell.className = "sm-cell";
    const eye = document.createElement("button");
    eye.type = "button";
    eye.className = "sm-eye" + (e.hidden ? " hidden" : "");
    eye.textContent = e.hidden ? "🚫" : "👁";
    eye.title = e.hidden ? "Hidden from the loading bar" : "Shown on the loading bar";
    eye.addEventListener("click", () => {
      invoke("set_startup_hidden", { id: e.id, hidden: !e.hidden })
        .then(reload)
        .catch((err) => console.error("[control] set_startup_hidden failed:", err));
    });
    const eyeCap = document.createElement("span");
    eyeCap.className = "sm-cap";
    eyeCap.textContent = e.hidden ? "hidden" : "on bar";
    eyeCell.append(eye, eyeCap);

    // Switch = starts with Windows (the real one).
    const swCell = document.createElement("div");
    swCell.className = "sm-cell";
    const locked = e.toggle_class === "admin" || (e.toggle_class === "protected" && !smAllowProtected.checked);
    const sw = document.createElement("button");
    sw.type = "button";
    sw.className = "sm-switch" + (e.enabled ? " on" : "") + (locked ? " lock" : "");
    sw.disabled = locked;
    sw.setAttribute("role", "switch");
    sw.setAttribute("aria-checked", String(e.enabled));
    sw.title = locked ? reasonFor(e.toggle_class) : "";
    sw.addEventListener("click", () => { if (!locked) toggleEntry(e); });
    const swCap = document.createElement("span");
    swCap.className = "sm-cap" + (locked ? " lockc" : "");
    swCap.textContent = locked ? `🔒 ${reasonFor(e.toggle_class)}` : "at startup";
    swCell.append(sw, swCap);

    row.append(icon, nameWrap, time, imp, folderCell, eyeCell, swCell);
    return row;
  }

  function beginRename(e: StartupEntry, nameWrap: HTMLElement) {
    nameWrap.innerHTML = "";
    const input = document.createElement("input");
    input.className = "sm-name-input";
    input.value = nameOf(e);
    const ok = document.createElement("button");
    ok.type = "button";
    ok.className = "sm-ok";
    ok.textContent = "✓";
    const commit = () => {
      const value = input.value.trim() === e.detected_name ? "" : input.value.trim();
      invoke("set_startup_name", { id: e.id, name: value })
        .then(reload)
        .catch((err) => console.error("[control] set_startup_name failed:", err));
    };
    ok.addEventListener("click", commit);
    input.addEventListener("keydown", (ev) => {
      if (ev.key === "Enter") commit();
      if (ev.key === "Escape") reload();
    });
    nameWrap.append(input, ok);
    input.focus();
    input.select();
  }

  async function toggleEntry(e: StartupEntry) {
    const turningOff = e.enabled;
    const force = e.toggle_class === "protected";
    if (force && turningOff) {
      const okConfirm = await confirmModal({
        title: `Disable "${nameOf(e)}"?`,
        body:
          `"${nameOf(e)}" looks like an anti-cheat entry. Disabling it may stop games launching ` +
          `and could risk a ban.`,
        confirmLabel: "Disable anyway",
        cancelLabel: "Keep it on",
        danger: true,
      });
      if (!okConfirm) return;
    }
    try {
      await invoke("set_startup_enabled", { id: e.id, on: !e.enabled, force });
    } catch (err) {
      console.error("[control] set_startup_enabled failed:", err);
    }
    reload();
  }

  async function reload() {
    try {
      entries = await invoke<StartupEntry[]>("list_startup_entries");
    } catch (e) {
      console.error("[control] list_startup_entries failed:", e);
      return;
    }
    renderList();
  }

  smAllowProtected.addEventListener("change", renderList);

  // Initial load: restore the saved sort, then fetch rows.
  invoke<{ manager_sort?: string }>("get_config")
    .then((cfg) => {
      if (cfg.manager_sort === "time" || cfg.manager_sort === "impact" || cfg.manager_sort === "name") {
        sortMode = cfg.manager_sort;
      }
    })
    .catch(() => {})
    .finally(() => {
      renderSortChips();
      reload();
    });
}

/** Minimal CSS.escape fallback for attribute selectors (ids are file paths). */
function cssEscape(s: string): string {
  return (window.CSS && CSS.escape) ? CSS.escape(s) : s.replace(/["\\]/g, "\\$&");
}
