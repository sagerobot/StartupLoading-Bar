import { describe, it, expect } from "vitest";
import { renderOrder } from "./order";

describe("renderOrder", () => {
  it("packs launched left in launch order; pending keep given order; no gaps", () => {
    expect(renderOrder(["a", "b", "c", "d", "e"], ["c", "e"]))
      .toEqual(["c", "e", "a", "b", "d"]);
  });

  it("keeps a landed app's index when a later app launches (locked once landed)", () => {
    expect(renderOrder(["a", "b", "c"], ["b"])).toEqual(["b", "a", "c"]);
    expect(renderOrder(["a", "b", "c"], ["b", "c"])).toEqual(["b", "c", "a"]);
  });

  it("preserves launch order within the completed cluster", () => {
    expect(renderOrder(["a", "b", "c"], ["c", "a"])).toEqual(["c", "a", "b"]);
  });

  it("ignores launched ids not in the given set", () => {
    expect(renderOrder(["a", "b"], ["x", "a"])).toEqual(["a", "b"]);
  });

  it("returns the given order when nothing has launched", () => {
    expect(renderOrder(["a", "b", "c"], [])).toEqual(["a", "b", "c"]);
  });
});
