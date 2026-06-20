import { computeLayout } from "./layout";

export interface AppView { id: string; name: string; provisional: boolean; }

/** App config shape shared with the Rust `get_config` command. */
export interface Config {
  enabled: boolean;
  theme: string;
  confirmation_linger_secs: number;
  run_at_login: boolean;
  compression_mode: string;
}

type Status = "pending" | "done";

export class GlassRenderer {
  private bar: HTMLElement;
  private apps: AppView[] = [];
  private status = new Map<string, Status>();
  private order: string[] = [];
  private icons = new Map<string, string>();

  constructor(bar: HTMLElement) { this.bar = bar; }

  setApps(apps: AppView[]) {
    this.apps = apps;
    this.order = apps.map(a => a.id);
    this.status = new Map(apps.map(a => [a.id, "pending" as Status]));
    this.relayout();
    this.paint();
  }

  markLaunched(id: string) {
    const s = this.status.get(id);
    if (s === undefined || s === "done") return; // unknown or already counted
    this.status.set(id, "done");
    this.paint();
  }

  applyIcons(icons: Record<string, string>) {
    for (const [id, url] of Object.entries(icons)) this.icons.set(id, url);
    this.paint();
  }

  /** Completion sequence: mark all done, pulse, fade the bar, then show the
   *  "Ready" chip which auto-dismisses after `lingerSecs` (or on click). */
  showReady(elapsedSecs: number, lingerSecs: number, onDismiss: () => void) {
    for (const id of this.order) this.status.set(id, "done");
    this.paint();
    this.bar.classList.add("alldone");

    window.setTimeout(() => this.bar.classList.add("fading"), 800);

    window.setTimeout(() => {
      this.bar.style.display = "none";
      const chip = this.ensureChip(elapsedSecs);
      chip.classList.add("show");

      // Guard so click + auto-dismiss timeout can't both fire onDismiss
      // (which would call window.close() twice).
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
      document.body.appendChild(chip);
    }
    chip.textContent = `✓ Ready (took ${Math.round(elapsedSecs)}s)`;
    return chip;
  }

  /** The actively-loading segment = the first app still pending. */
  private currentId(): string | undefined {
    return this.order.find(id => this.status.get(id) === "pending");
  }

  private relayout() {
    const { barWidth, segmentWidth } = computeLayout({
      appCount: this.apps.length,
      monitorWidth: window.screen.width,
    });
    this.bar.style.width = `${barWidth}px`;
    this.bar.classList.toggle("compressed", segmentWidth < 90);
  }

  private paint() {
    const current = this.currentId();
    this.bar.innerHTML = "";
    for (const app of this.apps) {
      const state =
        this.status.get(app.id) === "done"
          ? "done"
          : app.id === current
            ? "current"
            : "pending";
      const seg = document.createElement("div");
      seg.className = `seg ${state}${app.provisional ? " provisional" : ""}`;
      const iconUrl = this.icons.get(app.id);
      if (iconUrl) {
        const img = document.createElement("img");
        img.src = iconUrl;
        img.alt = "";
        seg.appendChild(img);
      }
      const nm = document.createElement("span");
      nm.className = "nm";
      nm.textContent = app.name;
      seg.appendChild(nm);
      this.bar.appendChild(seg);
    }
  }
}
