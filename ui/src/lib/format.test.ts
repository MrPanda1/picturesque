import { describe, expect, it } from "vitest";
import { formatSize } from "./format";

describe("formatSize", () => {
  it("formats sizes", () => {
    expect(formatSize(351_613_724)).toBe("351.6 MB");
    expect(formatSize(2_500_000_000)).toBe("2.5 GB");
    expect(formatSize(158)).toBe("1 KB");
  });
});
