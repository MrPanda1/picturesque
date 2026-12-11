import { expect, test } from "@playwright/test";
import { call, LIBRARY } from "./helpers";

test("sets up the library folder in the wizard", async ({ page, request }) => {
  await page.goto("/");
  // First launch opens the wizard by itself; other tests may have set a
  // library folder already, so open it from Settings if needed.
  const wizard = page.getByTestId("setup-wizard");
  if (!(await wizard.isVisible())) {
    await page
      .getByRole("navigation", { name: "Main" })
      .getByRole("button", { name: "Settings" })
      .click();
    await page.getByTestId("open-setup").click();
  }

  await page.getByTestId("setup-library-root").fill(LIBRARY);
  await page.getByTestId("setup-next").click();
  await expect(wizard).toBeHidden();

  const settings = await call<{ library_root: string }>(
    request,
    "get_settings",
    null,
  );
  expect(settings.library_root).toBe(LIBRARY);
});
