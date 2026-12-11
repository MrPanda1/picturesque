import { join } from "node:path";
import { expect, test } from "@playwright/test";
import { folder, jpeg } from "./fixtures";
import { REVIEW, call } from "./helpers";

// Leave the shared backend on the review folder for the other tests.
test.afterEach(async ({ request }) => {
  await call(request, "open_folder", { path: REVIEW });
});

test("reviews a folder in place and switches back", async ({
  page,
  request,
}) => {
  await call(request, "update_settings", { onboarding: { tour_done: true } });
  const shoot = folder({
    "shoot/a.JPG": jpeg(9301),
    "shoot/b.JPG": jpeg(9302),
  });
  const dir = join(shoot, "shoot");

  await page.goto("/");
  const switcher = page.getByTestId("session-switcher");
  await switcher.click();
  // A browser has no folder dialog: the path is typed.
  await page.getByTestId("open-folder").click();
  await page.getByTestId("open-folder-path").fill(dir);
  await page.getByTestId("open-folder-go").click();

  await expect(switcher).toContainText("shoot");
  await expect(page.locator("[data-photo-id]")).toHaveCount(2, {
    timeout: 30_000,
  });
  // Nothing was copied: the photos are catalogued where they are, and the
  // folder is the only source.
  const settings = await call<{ open_folder: string }>(
    request,
    "get_settings",
    null,
  );
  expect(settings.open_folder).toBe(dir);
  const sources = await call<{ path: string }[]>(
    request,
    "list_import_sources",
    null,
  );
  expect(sources.map((s) => s.path)).toEqual([dir]);

  // The folder is in the recent list once another one is open.
  await call(request, "open_folder", { path: REVIEW });
  await page.reload();
  await switcher.click();
  await expect(page.getByTestId("recent-folder").first()).toContainText(
    "shoot",
  );
});
