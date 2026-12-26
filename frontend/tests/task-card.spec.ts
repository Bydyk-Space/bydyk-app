import { expect, test } from "@playwright/test";

import { mockBackend, ownTask, problemsOf, URGENT } from "./backend.ts";

const TODAY = "2026-12-15";

test("a task's hover text names its tags, unless its only tag is named like its space", async ({
  page,
}) => {
  const problems = problemsOf(page);
  const days = [
    {
      date: TODAY,
      entries: [
        ownTask("Water the plants", TODAY),
        ownTask("Fix the build", TODAY, { tags: ["space-work", URGENT] }),
        ownTask("Call back", TODAY, { tags: [URGENT] }),
      ],
    },
  ];
  await mockBackend(page, { today: TODAY, days });
  await page.clock.setFixedTime(new Date(`${TODAY}T10:20:00`));
  await page.goto("/");

  const hover = (title: string) => page.locator(`[title^="${title}"]`).first();
  // The space is Work and so is its first tag: "Work" once.
  await expect(hover("Water the plants")).toHaveAttribute("title", /· Work$/);
  await expect(hover("Water the plants")).not.toHaveAttribute("title", /Work · Work/);
  // With another tag, or a tag of another name, the tags are listed.
  await expect(hover("Fix the build")).toHaveAttribute("title", /· Work · Work, Urgent$/);
  await expect(hover("Call back")).toHaveAttribute("title", /· Work · Urgent$/);
  expect(problems).toEqual([]);
});
