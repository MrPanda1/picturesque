import { cleanup, render, screen, within } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { GearStats, LibraryStats } from "../api";
import StatsView from "./StatsView.svelte";

function gear(
  label: string,
  photos: number,
  focal: [number, number][] = [],
): GearStats {
  return {
    label,
    camera: null,
    lens: null,
    photos,
    focal_lengths: focal.map(([value, count]) => ({ value, count })),
  };
}

const STATS: LibraryStats = {
  photos: 203,
  cameras: [
    gear("Canon EOS R6", 100, [
      [35, 50],
      [50, 30],
      [85, 10],
      [24, 5],
      [70, 3],
      [16, 2],
    ]),
    gear("Canon EOS R5", 100, [[24, 100]]),
    gear("Apple iPhone 15 Pro", 3),
  ],
  lenses: [gear("RF35mm F1.8", 60)],
};

afterEach(() => cleanup());

describe("StatsView", () => {
  it("lists gear most used first and focal lengths per camera", async () => {
    render(StatsView, {
      props: { load: () => Promise.resolve(STATS), visible: true },
    });

    expect(await screen.findByTestId("top-camera")).toHaveTextContent(
      "Canon EOS R6",
    );
    expect(screen.getByTestId("top-lens")).toHaveTextContent("RF35mm F1.8");
    expect(screen.getByTestId("total-photos")).toHaveTextContent("203");

    const cameras = within(screen.getByTestId("camera-stats"));
    const rows = cameras.getAllByTestId("gear-row");
    expect(rows.map((r) => r.querySelector("th")?.textContent)).toEqual([
      "Canon EOS R6",
      "Canon EOS R5",
      "Apple iPhone 15 Pro",
    ]);
    expect(within(rows[0]!).getByTestId("gear-photos")).toHaveTextContent(
      "100",
    );
    expect(rows[0]).toHaveTextContent("49%");

    const focal = screen.getAllByTestId("focal-lengths");
    expect(focal).toHaveLength(2);
    expect(focal[0]).toHaveTextContent("35 mm");
    expect(focal[0]).toHaveTextContent("50%");
    // Five shown, the rest summarized.
    expect(focal[0]!.querySelectorAll("li")).toHaveLength(5);
    expect(focal[0]).toHaveTextContent("and 1 other");
  });

  it("explains an empty folder and loads only when visible", async () => {
    const load = vi.fn().mockResolvedValue({
      ...STATS,
      photos: 0,
      cameras: [],
      lenses: [],
    });
    const view = render(StatsView, { props: { load, visible: false } });
    expect(load).not.toHaveBeenCalled();
    await view.rerender({ load, visible: true });
    expect(await screen.findByTestId("stats-empty")).toBeInTheDocument();
    expect(load).toHaveBeenCalledTimes(1);
  });

  it("shows an error instead of loading forever when drawing fails", async () => {
    // Two rows with one name cannot be drawn (the backend merges them).
    const twice = gear("Canon EOS R5", 30);
    render(StatsView, {
      props: {
        load: () => Promise.resolve({ ...STATS, cameras: [twice, twice] }),
        visible: true,
      },
    });
    expect(await screen.findByTestId("stats-failed")).toHaveTextContent(
      "Statistics could not be shown",
    );
  });
});
