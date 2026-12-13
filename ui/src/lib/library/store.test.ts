import { describe, expect, it, vi } from "vitest";
import type { PhotoFacets, PhotoPage, PhotoSummary } from "../api";
import { LibraryStore, type LibraryApi } from "./store.svelte";

function photo(id: number): PhotoSummary {
  return {
    id,
    captured_at: null,
    day: null,
    camera: null,
    lens: null,
    width: null,
    height: null,
    has_raw: false,
    has_image: true,
    file_name: `${id}.jpg`,
    series_id: null,
    best_in_series: false,
    series_size: 0,
    quality: null,
    version: `v${id}`,
  };
}

function facets(total: number): PhotoFacets {
  return {
    total,
    first_day: null,
    last_day: null,
    days: [{ value: "2026-10-12", count: total }],
    cameras: [],
    lenses: [],
  };
}

/** A backend with `total` photos served in pages. */
function backend(total: number): LibraryApi {
  return {
    photoFacets: vi.fn().mockResolvedValue(facets(total)),
    queryPhotos: vi.fn(async (q): Promise<PhotoPage> => {
      const start = q.cursor ? Number(q.cursor) : 0;
      const end = Math.min(total, start + (q.limit ?? 200));
      const photos = Array.from({ length: end - start }, (_, i) =>
        photo(start + i + 1),
      );
      return { photos, next_cursor: end < total ? String(end) : null, total };
    }),
  };
}

describe("LibraryStore", () => {
  it("loads facets and the first page", async () => {
    const store = new LibraryStore(backend(1000));

    await store.load();

    expect(store.total).toBe(1000);
    expect(store.photos).toHaveLength(300);
    expect(store.sections).toEqual([
      { day: "2026-10-12", start: 0, count: 1000 },
    ]);
  });

  it("loads further pages only as needed", async () => {
    const api = backend(1000);
    const store = new LibraryStore(api);
    await store.load();

    await store.ensureLoaded(650);
    expect(store.photos).toHaveLength(900);
    await store.ensureLoaded(100);
    expect(api.queryPhotos).toHaveBeenCalledTimes(3);
    await store.ensureLoaded(5000);
    expect(store.photos).toHaveLength(1000);
  });

  it("serializes overlapping requests", async () => {
    const api = backend(1000);
    const store = new LibraryStore(api);
    await store.load();

    await Promise.all([
      store.ensureLoaded(400),
      store.ensureLoaded(500),
      store.ensureLoaded(320),
    ]);

    expect(store.photos).toHaveLength(600);
    expect(new Set(store.photos.map((p) => p.id)).size).toBe(600);
  });

  it("refreshes the loaded photos in place", async () => {
    const api = backend(1000);
    const store = new LibraryStore(api);
    await store.load();
    await store.ensureLoaded(400);

    vi.mocked(api.photoFacets).mockResolvedValue(facets(999));
    await store.refresh();

    expect(store.total).toBe(999);
    expect(store.photos).toHaveLength(600);
    await store.ensureLoaded(700);
    expect(store.photos.map((p) => p.id).slice(598, 602)).toEqual([
      599, 600, 601, 602,
    ]);
  });

  it("shows ranked photos in ranking order under one heading", async () => {
    const api = backend(10);
    vi.mocked(api.queryPhotos).mockImplementation(async (q) => ({
      // The backend returns matches in its own order.
      photos: (q.photo_ids ?? [])
        .filter((id) => id !== 7)
        .sort()
        .map((id) => photo(id)),
      next_cursor: null,
      total: 3,
    }));
    vi.mocked(api.photoFacets).mockResolvedValue(facets(3));
    const store = new LibraryStore(api);

    await store.setFilter(
      { min_sharpness: 0.5 },
      { ids: [9, 7, 2, 5], label: "Matching “dog”" },
    );

    expect(api.queryPhotos).toHaveBeenCalledWith({
      min_sharpness: 0.5,
      photo_ids: [9, 7, 2, 5],
      limit: 1000,
    });
    expect(store.photos.map((p) => p.id)).toEqual([9, 2, 5]);
    expect(store.sections).toEqual([
      { day: null, label: "Matching “dog”", start: 0, count: 3 },
    ]);
    await store.refresh();
    expect(store.photos.map((p) => p.id)).toEqual([9, 2, 5]);

    // Without a ranking, the timeline is back.
    vi.mocked(api.photoFacets).mockResolvedValue(facets(10));
    await store.setFilter({});
    expect(store.sections[0]!.day).toBe("2026-10-12");
  });

  it("drops the search heading when a refresh overtakes clearing the search", async () => {
    const api = backend(10);
    const store = new LibraryStore(api);
    await store.setFilter({}, { ids: [2, 5], label: "Matching “red”" });

    // Clearing the search reloads; a refresh (series changed) starts
    // meanwhile and wins.
    const cleared = store.setFilter({});
    const refreshed = store.refresh();
    await Promise.all([cleared, refreshed]);

    // The timeline's day sections, not the search heading.
    expect(store.sections[0]!.day).toBe("2026-10-12");
  });

  it("refreshes only the counts", async () => {
    const api = backend(1000);
    const store = new LibraryStore(api);
    await store.load();
    vi.mocked(api.photoFacets).mockResolvedValue(facets(999));
    await store.refreshFacets();
    expect(store.total).toBe(999);
    expect(store.photos).toHaveLength(300);
  });

  it("reports errors", async () => {
    const store = new LibraryStore({
      photoFacets: vi.fn().mockRejectedValue(new Error("catalog unavailable")),
      queryPhotos: vi.fn(),
    });

    await store.load();

    expect(store.error).toBe("catalog unavailable");
  });
});

/** A backend listing `ids` in order (changeable between calls). */
function listing(ids: number[]): LibraryApi {
  return {
    photoFacets: vi.fn(async () => facets(ids.length)),
    queryPhotos: vi.fn(async (q): Promise<PhotoPage> => {
      const start = q.cursor ? Number(q.cursor) : 0;
      const end = Math.min(ids.length, start + (q.limit ?? 200));
      return {
        photos: ids.slice(start, end).map(photo),
        next_cursor: end < ids.length ? String(end) : null,
        total: ids.length,
      };
    }),
  };
}

describe("LibraryStore new arrivals (§4.3)", () => {
  /** Refreshes after `change` and returns where photo `id` went. */
  async function follow(ids: number[], change: () => void, id: number) {
    const store = new LibraryStore(listing(ids));
    await store.load();
    const old = store.photos.findIndex((p) => p.id === id);
    change();
    let moved: number | null | undefined;
    await store.refresh((reindex) => (moved = reindex(old)));
    return { store, moved };
  }

  it.each([
    ["before the photo", [10, 20, 30], () => [5], 20, 2],
    ["after the photo", [10, 20, 30], () => [], 20, 1],
    ["several, around it", [10, 20, 30], () => [1, 2], 30, 4],
  ])("follows a photo when one arrives %s", async (_, ids, before, id, at) => {
    const { store, moved } = await follow(
      ids,
      () => {
        ids.unshift(...before());
        ids.push(99);
      },
      id,
    );

    expect(moved).toBe(at);
    expect(store.photos[at]!.id).toBe(id);
  });

  it("reports a photo that left as gone", async () => {
    const ids = [10, 20, 30];
    const { moved } = await follow(ids, () => ids.splice(1, 1), 20);
    expect(moved).toBeNull();
  });

  it("keeps the loaded photos loaded when arrivals come first", async () => {
    const ids = Array.from({ length: 300 }, (_, i) => i + 100);
    const store = new LibraryStore(listing(ids));
    await store.load();
    ids.unshift(1, 2, 3);

    let moved: number | null = null;
    await store.refresh((reindex) => (moved = reindex(299)));

    // The last photo loaded before is still loaded, three places on.
    expect(moved).toBe(302);
    expect(store.photos[302]!.id).toBe(399);
  });
});

describe("LibraryStore filters", () => {
  it.each([
    [{}, 700, 1],
    [{ sort: "captured_asc" as const }, 700, 1],
    [{ lens: "RF50" }, 900, 2],
  ])("counts every photo in Review with %o", async (filter, review, calls) => {
    const api = backend(700);
    vi.mocked(api.photoFacets).mockImplementation(async (f) =>
      facets(f ? 700 : 900),
    );
    const store = new LibraryStore(api);

    await store.setFilter(filter);
    expect(store.total).toBe(700);
    expect(store.reviewTotal).toBe(review);
    expect(api.photoFacets).toHaveBeenCalledTimes(calls);
    await store.refresh();
    expect(store.reviewTotal).toBe(review);
  });

  it("sends the filter with facets and every page", async () => {
    const api = backend(700);
    const store = new LibraryStore(api);

    await store.setFilter({ best_only: true });
    await store.ensureLoaded(400);

    expect(api.photoFacets).toHaveBeenCalledWith({ best_only: true });
    for (const [q] of (api.queryPhotos as ReturnType<typeof vi.fn>).mock
      .calls) {
      expect(q.best_only).toBe(true);
    }
  });
});
