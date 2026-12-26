// How the audit log's entries read: what each action is called, the names
// of the fields it changed, and their values as the rest of the app shows
// them.

import type { Action, Activity, Fact } from "./bindings.ts";
import { addDays, shortDate } from "./dates.ts";
import { remindersLabel } from "./reminders.ts";

/** What each action is called, as the start of a line: "Edited task". */
const actionLabels: Record<Action, string> = {
  backupRestored: "Restored a backup",
  backupSaved: "Saved a backup",
  eventCreated: "Added event",
  eventDeleted: "Deleted event",
  eventEdited: "Edited event",
  eventRestored: "Restored event",
  feedCreated: "Linked calendar",
  feedDeleted: "Removed calendar",
  feedEdited: "Edited calendar",
  feedRestored: "Restored calendar",
  recoveryCodeAcknowledged: "Confirmed the recovery code is saved",
  recoveryCodeSaved: "Saved the recovery code to a file",
  recoveryCodeShown: "Showed the recovery code",
  settingsChanged: "Changed settings",
  spaceCreated: "Added space",
  spaceDeleted: "Deleted space",
  spaceEdited: "Edited space",
  spaceHidden: "Hid space from the calendar",
  spaceRestored: "Restored space",
  spaceShown: "Showed space in the calendar",
  tagCreated: "Added tag",
  tagDeleted: "Deleted tag",
  tagEdited: "Edited tag",
  tagRestored: "Restored tag",
  taskCompleted: "Completed task",
  taskCreated: "Added task",
  taskDeleted: "Deleted task",
  taskEdited: "Edited task",
  taskReopened: "Reopened task",
  taskRestored: "Restored task",
  trashPurged: "Erased old items from the Trash",
  unlockedWithPassphrase: "Unlocked with the passphrase",
  unlockedWithRecoveryCode: "Unlocked with the recovery code",
  unlockFailed: "Failed to unlock",
  vaultCreated: "Set up Bydyk",
};

export function actionLabel(action: Action): string {
  return actionLabels[action];
}

/** Whether the action added an item, whose fields then have no value before. */
export function isCreation(action: Action): boolean {
  return action.endsWith("Created") && isItemAction(action);
}

/** Whether the action was on an item, which then has a title (or had one). */
export function isItemAction(action: Action): boolean {
  return /^(event|feed|space|tag|task)[A-Z]/.test(action);
}

/** Item fields by their database column, settings by their own name. */
const fieldLabels: Record<string, string> = {
  cfp_date: "CFP deadline",
  cfp_time: "CFP time",
  cfp_zone: "CFP time zone",
  checkUpdates: "Look for new versions",
  color: "Color",
  conference_status: "Conference status",
  defaultZone: "Default time zone",
  due_at_cfp: "Due at the CFP deadline",
  due_date: "Due date",
  due_time: "Due time",
  due_zone: "Due time zone",
  email: "Your address in it",
  end_date: "End date",
  end_time: "End time",
  event_id: "Event",
  event_type: "Type",
  icon: "Icon",
  keepRunning: "Keep running when closed",
  leadDays: "Start working on tasks",
  location: "Location",
  name: "Name",
  notes: "Notes",
  reminder_minutes: "Reminder",
  reminderPreset: "Reminders set in one go",
  reminders: "Reminders",
  reminderTime: "Remind at",
  repeat: "Repeats",
  space_id: "Space",
  start_date: "Start date",
  start_time: "Start time",
  tags: "Tags",
  textSize: "Text size",
  theme: "Theme",
  timeFormat: "Time format",
  title: "Title",
  url: "Address",
  weekStart: "Week starts on",
  work_date: "Work date",
  work_time: "Work time",
  work_zone: "Work time zone",
  zone: "Time zone",
};

export function fieldLabel(field: string): string {
  return fieldLabels[field] ?? field;
}

/** Names that read better than the stored ones. */
const valueLabels: Record<string, string> = {
  system: "Auto",
  twelveHour: "am / pm",
  twentyFourHour: "24-hour",
};

/**
 * A field's value as the rest of the app would show it; "none" for no value.
 * `time` writes an `HH:MM` time the way the user chose.
 */
export function valueText(
  field: string,
  value: string | null | undefined,
  time: (hhmm: string) => string,
  today: string,
): string {
  if (value === null || value === undefined) return "none";
  if (/^\d{2}:\d{2}$/.test(value)) return time(value);
  if (/^\d{4}-\d{2}-\d{2}$/.test(value)) return shortDate(value, today);
  if (field === "reminders" || field === "reminderPreset") {
    const minutes = parseMinutes(value);
    if (minutes) return minutes.length === 0 ? "none" : remindersLabel(minutes);
  }
  if (field === "reminder_minutes" && /^\d+$/.test(value)) return remindersLabel([Number(value)]);
  if (field === "leadDays" && /^\d+$/.test(value)) {
    return value === "0" ? "On the due day" : `${value} ${value === "1" ? "day" : "days"} before`;
  }
  if (value === "true") return "on";
  if (value === "false") return "off";
  if (valueLabels[value]) return valueLabels[value];
  // A choice's stored name, such as "dark" or "twelveHour": spelled out.
  if (choiceFields.has(field) && /^[a-z]+(?:[A-Z][a-z]*)*$/.test(value)) {
    const words = value.replace(/([A-Z])/g, " $1").toLowerCase();
    return words.charAt(0).toUpperCase() + words.slice(1);
  }
  return value;
}

/** Fields whose value is one of a fixed set of choices, stored by name. */
const choiceFields = new Set([
  "color",
  "conference_status",
  "event_type",
  "icon",
  "repeat",
  "textSize",
  "theme",
  "timeFormat",
  "weekStart",
]);

function parseMinutes(text: string): number[] | null {
  try {
    const parsed: unknown = JSON.parse(text);
    return Array.isArray(parsed) && parsed.every((each) => typeof each === "number")
      ? parsed
      : null;
  } catch {
    return null;
  }
}

function counted(count: number, one: string, many: string): string {
  return `${count} ${count === 1 ? one : many}`;
}

/** A fact about an entry as a line of its own. */
export function factText(fact: Fact, today: string): string {
  const count = Number(fact.value);
  switch (fact.name) {
    case "attempts":
      return `${counted(count, "wrong passphrase or recovery code", "wrong passphrases or recovery codes")} since the last unlock`;
    case "day":
      return `For ${shortDate(fact.value, today)}`;
    case "events":
      return `${counted(count, "event", "events")} went with it`;
    case "feeds":
      return `${counted(count, "linked calendar", "linked calendars")} went with it`;
    case "file":
      return fact.value;
    case "items":
      return `${counted(count, "item", "items")} erased after 30 days`;
    case "tasks":
      return `${counted(count, "task", "tasks")} went with it`;
    case "tasksMoved":
      return `${counted(count, "task", "tasks")} moved with the CFP deadline`;
    default:
      return `${fact.name}: ${fact.value}`;
  }
}

/** "Today", "Yesterday" or the date, for a heading over a day's entries. */
export function dayHeading(date: string, today: string): string {
  if (date === today) return "Today";
  if (date === addDays(today, -1)) return "Yesterday";
  return shortDate(date, today);
}

/** Entries grouped by day, keeping their order. */
export function byDay(entries: Activity[]): { date: string; entries: Activity[] }[] {
  const days: { date: string; entries: Activity[] }[] = [];
  for (const entry of entries) {
    const last = days.at(-1);
    if (last?.date === entry.date) last.entries.push(entry);
    else days.push({ date: entry.date, entries: [entry] });
  }
  return days;
}
