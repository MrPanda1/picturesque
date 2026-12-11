import { describe, expect, it } from "vitest";
import { joinPath } from "./path";

describe("joinPath", () => {
  it("uses the folder's separator", () => {
    expect(joinPath("/photos/", "2026/a.JPG")).toBe("/photos/2026/a.JPG");
    expect(joinPath("C:\\Photos", "2026/a.JPG")).toBe(
      "C:\\Photos\\2026\\a.JPG",
    );
  });
});
