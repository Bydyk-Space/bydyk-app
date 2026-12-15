// Display helpers for calendar dates. Dates travel as `YYYY-MM-DD` strings;
// deciding which day something belongs to is done in Rust, never here.

/** A `YYYY-MM-DD` string as a local Date at midnight. */
function toDate(day: string): Date {
  const [year, month, date] = day.split("-").map(Number);
  return new Date(year ?? 1970, (month ?? 1) - 1, date ?? 1);
}

/** A local Date as `YYYY-MM-DD`. */
function toDay(date: Date): string {
  const two = (n: number) => String(n).padStart(2, "0");
  return `${date.getFullYear()}-${two(date.getMonth() + 1)}-${two(date.getDate())}`;
}

/** Whole days from one `YYYY-MM-DD` to another; negative when `to` is earlier. */
export function daysBetween(from: string, to: string): number {
  return Math.round((toDate(to).getTime() - toDate(from).getTime()) / 86_400_000);
}

/** The day `days` after `day`. */
export function addDays(day: string, days: number): string {
  const date = toDate(day);
  date.setDate(date.getDate() + days);
  return toDay(date);
}

const weekdayAndDate = new Intl.DateTimeFormat(undefined, {
  weekday: "short",
  day: "numeric",
  month: "short",
});
const weekdayLong = new Intl.DateTimeFormat(undefined, { weekday: "long" });
const withYear = new Intl.DateTimeFormat(undefined, {
  day: "numeric",
  month: "short",
  year: "numeric",
});
const dateOnly = new Intl.DateTimeFormat(undefined, { day: "numeric", month: "short" });
const weekdayShort = new Intl.DateTimeFormat(undefined, { weekday: "short" });
const monthAndYear = new Intl.DateTimeFormat(undefined, { month: "long", year: "numeric" });
const fullDate = new Intl.DateTimeFormat(undefined, {
  weekday: "long",
  day: "numeric",
  month: "long",
});

/** "Today", "Tomorrow", "Yesterday", or the weekday name for the coming week. */
export function dayName(day: string, today: string): string {
  const offset = daysBetween(today, day);
  if (offset === 0) return "Today";
  if (offset === 1) return "Tomorrow";
  if (offset === -1) return "Yesterday";
  if (offset > 1 && offset < 7) return weekdayLong.format(toDate(day));
  return shortDate(day, today);
}

/** "Mon 14 Dec", with the year when it is not this year. */
export function shortDate(day: string, today: string): string {
  const sameYear = day.slice(0, 4) === today.slice(0, 4);
  return sameYear ? weekdayAndDate.format(toDate(day)) : withYear.format(toDate(day));
}

/** "14 Dec" or "14–16 Dec", with the year when it is not this year. */
export function dateRange(from: string, to: string, today: string): string {
  const year = from.slice(0, 4) === today.slice(0, 4) ? dateOnly : withYear;
  return from === to ? year.format(toDate(from)) : year.formatRange(toDate(from), toDate(to));
}

/** "14 Dec 2026", for showing a chosen date in a field. */
export function mediumDate(day: string): string {
  return withYear.format(toDate(day));
}

/** "Monday 14 December", for naming a day to a screen reader. */
export function longDate(day: string): string {
  return fullDate.format(toDate(day));
}

/** Today on this computer's calendar, as `YYYY-MM-DD`. Only a starting value for date fields. */
export function localToday(): string {
  return toDay(new Date());
}

// ----------------------------------------------------------------- weeks

/** The first and last day of the week that contains `day`, for weeks that start on `first`. */
export function weekRange(day: string, first: number): { from: string; to: string } {
  const lead = (toDate(day).getDay() - first + 7) % 7;
  const from = addDays(day, -lead);
  return { from, to: addDays(from, 6) };
}

/** "Dec 14 – 20, 2026": a run of days as a heading. */
export function periodTitle(from: string, to: string): string {
  return withYear.formatRange(toDate(from), toDate(to));
}

/** "Mon": the short weekday name of a day. */
export function weekdayName(day: string): string {
  return weekdayShort.format(toDate(day));
}

// ---------------------------------------------------------------- months
// A month is `YYYY-MM`. The calendar shows whole weeks, so its first and last
// days usually belong to the neighbouring months.

/** "December 2026". */
export function monthTitle(month: string): string {
  return monthAndYear.format(toDate(`${month}-01`));
}

/** The month `by` months after `month`. */
export function shiftMonth(month: string, by: number): string {
  const date = toDate(`${month}-01`);
  date.setMonth(date.getMonth() + by);
  return toDay(date).slice(0, 7);
}

/** A week-start setting as `Date.getDay` numbers weekdays (0 = Sunday). */
export function weekdayNumber(weekStart: "monday" | "sunday" | "saturday"): 0 | 1 | 6 {
  return ({ sunday: 0, monday: 1, saturday: 6 } as const)[weekStart];
}

/** Short weekday names for a week that starts on `first`: "Mon", "Tue", ... */
export function weekdayNames(first: number): string[] {
  // 4 January 1970 was a Sunday.
  return Array.from({ length: 7 }, (_, index) =>
    weekdayShort.format(new Date(1970, 0, 4 + first + index)),
  );
}

/** The first and last day of the whole weeks that cover `month`. */
export function monthGrid(month: string, first: number): { from: string; to: string } {
  const start = toDate(`${month}-01`);
  const lead = (start.getDay() - first + 7) % 7;
  const daysInMonth = new Date(start.getFullYear(), start.getMonth() + 1, 0).getDate();
  const weeks = Math.ceil((lead + daysInMonth) / 7);
  const from = addDays(`${month}-01`, -lead);
  return { from, to: addDays(from, weeks * 7 - 1) };
}

/** The day of the month, 1 to 31. */
export function dayOfMonth(day: string): number {
  return Number(day.slice(8, 10));
}

// ----------------------------------------------------------------- times

/** `HH:MM` moved by `minutes`, kept within the same day. */
export function addMinutes(time: string, minutes: number): string {
  const total = minutesOf(time) + minutes;
  const clamped = Math.min(Math.max(total, 0), 23 * 60 + 59);
  const two = (n: number) => String(n).padStart(2, "0");
  return `${two(Math.floor(clamped / 60))}:${two(clamped % 60)}`;
}

/** Minutes since midnight for an `HH:MM` time. */
export function minutesOf(time: string): number {
  const [hours, minutes] = time.split(":").map(Number);
  return (hours ?? 0) * 60 + (minutes ?? 0);
}

/** The zone this computer is in, such as "Europe/Kyiv". */
export const systemZone = Intl.DateTimeFormat().resolvedOptions().timeZone;

/** "Anywhere on Earth": the last zone in which a calendar day ends (UTC−12). */
export const ANYWHERE_ON_EARTH = "Etc/GMT+12";

/** Every IANA zone name this system knows, for the zone picker. */
export function zoneNames(): string[] {
  const names = Intl.supportedValuesOf("timeZone");
  return names.includes(ANYWHERE_ON_EARTH) ? names : [...names, ANYWHERE_ON_EARTH];
}
