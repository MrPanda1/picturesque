import { describe, expect, it, vi } from "vitest";
import { ApiError } from "../api/error";
import type { PrintedPhoto } from "../api";
import {
  Printed,
  byDay,
  dayLabel,
  localMidnight,
  type PrintedApi,
} from "./printed.svelte";

function photo(operation: number, printed_at: string): PrintedPhoto {
  return {
    operation,
    photo_name: `IMG_${operation}.JPG`,
    printed_at,
    copies: 1,
    reprint: false,
    in_completed: true,
    version: "abc",
  };
}

describe("localMidnight", () => {
  it("is the start of the local day, in UTC without milliseconds", () => {
    const at = new Date(2026, 11, 12, 15, 30, 12, 345);
    const midnight = localMidnight(at);
    expect(midnight).toMatch(/^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$/);
    expect(new Date(midnight).getTime()).toBe(new Date(2026, 11, 12).getTime());
  });
});

describe("byDay", () => {
  it("groups prints by local day, today and yesterday by name", () => {
    const now = new Date(2026, 11, 12, 18);
    const at = (d: number, h: number) => new Date(2026, 11, d, h).toISOString();
    const days = byDay(
      [
        photo(4, at(12, 10)),
        photo(3, at(12, 9)),
        photo(2, at(11, 23)),
        photo(1, at(9, 8)),
      ],
      now,
    );
    expect(days.map((d) => d.label.length > 0)).toEqual([true, true, true]);
    expect(days[0]!.label).toBe("Today");
    expect(days[0]!.photos.map((p) => p.operation)).toEqual([4, 3]);
    expect(days[1]!.label).toBe("Yesterday");
    expect(days[2]!.label).toBe(dayLabel(new Date(2026, 11, 9), now));
    expect(days[2]!.label).not.toBe("Today");
  });
});

describe("Printed", () => {
  const now = new Date(2026, 11, 12, 18);

  it("loads today, then the day of the older print with Show more", async () => {
    const backend: PrintedApi = {
      printedPhotos: vi.fn<PrintedApi["printedPhotos"]>(async (since) =>
        since === localMidnight(now)
          ? {
              photos: [photo(5, now.toISOString())],
              older: "2026-12-09T08:00:00Z",
            }
          : {
              photos: [
                photo(5, now.toISOString()),
                photo(1, "2026-12-09T08:00:00Z"),
              ],
              older: null,
            },
      ),
    };
    const printed = new Printed(backend, () => now);

    await printed.load();
    expect(printed.photos.map((p) => p.operation)).toEqual([5]);
    expect(printed.older).toBe("2026-12-09T08:00:00Z");

    await printed.more();
    expect(backend.printedPhotos).toHaveBeenLastCalledWith(
      localMidnight(new Date("2026-12-09T08:00:00Z")),
    );
    expect(printed.photos).toHaveLength(2);
    expect(printed.older).toBeNull();

    // Reloading keeps the days shown.
    await printed.load();
    expect(backend.printedPhotos).toHaveBeenLastCalledWith(
      localMidnight(new Date("2026-12-09T08:00:00Z")),
    );
  });

  it("loads again once the local date changes", async () => {
    let clock = new Date(2026, 11, 12, 23, 59);
    const backend: PrintedApi = {
      printedPhotos: vi.fn<PrintedApi["printedPhotos"]>(async () => ({
        photos: [photo(1, new Date(2026, 11, 12, 22).toISOString())],
        older: null,
      })),
    };
    const printed = new Printed(backend, () => clock);

    await printed.newDay();
    expect(backend.printedPhotos).not.toHaveBeenCalled();
    await printed.load();
    expect(printed.days()[0]!.label).toBe("Today");
    await printed.newDay();
    expect(backend.printedPhotos).toHaveBeenCalledTimes(1);

    clock = new Date(2026, 11, 13, 0, 1);
    await printed.newDay();
    expect(backend.printedPhotos).toHaveBeenCalledTimes(2);
    expect(backend.printedPhotos).toHaveBeenLastCalledWith(
      localMidnight(clock),
    );
    expect(printed.days()[0]!.label).toBe("Yesterday");
    await printed.newDay();
    expect(backend.printedPhotos).toHaveBeenCalledTimes(2);
  });

  it("shows a load error", async () => {
    const printed = new Printed(
      {
        printedPhotos: async () => {
          throw new ApiError("internal", "the catalog is locked");
        },
      },
      () => now,
    );
    await printed.load();
    expect(printed.error).toBe("the catalog is locked");
    expect(printed.loaded).toBe(true);
  });
});
