import { describe, expect, it } from "vitest";
import { Copies } from "./copies.svelte";

describe("Copies", () => {
  it("starts at the default and keeps the operator's count", () => {
    const copies = new Copies();
    copies.configure(2, 99);
    expect(copies.count).toBe(2);

    copies.key("+");
    copies.key("=");
    expect(copies.count).toBe(4);
    // Settings saved without a new default: the count stays.
    copies.configure(2, 99);
    expect(copies.count).toBe(4);
    copies.configure(1, 99);
    expect(copies.count).toBe(1);
  });

  it("clamps to 1 and the maximum", () => {
    const copies = new Copies();
    copies.configure(1, 5);
    for (const [key, count] of [
      ["-", 1],
      ["9", 5],
      ["+", 5],
      ["3", 3],
      ["-", 2],
    ] as const) {
      expect(copies.key(key)).toBe(true);
      expect(copies.count, key).toBe(count);
    }
    expect(copies.key("0")).toBe(false);
    expect(copies.key("p")).toBe(false);
    copies.configure(1, 2);
    expect(copies.count).toBe(2);
  });
});
