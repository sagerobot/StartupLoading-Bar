import type { ThemeManifest } from "./types";

/** Flat, opaque skin: no blur, square-ish corners, single blue accent, subtle
 *  leading edge. Same param keys as Glass with different values — switching to it
 *  must restyle the bar with no renderer or structural-CSS change. */
export const minimal: ThemeManifest = {
  id: "minimal",
  name: "Minimal",
  params: [
    { key: "bar-bg",          label: "Bar background", type: "color",  cssVar: "--bar-bg",          default: "#1c222c" },
    { key: "bar-border",      label: "Bar border",     type: "color",  cssVar: "--bar-border",      default: "rgba(255,255,255,.10)" },
    { key: "bar-radius",      label: "Corner radius",  type: "length", cssVar: "--bar-radius",      default: "8px", min: 0, max: 24, step: 1, unit: "px" },
    { key: "bar-blur",        label: "Backdrop blur",  type: "length", cssVar: "--bar-blur",        default: "0px", min: 0, max: 20, step: 1, unit: "px" },
    { key: "seg-text",        label: "Segment text",   type: "color",  cssVar: "--seg-text",        default: "#9aa6b6" },
    { key: "fill-start",      label: "Fill start",     type: "color",  cssVar: "--fill-start",      default: "#5b8cff" },
    { key: "fill-end",        label: "Fill end",       type: "color",  cssVar: "--fill-end",        default: "#3a6dff" },
    { key: "done-text",       label: "Done text",      type: "color",  cssVar: "--done-text",       default: "#ffffff" },
    { key: "current-text",    label: "Current text",   type: "color",  cssVar: "--current-text",    default: "#cfe0ff" },
    { key: "fill-edge",           label: "Leading edge",   type: "color",  cssVar: "--fill-edge",           default: "#cfe0ff" },
    { key: "fill-edge-intensity", label: "Edge intensity", type: "length", cssVar: "--fill-edge-intensity", default: "0.6", min: 0, max: 2, step: 0.1 },
    { key: "glow",            label: "Completion glow", type: "color", cssVar: "--glow",            default: "rgba(91,140,255,.5)" },
  ],
  chrome: {
    bg: "#16181b",
    surface: "#202327",
    border: "rgba(255, 255, 255, 0.09)",
    text: "#e8eaed",
    muted: "#9aa0a6",
    accent: "#7fb0ff",
  },
};
