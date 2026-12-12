import { mkdirSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { REVIEW, call } from "./helpers";

/** Output folders next to, not inside, the shared review folder. */
const OUT = join(tmpdir(), "picturesque-e2e-station");
const PRINT = join(OUT, "Print");
const REJECT = join(OUT, "Reject");
const COMPLETED = join(OUT, "Completed");
const STAGING = join(OUT, "Staging");

// Leave the shared backend with no output folders, on the review folder.
test.afterEach(async ({ request }) => {
  await call(request, "update_settings", {
    print_folder: null,
    reject_folder: null,
    completed_folder: null,
    staging_folder: null,
  });
  await call(request, "open_folder", { path: REVIEW });
});

test("sets the station's folders and refuses overlapping ones", async ({
  page,
  request,
}) => {
  for (const dir of [PRINT, REJECT, COMPLETED, STAGING])
    mkdirSync(dir, { recursive: true });
  await call(request, "update_settings", { onboarding: { tour_done: true } });
  await call(request, "open_folder", { path: REVIEW });

  await page.goto("/");
  await expect(page.getByTestId("outputs-missing")).toBeVisible();
  await page
    .getByRole("navigation", { name: "Main" })
    .getByRole("button", { name: "Settings" })
    .click();
  await expect(page.getByTestId("review-folder")).toHaveText(REVIEW);

  // A Reject folder inside Review is refused, with what to do.
  await page.getByTestId("print_folder").fill(PRINT);
  await page.getByTestId("reject_folder").fill(join(REVIEW, "Reject"));
  await page.getByTestId("completed_folder").fill(COMPLETED);
  await page.getByTestId("staging_folder").fill(STAGING);
  mkdirSync(join(REVIEW, "Reject"), { recursive: true });
  await page.getByTestId("save-settings").click();
  await expect(page.getByTestId("settings-error")).toContainText(
    "is inside the Review folder",
  );

  await page.getByTestId("reject_folder").fill(REJECT);
  await page.getByTestId("save-settings").click();
  await expect(page.getByTestId("save-settings")).toBeDisabled();
  await expect(page.getByTestId("settings-error")).toHaveCount(0);
  const settings = await call<Record<string, unknown>>(
    request,
    "get_settings",
    null,
  );
  expect(settings).toMatchObject({
    print_folder: PRINT,
    reject_folder: REJECT,
    completed_folder: COMPLETED,
    staging_folder: STAGING,
  });

  // With all four set, the Review screen has no notice.
  await page
    .getByRole("navigation", { name: "Main" })
    .getByRole("button", { name: "Review" })
    .click();
  await expect(page.getByTestId("outputs-missing")).toHaveCount(0);

  // Opening an output folder as the Review folder is refused.
  const response = await request.post("/api/commands/open_folder", {
    data: { path: OUT },
  });
  expect(response.ok()).toBe(false);
  expect(await response.text()).toContain("is inside the Review folder");
});
