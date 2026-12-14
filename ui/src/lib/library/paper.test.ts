import { afterEach, describe, expect, it, vi } from "vitest";
import { cleanup, render, screen, fireEvent } from "@testing-library/svelte";
import { Paper, type PaperApi } from "./paper.svelte";
import PaperButton from "./PaperButton.svelte";

function api(left: number): PaperApi & {
  setPaperLeft: ReturnType<typeof vi.fn>;
} {
  return {
    paperStatus: vi.fn(async () => ({ left, per_pack: 150 })),
    setPaperLeft: vi.fn(async (n: number) => ({ left: n, per_pack: 150 })),
  };
}

afterEach(cleanup);

describe("Paper", () => {
  it("is ok, low at 10 or fewer, out at 0 or below", async () => {
    for (const [left, level] of [
      [150, "ok"],
      [11, "ok"],
      [10, "low"],
      [1, "low"],
      [0, "out"],
      [-3, "out"],
    ] as const) {
      const paper = new Paper(api(left));
      await paper.load();
      expect(paper.level, `${left}`).toBe(level);
    }
  });

  it("says when copies would run past the pack", async () => {
    const paper = new Paper(api(3));
    expect(paper.runsOut(99)).toBe(false);
    await paper.load();
    expect(paper.runsOut(3)).toBe(false);
    expect(paper.runsOut(4)).toBe(true);
  });
});

describe("PaperButton", () => {
  it("shows prints left and corrects them, or starts a new pack", async () => {
    const backend = api(87);
    const paper = new Paper(backend);
    await paper.load();
    render(PaperButton, { paper });
    const button = screen.getByTestId("paper-left");
    expect(button).toHaveTextContent("87 prints left");

    await fireEvent.click(button);
    const field = screen.getByTestId("paper-count");
    expect(field).toHaveValue("87");
    await fireEvent.input(field, { target: { value: "12x" } });
    expect(screen.getByTestId("paper-save")).toBeDisabled();
    await fireEvent.input(field, { target: { value: "40" } });
    await fireEvent.keyDown(field, { key: "Enter" });
    expect(backend.setPaperLeft).toHaveBeenLastCalledWith(40);
    await vi.waitFor(() =>
      expect(screen.queryByTestId("paper-editor")).toBeNull(),
    );
    expect(button).toHaveTextContent("40 prints left");

    await fireEvent.click(button);
    await fireEvent.click(screen.getByTestId("paper-new-pack"));
    expect(backend.setPaperLeft).toHaveBeenLastCalledWith(150);
  });

  it("says out of paper at zero", async () => {
    const paper = new Paper(api(0));
    await paper.load();
    render(PaperButton, { paper });
    expect(screen.getByTestId("paper-left")).toHaveTextContent("Out of paper");
  });
});
