import { computeLayout } from "./layout";

export interface AppView { id: string; name: string; icon: string | null; }
type Status = "pending" | "current" | "done";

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
    if (!this.status.has(id)) return;
    this.status.set(id, "done");
    const nextPending = this.order.find(i => this.status.get(i) === "pending");
    if (nextPending) this.status.set(nextPending, "current");
    this.paint();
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
    this.bar.innerHTML = "";
    for (const app of this.apps) {
      const seg = document.createElement("div");
      seg.className = `seg ${this.status.get(app.id) ?? "pending"}`;
      if (app.icon) {
        const img = document.createElement("img");
        img.src = app.icon; seg.appendChild(img);
      }
      const nm = document.createElement("span");
      nm.className = "nm"; nm.textContent = app.name;
      seg.appendChild(nm);
      this.bar.appendChild(seg);
    }
  }
}
