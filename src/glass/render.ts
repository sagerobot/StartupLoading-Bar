import { computeLayout } from "./layout";

export interface AppView { id: string; name: string; icon: string | null; }
type Status = "pending" | "done";

export class GlassRenderer {
  private bar: HTMLElement;
  private apps: AppView[] = [];
  private status = new Map<string, Status>();
  private order: string[] = [];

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
      seg.className = `seg ${state}`;
      if (app.icon) {
        const img = document.createElement("img");
        img.src = app.icon;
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
