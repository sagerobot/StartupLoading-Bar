import { icon } from "./icons";

export interface SectionDef {
  id: string;
  label: string;
  iconName: string;
  mount: (panel: HTMLElement) => void;
}

/** Build the sidebar nav and show one panel at a time. The first section is
 *  active on load. Each section is mounted once into its panel. */
export function mountShell(sections: SectionDef[]) {
  const navList = document.getElementById("nav-list")!;
  const panels = new Map<string, HTMLElement>();
  for (const p of document.querySelectorAll<HTMLElement>("#content .panel")) {
    panels.set(p.dataset.panel!, p);
  }

  function activate(id: string) {
    for (const [pid, panel] of panels) panel.hidden = pid !== id;
    navList.querySelectorAll<HTMLElement>(".nav-item").forEach((b) =>
      b.classList.toggle("active", b.dataset.section === id)
    );
    document.getElementById("nav-about")!.classList.toggle("active", id === "about");
  }

  for (const s of sections) {
    const li = document.createElement("li");
    const btn = document.createElement("button");
    btn.className = "nav-item";
    btn.dataset.section = s.id;
    btn.append(icon(s.iconName), Object.assign(document.createElement("span"), { textContent: s.label }));
    btn.addEventListener("click", () => activate(s.id));
    li.appendChild(btn);
    navList.appendChild(li);

    const panel = panels.get(s.id);
    if (panel) s.mount(panel);
  }

  document.getElementById("nav-about")!.addEventListener("click", () => activate("about"));

  if (sections.length) activate(sections[0].id);
}
