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

/** Output folders outside the shared review folder; Staging on Print's
 * drive, as the station requires. */
const OUT = join(tmpdir(), "picturesque-e2e-print");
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
    // The keys print at once; the copies question has its own tests.
    confirm_copies: false,
  });
});

// The photos are the newest of the shared folder, so End reaches them;
// they are removed again so End in other specs is unaffected.
const TIME = new Date("2031-01-02T10:00:00");

test.afterEach(async ({ request }) => {
  await call(request, "update_settings", {
    print_folder: null,
    completed_folder: null,
    staging_folder: null,
    confirm_copies: true,
  });
  rmSync(join(REVIEW, "print"), { recursive: true, force: true });
  await call(request, "scan_import_sources", {});
});

function tile(page: Page, name: string) {
  return page.locator("[data-photo-id]", { has: page.getByAltText(name) });
}

async function showLast(page: Page, name: string) {
  await page.goto("/");
  await page.locator("[data-photo-id]").first().click();
  await page.keyboard.press("End");
  await expect(page.getByTestId("library-current")).toContainText(name);
}

test("P with 1 copy sends one JPEG to Print and the photo to Completed", async ({
  page,
  request,
}) => {
  const bytes = jpeg(9901);
  await importFiles(request, { "print/one.JPG": { bytes, time: TIME } });
  await showLast(page, "one.JPG");
  await expect(page.getByTestId("copy-count")).toHaveText("1");

  await page.keyboard.press("p");

  await expect(page.getByTestId("routing-message")).toContainText(
    "Sent 1 copy of one.JPG to Print.",
  );
  await expect(tile(page, "one.JPG")).toHaveCount(0);
  expect(readdirSync(PRINT)).toEqual(["one_001.JPG"]);
  expect(readFileSync(join(PRINT, "one_001.JPG"))).toEqual(bytes);
  expect(readdirSync(COMPLETED)).toEqual(["one.JPG"]);
  expect(readdirSync(STAGING)).toEqual([]);
  expect(existsSync(join(REVIEW, "print/one.JPG"))).toBe(false);
});

test("the copy keys set the count, and U undoes a print", async ({
  page,
  request,
}) => {
  await importFiles(request, {
    "print/three.JPG": { bytes: jpeg(9902), time: TIME },
  });
  await showLast(page, "three.JPG");
  const count = page.getByTestId("copy-count");
  await page.keyboard.press("5");
  await expect(count).toHaveText("5");
  await page.keyboard.press("-");
  await page.keyboard.press("-");
  await page.keyboard.press("-");
  await expect(count).toHaveText("2");
  await page.keyboard.press("=");
  await expect(count).toHaveText("3");

  await page.keyboard.press("p");

  await expect(page.getByTestId("routing-message")).toContainText(
    "Sent 3 copies of three.JPG to Print.",
  );
  expect(readdirSync(PRINT).sort()).toEqual([
    "three_001.JPG",
    "three_002.JPG",
    "three_003.JPG",
  ]);
  expect(readdirSync(COMPLETED)).toEqual(["three.JPG"]);

  await page.keyboard.press("u");

  await expect(page.getByTestId("routing-message")).toContainText(
    "Undid printing three.JPG; it is back in Review.",
  );
  await expect(tile(page, "three.JPG")).toHaveCount(1);
  expect(readdirSync(PRINT)).toEqual([]);
  expect(readdirSync(COMPLETED)).toEqual([]);
  expect(existsSync(join(REVIEW, "print/three.JPG"))).toBe(true);
  // The count stays as the operator set it.
  await expect(count).toHaveText("3");
});

test("the Print button asks how many copies, and Enter prints them", async ({
  page,
  request,
}) => {
  await call(request, "update_settings", { confirm_copies: true });
  await importFiles(request, {
    "print/asked.JPG": { bytes: jpeg(9903), time: TIME },
  });
  await showLast(page, "asked.JPG");
  await page.getByTestId("copies-more").click();
  const print = page.getByTestId("action-print");
  await expect(print).toContainText("Print 2 copies");
  await page.screenshot({ path: "test-results/action-bar.png" });

  await print.click();

  const dialog = page.getByTestId("print-prompt");
  await expect(dialog).toContainText("Print asked.JPG");
  const field = page.getByTestId("print-prompt-count");
  await expect(field).toBeFocused();
  await expect(field).toHaveValue("2");
  // Typing replaces the count; the arrows change it.
  await page.keyboard.type("4");
  await page.keyboard.press("ArrowDown");
  await expect(field).toHaveValue("3");
  // The shortcuts behind wait while it is open: X is typed, not Reject.
  await page.keyboard.press("x");
  await expect(field).toHaveValue("3x");
  await expect(page.getByTestId("print-prompt-hint")).toContainText(
    "Type a number",
  );
  await page.keyboard.press("Backspace");
  await expect(field).toHaveValue("3");
  await page.screenshot({ path: "test-results/print-dialog.png" });
  await page.keyboard.press("Enter");

  await expect(dialog).toHaveCount(0);
  await expect(page.getByTestId("routing-message")).toContainText(
    "Sent 3 copies of asked.JPG to Print.",
  );
  expect(readdirSync(PRINT).sort()).toEqual([
    "asked_001.JPG",
    "asked_002.JPG",
    "asked_003.JPG",
  ]);
  // The count chosen was for this print only.
  await expect(page.getByTestId("copy-count")).toHaveText("2");
});

test("Esc closes the copies question without printing", async ({
  page,
  request,
}) => {
  await call(request, "update_settings", { confirm_copies: true });
  await importFiles(request, {
    "print/kept.JPG": { bytes: jpeg(9904), time: TIME },
  });
  await showLast(page, "kept.JPG");
  await page.keyboard.press("p");
  await expect(page.getByTestId("print-prompt")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("print-prompt")).toHaveCount(0);
  await expect(tile(page, "kept.JPG")).toHaveCount(1);
  expect(readdirSync(PRINT)).toEqual([]);
});
