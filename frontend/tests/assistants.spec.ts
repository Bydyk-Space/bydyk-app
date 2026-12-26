import { expect, test } from "@playwright/test";

import { emitFromBackend, mockBackend, problemsOf, timesAsked } from "./backend.ts";

const TODAY = "2026-12-15";

test("assistants get nothing until allowed, and then Settings says how to connect one", async ({
  page,
}) => {
  const problems = problemsOf(page);
  await mockBackend(page, { today: TODAY, days: [] });
  await page.goto("/");
  await page.getByRole("button", { name: "Settings" }).click();
  const settings = page.getByRole("dialog");
  await settings.getByRole("tab", { name: "Assistants" }).click();

  const access = settings.getByRole("tablist", { name: "What assistants may do" });
  await expect(access.getByRole("tab", { name: "Nothing" })).toHaveAttribute(
    "aria-selected",
    "true",
  );
  await expect(settings).toContainText("Until then every request is refused.");
  // Nothing to connect to while it is off.
  await expect(settings.getByText("Connect an assistant")).toHaveCount(0);

  await access.getByRole("tab", { name: "Read", exact: true }).click();
  await expect(settings).toContainText("cannot change anything");
  await expect(settings.getByLabel("Configuration for Claude Desktop")).toContainText(
    '"command": "/Applications/Bydyk.app/Contents/MacOS/bydyk"',
  );
  await expect(settings.getByLabel("Configuration for Claude Desktop")).toContainText('"mcp"');
  await expect(settings.getByLabel("Command for Claude Code")).toHaveText(
    'claude mcp add bydyk -- "/Applications/Bydyk.app/Contents/MacOS/bydyk" mcp',
  );

  await access.getByRole("tab", { name: "Read and change" }).click();
  await expect(settings).toContainText("What it deletes goes to the Trash.");
  expect(problems).toEqual([]);
});

test("what an assistant changes shows without reloading the window", async ({ page }) => {
  const problems = problemsOf(page);
  await mockBackend(page, { today: TODAY, days: [] });
  await page.goto("/");
  await expect(page.getByRole("navigation", { name: "Main" })).toBeVisible();

  // The backend says an assistant changed something: the calendar and the
  // spaces are asked for again.
  const before = {
    calendar: await timesAsked(page, "calendar"),
    spaces: await timesAsked(page, "list_spaces"),
  };
  expect(before.calendar).toBeGreaterThan(0);
  await emitFromBackend(page, "data-changed");
  await expect.poll(() => timesAsked(page, "calendar")).toBeGreaterThan(before.calendar);
  await expect.poll(() => timesAsked(page, "list_spaces")).toBeGreaterThan(before.spaces);
  expect(problems).toEqual([]);
});
