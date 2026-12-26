import { expect, test } from "@playwright/test";

import type { Activity } from "../src/lib/bindings.ts";
import { mockBackend, problemsOf } from "./backend.ts";

// The log heads its days by the real date, so the entries are dated from it.
function localDay(offset: number): string {
  const day = new Date();
  day.setDate(day.getDate() + offset);
  const two = (value: number) => String(value).padStart(2, "0");
  return `${day.getFullYear()}-${two(day.getMonth() + 1)}-${two(day.getDate())}`;
}
const TODAY = localDay(0);

const edited: Activity = {
  id: 3,
  date: TODAY,
  time: "15:42",
  action: "taskEdited",
  title: "Dentist",
  changes: [
    { field: "due_date", before: "2026-12-20", after: "2026-12-22" },
    { field: "notes", before: null, after: "Bring the X-ray" },
  ],
  facts: [],
};
const deleted: Activity = {
  id: 2,
  date: TODAY,
  time: "09:05",
  action: "spaceDeleted",
  actor: "Claude",
  title: "Trip",
  changes: [],
  facts: [{ name: "tasks", value: "2" }],
};
const erased: Activity = {
  id: 1,
  date: localDay(-1),
  time: "18:00",
  action: "taskCreated",
  title: "",
  changes: [],
  facts: [],
};

test("the Activity tab lists what was done by day, with each change's values", async ({ page }) => {
  const problems = problemsOf(page);
  await mockBackend(page, { today: TODAY, days: [], activity: [edited, deleted, erased] });
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("dialog");
  await settings.getByRole("tab", { name: "Activity" }).click();

  const today = settings.getByRole("region", { name: "Today" });
  await expect(today.getByRole("listitem").first()).toContainText(/15:42\s*Edited task “Dentist”/);
  // Dates are written as the browser's language writes them.
  await expect(today).toContainText(/Due date: Sun,? (20 Dec|Dec 20).* → Tue,? (22 Dec|Dec 22)/);
  await expect(today).toContainText("Notes: none → Bring the X-ray");
  // What an assistant did carries its name.
  await expect(today).toContainText(/Deleted space “Trip”\s*by Claude/);
  await expect(today).toContainText("2 tasks went with it");

  const yesterday = settings.getByRole("region", { name: "Yesterday" });
  await expect(yesterday).toContainText("Added task (erased)");
  // A short log fits on one page.
  await expect(settings.getByRole("button", { name: "Show older" })).toHaveCount(0);
  expect(problems).toEqual([]);
});

test("a long log is shown a page at a time, and an empty one says so", async ({ page }) => {
  const problems = problemsOf(page);
  const many: Activity[] = Array.from({ length: 60 }, (_, n) => ({
    ...edited,
    id: 60 - n,
    title: `Task ${60 - n}`,
    changes: [],
  }));
  await mockBackend(page, { today: TODAY, days: [], activity: many });
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("dialog");
  await settings.getByRole("tab", { name: "Activity" }).click();

  await expect(settings.getByText("“Task 60”")).toBeVisible();
  await expect(settings.getByText("“Task 1”", { exact: true })).toHaveCount(0);
  await settings.getByRole("button", { name: "Show older" }).click();
  await expect(settings.getByText("“Task 1”", { exact: true })).toBeVisible();
  await expect(settings.getByRole("button", { name: "Show older" })).toHaveCount(0);
  expect(problems).toEqual([]);
});

test("with nothing recorded, the Activity tab says so", async ({ page }) => {
  await mockBackend(page, { today: TODAY, days: [] });
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("dialog");
  await settings.getByRole("tab", { name: "Activity" }).click();
  await expect(settings).toContainText("Nothing has been recorded yet.");
});
