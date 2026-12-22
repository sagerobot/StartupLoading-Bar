import { computeLayout } from "./layout";
import { renderOrder } from "./order";
import { showName, type CompressionMode } from "./compression";
import { stepFill, sweepDurationMs, type FillFeel } from "./fill";

export interface AppView { id: string; name: string; provisional: boolean; }

/** App config shape shared with the Rust `get_config` command. */
export interface Config {
  enabled: boolean;
  theme: string;
  confirmation_linger_secs: number;
  run_at_login: boolean;
  compression_mode: string;
  bar_anchor: string;
  bar_offset_px: number;
  bar_bounds: string;
  post_boot: string;
  close_action: string;
  fill_feel: string;
  theme_overrides: Record<string, Record<string, string>>;
}

interface SegNode { el: HTMLElement; img: HTMLImageElement; nm: HTMLElement; }

export class BarRenderer {
  private bar: HTMLElement;
  private apps: AppView[] = [];
  private given: string[] = [];
  private launchedOrder: string[] = [];
  private launched = new Set<string>();
  private nodes = new Map<string, SegNode>();
  private icons = new Map<string, string>();
  private segW = 0;
  private compressionMode: CompressionMode = "current-keeps-name";
  private fill!: HTMLElement;
  private fillEdge!: HTMLElement;
  private displayed = 0; // rendered fill fraction 0..1
  private target = 0;    // desired fill fraction 0..1
  private feel: FillFeel = "balanced";
  private rafId = 0;
  private lastTs = 0;
  private previewRaf = 0; // scripted demo/preview sweep loop (separate from rafId)
  private readyTimers: number[] = []; // showReady's fade/chip timers, so they're cancelable
  private reducedMotion =
    typeof window !== "undefined" && typeof window.matchMedia === "function"
      ? window.matchMedia("(prefers-reduced-motion: reduce)").matches
      : false;

  constructor(bar: HTMLElement) { this.bar = bar; }

  setCompressionMode(mode: string) { this.compressionMode = mode as CompressionMode; }

  setFeel(feel: string) { this.feel = (feel as FillFeel); }

  setApps(apps: AppView[]) {
    this.apps = apps;
    this.given = apps.map((a) => a.id);
    this.launchedOrder = [];
    this.launched = new Set();
    this.icons.clear(); // avoid carrying stale icons across a re-init
    this.displayed = 0;
    this.target = 0;
    if (this.rafId) { cancelAnimationFrame(this.rafId); this.rafId = 0; }
    this.stopFillSweep(); // cancel any scripted sweep + in-flight completion timers
    this.relayout();
    this.buildNodes();   // ensureFill() runs here; writeFill() shows 0%
    this.paint();
  }

  markLaunched(id: string) {
    if (!this.nodes.has(id) || this.launched.has(id)) return; // unknown or counted
    this.launched.add(id);
    this.launchedOrder.push(id);
    this.paint();
    this.updateFillTarget();
  }

  applyIcons(icons: Record<string, string>) {
    for (const [id, url] of Object.entries(icons)) {
      this.icons.set(id, url);
      const node = this.nodes.get(id);
      if (node) { node.img.src = url; node.img.style.display = "block"; }
    }
  }

  /** Completion sequence: sweep remaining apps into the cluster, pulse, fade the
   *  bar, then show the "Ready" chip which auto-dismisses after `lingerSecs`.
   *  `usualSecs` (the typical time, once known) is shown for comparison. */
  showReady(elapsedSecs: number, lingerSecs: number, onDismiss: () => void, usualSecs: number | null = null) {
    this.clearReadyTimers(); // a fresh completion supersedes any in-flight one
    for (const id of renderOrder(this.given, this.launchedOrder)) {
      if (!this.launched.has(id)) { this.launched.add(id); this.launchedOrder.push(id); }
    }
    this.paint();
    this.updateFillTarget();
    this.bar.classList.add("alldone");

    this.readyTimers.push(window.setTimeout(() => this.bar.classList.add("fading"), 800));

    this.readyTimers.push(window.setTimeout(() => {
      this.bar.style.display = "none";
      const chip = this.ensureChip(elapsedSecs, usualSecs);
      chip.classList.add("show");

      // Guard so click + auto-dismiss timeout can't both fire onDismiss.
      let dismissed = false;
      const dismiss = () => {
        if (dismissed) return;
        dismissed = true;
        chip.classList.add("fading");
        this.readyTimers.push(window.setTimeout(onDismiss, 500));
      };
      chip.addEventListener("click", dismiss, { once: true });
      this.readyTimers.push(window.setTimeout(dismiss, Math.max(lingerSecs, 1) * 1000));
    }, 1400));
  }

  /** Cancel any in-flight showReady fade/chip timers (so a restart/pause doesn't
   *  get hit by a stale "hide the bar" or loop callback). */
  private clearReadyTimers() {
    for (const t of this.readyTimers) window.clearTimeout(t);
    this.readyTimers = [];
  }

  private ensureChip(elapsedSecs: number, usualSecs: number | null): HTMLElement {
    let chip = document.getElementById("chip");
    if (!chip) {
      chip = document.createElement("div");
      chip.id = "chip";
      (this.bar.parentElement ?? document.body).appendChild(chip);
    }
    const usual = usualSecs == null ? "" : `, usually ${usualSecs}s`;
    // With no startup apps there was nothing to time.
    chip.textContent = this.apps.length
      ? `✓ Ready (took ${Math.round(elapsedSecs)}s${usual})`
      : "✓ Ready";
    return chip;
  }

  /** Create the fill layer + leading edge once; (re)attach as the bar's first child. */
  private ensureFill() {
    if (!this.fill) {
      this.fill = document.createElement("div");
      this.fill.className = "bar-fill";
      this.fillEdge = document.createElement("div");
      this.fillEdge.className = "bar-fill-edge";
      this.fill.appendChild(this.fillEdge);
    }
    this.bar.insertBefore(this.fill, this.bar.firstChild);
    this.writeFill();
  }

  private writeFill() { this.fill.style.width = `${this.displayed * 100}%`; }

  private targetFraction(): number {
    return this.apps.length ? this.launched.size / this.apps.length : 0;
  }

  /** Point the controller at the current launched ratio; animate (or jump, under
   *  reduced motion / no apps) the fill toward it. */
  private updateFillTarget() {
    this.target = this.targetFraction();
    if (this.reducedMotion) { this.displayed = this.target; this.writeFill(); return; }
    this.startFillLoop();
  }

  private startFillLoop() {
    if (this.rafId) return;
    this.lastTs = 0;
    const tick = (ts: number) => {
      if (!this.lastTs) this.lastTs = ts;
      const dt = ts - this.lastTs;
      this.lastTs = ts;
      this.displayed = stepFill(this.displayed, this.target, this.feel, dt);
      this.writeFill();
      if (Math.abs(this.displayed - this.target) < 1e-4) { this.rafId = 0; return; }
      this.rafId = requestAnimationFrame(tick);
    };
    this.rafId = requestAnimationFrame(tick);
  }

  /** Stop a running scripted demo/preview sweep + cancel any in-flight completion. */
  stopFillSweep() {
    if (this.previewRaf) { cancelAnimationFrame(this.previewRaf); this.previewRaf = 0; }
    this.clearReadyTimers();
  }

  /** Drive a continuous demo/preview fill sweep 0→100% over the current feel's
   *  duration (no real launch events): the fill glides smoothly while each segment
   *  ticks "done" as the edge passes its boundary, then `onComplete` fires. The
   *  real boot bar instead stays event-driven via markLaunched — this is only for
   *  the scripted preview + demo overlay, where the feel sets a watchable pace.
   *  Assumes setApps() has already built the segments. */
  playFillSweep(onComplete: () => void) {
    this.stopFillSweep();
    if (this.rafId) { cancelAnimationFrame(this.rafId); this.rafId = 0; }
    this.launched = new Set();
    this.launchedOrder = [];
    this.displayed = 0;
    this.target = 0;
    this.bar.style.display = "";
    this.bar.classList.remove("alldone", "fading");
    this.paint();
    this.writeFill();
    const total = this.apps.length || 1;
    const durationMs = Math.max(sweepDurationMs(this.feel), 1);
    const smoothstep = (t: number) => t * t * (3 - 2 * t);
    let startTs = 0;
    let lastReached = -1;
    const tick = (ts: number) => {
      if (!startTs) startTs = ts;
      const t = Math.min((ts - startTs) / durationMs, 1);
      const p = smoothstep(t);
      // Tick each segment "done" as the fill edge passes its right boundary.
      const reached = Math.min(Math.floor(p * total + 1e-6), total);
      if (reached !== lastReached) {
        lastReached = reached;
        for (let k = 0; k < reached; k++) {
          const id = this.apps[k]?.id;
          if (id && !this.launched.has(id)) { this.launched.add(id); this.launchedOrder.push(id); }
        }
        this.paint();
      }
      this.displayed = p;
      this.target = p;
      this.writeFill();
      if (t < 1) { this.previewRaf = requestAnimationFrame(tick); }
      else { this.previewRaf = 0; onComplete(); }
    };
    this.previewRaf = requestAnimationFrame(tick);
  }

  private relayout() {
    const { barWidth, segmentWidth } = computeLayout({
      appCount: this.apps.length,
      monitorWidth: window.screen.width,
    });
    this.bar.style.width = `${barWidth}px`;
    this.bar.style.display = this.apps.length ? "" : "none"; // no empty shell
    this.segW = segmentWidth;
    this.bar.classList.toggle("compressed", segmentWidth < 90);
  }

  /** Create one stable node per app (once) so positions can animate. */
  private buildNodes() {
    this.bar.innerHTML = "";
    this.nodes.clear();
    this.ensureFill();
    for (const app of this.apps) {
      const el = document.createElement("div");
      el.className = "seg pending";
      const img = document.createElement("img");
      img.alt = "";
      img.style.display = "none";
      const existing = this.icons.get(app.id);
      if (existing) { img.src = existing; img.style.display = "block"; }
      el.appendChild(img);
      const nm = document.createElement("span");
      nm.className = "nm";
      nm.textContent = app.name;
      el.appendChild(nm);
      this.bar.appendChild(el);
      this.nodes.set(app.id, { el, img, nm });
    }
  }

  /** Reposition every node to its slot in the current render order and set its
   *  state class. Completed apps pack left (launch order); the leftmost pending
   *  is "current". Position is driven by CSS transition on `transform`. */
  private paint() {
    const order = renderOrder(this.given, this.launchedOrder);
    const firstPending = order.find((id) => !this.launched.has(id));
    order.forEach((id, idx) => {
      const node = this.nodes.get(id);
      if (!node) return;
      const app = this.apps.find((a) => a.id === id);
      const state = this.launched.has(id)
        ? "done"
        : id === firstPending
          ? "current"
          : "pending";
      node.el.className = `seg ${state}${app?.provisional ? " provisional" : ""}`;
      node.el.style.width = `${this.segW}px`;
      node.el.style.transform = `translateX(${idx * this.segW}px)`;
      const isCurrent = state === "current";
      node.nm.style.display = showName(this.compressionMode, this.segW, isCurrent) ? "" : "none";
    });
  }
}
