import { mkdirSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { jpeg } from "./fixtures";
import { call, importFiles, REVIEW } from "./helpers";

const OUT = join(tmpdir(), "picturesque-e2e-paper");
const PRINT = join(OUT, "Print");
const COMPLETED = join(OUT, "Completed");
const STAGING = join(OUT, "Staging");
const TIME = new Date("2032-02-02T10:00:00");

test.beforeEach(async ({ request }) => {
  rmSync(OUT, { recursive: true, force: true });
  for (const dir of [PRINT, COMPLETED, STAGING])
    mkdirSync(dir, { recursive: true });
  await call(request, "update_settings", {
    print_folder: PRINT,
    completed_folder: COMPLETED,
    staging_folder: STAGING,
    confirm_copies: true,
  });
});

test.afterEach(async ({ request }) => {
  await call(request, "update_settings", {
    print_folder: null,
    completed_folder: null,
    staging_folder: null,
  });
  await call(request, "set_paper_left", { left: 150 });
  rmSync(join(REVIEW, "paper"), { recursive: true, force: true });
  await call(request, "scan_import_sources", {});
});

test("the paper count goes down with each print, warns, and is corrected by hand", async ({
  page,
  request,
}) => {
  await call(request, "set_paper_left", { left: 3 });
  await importFiles(request, {
    "paper/p.JPG": { bytes: jpeg(9951), time: TIME },
  });
  await page.goto("/");
  await page.locator("[data-photo-id]").first().click();
  await page.keyboard.press("End");
  await expect(page.getByTestId("library-current")).toContainText("p.JPG");
  const left = page.getByTestId("action-bar").getByTestId("paper-left");
  await expect(left).toHaveText("3 prints left");

  await page.getByTestId("action-print").click();
  await page.getByTestId("print-prompt-count").fill("4");
  await expect(page.getByTestId("print-prompt-paper")).toContainText(
    "Only 3 prints left",
  );
  await page.getByTestId("print-prompt-count").fill("2");
  await expect(page.getByTestId("print-prompt-paper")).toHaveCount(0);
  await page.keyboard.press("Enter");
  await expect(left).toHaveText("1 print left");

  await page.keyboard.press("u");
  await expect(left).toHaveText("3 prints left");

  await left.click();
  await page.getByTestId("paper-new-pack").click();
  await expect(left).toHaveText("150 prints left");
  await page.screenshot({ path: test.info().outputPath("paper.png") });

  // Prints per day on Statistics.
  await page.keyboard.press("p");
  await page.keyboard.press("Enter");
  await expect(left).toHaveText("149 prints left");
  await page
    .getByRole("navigation", { name: "Main" })
    .getByRole("button", { name: "Statistics" })
    .click();
  await expect(page.getByTestId("prints-day-row").first()).toBeVisible();
  await page.screenshot({ path: test.info().outputPath("stats.png") });
});
