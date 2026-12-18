// Reminders as the editors offer them: a handful of ready-made choices of
// "how long before", and how any number of minutes reads.

const HOUR = 60;
const DAY = 24 * HOUR;
const WEEK = 7 * DAY;

/** The most reminders one task or event can have; the backend's limit. */
export const maxReminders = 5;

/** Offered for something with a time, in minutes before it. */
export const timedChoices = [0, 1, 5, 10, 15, 30, HOUR, 2 * HOUR, DAY, 2 * DAY, WEEK];
/** Offered for something with only a date: whole days before it. */
export const dayChoices = [0, DAY, 2 * DAY, WEEK, 2 * WEEK];

const unit = (minutes: number): [number, string] => {
  if (minutes % WEEK === 0) return [minutes / WEEK, "week"];
  if (minutes % DAY === 0) return [minutes / DAY, "day"];
  if (minutes % HOUR === 0) return [minutes / HOUR, "hour"];
  return [minutes, "minute"];
};

const counted = (count: number, unit: string) => `${count} ${unit}${count === 1 ? "" : "s"}`;

/**
 * "10 minutes before", "1 day before"; none before is "At the time", or
 * "On the day" for something that has only a date.
 */
export function reminderLabel(minutes: number, timed: boolean): string {
  if (minutes === 0) return timed ? "At the time" : "On the day";
  return `${counted(...unit(minutes))} before`;
}

/** Several reminders in one phrase: "10 minutes and 1 minute before". */
export function remindersLabel(minutes: number[]): string {
  const parts = minutes.map((each) => (each === 0 ? "at the time" : counted(...unit(each))));
  const last = parts.pop() ?? "";
  const listed = parts.length > 0 ? `${parts.join(", ")} and ${last}` : last;
  return minutes.at(-1) === 0 ? listed : `${listed} before`;
}
