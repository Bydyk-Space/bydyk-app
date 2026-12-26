import { describe, expect, it } from "vitest";

import {
  byDay,
  dayHeading,
  factText,
  fieldLabel,
  isCreation,
  isItemAction,
  valueText,
} from "./activity.ts";
import type { Activity } from "./bindings.ts";
import { shortDate } from "./dates.ts";

const TODAY = "2026-12-15";
const time = (hhmm: string) => `at ${hhmm}`;

function entry(id: number, date: string): Activity {
  return { id, date, time: "10:00", action: "taskEdited", title: "", changes: [], facts: [] };
}

describe("values", () => {
  it("shows times, dates and reminders as the rest of the app does", () => {
    expect(valueText("due_time", "15:30", time, TODAY)).toBe("at 15:30");
    expect(valueText("due_date", "2026-12-22", time, TODAY)).toBe(shortDate("2026-12-22", TODAY));
    expect(valueText("reminders", "[10,1440]", time, TODAY)).toBe("10 minutes and 1 day before");
    expect(valueText("reminders", "[]", time, TODAY)).toBe("none");
  });

  it("names settings' choices the way Settings does, and nothing as none", () => {
    expect(valueText("theme", "system", time, TODAY)).toBe("Auto");
    expect(valueText("timeFormat", "twelveHour", time, TODAY)).toBe("am / pm");
    expect(valueText("keepRunning", "false", time, TODAY)).toBe("off");
    expect(valueText("leadDays", "7", time, TODAY)).toBe("7 days before");
    expect(valueText("theme", "dark", time, TODAY)).toBe("Dark");
    expect(valueText("event_type", "appointment", time, TODAY)).toBe("Appointment");
    expect(valueText("title", "dark", time, TODAY)).toBe("dark");
    expect(valueText("notes", null, time, TODAY)).toBe("none");
    expect(fieldLabel("due_date")).toBe("Due date");
    expect(fieldLabel("somethingNew")).toBe("somethingNew");
  });
});

describe("entries", () => {
  it("say what went with a deletion and how many tries failed", () => {
    expect(factText({ name: "tasks", value: "1" }, TODAY)).toBe("1 task went with it");
    expect(factText({ name: "tasks", value: "3" }, TODAY)).toBe("3 tasks went with it");
    expect(factText({ name: "day", value: "2026-12-16" }, TODAY)).toBe(
      `For ${shortDate("2026-12-16", TODAY)}`,
    );
    expect(factText({ name: "attempts", value: "2" }, TODAY)).toBe(
      "2 wrong passphrases or recovery codes since the last unlock",
    );
  });

  it("are grouped by day under Today, Yesterday or the date", () => {
    const days = byDay([entry(3, TODAY), entry(2, TODAY), entry(1, "2026-12-14")]);
    expect(days.map((day) => [day.date, day.entries.length])).toEqual([
      [TODAY, 2],
      ["2026-12-14", 1],
    ]);
    expect(dayHeading(TODAY, TODAY)).toBe("Today");
    expect(dayHeading("2026-12-14", TODAY)).toBe("Yesterday");
    expect(dayHeading("2026-12-01", TODAY)).toBe(shortDate("2026-12-01", TODAY));
  });

  it("know which actions were on an item", () => {
    expect(isItemAction("taskDeleted")).toBe(true);
    expect(isItemAction("tagEdited")).toBe(true);
    expect(isItemAction("trashPurged")).toBe(false);
    expect(isItemAction("settingsChanged")).toBe(false);
    expect(isCreation("taskCreated")).toBe(true);
    expect(isCreation("taskEdited")).toBe(false);
    expect(isCreation("vaultCreated")).toBe(false);
  });
});
