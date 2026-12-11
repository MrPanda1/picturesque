import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { ReanalyzeResult } from "../api";
import Reanalyze from "./Reanalyze.svelte";

afterEach(cleanup);

function setup(result: ReanalyzeResult) {
  const reanalyze = vi.fn(async () => result);
  render(Reanalyze, { reanalyze, label: "Re-analyze all photos" });
  return reanalyze;
}

describe("Reanalyze", () => {
  it("says how many photos are analyzed again", async () => {
    setup({ photos: 2 });
    await fireEvent.click(screen.getByTestId("reanalyze"));

    expect(await screen.findByTestId("reanalyze-message")).toHaveTextContent(
      "Analyzing 2 photos again.",
    );
  });
});
