import { expect, test } from "@playwright/test";
import { jpegWithGear, type Gear } from "./fixtures";
import { call, importFiles } from "./helpers";

const DAY = "2004-07-08";
const ALPHA = { make: "Statcam", model: "Alpha", lens: "Stat 24-70" };
const BETA = { make: "Statcam", model: "Beta", lens: "Stat 85" };
const GAMMA = { make: "Statcam", model: "Gamma" };

interface Row {
  label: string;
  photos: number;
  focal_lengths: { value: number; count: number }[];
}

test("ranks cameras and lenses by photos and lists focal lengths", async ({
  page,
  request,
}) => {
  const files: Record<string, { bytes: Buffer; time: Date }> = {};
  const add = (name: string, n: number, gear: Gear, seed: number) => {
    for (let i = 0; i < n; i++)
      files[`stats/${name}_${i}.JPG`] = {
        bytes: jpegWithGear(seed + i, gear),
        time: new Date(`${DAY}T10:${String(seed % 60).padStart(2, "0")}:00`),
      };
  };
  add("alpha35", 20, { ...ALPHA, focal: 35 }, 12000);
  add("alpha50", 5, { ...ALPHA, focal: 50 }, 12100);
  add("beta", 22, { ...BETA, focal: 85 }, 12200);
  add("gamma", 3, GAMMA, 12300);
  await importFiles(request, files);

  const stats = await call<{ cameras: Row[]; lenses: Row[] }>(
    request,
    "library_stats",
    null,
  );
  const camera = (label: string) =>
    stats.cameras.find((c) => c.label === label)!;
  const alpha = camera("Statcam Alpha");
  expect(alpha.photos).toBe(25);
  expect(alpha.focal_lengths).toEqual([
    { value: 35, count: 20 },
    { value: 50, count: 5 },
  ]);
  expect(camera("Statcam Beta").photos).toBe(22);
  expect(camera("Statcam Gamma").photos).toBe(3);

  await page.goto("/");
  await page
    .getByRole("navigation", { name: "Main" })
    .getByRole("button", { name: "Statistics" })
    .click();

  // The table follows the API's ranking: most photos first.
  const rows = page.getByTestId("camera-stats").getByTestId("gear-row");
  const labels = (await rows.locator("th").allTextContents()).filter((l) =>
    l.startsWith("Statcam"),
  );
  expect(labels).toEqual(["Statcam Alpha", "Statcam Beta", "Statcam Gamma"]);
  expect(labels).toEqual(
    stats.cameras.map((c) => c.label).filter((l) => l.startsWith("Statcam")),
  );
  await expect(
    rows.filter({ hasText: "Statcam Alpha" }).getByTestId("gear-photos"),
  ).toHaveText("25");
  await expect(
    page.getByTestId("lens-stats").getByRole("rowheader", { name: "Stat 85" }),
  ).toBeVisible();

  const focal = page
    .getByTestId("focal-lengths")
    .filter({ hasText: "Statcam Alpha" });
  await expect(focal.locator("li").first()).toContainText("35 mm");
  await expect(focal.locator("li").first()).toContainText("80%");
});

test("counts one camera once however its files spell it", async ({
  page,
  request,
}) => {
  const time = new Date("2007-01-01T10:00:00");
  await importFiles(request, {
    "spelling/a.JPG": {
      bytes: jpegWithGear(15001, {
        make: "Spellcam",
        model: "Spellcam Delta",
        focal: 28,
      }),
      time,
    },
    "spelling/b.JPG": {
      bytes: jpegWithGear(15002, {
        make: "Spellcam",
        model: "Delta",
        focal: 28,
      }),
      time,
    },
  });
  const stats = await call<{ cameras: Row[] }>(request, "library_stats", null);
  const delta = stats.cameras.filter((c) => c.label === "Spellcam Delta");
  expect(delta).toHaveLength(1);
  expect(delta[0]!.photos).toBe(2);
  expect(delta[0]!.focal_lengths).toEqual([{ value: 28, count: 2 }]);

  await page.goto("/");
  await page
    .getByRole("navigation", { name: "Main" })
    .getByRole("button", { name: "Statistics" })
    .click();
  await expect(
    page
      .getByTestId("camera-stats")
      .getByRole("rowheader", { name: "Spellcam Delta" }),
  ).toHaveCount(1);
});
