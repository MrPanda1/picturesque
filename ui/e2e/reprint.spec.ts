import {
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
} from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { jpeg } from "./fixtures";
import { call, importFiles, REVIEW } from "./helpers";

/** Output folders of their own; Staging on Print's drive. */
const OUT = join(tmpdir(), "picturesque-e2e-reprint");
const PRINT = join(OUT, "Print");
const COMPLETED = join(OUT, "Completed");
const STAGING = join(OUT, "Staging");

test.beforeEach(async ({ request }) => {
  rmSync(OUT, { recursive: true, force: true });
  for (const dir of [PRINT, COMPLETED, STAGING])
    mkdirSync(dir, { recursive: true });
  await call(request, "update_settings", {
    print_folder: PRINT,
    completed_folder: COMPLETED,
    staging_folder: STAGING,
  });
});

test.afterEach(async ({ request }) => {
  await call(request, "update_settings", {
    print_folder: null,
    completed_folder: null,
    staging_folder: null,
    confirm_copies: true,
  });
  rmSync(join(REVIEW, "reprint"), { recursive: true, force: true });
  await call(request, "scan_import_sources", {});
});

/** The toast of the tab on screen (the Review tab keeps its own, hidden). */
const toast = (page: Page) =>
  page.locator('[data-testid="routing-message"]:visible');

test("Reprint sends more copies from Completed, and U removes them", async ({
  page,
  request,
}) => {
  const bytes = jpeg(9911);
  await importFiles(request, { "reprint/again.JPG": { bytes } });
  const photos = await call<{ photos: { id: number; file_name: string }[] }>(
    request,
    "query_photos",
    { limit: 500 },
  );
  const photo = photos.photos.find((p) => p.file_name === "again.JPG")!;
  await call(request, "print_photo", { photo_id: photo.id, copies: 1 });
  expect(readdirSync(PRINT)).toEqual(["again_001.JPG"]);

  await page.goto("/");
  await page.getByRole("button", { name: "Printed" }).click();
  const row = page.getByTestId("printed-row").filter({ hasText: "again.JPG" });
  await expect(row).toHaveCount(1);
  await expect(page.getByTestId("printed-day").first()).toContainText("Today");
  await expect(row.getByRole("img")).toHaveJSProperty("complete", true);
  await row.getByTestId("reprint").click();

  const dialog = page.getByTestId("print-prompt");
  await expect(dialog).toContainText("Reprint again.JPG");
  await page.keyboard.press("ArrowUp");
  await expect(page.getByTestId("print-prompt-yes")).toContainText(
    "Reprint 2 copies",
  );
  await page.keyboard.press("Enter");

  await expect(toast(page)).toContainText(
    "Sent 2 copies of again.JPG to Print again.",
  );
  expect(readdirSync(PRINT).sort()).toEqual([
    "again_001.JPG",
    "again_002.JPG",
    "again_003.JPG",
  ]);
  expect(readFileSync(join(PRINT, "again_003.JPG"))).toEqual(bytes);
  expect(readdirSync(COMPLETED)).toEqual(["again.JPG"]);
  expect(readdirSync(STAGING)).toEqual([]);
  await expect(page.getByTestId("reprint-badge")).toHaveCount(1);
  await page.screenshot({ path: "../docs/_static/printed-tab.png" });

  await page.keyboard.press("u");

  await expect(toast(page)).toContainText(
    "Undid reprinting again.JPG; its copies were removed from Print.",
  );
  expect(readdirSync(PRINT)).toEqual(["again_001.JPG"]);
  expect(readdirSync(COMPLETED)).toEqual(["again.JPG"]);
  expect(existsSync(join(REVIEW, "reprint/again.JPG"))).toBe(false);
  await expect(page.getByTestId("reprint-badge")).toHaveCount(0);
});
