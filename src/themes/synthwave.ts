import type { ThemeManifest } from "./types";

/** Outrun-neon skin: hot-magenta → electric-cyan fill on a deep indigo bar,
 *  neon-magenta border + completion glow, cyan pending text, bright cyan leading
 *  edge. Same param surface as the other skins (colors/radius/blur/edge/glow) —
 *  no structural change. (Scanlines would need new structural CSS — a later L2
 *  step — so they're intentionally not part of this skin.) */
export const synthwave: ThemeManifest = {
  id: "synthwave",
  name: "Synthwave",
  params: [
    { key: "bar-bg",          label: "Bar background", type: "color",  cssVar: "--bar-bg",          default: "rgba(26,11,46,.82)" },
    { key: "bar-border",      label: "Bar border",     type: "color",  cssVar: "--bar-border",      default: "rgba(255,43,214,.55)" },
    { key: "bar-radius",      label: "Corner radius",  type: "length", cssVar: "--bar-radius",      default: "10px", min: 0, max: 24, step: 1, unit: "px" },
    { key: "bar-blur",        label: "Backdrop blur",  type: "length", cssVar: "--bar-blur",        default: "8px", min: 0, max: 20, step: 1, unit: "px" },
    { key: "seg-text",        label: "Segment text",   type: "color",  cssVar: "--seg-text",        default: "#7df9ff" },
    { key: "fill-start",      label: "Fill start",     type: "color",  cssVar: "--fill-start",      default: "#ff2bd6" },
    { key: "fill-end",        label: "Fill end",       type: "color",  cssVar: "--fill-end",        default: "#00e6ff" },
    { key: "done-text",       label: "Done text",      type: "color",  cssVar: "--done-text",       default: "#14002b" },
    { key: "current-text",    label: "Current text",   type: "color",  cssVar: "--current-text",    default: "#ffffff" },
    { key: "fill-edge",           label: "Leading edge",   type: "color",  cssVar: "--fill-edge",           default: "#9bf6ff" },
    { key: "fill-edge-intensity", label: "Edge intensity", type: "length", cssVar: "--fill-edge-intensity", default: "1.4", min: 0, max: 2, step: 0.1 },
    { key: "glow",            label: "Completion glow", type: "color", cssVar: "--glow",            default: "rgba(255,43,214,.7)" },
  ],
  chrome: {
    bg: "#1a1030",
    surface: "#251745",
    border: "rgba(255, 120, 243, 0.18)",
    text: "#f4ebff",
    muted: "#b0a0d0",
    accent: "#ff4fd8",
  },
};
