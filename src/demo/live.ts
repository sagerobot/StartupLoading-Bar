import type { BarRenderer, AppView } from "../engine/render";

/** Paint a representative static bar that shows every visual state at once: all
 *  segments but the last two marked done (fill + done-text), the second-last
 *  left as the renderer's "current" (current-text + shimmer), the last pending
 *  (seg-text + bar bg/border/blur/radius). Adds a steady completion glow so the
 *  --glow param is visible without running a cycle. Assumes apps.length >= 3. */
export function paintRepresentative(renderer: BarRenderer, apps: AppView[]): void {
  renderer.setApps(apps);
  for (let i = 0; i < apps.length - 2; i++) {
    renderer.markLaunched(apps[i].id);
  }
  document.getElementById("bar")?.classList.add("preview-glow");
}
