import { cleanup, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it } from "vitest";
import type { PhotoSummary } from "../api";
import Tile from "./Tile.svelte";
import tileSource from "./Tile.svelte?raw";

afterEach(cleanup);

function photo(over: Partial<PhotoSummary> = {}): PhotoSummary {
  return {
    id: 1,
    captured_at: null,
    day: null,
    camera: null,
    lens: null,
    width: null,
    height: null,
    has_raw: false,
    has_image: true,
    file_name: "a.jpg",
    series_id: null,
    best_in_series: false,
    series_size: 1,
    quality: null,
    version: "000000000001",
    ...over,
  };
}

function show(p: PhotoSummary) {
  render(Tile, {
    photo: p,
    size: 200,
    selected: false,
    focused: false,
    onclick: () => {},
    ondblclick: () => {},
  });
}

describe("Tile badges", () => {
  it("marks the best photo of a series", () => {
    show(photo({ best_in_series: true, series_id: 1, series_size: 3 }));
    expect(screen.getByTestId("best-mark")).toBeInTheDocument();
  });

  it("leaves other photos unmarked", () => {
    show(photo());
    expect(screen.queryByTestId("best-mark")).toBeNull();
  });
});

describe("Tile image", () => {
  // A new photo under a reused id must not show the old photo's image
  // the web view still holds (station testing, note 3).
  it("changes its URL when the photo's contents change", async () => {
    const { rerender } = render(Tile, {
      photo: photo({ id: 5, version: "aaaaaaaaaaaa" }),
      size: 200,
      selected: false,
      focused: false,
      onclick: () => {},
      ondblclick: () => {},
    });
    const img = () => screen.getByRole("img") as HTMLImageElement;
    expect(img().getAttribute("src")).toBe("/api/images/grid/5?v=aaaaaaaaaaaa");
    await rerender({ photo: photo({ id: 5, version: "bbbbbbbbbbbb" }) });
    expect(img().getAttribute("src")).toBe("/api/images/grid/5?v=bbbbbbbbbbbb");
  });
});

describe("Tile styles", () => {
  // WebKitGTK repaints every filtered tile on any change; with thousands of
  // photos the app froze and ran out of memory (#192).
  it("use no CSS filters", () => {
    const style = tileSource.slice(tileSource.indexOf("<style>"));
    expect(style).not.toMatch(/(^|[^-])filter\s*:/m);
    expect(style).not.toMatch(/backdrop-filter\s*:/);
  });
});
