import { describe, expect, it } from "vitest";
import {
  moveItem,
  movePinnedKey,
  reorderItem,
  toggleHiddenKey,
  togglePinnedKey,
} from "../listOrder";

describe("reorderItem & moveItem", () => {
  it("moves items forward and backward without mutating input", () => {
    const src = ["a", "b", "c", "d"];
    expect(reorderItem(src, 0, 2)).toEqual(["b", "c", "a", "d"]);
    expect(reorderItem(src, 3, 1)).toEqual(["a", "d", "b", "c"]);
    expect(moveItem(src, 1, -1)).toEqual(["b", "a", "c", "d"]);
    expect(moveItem(src, 1, 1)).toEqual(["a", "c", "b", "d"]);
    expect(src).toEqual(["a", "b", "c", "d"]);
  });

  it("ignores out-of-bounds or no-op moves", () => {
    expect(reorderItem(["a", "b"], 0, 0)).toEqual(["a", "b"]);
    expect(moveItem(["a", "b"], 0, -1)).toEqual(["a", "b"]);
    expect(moveItem(["a", "b"], 1, 1)).toEqual(["a", "b"]);
  });
});

describe("toggleHiddenKey, togglePinnedKey & movePinnedKey", () => {
  it("toggles hidden keys cleanly", () => {
    expect(toggleHiddenKey([], "webp")).toEqual(["webp"]);
    expect(toggleHiddenKey(["jpg", "webp"], "jpg")).toEqual(["webp"]);
  });

  it("pins, unpins, and shifts pinned slots in order", () => {
    let pinned = togglePinnedKey([], "jpg");
    pinned = togglePinnedKey(pinned, "png");
    pinned = togglePinnedKey(pinned, "pdf");
    expect(pinned).toEqual(["jpg", "png", "pdf"]);

    expect(movePinnedKey(pinned, "pdf", -1)).toEqual(["jpg", "pdf", "png"]);
    expect(movePinnedKey(pinned, "jpg", 1)).toEqual(["png", "jpg", "pdf"]);
    expect(movePinnedKey(pinned, "missing", -1)).toEqual(["jpg", "png", "pdf"]);

    expect(togglePinnedKey(pinned, "png")).toEqual(["jpg", "pdf"]);
  });
});
