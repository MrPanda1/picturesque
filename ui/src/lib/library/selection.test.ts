import { describe, expect, it } from "vitest";
import { Selection } from "./selection.svelte";

const list = (s: Selection) => [...s.selected].sort((a, b) => a - b);

describe("Selection", () => {
  it("selects one photo on a plain click", () => {
    const s = new Selection();
    s.click(3);
    s.click(5);

    expect(list(s)).toEqual([5]);
    expect(s.focus).toBe(5);
  });

  it("extends a range from the anchor with shift", () => {
    const s = new Selection();
    s.click(4);
    s.click(7, { shift: true });
    expect(list(s)).toEqual([4, 5, 6, 7]);

    s.click(2, { shift: true });
    expect(list(s)).toEqual([2, 3, 4]);
  });

  it("toggles with ctrl/cmd and adds ranges to the selection", () => {
    const s = new Selection();
    s.click(1);
    s.click(3, { toggle: true });
    s.click(1, { toggle: true });
    expect(list(s)).toEqual([3]);

    // The last ctrl/cmd-clicked photo is the anchor, as in file managers.
    s.click(5, { shift: true, toggle: true });
    expect(list(s)).toEqual([1, 2, 3, 4, 5]);
  });

  it("moves within bounds and can extend", () => {
    const s = new Selection();
    s.moveTo(-3, 10);
    expect(s.focus).toBe(0);
    s.moveTo(2, 10, true);
    expect(list(s)).toEqual([0, 1, 2]);
    s.moveTo(99, 10);
    expect(list(s)).toEqual([9]);
  });

  it("clears", () => {
    const s = new Selection();
    s.click(1);
    s.clear();

    expect(s.size).toBe(0);
    expect(s.focus).toBeNull();
  });

  it("builds a selection with Space and the arrows", () => {
    const s = new Selection();
    s.moveTo(2, 10);
    // The photo an arrow selected stays selected.
    s.toggleFocus();
    expect(list(s)).toEqual([2]);
    s.moveTo(4, 10);
    expect(list(s)).toEqual([2]);
    expect(s.focus).toBe(4);
    s.toggleFocus();
    s.moveTo(5, 10);
    s.toggleFocus();
    expect(list(s)).toEqual([2, 4, 5]);

    // Space again removes the photo; a plain click starts over.
    s.toggleFocus();
    expect(list(s)).toEqual([2, 4]);
    s.click(7);
    s.moveTo(8, 10);
    expect(list(s)).toEqual([8]);
  });

  it("does nothing on Space without a focused photo", () => {
    const s = new Selection();
    s.toggleFocus();
    expect(s.size).toBe(0);
    s.moveTo(1, 10);
    expect(list(s)).toEqual([1]);
  });

  describe("remap (photos arrived or left)", () => {
    // Old list [a, b, c, d]; new list [x, a, b, y, d]: c left.
    const reindex = (i: number) => [1, 2, null, 4][i] ?? null;

    it("follows the focus, selection and anchor to their photos", () => {
      const s = new Selection();
      s.click(0);
      s.click(1, { shift: true });
      s.click(3, { toggle: true });

      s.remap(reindex, 5);

      expect(list(s)).toEqual([1, 2, 4]);
      expect(s.focus).toBe(4);
      s.click(1, { shift: true });
      // The anchor moved with its photo (d, now 4).
      expect(list(s)).toEqual([1, 2, 3, 4]);
    });

    it.each([
      [2, 2],
      // The last photo left: the focus stays in the list.
      [3, 1],
    ])("keeps a focus whose photo left at %i in place", (focus, at) => {
      const s = new Selection();
      s.click(focus);
      s.remap((i) => (i === focus ? null : i), at + 1);

      expect(s.focus).toBe(at);
      expect(s.size).toBe(0);
    });

    it("keeps marking with Space after a remap", () => {
      const s = new Selection();
      s.click(0);
      s.toggleFocus();
      s.moveTo(2, 4);
      s.toggleFocus();

      s.remap((i) => i + 1, 5);
      s.moveTo(1, 5);

      expect(list(s)).toEqual([1, 3]);
      expect(s.focus).toBe(1);
    });
  });
});
