import { expect, test, type Locator, type Page } from "@playwright/test";

import { feedEvent, mockBackend, ownEvent, problemsOf, settings } from "./backend.ts";

// The week with events only: a time grid. Tuesday 15 December 2026 holds
// every kind of event the grid draws differently.
const TODAY = "2026-12-15";
const days = [
  {
    date: TODAY,
    entries: [
      ownEvent("Offsite", { date: TODAY }),
      ownEvent("Standup", { date: TODAY, starts: "09:30", ends: "09:45" }, { past: true }),
      feedEvent("Design sync", { date: TODAY, starts: "13:00", ends: "13:30" }),
      ownEvent("Planning", { date: TODAY, starts: "15:00", ends: "16:00" }),
      feedEvent("Customer call", { date: TODAY, starts: "15:30", ends: "16:30" }),
      feedEvent("Quick sync", { date: TODAY, starts: "15:45", ends: "16:00" }),
      ownEvent("Workshop", { date: TODAY, starts: "10:00", ends: "12:00" }, { location: "Room 2" }),
    ],
  },
  {
    date: "2026-12-17",
    entries: [feedEvent("Dentist", { date: "2026-12-17", starts: "14:00", ends: "15:00" })],
  },
];
const TIMED = [
  "Standup",
  "Design sync",
  "Planning",
  "Customer call",
  "Quick sync",
  "Workshop",
  "Dentist",
];

async function open(page: Page, chosen = settings) {
  await mockBackend(page, { today: TODAY, days, settings: chosen });
  await page.clock.setFixedTime(new Date(`${TODAY}T10:20:00`));
  await page.goto("/");
  await page.getByRole("checkbox", { name: "Tasks" }).click();
  await expect(page.locator("[data-hours]")).toBeVisible();
}

/** A label of the hour scale, apart from the same time written on an event. */
const hourLabel = (page: Page, label: string) =>
  page.locator("[data-hours]").getByText(label, { exact: true });

const block = (page: Page, title: string) =>
  page.getByRole("button", { name: new RegExp(title) }).first();

async function box(target: Locator) {
  const found = await target.boundingBox();
  if (!found) throw new Error("not on the page");
  return found;
}

/** Where the line of an hour is: the middle of its label. */
async function lineOf(page: Page, label: string) {
  const found = await box(hourLabel(page, label));
  return found.y + found.height / 2;
}

/** How far below the top of an event's box its first line of text starts. */
function textTop(target: Locator) {
  return target.evaluate((button) => {
    const first = [...button.querySelectorAll("span")].find(
      (span) =>
        !span.classList.contains("sr-only") &&
        span.children.length === 0 &&
        span.textContent?.trim(),
    );
    if (!first) throw new Error("an event without text");
    const range = document.createRange();
    range.selectNodeContents(first);
    return Math.round(range.getBoundingClientRect().top - button.getBoundingClientRect().top);
  });
}

test("the hour scale appears with events alone and goes with the tasks back on", async ({
  page,
}) => {
  const problems = problemsOf(page);
  await mockBackend(page, { today: TODAY, days });
  await page.goto("/");
  await expect(page.getByRole("checkbox", { name: "Events" })).toBeChecked();
  await expect(hourLabel(page, "13:00")).toHaveCount(0);

  await page.getByRole("checkbox", { name: "Tasks" }).click();
  await expect(hourLabel(page, "13:00")).toBeVisible();
  // The first hour of the scale is labelled too.
  await expect(hourLabel(page, "08:00")).toBeVisible();

  await page.getByRole("checkbox", { name: "Tasks" }).click();
  await expect(hourLabel(page, "13:00")).toHaveCount(0);
  expect(problems).toEqual([]);
});

test("an event sits at its hour and is as tall as it is long", async ({ page }) => {
  await open(page);
  const hour = (await lineOf(page, "14:00")) - (await lineOf(page, "13:00"));
  const sync = await box(block(page, "Design sync"));
  const workshop = await box(block(page, "Workshop"));

  expect(Math.abs(sync.y - (await lineOf(page, "13:00")))).toBeLessThan(3);
  expect(Math.abs(workshop.y - (await lineOf(page, "10:00")))).toBeLessThan(3);
  expect(Math.abs(sync.height - hour / 2)).toBeLessThan(4);
  expect(Math.abs(workshop.height - hour * 2)).toBeLessThan(4);
  // A quarter of an hour is drawn as half an hour, so it can be read.
  expect(Math.abs((await box(block(page, "Standup"))).height - hour / 2)).toBeLessThan(4);
});

test("events that overlap sit side by side, and what lasts all day is above the grid", async ({
  page,
}) => {
  await open(page);
  const [planning, call, quick] = await Promise.all(
    ["Planning", "Customer call", "Quick sync"].map((title) => box(block(page, title))),
  );
  expect(planning!.x + planning!.width).toBeLessThanOrEqual(call!.x + 1);
  expect(call!.x + call!.width).toBeLessThanOrEqual(quick!.x + 1);

  const offsite = await box(block(page, "Offsite"));
  expect(offsite.y + offsite.height).toBeLessThan(await lineOf(page, "08:00"));
});

test("every event starts its text at the same distance from its top", async ({ page }) => {
  await open(page);
  // Short and tall, own and from a feed, alone and three abreast.
  const tops = await Promise.all(TIMED.map((title) => textTop(block(page, title))));
  expect(new Set(tops).size, `text tops of ${TIMED.join(", ")}: ${tops.join(", ")}`).toBe(1);
});

test("an event shows the time it starts, whole and on one line", async ({ page }) => {
  await open(page, { ...settings, timeFormat: "twelveHour" });
  for (const [title, time] of [
    ["Design sync", "1:00 pm"],
    ["Workshop", "10:00 am"],
    ["Dentist", "2:00 pm"],
  ] as const) {
    const shown = block(page, title).getByText(time, { exact: true });
    await expect(shown).toBeVisible();
    const line = await box(shown);
    const around = await box(block(page, title));
    // One line of small text, inside its event.
    expect(line.height).toBeLessThan(20);
    expect(line.x + line.width).toBeLessThanOrEqual(around.x + around.width);
  }
  // The hour labels fit their column with the longer am and pm form.
  const label = await box(hourLabel(page, "12:00 pm"));
  const column = await box(hourLabel(page, "12:00 pm").locator(".."));
  expect(label.x).toBeGreaterThanOrEqual(column.x);
});

test("the whole day fits the window without scrolling", async ({ page }) => {
  await open(page);
  const scrolls = await page
    .locator("main")
    .evaluate((main) => main.scrollHeight - main.clientHeight);
  expect(scrolls).toBe(0);
  const last = await box(hourLabel(page, "17:00"));
  expect(last.y + last.height).toBeLessThan(900);
});
