import { cleanup, fireEvent, render, screen } from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { Settings } from "../api";
import { ApiError } from "../api/error";
import SettingsPanel from "./SettingsPanel.svelte";

const getSettings = vi.fn();
const updateSettings = vi.fn();
vi.mock("../api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("../api")>();
  return {
    ...actual,
    getSettings: () => getSettings(),
    updateSettings: (u: unknown) => updateSettings(u),
    canPickFolders: () => false,
  };
});

const SETTINGS: Settings = {
  series: { max_gap_seconds: 10, max_distance: 16 },
  ranking: { sharpness: 0.6, exposure: 0.3, noise: 0.1 },
  import: { rescan_minutes: 5 },
  onboarding: { tour_done: true },
  open_folder: "C:\\Review",
  recent_folders: [],
  pair_view: "image",
  print_folder: "D:\\Print",
  reject_folder: null,
  completed_folder: null,
  staging_folder: null,
  copies: { default: 1, max: 99 },
  auto_advance: true,
  confirm_reject: false,
  confirm_copies: true,
  reject_rest: true,
  paper: { per_pack: 150, left: 150, used_then: 0 },
  apply_orientation: true,
  reopen_last_folder: true,
  start_maximized: true,
};

describe("SettingsPanel", () => {
  beforeEach(() => {
    getSettings.mockReset();
    updateSettings.mockReset();
    getSettings.mockResolvedValue(SETTINGS);
  });
  afterEach(() => {
    cleanup();
  });

  it("shows the four folders and changes Review through Open folder", async () => {
    const onopenfolder = vi.fn();
    render(SettingsPanel, { onopenfolder });

    // Shown once the settings are loaded.
    expect(await screen.findByText("C:\\Review")).toHaveAttribute(
      "data-testid",
      "review-folder",
    );
    expect(screen.getByTestId("print_folder")).toHaveValue("D:\\Print");
    expect(screen.getByTestId("reject_folder")).toHaveValue("");
    await fireEvent.click(screen.getByTestId("change-review-folder"));
    expect(onopenfolder).toHaveBeenCalledOnce();
  });

  it("saves changed folders and printing settings, clearing with null", async () => {
    updateSettings.mockImplementation((u: Partial<Settings>) =>
      Promise.resolve({ ...SETTINGS, ...u }),
    );
    render(SettingsPanel);
    const reject = await screen.findByTestId("reject_folder");
    await fireEvent.input(reject, { target: { value: " C:\\Reject " } });
    await fireEvent.click(screen.getByTestId("clear-print_folder"));
    await fireEvent.input(screen.getByTestId("copies-default"), {
      target: { value: "2" },
    });
    await fireEvent.click(screen.getByTestId("confirm-reject"));
    expect(screen.getByTestId("confirm-copies")).toBeChecked();
    await fireEvent.click(screen.getByTestId("confirm-copies"));

    await fireEvent.click(screen.getByTestId("save-settings"));

    expect(updateSettings).toHaveBeenCalledWith({
      print_folder: null,
      reject_folder: "C:\\Reject",
      copies: { default: 2, max: 99 },
      confirm_reject: true,
      confirm_copies: false,
    });
  });

  it("saves the display and start switches that changed", async () => {
    updateSettings.mockImplementation((u: Partial<Settings>) =>
      Promise.resolve({ ...SETTINGS, ...u }),
    );
    render(SettingsPanel);
    const orientation = await screen.findByTestId("apply_orientation");
    expect(orientation).toBeChecked();
    expect(screen.getByTestId("reopen_last_folder")).toBeChecked();
    expect(screen.getByTestId("start_maximized")).toBeChecked();
    await fireEvent.click(orientation);
    await fireEvent.click(screen.getByTestId("reopen_last_folder"));

    await fireEvent.click(screen.getByTestId("save-settings"));

    expect(updateSettings).toHaveBeenCalledWith({
      apply_orientation: false,
      reopen_last_folder: false,
    });
    expect(await screen.findByTestId("apply_orientation")).not.toBeChecked();
  });

  it("shows why the backend refused the folders", async () => {
    updateSettings.mockRejectedValue(
      new ApiError(
        "invalid_arguments",
        "The Reject folder `C:\\Review\\x` is inside the Review folder `C:\\Review`.",
      ),
    );
    render(SettingsPanel);
    const reject = await screen.findByTestId("reject_folder");
    await fireEvent.input(reject, { target: { value: "C:\\Review\\x" } });

    await fireEvent.click(screen.getByTestId("save-settings"));

    expect(await screen.findByTestId("settings-error")).toHaveTextContent(
      "is inside the Review folder",
    );
  });
});
