import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen } from "@testing-library/svelte";
import PrintsByDay from "./PrintsByDay.svelte";

afterEach(cleanup);

describe("PrintsByDay", () => {
  it("lists each day with prints, from local midnight 30 days back", async () => {
    const load = vi.fn(async (_since: string) => [
      { day: "2026-12-13", photos: 40, copies: 52 },
      { day: "2026-12-12", photos: 3, copies: 3 },
    ]);
    render(PrintsByDay, { load, visible: true });
    await vi.waitFor(() =>
      expect(screen.getAllByTestId("prints-day-row")).toHaveLength(2),
    );
    const since = new Date(load.mock.calls[0]![0]);
    const back = new Date();
    back.setHours(0, 0, 0, 0);
    back.setDate(back.getDate() - 29);
    expect(since.getTime()).toBe(back.getTime());
    expect(
      screen.getAllByTestId("prints-day-copies").map((c) => c.textContent),
    ).toEqual(["52", "3"]);
    expect(screen.getByTestId("prints-by-day")).toHaveTextContent(
      "55 prints in the last 30 days",
    );
  });

  it("says when nothing was printed", async () => {
    render(PrintsByDay, { load: async () => [], visible: true });
    await vi.waitFor(() =>
      expect(screen.getByTestId("prints-by-day")).toHaveTextContent(
        "Nothing printed in the last 30 days.",
      ),
    );
  });
});
