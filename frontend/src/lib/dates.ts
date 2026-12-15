// Display helpers for calendar dates. Dates travel as `YYYY-MM-DD` strings;
// deciding which day something belongs to is done in Rust, never here.

/** A `YYYY-MM-DD` string as a local Date at midnight. */
function toDate(day: string): Date {
  const [year, month, date] = day.split("-").map(Number);
  return new Date(year ?? 1970, (month ?? 1) - 1, date ?? 1);
}

function daysBetween(from: string, to: string): number {
  return Math.round((toDate(to).getTime() - toDate(from).getTime()) / 86_400_000);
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

/** Today on this computer's calendar, as `YYYY-MM-DD`. Only a starting value for date fields. */
export function localToday(): string {
  const now = new Date();
  const two = (n: number) => String(n).padStart(2, "0");
  return `${now.getFullYear()}-${two(now.getMonth() + 1)}-${two(now.getDate())}`;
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
