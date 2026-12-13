import { mkdirSync, rmSync, utimesSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { jpeg } from "./fixtures";
import { call, importFiles, REVIEW } from "./helpers";

/** Outside the shared review folder, as the station requires. */
const REJECT = join(tmpdir(), "picturesque-e2e-reject-arrival");
// The newest photos of the shared folder, so End reaches them.
const TIME = new Date("2032-01-01T10:00:00");

test.afterEach(async ({ request }) => {
  await call(request, "update_settings", { reject_folder: null });
  rmSync(join(REVIEW, "arrival"), { recursive: true, force: true });
  await call(request, "scan_import_sources", {});
});

// Station testing, note 3: the grid showed a rejected photo's thumbnail
// for the photo that arrived next, which had been given the same id.
test("a photo arriving after a reject shows its own thumbnail", async ({
  page,
  request,
}) => {
  rmSync(REJECT, { recursive: true, force: true });
  mkdirSync(REJECT, { recursive: true });
  await call(request, "update_settings", { reject_folder: REJECT });
  await importFiles(request, {
    "arrival/first.JPG": { bytes: jpeg(9901), time: TIME },
  });
  await page.goto("/");
  const first = page.getByAltText("first.JPG");
  await expect(first).toBeVisible();
  const rejectedSrc = await first.getAttribute("src");
  expect(rejectedSrc).toMatch(/\?v=[0-9a-f]{12}$/);
  await first.click();
  await page.keyboard.press("x");
  await expect(first).toHaveCount(0);

  const path = join(REVIEW, "arrival/second.JPG");
  writeFileSync(path, jpeg(9902));
  utimesSync(path, TIME, TIME);
  await call(request, "scan_import_sources", {});

  const second = page.getByAltText("second.JPG");
  await expect(second).toBeVisible({ timeout: 30_000 });
  const src = await second.getAttribute("src");
  expect(src).not.toBe(rejectedSrc);
  // Neither the id nor the contents are the rejected photo's.
  const [path1, v1] = rejectedSrc!.split("?v=");
  const [path2, v2] = src!.split("?v=");
  expect(path2).not.toBe(path1);
  expect(v2).not.toBe(v1);
  // The image the web view shows is really loaded.
  await expect
    .poll(() => second.evaluate((img: HTMLImageElement) => img.naturalWidth))
    .toBeGreaterThan(0);
});
