export type SortMode = "name" | "time" | "impact";
export type ImpactBucket = { fraction: number; label: "low" | "med" | "high" } | null;

/** Seconds → "m:ss" (e.g. 72 → "1:12"). */
export function formatOffset(secs: number): string {
  const m = Math.floor(secs / 60);
  const s = secs % 60;
  return `${m}:${s.toString().padStart(2, "0")}`;
}

/** Bucket impact scores relative to the largest in the set. null/zero → null. */
export function bucketImpacts(scores: (number | null)[]): ImpactBucket[] {
  const max = scores.reduce<number>((m, v) => (v != null && v > m ? v : m), 0);
  if (max <= 0) return scores.map(() => null);
  return scores.map((v) => {
    if (v == null || v <= 0) return null;
    const fraction = v / max;
    const label = fraction < 1 / 3 ? "low" : fraction < 2 / 3 ? "med" : "high";
    return { fraction, label };
  });
}

/** Sort a copy of `entries` by mode. Missing time/impact sort last. */
export function sortEntries<T>(
  entries: T[],
  mode: SortMode,
  key: (e: T) => { name: string; time: number | null; impact: number | null },
): T[] {
  const out = [...entries];
  if (mode === "name") {
    out.sort((a, b) => key(a).name.toLowerCase().localeCompare(key(b).name.toLowerCase()));
  } else if (mode === "time") {
    out.sort((a, b) => nullsLast(key(a).time, key(b).time, (x, y) => x - y));
  } else {
    out.sort((a, b) => nullsLast(key(a).impact, key(b).impact, (x, y) => y - x));
  }
  return out;
}

function nullsLast(a: number | null, b: number | null, cmp: (x: number, y: number) => number): number {
  if (a == null && b == null) return 0;
  if (a == null) return 1;
  if (b == null) return -1;
  return cmp(a, b);
}
