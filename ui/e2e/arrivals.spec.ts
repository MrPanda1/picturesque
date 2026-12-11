import { expect, test } from "@playwright/test";
import { writeFileSync, utimesSync } from "node:fs";
import { join } from "node:path";
import { jpeg } from "./fixtures";
import { call, importFiles, REVIEW } from "./helpers";

test("a photo arriving before the one in the loupe does not move it (§4.3)", async ({
  page,
  request,
}) => {
  // The newest photo of the shared folder, so End reaches it.
  await importFiles(request, {
    "arrivals/current.JPG": {
      bytes: jpeg(9711),
      time: new Date("2030-01-01T10:00:00"),
    },
  });
  await page.goto("/");
  await page.locator("[data-photo-id]").first().click();
  await page.keyboard.press("End");
  await page.keyboard.press("Enter");
  const name = page.getByTestId("loupe-file-name");
  const position = page.getByTestId("loupe-position");
  await expect(name).toHaveText("current.JPG");
  const [at, total] = (await position.innerText()).split(" / ").map(Number);

  // Taken earlier, so oldest first it sorts before the photo shown.
  const path = join(REVIEW, "arrivals/earlier.JPG");
  writeFileSync(path, jpeg(9712));
  const time = new Date("2029-01-01T10:00:00");
  utimesSync(path, time, time);
  await call(request, "scan_import_sources", {});

  await expect(position).toHaveText(`${at! + 1} / ${total! + 1}`, {
    timeout: 30_000,
  });
  await expect(name).toHaveText("current.JPG");
  await expect(page.getByTestId("loupe-image")).toHaveAttribute(
    "alt",
    "current.JPG",
  );
  // Closing the loupe leaves the same photo selected.
  await page.keyboard.press("Escape");
  await expect(page.getByTestId("library-current")).toContainText(
    "current.JPG",
  );
});
