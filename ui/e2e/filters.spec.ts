import { expect, test } from "@playwright/test";
import { jpeg, jpegWithGear } from "./fixtures";
import { call, importFiles } from "./helpers";

const DAY = "2003-04-05";

test("filters the timeline and keeps filters for the session", async ({
  page,
  request,
}) => {
  await importFiles(
    request,
    Object.fromEntries(
      [0, 1, 2, 3, 4].map((i) => [
        `filter/IMG_${i}.JPG`,
        { bytes: jpeg(8000 + i), time: new Date(`${DAY}T09:00:0${i}`) },
      ]),
    ),
  );
  const expected = async (query: object) =>
    (
      await call<{ total: number }>(request, "query_photos", {
        ...query,
        limit: 1,
      })
    ).total;
  const all = await expected({});
  const chip = `Remove filter ${DAY} – ${DAY}`;

  await page.goto("/");
  const count = page.getByTestId("library-count");
  await expect(count).toHaveText(`${all} in Review`);

  // A date range.
  await page.getByTestId("filter-from").fill(DAY);
  await page.getByTestId("filter-to").fill(DAY);
  await expect(count).toHaveText(`5 shown · ${all} in Review`);
  await expect(page.getByRole("button", { name: chip })).toBeVisible();

  // Filters survive a reload in the same session.
  await page.reload();
  await expect(count).toHaveText(`5 shown · ${all} in Review`);

  // Removing the chip clears it; so does Clear all.
  await page.getByRole("button", { name: chip }).click();
  await expect(count).toHaveText(`${all} in Review`);
  await page.getByTestId("filter-from").fill(DAY);
  await expect(page.getByTestId("clear-filters")).toBeVisible();
  await page.getByTestId("clear-filters").click();
  await expect(count).toHaveText(`${all} in Review`);

  // A filter nothing matches.
  await page.getByTestId("filter-from").fill("1990-01-01");
  await page.getByTestId("filter-to").fill("1990-01-02");
  await expect(page.getByTestId("no-match")).toBeVisible();
  // The empty result offers the way back.
  await page.getByTestId("no-match-clear").click();
  await expect(count).toHaveText(`${all} in Review`);
});

test("shows the filtered photos right away after scrolling down", async ({
  page,
  request,
}) => {
  // Many days, so the timeline is much taller than the window.
  const days = Array.from({ length: 40 }, (_, i) => {
    const d = new Date(Date.UTC(1999, 0, 1 + i));
    return d.toISOString().slice(0, 10);
  });
  await importFiles(
    request,
    Object.fromEntries(
      days.map((day, i) => [
        `scrolled/IMG_${i}.JPG`,
        { bytes: jpeg(9000 + i), time: new Date(`${day}T10:00:00`) },
      ]),
    ),
  );

  await page.setViewportSize({ width: 1280, height: 720 });
  await page.goto("/");
  // Newest first, so these old days are at the bottom.
  await page.getByTestId("sort").selectOption("captured_desc");
  const timeline = page.getByTestId("timeline");
  await expect(timeline.locator("button.tile").first()).toBeVisible();
  // Scroll far down, past where the filtered result will end.
  await timeline.evaluate((el) => (el.scrollTop = el.scrollHeight));
  await expect(
    page.locator("[data-testid=day-header][data-day='1999-01-01']"),
  ).toBeVisible();

  // The newest day only: the timeline gets much shorter.
  const last = days[days.length - 1]!;
  await page.getByTestId("filter-from").fill(last);
  await page.getByTestId("filter-to").fill(last);
  await expect(page.getByTestId("library-count")).toHaveText(
    /^1 shown · \d+ in Review$/,
  );
  // Without scrolling, the photo is shown.
  await expect(timeline.locator("button.tile")).toHaveCount(1);
  await expect(timeline.locator("button.tile")).toBeInViewport();
  await page.getByTestId("clear-filters").click();
});

test("never shows a previous photo's thumbnail after filtering", async ({
  page,
  request,
}) => {
  // Three photos on each of two days. The older day's photos come last;
  // filtered to that day, they move to other places in the grid.
  const [older, newer] = ["2002-06-06", "2002-06-07"];
  await importFiles(
    request,
    Object.fromEntries(
      [0, 1, 2, 3, 4, 5].map((i) => [
        `stale/IMG_${i}.JPG`,
        {
          bytes: jpeg(9500 + i),
          time: new Date(`${i < 3 ? older : newer}T08:00:0${i}`),
        },
      ]),
    ),
  );

  await page.goto("/");
  await page.getByTestId("filter-from").fill(older);
  await page.getByTestId("filter-to").fill(newer);
  const tiles = page.getByTestId("timeline").locator("button.tile");
  await expect(tiles).toHaveCount(6);
  await expect
    .poll(() =>
      tiles.evaluateAll((all) =>
        all.every((t) => t.querySelector("img")?.complete),
      ),
    )
    .toBe(true);

  // Browsers keep showing an <img>'s previous picture until a new src has
  // loaded (WebKitGTK does, until the thumbnail is created), so a tile must
  // not reuse the image of a different photo.
  await tiles.evaluateAll((all) =>
    all.forEach((t) => {
      t.querySelector("img")!.dataset.shown = t.getAttribute("data-photo-id")!;
    }),
  );
  await page.getByTestId("filter-to").fill(older);
  await expect(tiles).toHaveCount(3);
  const shown = await tiles.evaluateAll((all) =>
    all.map((t) => [
      t.getAttribute("data-photo-id"),
      t.querySelector("img")!.dataset.shown ?? null,
    ]),
  );
  for (const [id, before] of shown)
    expect(
      before === null || before === id,
      `tile ${id} showed ${before}`,
    ).toBe(true);
  await page.getByTestId("clear-filters").click();
});

test("filters by camera with one click", async ({ page, request }) => {
  const day = "2005-03-04";
  const gear = (model: string) => ({ make: "Filtercam", model });
  await importFiles(request, {
    ...Object.fromEntries(
      [0, 1, 2].map((i) => [
        `cams/one_${i}.JPG`,
        {
          bytes: jpegWithGear(13000 + i, gear("One")),
          time: new Date(`${day}T09:00:0${i}`),
        },
      ]),
    ),
    "cams/two.JPG": {
      bytes: jpegWithGear(13010, gear("Two")),
      time: new Date(`${day}T10:00:00`),
    },
  });

  await page.goto("/");
  const count = page.getByTestId("library-count");
  const cameras = page.getByTestId("filter-cameras");
  const one = cameras.getByRole("radio", { name: /^Filtercam One/ });
  await expect(one).toContainText("3");
  await one.click();
  await expect(count).toHaveText(/^3 shown · \d+ in Review$/);
  await expect(one).toHaveAttribute("aria-checked", "true");
  await expect(
    page.getByRole("button", { name: "Remove filter Filtercam One" }),
  ).toBeVisible();

  await cameras.getByRole("radio", { name: /^Filtercam Two/ }).click();
  await expect(count).toHaveText(/^1 shown · \d+ in Review$/);
  // Clicking the chosen camera again shows every camera.
  await cameras.getByRole("radio", { name: /^Filtercam Two/ }).click();
  await expect(cameras.getByRole("radio", { name: "Any" })).toHaveAttribute(
    "aria-checked",
    "true",
  );
  await expect(count).not.toHaveText(/^1 shown · \d+ in Review$/);
});
