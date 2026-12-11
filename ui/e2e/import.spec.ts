import { expect, test } from "@playwright/test";

test("explains problems from the backend", async ({ page }) => {
  await page.goto("/");
  const nav = page.getByRole("navigation");

  await nav.getByRole("button", { name: "Settings" }).click();
  await page.getByTestId("library-root").fill("/definitely/not/here");
  await page.getByTestId("save-settings").click();
  // Either the folder is missing, or (once photos exist) switching
  // libraries is refused; both are explained.
  await expect(page.getByTestId("settings-error")).toContainText(
    /does not exist|not supported yet/,
  );
});
