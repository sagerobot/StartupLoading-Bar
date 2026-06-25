import { computeLayout } from "./layout";
import { renderOrder } from "./order";
import { showName, type CompressionMode } from "./compression";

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

  constructor(bar: HTMLElement) { this.bar = bar; }

  setCompressionMode(mode: string) { this.compressionMode = mode as CompressionMode; }

  setApps(apps: AppView[]) {
    this.apps = apps;
    this.given = apps.map((a) => a.id);
    this.launchedOrder = [];
    this.launched = new Set();
    this.icons.clear(); // avoid carrying stale icons across a re-init
    this.relayout();
    this.buildNodes();
    this.paint();
  }

  markLaunched(id: string) {
    if (!this.nodes.has(id) || this.launched.has(id)) return; // unknown or counted
    this.launched.add(id);
    this.launchedOrder.push(id);
    this.paint();
  }

  applyIcons(icons: Record<string, string>) {
    for (const [id, url] of Object.entries(icons)) {
      this.icons.set(id, url);
      const node = this.nodes.get(id);
      if (node) { node.img.src = url; node.img.style.display = "block"; }
    }
  }

  /** Completion sequence: sweep remaining apps into the cluster, pulse, fade the
   *  bar, then show the "Ready" chip which auto-dismisses after `lingerSecs`. */
  showReady(elapsedSecs: number, lingerSecs: number, onDismiss: () => void) {
    for (const id of renderOrder(this.given, this.launchedOrder)) {
      if (!this.launched.has(id)) { this.launched.add(id); this.launchedOrder.push(id); }
    }
    this.paint();
    this.bar.classList.add("alldone");

    window.setTimeout(() => this.bar.classList.add("fading"), 800);

    window.setTimeout(() => {
      this.bar.style.display = "none";
      const chip = this.ensureChip(elapsedSecs);
      chip.classList.add("show");

      // Guard so click + auto-dismiss timeout can't both fire onDismiss.
      let dismissed = false;
      const dismiss = () => {
        if (dismissed) return;
        dismissed = true;
        chip.classList.add("fading");
        window.setTimeout(onDismiss, 500);
      };
      chip.addEventListener("click", dismiss, { once: true });
      window.setTimeout(dismiss, Math.max(lingerSecs, 1) * 1000);
    }, 1400);
  }

  private ensureChip(elapsedSecs: number): HTMLElement {
    let chip = document.getElementById("chip");
    if (!chip) {
      chip = document.createElement("div");
      chip.id = "chip";
      (this.bar.parentElement ?? document.body).appendChild(chip);
    }
    chip.textContent = `✓ Ready (took ${Math.round(elapsedSecs)}s)`;
    return chip;
  }

  private relayout() {
    const { barWidth, segmentWidth } = computeLayout({
      appCount: this.apps.length,
      monitorWidth: window.screen.width,
    });
    this.bar.style.width = `${barWidth}px`;
    this.segW = segmentWidth;
    this.bar.classList.toggle("compressed", segmentWidth < 90);
  }

  /** Create one stable node per app (once) so positions can animate. */
  private buildNodes() {
    this.bar.innerHTML = "";
    this.nodes.clear();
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
