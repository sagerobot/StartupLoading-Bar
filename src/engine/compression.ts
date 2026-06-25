export type CompressionMode =
  | "current-keeps-name"
  | "truncate-then-hide-all"
  | "always-icon-only";

/** Below this segment width, names hide in the truncate-then-hide modes. */
const HIDE_BELOW = 56;
/** Segment width at/below which the bar is "compressed" (matches bar.css). */
const COMPRESSED_BELOW = 90;

/** Whether a segment renders its name (vs. icon-only) given the compression
 *  mode, the segment's px width, and whether it is the currently-loading one.
 *  Truncation of a shown-but-narrow name is handled by CSS. Pure. */
export function showName(
  mode: CompressionMode,
  segmentWidth: number,
  isCurrent: boolean,
): boolean {
  switch (mode) {
    case "always-icon-only":
      return segmentWidth >= COMPRESSED_BELOW;
    case "truncate-then-hide-all":
      return segmentWidth >= HIDE_BELOW;
    case "current-keeps-name":
    default:
      return isCurrent || segmentWidth >= HIDE_BELOW;
  }
}
