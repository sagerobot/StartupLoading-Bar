import "../engine/bar.css";
import { BarRenderer, type AppView } from "../engine/render";
import { applyTheme } from "../themes/params";

/** Generic segments for the preview — about the visual style, not real data. */
const PREVIEW_APPS: AppView[] = [
  { id: "p1", name: "Browser", provisional: false },
  { id: "p2", name: "Chat", provisional: false },
  { id: "p3", name: "Music", provisional: false },
  { id: "p4", name: "Cloud", provisional: false },
  { id: "p5", name: "Notes", provisional: false },
];

export interface PreviewHandle {
  /** Re-skin the inline bar with a theme + optional draft overrides. */
  applyTheme(themeId: string, overrides: Record<string, string>): void;
  setFeel(feel: string): void;
}

const AUTOPLAY_KEY = "slb-preview-autoplay";
const PREVIEW_LINGER_SECS = 1.6;

export function mountPreview(container: HTMLElement): PreviewHandle {
  container.classList.add("theme-preview");
  container.innerHTML = `
    <div class="tp-stage"><div id="bar"></div></div>
    <div class="tp-controls">
      <button id="tp-play" class="tp-btn" title="Play">▶</button>
      <label class="tp-autoplay"><input type="checkbox" id="tp-autoplay" /> Autoplay</label>
      <div class="tp-seg">
        <button id="tp-bar" class="tp-segbtn active">Bar</button>
        <button id="tp-ready" class="tp-segbtn">Ready</button>
      </div>
    </div>`;
  const stage = container.querySelector<HTMLElement>(".tp-stage")!;
  const bar = container.querySelector<HTMLElement>("#bar")!;
  const playBtn = container.querySelector<HTMLElement>("#tp-play")!;
  const autoplayCb = container.querySelector<HTMLInputElement>("#tp-autoplay")!;
  const barBtn = container.querySelector<HTMLElement>("#tp-bar")!;
  const readyBtn = container.querySelector<HTMLElement>("#tp-ready")!;
  const renderer = new BarRenderer(bar);

  let themeId = "glass";
  let overrides: Record<string, string> = {};
  let playing = false;
  const timers: number[] = [];

  function clearTimers() { for (const t of timers) window.clearTimeout(t); timers.length = 0; }
  function removeChip() { stage.querySelector("#chip")?.remove(); }

  /** Static representative frame: first two done, third current, rest pending. */
  function renderStaticBar() {
    clearTimers(); renderer.stopFillSweep(); removeChip();
    bar.style.display = ""; bar.classList.remove("alldone", "fading");
    renderer.setApps(PREVIEW_APPS);
    renderer.markLaunched("p1");
    renderer.markLaunched("p2");
  }

  /** Static end-state: hide the bar, show the themed ✓ chip immediately. */
  function showReadyStatic() {
    clearTimers(); renderer.stopFillSweep();
    bar.style.display = "none";
    let chip = stage.querySelector<HTMLElement>("#chip");
    if (!chip) { chip = document.createElement("div"); chip.id = "chip"; stage.appendChild(chip); }
    chip.textContent = "✓ Ready (took 12s)";
    chip.classList.add("show");
  }

  function selectStatic(which: "bar" | "ready") {
    barBtn.classList.toggle("active", which === "bar");
    readyBtn.classList.toggle("active", which === "ready");
    if (which === "bar") renderStaticBar(); else showReadyStatic();
  }

  function playCycle() {
    clearTimers(); removeChip();
    bar.style.display = ""; bar.classList.remove("alldone", "fading");
    renderer.setApps(PREVIEW_APPS); // rebuild the segments; the sweep resets to 0
    // One continuous fill sweep paced by the current feel, then the completion
    // chip, then loop while still playing.
    renderer.playFillSweep(() => {
      renderer.showReady(8, PREVIEW_LINGER_SECS, () => { if (playing) playCycle(); });
    });
  }

  function setPlaying(on: boolean) {
    playing = on;
    playBtn.textContent = on ? "⏸" : "▶";
    playBtn.title = on ? "Pause" : "Play";
    if (on) playCycle(); else { renderer.stopFillSweep(); clearTimers(); }
  }

  function apply(id: string, ov: Record<string, string>) {
    themeId = id; overrides = ov;
    applyTheme(id, ov);
  }

  playBtn.addEventListener("click", () => setPlaying(!playing));
  barBtn.addEventListener("click", () => { setPlaying(false); selectStatic("bar"); });
  readyBtn.addEventListener("click", () => { setPlaying(false); selectStatic("ready"); });
  autoplayCb.addEventListener("change", () => {
    try { localStorage.setItem(AUTOPLAY_KEY, autoplayCb.checked ? "1" : "0"); } catch { /* no storage */ }
    setPlaying(autoplayCb.checked);
  });

  // Initial state: static bar frame; honor a saved autoplay preference.
  let autoplay = false;
  try { autoplay = localStorage.getItem(AUTOPLAY_KEY) === "1"; } catch { /* no storage */ }
  autoplayCb.checked = autoplay;
  apply(themeId, overrides);
  selectStatic("bar");
  if (autoplay) setPlaying(true);

  return {
    applyTheme: apply,
    setFeel: (feel: string) => {
      renderer.setFeel(feel);
      if (playing) playCycle(); // restart so the new pace is visible immediately
    },
  };
}
