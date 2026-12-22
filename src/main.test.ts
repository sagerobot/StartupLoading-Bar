// @vitest-environment happy-dom
import { describe, it, expect, beforeEach, vi, afterEach } from "vitest";

const tauri = vi.hoisted(() => ({
  emit: (_ev: unknown) => {},
  invoke: vi.fn(),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: tauri.invoke }));
vi.mock("@tauri-apps/api/window", () => ({ getCurrentWindow: () => ({ close: async () => {} }) }));
vi.mock("@tauri-apps/api/event", () => ({
  listen: async (_name: string, cb: (e: { payload: unknown }) => void) => {
    tauri.emit = (payload) => cb({ payload });
  },
}));

const READY = { kind: "ready", elapsed_secs: 3, usual_secs: null };
const CONFIG = { theme: "glass", confirmation_linger_secs: 1, compression_mode: "current-keeps-name", fill_feel: "balanced", bar_anchor: "top", bar_offset_px: 50 };

/** Load the overlay page. `snapshot` is what the monitor reported before the
 *  page was listening; the app list arrives only when `loadApps` is called. */
async function openOverlay(snapshot: { launched: string[]; ready: unknown }) {
  let loadApps!: () => void;
  const apps = new Promise((resolve) => {
    loadApps = () => resolve([
      { id: "a", name: "A", provisional: false },
      { id: "b", name: "B", provisional: false },
    ]);
  });
  tauri.invoke.mockImplementation(async (cmd: string) => {
    if (cmd === "get_monitor_state") return snapshot;
    if (cmd === "get_startup_apps") return apps;
    if (cmd === "get_config") return CONFIG;
    return {};
  });
  vi.resetModules();
  await import("./main"); // dynamic: the page boots on import, once per test
  await vi.advanceTimersByTimeAsync(0);
  return { loadApps };
}
const finished = () => tauri.invoke.mock.calls.filter(([cmd]) => cmd === "finish_overlay").length;

beforeEach(() => {
  vi.useFakeTimers();
  tauri.invoke.mockReset();
  document.body.innerHTML = '<div id="bar"></div>';
});
afterEach(() => { vi.useRealTimers(); });

describe("overlay boot", () => {
  it("shows launches and finishes when both happened before the page loaded", async () => {
    const { loadApps } = await openOverlay({ launched: ["a"], ready: null });
    loadApps();
    await vi.advanceTimersByTimeAsync(0);
    expect(document.querySelectorAll(".seg.done").length).toBe(1);

    const second = await openOverlay({ launched: ["a", "b"], ready: READY });
    second.loadApps();
    await vi.advanceTimersByTimeAsync(5000);
    expect(finished()).toBe(1);
  });

  it("still finishes when Ready arrives while the app list is loading", async () => {
    const { loadApps } = await openOverlay({ launched: [], ready: null });
    tauri.emit(READY);
    await vi.advanceTimersByTimeAsync(100);
    loadApps();
    await vi.advanceTimersByTimeAsync(5000);
    expect(finished()).toBe(1);
  });

  it("finishes once when Ready is both missed and delivered", async () => {
    const { loadApps } = await openOverlay({ launched: [], ready: READY });
    loadApps();
    await vi.advanceTimersByTimeAsync(0);
    tauri.emit(READY);
    await vi.advanceTimersByTimeAsync(5000);
    expect(finished()).toBe(1);
  });
});
