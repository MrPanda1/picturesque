import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from "@testing-library/svelte";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import App from "./App.svelte";

const appInfo = vi.fn();
const pipelineStatus = vi.fn();
vi.mock("./lib/api", async (importOriginal) => {
  const actual = await importOriginal<typeof import("./lib/api")>();
  return {
    ...actual,
    appInfo: () => appInfo(),
    getSettings: () =>
      Promise.resolve({
        series: { max_gap_seconds: 10, max_distance: 16 },
        ranking: { sharpness: 0.6, exposure: 0.3, noise: 0.1 },
        import: { rescan_minutes: 5 },
        onboarding: { tour_done: false },
        open_folder: null,
        recent_folders: [],
        pair_view: "image",
        print_folder: null,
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
      }),
    onAppEvent: () => () => {},
    photoFacets: () =>
      Promise.resolve({
        total: 0,
        first_day: null,
        last_day: null,
        days: [],
        cameras: [],
        lenses: [],
      }),
    queryPhotos: () =>
      Promise.resolve({ photos: [], next_cursor: null, total: 0 }),
    canPickFolders: () => false,
    pipelineStatus: () => pipelineStatus(),
    listImportSources: () => Promise.resolve([]),
    pipelineJobs: () => Promise.resolve([]),
    pipelineLog: () => Promise.resolve([]),
    paperStatus: () => Promise.resolve({ left: 150, per_pack: 150 }),
  };
});

const idle = {
  queued: 0,
  imported: 0,
  duplicates: 0,
  failed: 0,
  active: null,
  scanning: false,
  paused: null,
};

describe("App", () => {
  // Hooks use block bodies: a function returned from beforeEach runs as teardown.
  beforeEach(() => {
    appInfo.mockReset();
    pipelineStatus.mockReset();
    pipelineStatus.mockResolvedValue(idle);
  });
  afterEach(() => {
    cleanup();
  });

  it("shows the backend name and version", async () => {
    appInfo.mockResolvedValue({ name: "LionsLens", version: "0.1.0" });

    render(App);

    expect(await screen.findByTestId("app-version")).toHaveTextContent(
      "v0.1.0",
    );
    expect(
      await screen.findByRole("button", { name: "Review" }),
    ).toBeInTheDocument();
  });

  it("says on the review screen why new photos stopped coming", async () => {
    appInfo.mockResolvedValue({ name: "LionsLens", version: "0.1.0" });
    const reason =
      "the Review folder /media/card cannot be read (it does not exist); reconnect its drive or check its permissions. Photos already shown stay";
    pipelineStatus.mockResolvedValue({ ...idle, paused: reason });

    render(App);

    expect(await screen.findByTestId("import-paused")).toHaveTextContent(
      `Importing paused: ${reason}.`,
    );
  });

  it("asks for a folder when none is open", async () => {
    appInfo.mockResolvedValue({ name: "LionsLens", version: "0.1.0" });

    render(App);

    // Nothing can be printed or rejected until the output folders are set.
    expect(await screen.findByTestId("outputs-missing")).toHaveTextContent(
      "Set the Print, Reject, Completed and Staging folders in Settings",
    );
    const empty = await screen.findByTestId("library-empty");
    expect(empty).toHaveTextContent("No folder open");
    // Without a folder dialog (a browser), the folder menu asks for a path.
    await fireEvent.click(
      within(empty).getByRole("button", { name: "Open folder…" }),
    );
    expect(await screen.findByTestId("open-folder-path")).toBeInTheDocument();

    await fireEvent.click(screen.getByRole("button", { name: "Activity" }));
    expect(await screen.findByTestId("no-folder-hint")).toBeInTheDocument();
  });

  it("shows import progress in the header and opens the activity", async () => {
    appInfo.mockResolvedValue({ name: "LionsLens", version: "0.1.0" });
    pipelineStatus.mockResolvedValue({
      ...idle,
      queued: 12,
      failed: 2,
      active: { job_id: 3, file_name: "IMG_0003.CR3", stage: "copying" },
    });

    render(App);

    const ring = await screen.findByTestId("activity-ring");
    expect(ring).toHaveTextContent("Importing · 12 left");
    expect(ring).toHaveTextContent("2 failed");
    // The empty library says photos are on their way.
    expect(await screen.findByText("Importing…")).toBeInTheDocument();

    ring.click();
    const details = await screen.findByTestId("activity-popover");
    expect(details).toHaveTextContent("copying IMG_0003.CR3");
    screen.getByRole("button", { name: "Open Activity" }).click();
    expect(
      await screen.findByRole("heading", { name: "Folder" }),
    ).toBeVisible();
    expect(screen.getByRole("button", { name: "Activity" })).toHaveAttribute(
      "aria-current",
      "page",
    );
  });

  it("opens Help with ? or the header button", async () => {
    appInfo.mockResolvedValue({ name: "LionsLens", version: "0.1.0" });

    render(App);

    const button = await screen.findByTestId("open-help");
    await fireEvent.keyDown(window, { key: "?" });
    expect(await screen.findByTestId("help-dialog")).toBeInTheDocument();
    await fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByTestId("help-dialog")).toBeNull();

    await fireEvent.click(button);
    expect(await screen.findByTestId("help-dialog")).toBeInTheDocument();
  });

  it("shows an error when the backend is unavailable", async () => {
    appInfo.mockRejectedValue(new Error("no backend"));

    render(App);

    expect(await screen.findByRole("alert")).toHaveTextContent("no backend");
  });
});
