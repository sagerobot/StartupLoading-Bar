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
}

export function mountPreview(container: HTMLElement): PreviewHandle {
  container.classList.add("theme-preview");
  container.innerHTML = `<div class="tp-stage"><div id="bar"></div></div>`;
  const bar = container.querySelector<HTMLElement>("#bar")!;
  const renderer = new BarRenderer(bar);

  let themeId = "glass";
  let overrides: Record<string, string> = {};

  /** Static representative frame: first two done, third current, rest pending. */
  function renderStaticBar() {
    renderer.setApps(PREVIEW_APPS);
    renderer.markLaunched("p1");
    renderer.markLaunched("p2");
  }

  function apply(id: string, ov: Record<string, string>) {
    themeId = id;
    overrides = ov;
    applyTheme(id, ov);
  }

  renderStaticBar();
  apply(themeId, overrides);

  return { applyTheme: apply };
}
