import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/svelte";
import { afterEach, describe, expect, it, vi } from "vitest";
import HelpDialog from "./HelpDialog.svelte";
import { GUIDES, SHORTCUTS } from "./shortcuts";

const openExternal = vi.fn<(url: string) => Promise<void>>(async () => {});
vi.mock("../api/links", () => ({
  openExternal: (url: string) => openExternal(url),
}));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

describe("SHORTCUTS", () => {
  it("lists navigation, series, loupe and compare keys", () => {
    const keys = SHORTCUTS.flatMap((g) => g.items.map((i) => i.keys.join("+")));
    for (const key of ["C", "B", "S", "J", "F", "Space", "Enter", "?"])
      expect(keys).toContain(key);
    // P, X, U and the digits are kept for Print, Reject, Undo and copies.
    for (const key of [
      "P",
      "X",
      "U",
      "0",
      "1–5",
      "1–9",
      "+",
      "=",
      "-",
      "Ctrl+Z",
    ])
      expect(keys).not.toContain(key);
    expect(SHORTCUTS.map((g) => g.title)).toEqual([
      "Moving around",
      "Series",
      "Photo (loupe)",
      "Compare",
      "Anywhere",
    ]);
  });
});

describe("HelpDialog", () => {
  it("shows every shortcut group", () => {
    render(HelpDialog, { onclose: vi.fn() });

    for (const group of SHORTCUTS)
      expect(
        screen.getByRole("heading", { name: group.title }),
      ).toBeInTheDocument();
    const series = screen.getByTestId("shortcuts-Series");
    expect(
      within(series).getByText("Make this the best photo of its series"),
    ).toBeInTheDocument();
  });

  it("opens the guides in the browser", async () => {
    render(HelpDialog, { onclose: vi.fn() });

    await fireEvent.click(screen.getByRole("link", { name: GUIDES[0]!.label }));
    expect(openExternal).toHaveBeenCalledWith(GUIDES[0]!.url);
    expect(GUIDES.every((g) => g.url.startsWith("https://"))).toBe(true);
  });

  it("closes with Escape or Close", async () => {
    const onclose = vi.fn();
    render(HelpDialog, { onclose });

    await fireEvent.keyDown(window, { key: "Escape" });
    await fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onclose).toHaveBeenCalledTimes(2);
  });
});
