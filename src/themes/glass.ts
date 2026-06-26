import type { ThemeManifest } from "./types";

/** Flagship frosted-glass skin. Defaults are lifted verbatim from the original
 *  Phase 1 hard-coded glass.css so the default overlay is unchanged. */
export const glass: ThemeManifest = {
  id: "glass",
  name: "Glass",
  params: [
    { key: "bar-bg",          label: "Bar background", type: "color",  cssVar: "--bar-bg",          default: "rgba(17,21,28,.72)" },
    { key: "bar-border",      label: "Bar border",     type: "color",  cssVar: "--bar-border",      default: "rgba(255,255,255,.16)" },
    { key: "bar-radius",      label: "Corner radius",  type: "length", cssVar: "--bar-radius",      default: "16px", min: 0, max: 24, step: 1, unit: "px" },
    { key: "bar-blur",        label: "Backdrop blur",  type: "length", cssVar: "--bar-blur",        default: "10px", min: 0, max: 20, step: 1, unit: "px" },
    { key: "seg-text",        label: "Segment text",   type: "color",  cssVar: "--seg-text",        default: "#cbd4e0" },
    { key: "fill-start",      label: "Fill start",     type: "color",  cssVar: "--fill-start",      default: "#4ef0b0" },
    { key: "fill-end",        label: "Fill end",       type: "color",  cssVar: "--fill-end",        default: "#18c98b" },
    { key: "done-text",       label: "Done text",      type: "color",  cssVar: "--done-text",       default: "#06301f" },
    { key: "current-text",    label: "Current text",   type: "color",  cssVar: "--current-text",    default: "#063" },
    { key: "fill-edge",           label: "Leading edge",   type: "color",  cssVar: "--fill-edge",           default: "#d8fff0" },
    { key: "fill-edge-intensity", label: "Edge intensity", type: "length", cssVar: "--fill-edge-intensity", default: "1", min: 0, max: 2, step: 0.1 },
    { key: "glow",            label: "Completion glow", type: "color", cssVar: "--glow",            default: "rgba(78,240,176,.6)" },
  ],
  chrome: {
    bg: "#14181f",
    surface: "#1c222c",
    border: "rgba(255, 255, 255, 0.1)",
    text: "#e6ebf2",
    muted: "#9aa6b6",
    accent: "#18c98b",
  },
};
