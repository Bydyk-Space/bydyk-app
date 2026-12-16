// Times of day as the user reads them: 24-hour ("15:30") or with am and pm
// ("3:30 pm"), as chosen in Settings. Everywhere else a time is `HH:MM`.

import { app } from "./app.svelte.ts";
import type { TimeFormat } from "./bindings.ts";

/** An `HH:MM` time split for a 12-hour clock: "3:30" and "pm". */
function twelveHour(time: string): { clock: string; period: "am" | "pm" } {
  const hour = Number(time.slice(0, 2));
  return { clock: `${hour % 12 || 12}:${time.slice(3, 5)}`, period: hour < 12 ? "am" : "pm" };
}

/** "15:30" or "3:30 pm". */
export function formatTime(time: string, format: TimeFormat): string {
  if (format === "twentyFourHour") return time;
  const { clock, period } = twelveHour(time);
  return `${clock} ${period}`;
}

/** "15:30–16:00", or "3:30–4:00 pm" and "11:30 am–12:30 pm". Equal times are written once. */
export function formatTimeRange(start: string, end: string, format: TimeFormat): string {
  if (start === end) return formatTime(start, format);
  if (format === "twentyFourHour") return `${start}–${end}`;
  const from = twelveHour(start);
  const to = twelveHour(end);
  return from.period === to.period
    ? `${from.clock}–${to.clock} ${to.period}`
    : `${from.clock} ${from.period}–${to.clock} ${to.period}`;
}

/** A time in the user's chosen form. */
export function clock(time: string): string {
  return formatTime(time, app.settings.timeFormat);
}

/** A span of time in the user's chosen form. */
export function clockRange(start: string, end: string): string {
  return formatTimeRange(start, end, app.settings.timeFormat);
}
