import { expect, test, type Page } from "@playwright/test";

import type { UpdateStatus } from "../src/lib/bindings.ts";
import { emitFromBackend, mockBackend, problemsOf, UPDATE_FAILS } from "./backend.ts";

const TODAY = "2026-12-15";

const newer: UpdateStatus = { current: "0.1.0", available: "0.2.0", checked: true, error: null };
const upToDate: UpdateStatus = { current: "0.1.0", available: null, checked: true, error: null };

async function open(page: Page, update: UpdateStatus | null) {
  await mockBackend(page, { today: TODAY, days: [], update });
  await page.goto("/");
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();
}

function notice(page: Page) {
  return page.getByRole("navigation", { name: "Main" }).getByRole("status");
}

async function openSettings(page: Page) {
  await page.getByRole("button", { name: "Settings" }).click();
  return page.getByRole("dialog");
}

/** Settings, on its Updates tab. */
async function openUpdates(page: Page) {
  const settings = await openSettings(page);
  await settings.getByRole("tab", { name: "Updates" }).click();
  return settings;
}

test("a new version is offered at the foot of the sidebar, and a failed update says why", async ({
  page,
}) => {
  const problems = problemsOf(page);
  await open(page, newer);
  await expect(notice(page)).toContainText("Bydyk 0.2.0 is available. You have 0.1.0.");

  await notice(page).getByRole("button", { name: "Update and restart" }).click();
  await expect(notice(page)).toContainText(UPDATE_FAILS);
  await expect(notice(page).getByRole("button", { name: "Update and restart" })).toBeEnabled();
  expect(problems).toEqual([]);
});

test("Settings tells the version, finds none newer and lets automatic checks be turned off", async ({
  page,
}) => {
  const problems = problemsOf(page);
  await open(page, upToDate);
  await expect(notice(page)).toHaveCount(0);

  const settings = await openUpdates(page);
  await expect(settings).toContainText("This is Bydyk 0.1.0. It is up to date.");
  await settings.getByRole("button", { name: "Check now" }).click();
  await expect(settings).toContainText("It is up to date.");
  await expect(settings.getByRole("button", { name: "Update and restart" })).toHaveCount(0);

  const automatic = settings.getByRole("checkbox", { name: /Look for new versions automatically/ });
  await expect(automatic).toBeChecked();
  await automatic.click();
  await expect(automatic).not.toBeChecked();
  expect(problems).toEqual([]);
});

test("Check for Updates in the app menu opens Settings on Updates and looks for a new version", async ({
  page,
}) => {
  const problems = problemsOf(page);
  await open(page, { ...upToDate, checked: false });
  await expect(page.getByRole("dialog")).toHaveCount(0);

  await emitFromBackend(page, "show-updates");
  const settings = page.getByRole("dialog");
  await expect(settings.getByRole("tab", { name: "Updates" })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  // "Up to date" is only said once a check has been made.
  await expect(settings).toContainText("This is Bydyk 0.1.0. It is up to date.");
  expect(problems).toEqual([]);
});

test("Settings offers the new version too", async ({ page }) => {
  await open(page, newer);
  const settings = await openUpdates(page);
  await expect(settings).toContainText("This is Bydyk 0.1.0. Version 0.2.0 is available.");
  await expect(settings.getByRole("button", { name: "Update and restart" })).toBeVisible();
});

test("a development build offers no updating", async ({ page }) => {
  const problems = problemsOf(page);
  await open(page, null);
  await expect(notice(page)).toHaveCount(0);
  const settings = await openSettings(page);
  await expect(settings.getByText("Theme", { exact: true })).toBeVisible();
  await expect(settings.getByRole("tab", { name: "Updates" })).toHaveCount(0);
  expect(problems).toEqual([]);
});
