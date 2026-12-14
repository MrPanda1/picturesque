import { mkdirSync, readdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test, type Page } from "@playwright/test";
import { call, importFiles, REVIEW } from "./helpers";

/** Near-identical gradients with different bytes, so they form a series. */
async function similar(page: Page, hue: number): Promise<Buffer> {
  const data = await page.evaluate((hue) => {
    const canvas = document.createElement("canvas");
    canvas.width = 3000;
    canvas.height = 2000;
    const ctx = canvas.getContext("2d")!;
    const g = ctx.createLinearGradient(0, 0, 3000, 2000);
    g.addColorStop(0, `hsl(${hue} 60% 30%)`);
    g.addColorStop(1, `hsl(${hue + 40} 60% 70%)`);
    ctx.fillStyle = g;
    ctx.fillRect(0, 0, 3000, 2000);
    ctx.fillStyle = "#fff";
    for (let x = 0; x < 3000; x += 150)
      for (let y = 0; y < 2000; y += 150) ctx.fillRect(x, y, 40, 40);
    return canvas.toDataURL("image/jpeg", 0.8).split(",")[1]!;
  }, hue);
  return Buffer.from(data, "base64");
}

const OUT = join(tmpdir(), "picturesque-e2e-burst");
const PRINT = join(OUT, "Print");
const COMPLETED = join(OUT, "Completed");
const STAGING = join(OUT, "Staging");
const REJECT = join(OUT, "Reject");
const DAY = "2004-04-04";

test.beforeEach(async ({ request }) => {
  rmSync(OUT, { recursive: true, force: true });
  for (const dir of [PRINT, COMPLETED, STAGING, REJECT])
    mkdirSync(dir, { recursive: true });
  await call(request, "update_settings", {
    print_folder: PRINT,
    completed_folder: COMPLETED,
    staging_folder: STAGING,
    reject_folder: REJECT,
    confirm_copies: true,
    reject_rest: true,
  });
});

test.afterEach(async ({ request }) => {
  await call(request, "update_settings", {
    print_folder: null,
    completed_folder: null,
    staging_folder: null,
    reject_folder: null,
  });
  rmSync(join(REVIEW, "burst"), { recursive: true, force: true });
  await call(request, "scan_import_sources", {});
});

test("printing from the loupe rejects the rest of the burst, and U brings it all back", async ({
  page,
  request,
}) => {
  const at = (s: number) => new Date(`${DAY}T08:00:0${s}`);
  await page.goto("/");
  await importFiles(request, {
    "burst/a.JPG": { bytes: await similar(page, 300), time: at(0) },
    "burst/b.JPG": { bytes: await similar(page, 301), time: at(1) },
    "burst/c.JPG": { bytes: await similar(page, 302), time: at(2) },
  });
  await expect
    .poll(
      async () =>
        (
          await call<{ photos: { series_size: number }[] }>(
            request,
            "query_photos",
            { from: DAY, to: DAY },
          )
        ).photos.map((p) => p.series_size),
      { timeout: 60_000 },
    )
    .toEqual([3, 3, 3]);

  await page.reload();
  await page.getByTestId("filter-from").fill(DAY);
  await page.getByTestId("filter-to").fill(DAY);
  const timeline = page.getByTestId("timeline");
  await expect(timeline.locator("button.tile")).toHaveCount(3);
  await timeline.locator("button.tile").first().dblclick();
  await expect(page.getByTestId("series-ribbon-best")).toHaveCount(1);

  await page.getByTestId("action-print").click();
  const box = page.getByTestId("print-prompt-reject-rest");
  await expect(box).toBeChecked();
  await page.screenshot({
    path: test.info().outputPath("print-burst-dialog.png"),
  });
  await page.keyboard.press("Enter");

  await expect(page.getByTestId("routing-message")).toContainText(
    "Rejected 2 other photos of its series.",
  );
  expect(readdirSync(PRINT)).toHaveLength(1);
  expect(readdirSync(COMPLETED)).toHaveLength(1);
  expect(readdirSync(REJECT)).toHaveLength(2);
  expect(readdirSync(join(REVIEW, "burst"))).toEqual([]);

  await page.keyboard.press("u");

  await expect(page.getByTestId("routing-message")).toContainText(
    "with 2 other photos of its series.",
  );
  expect(readdirSync(join(REVIEW, "burst")).sort()).toEqual([
    "a.JPG",
    "b.JPG",
    "c.JPG",
  ]);
  expect(readdirSync(PRINT)).toEqual([]);
  expect(readdirSync(REJECT)).toEqual([]);
  expect(readdirSync(COMPLETED)).toEqual([]);
});
