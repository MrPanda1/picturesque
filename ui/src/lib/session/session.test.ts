import { describe, expect, it } from "vitest";
import {
  actionBlocked,
  folderName,
  outputsNotice,
  sessionLabel,
} from "./session";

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

describe("outputsNotice", () => {
  const all = {
    print_folder: "D:\\Print",
    reject_folder: "C:\\Reject",
    completed_folder: "C:\\Completed",
    staging_folder: "D:\\Staging",
  };

  it("says which folders are missing and what they block", () => {
    const none = {
      print_folder: null,
      reject_folder: null,
      completed_folder: null,
      staging_folder: null,
    };
    for (const [settings, notice] of [
      [all, null],
      [
        none,
        "Set the Print, Reject, Completed and Staging folders in Settings before printing or rejecting.",
      ],
      [
        { ...all, reject_folder: null },
        "Set the Reject folder in Settings before rejecting.",
      ],
      [
        { ...all, staging_folder: null },
        "Set the Staging folder in Settings before printing.",
      ],
      [
        { ...all, print_folder: null, completed_folder: null },
        "Set the Print and Completed folders in Settings before printing.",
      ],
    ] as const)
      expect(outputsNotice(settings)).toBe(notice);
  });

  it("says which folders keep each button off", () => {
    expect(actionBlocked(all, "print")).toBeNull();
    expect(actionBlocked(all, "reject")).toBeNull();
    expect(
      actionBlocked(
        { ...all, print_folder: null, staging_folder: null },
        "print",
      ),
    ).toBe("Set the Print and Staging folders in Settings first.");
    expect(actionBlocked({ ...all, reject_folder: null }, "print")).toBeNull();
    expect(actionBlocked({ ...all, reject_folder: null }, "reject")).toBe(
      "Set the Reject folder in Settings first.",
    );
    expect(
      actionBlocked({ ...all, completed_folder: null }, "reprint"),
    ).toBeNull();
    expect(actionBlocked({ ...all, staging_folder: null }, "reprint")).toBe(
      "Set the Staging folder in Settings first.",
    );
  });
});
