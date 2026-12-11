import { describe, expect, it } from "vitest";
import { folderName, outputsSet, sessionLabel } from "./session";

describe("folderName", () => {
  it("is the last part of a path on any platform", () => {
    expect(folderName("/home/me/Pictures/2026 Trip")).toBe("2026 Trip");
    expect(folderName("/home/me/Pictures/2026 Trip/")).toBe("2026 Trip");
    expect(folderName("E:\\DCIM\\100CANON")).toBe("100CANON");
    expect(folderName("/")).toBe("/");
  });
});

describe("sessionLabel", () => {
  it("names the open folder, if any", () => {
    expect(sessionLabel({ open_folder: "/cards/DCIM" })).toBe("DCIM");
    expect(sessionLabel({ open_folder: null })).toBe("No folder");
  });
});

describe("outputsSet", () => {
  it("needs all three output folders", () => {
    const all = {
      print_folder: "D:\\Print",
      reject_folder: "C:\\Reject",
      completed_folder: "C:\\Completed",
    };
    expect(outputsSet(all)).toBe(true);
    for (const key of Object.keys(all) as (keyof typeof all)[])
      expect(outputsSet({ ...all, [key]: null })).toBe(false);
  });
});
