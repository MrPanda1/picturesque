import { existsSync, mkdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { jpeg } from "./fixtures";
import { call, importFiles, REVIEW } from "./helpers";

/** Outside the shared review folder, as the station requires. */
const REJECT = join(tmpdir(), "picturesque-e2e-reject");

test.beforeEach(async ({ request }) => {
  rmSync(REJECT, { recursive: true, force: true });
  mkdirSync(REJECT, { recursive: true });
  await call(request, "update_settings", { reject_folder: REJECT });
});

// The photos are the newest of the shared folder, so End reaches them;
// they are removed again so End in other specs is unaffected.
const TIME = new Date("2031-01-01T10:00:00");

test.afterEach(async ({ request }) => {
  await call(request, "update_settings", { reject_folder: null });
  rmSync(join(REVIEW, "reject"), { recursive: true, force: true });
  await call(request, "scan_import_sources", {});
});

function tile(page: Page, name: string) {
  return page.locator("[data-photo-id]", { has: page.getByAltText(name) });
}

test("X moves the photo to the Reject folder and U brings it back", async ({
  page,
  request,
}) => {
  await importFiles(request, {
    "reject/keep-out.JPG": { bytes: jpeg(9801), time: TIME },
  });
  const original = join(REVIEW, "reject/keep-out.JPG");
  await page.goto("/");
  await page.locator("[data-photo-id]").first().click();
  await page.keyboard.press("End");
  await expect(page.getByTestId("library-current")).toContainText(
    "keep-out.JPG",
  );
  await page.keyboard.press("x");

  await expect(tile(page, "keep-out.JPG")).toHaveCount(0);
  expect(existsSync(join(REJECT, "keep-out.JPG"))).toBe(true);
  expect(existsSync(original)).toBe(false);

  await page.keyboard.press("u");
  await expect(page.getByTestId("routing-message")).toContainText(
    "keep-out.JPG is back in Review.",
  );
  await expect(tile(page, "keep-out.JPG")).toHaveCount(1);
  expect(existsSync(original)).toBe(true);
  expect(existsSync(join(REJECT, "keep-out.JPG"))).toBe(false);
  await expect(page.getByTestId("library-current")).toContainText(
    "keep-out.JPG",
  );
});

test("a name taken in the Reject folder gets a new one", async ({
  page,
  request,
}) => {
  writeFileSync(join(REJECT, "twin.JPG"), "already rejected");
  await importFiles(request, {
    "reject/twin.JPG": { bytes: jpeg(9802), time: TIME },
  });
  await page.goto("/");
  await page.locator("[data-photo-id]").first().click();
  await page.keyboard.press("End");
  await expect(page.getByTestId("library-current")).toContainText("twin.JPG");
  await page.keyboard.press("x");

  await expect(tile(page, "twin.JPG")).toHaveCount(0);
  expect(existsSync(join(REJECT, "twin (2).JPG"))).toBe(true);

  // Undo puts the photo back under its own name in Review.
  await page.keyboard.press("u");
  await expect(tile(page, "twin.JPG")).toHaveCount(1);
  expect(existsSync(join(REVIEW, "reject/twin.JPG"))).toBe(true);
  expect(existsSync(join(REJECT, "twin.JPG"))).toBe(true);
});

test("the Reject and Undo buttons do what X and U do", async ({
  page,
  request,
}) => {
  await importFiles(request, {
    "reject/by-button.JPG": { bytes: jpeg(9803), time: TIME },
  });
  const original = join(REVIEW, "reject/by-button.JPG");
  await page.goto("/");
  await page.locator("[data-photo-id]").first().click();
  await page.keyboard.press("End");
  await expect(page.getByTestId("library-current")).toContainText(
    "by-button.JPG",
  );
  await page.getByTestId("action-reject").click();

  await expect(tile(page, "by-button.JPG")).toHaveCount(0);
  expect(existsSync(join(REJECT, "by-button.JPG"))).toBe(true);

  await page.getByTestId("action-undo").click();
  await expect(page.getByTestId("routing-message")).toContainText(
    "by-button.JPG is back in Review.",
  );
  await expect(tile(page, "by-button.JPG")).toHaveCount(1);
  expect(existsSync(original)).toBe(true);
});
