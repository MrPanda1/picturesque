import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Settings } from "../api";
import SetupWizard from "./SetupWizard.svelte";

const SETTINGS: Settings = {
  library_root: null,
  series: { max_gap_seconds: 10, max_distance: 16 },
  ranking: { sharpness: 0.6, exposure: 0.3, noise: 0.1 },
  import: { rescan_minutes: 5 },
  auto_pick: { enabled: true, min_quality: 0.5 },
  onboarding: { tour_done: false },
  open_folder: null,
  recent_folders: [],
  pair_view: "image",
};

const getSettings = vi.fn<() => Promise<Settings>>();
const updateSettings = vi.fn<(u: Partial<Settings>) => Promise<Settings>>();

vi.mock("../api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../api")>();
  return {
    ...actual,
    getSettings: () => getSettings(),
    updateSettings: (u: Partial<Settings>) => updateSettings(u),
    onAppEvent: () => () => {},
    canPickFolders: () => false,
  };
});

beforeEach(() => {
  getSettings.mockResolvedValue(SETTINGS);
  updateSettings.mockImplementation(async (u) => ({ ...SETTINGS, ...u }));
});

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
});

const done = () => fireEvent.click(screen.getByTestId("setup-next"));

describe("SetupWizard", () => {
  it("sets the library folder and closes", async () => {
    const onclose = vi.fn();
    render(SetupWizard, { onclose });

    const root = await screen.findByTestId("setup-library-root");
    // Photos are only read.
    expect(screen.getByTestId("setup-copy-only")).toHaveTextContent(
      "Importing never moves, renames, edits or deletes your photos",
    );
    await fireEvent.input(root, { target: { value: " /photos/library " } });
    await done();

    expect(updateSettings).toHaveBeenCalledWith({
      library_root: "/photos/library",
    });
    await vi.waitFor(() => expect(onclose).toHaveBeenCalledOnce());
  });

  it("stays open and shows why when saving fails", async () => {
    updateSettings.mockRejectedValue(new Error("folder is not writable"));
    const onclose = vi.fn();
    render(SetupWizard, { onclose });

    const root = await screen.findByTestId("setup-library-root");
    await fireEvent.input(root, { target: { value: "/read-only" } });
    await done();

    expect(await screen.findByRole("alert")).toHaveTextContent(
      "folder is not writable",
    );
    expect(onclose).not.toHaveBeenCalled();
  });

  it("needs a library folder", async () => {
    render(SetupWizard, { onclose: vi.fn() });

    await screen.findByTestId("setup-library-root");
    expect(screen.getByTestId("setup-next")).toBeDisabled();
  });

  it("starts from the settings already saved", async () => {
    getSettings.mockResolvedValue({ ...SETTINGS, library_root: "/lib" });
    const onclose = vi.fn();
    render(SetupWizard, { onclose });

    expect(await screen.findByDisplayValue("/lib")).toBeInTheDocument();
    await done();
    // Nothing changed: nothing to save.
    expect(updateSettings).not.toHaveBeenCalled();
    await vi.waitFor(() => expect(onclose).toHaveBeenCalledOnce());
  });

  it("closes with Close or Escape", async () => {
    const onclose = vi.fn();
    render(SetupWizard, { onclose });
    await screen.findByTestId("setup-library-root");

    await fireEvent.keyDown(window, { key: "Escape" });
    await vi.waitFor(() => expect(onclose).toHaveBeenCalledOnce());
    await fireEvent.click(screen.getByRole("button", { name: "Close" }));
    expect(onclose).toHaveBeenCalledTimes(2);
  });
});
