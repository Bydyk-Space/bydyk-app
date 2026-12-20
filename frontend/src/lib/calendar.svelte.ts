// What the calendar is showing. Kept outside the page so that going to a
// space and back returns to the same week or month.

import { localToday } from "./dates.ts";

export type CalendarView = "week" | "month";

export const calendar = $state<{
  view: CalendarView;
  /**
   * `YYYY-MM-DD`: any day of the week or month on screen. `null` follows
   * today: the week or month is the current one, and moves on by itself
   * when a new one begins.
   */
  date: string | null;
  /** Whether tasks are shown. Switched off, the calendar holds events only. */
  tasks: boolean;
  /** Whether events are shown: Bydyk's own, linked calendars' and CFP deadlines. */
  events: boolean;
}>({ view: "week", date: null, tasks: true, events: true });

/**
 * Today on this computer, kept current. Bydyk can sit in the tray for
 * days, so the date is looked at again every half minute and whenever the
 * window is shown or focused; timers alone are slowed down while it is hidden.
 */
export const clock = $state({ today: localToday() });

function look() {
  const today = localToday();
  if (today !== clock.today) clock.today = today;
}

if (typeof window !== "undefined") {
  const HALF_A_MINUTE = 30_000;
  setInterval(look, HALF_A_MINUTE);
  window.addEventListener("focus", look);
  document.addEventListener("visibilitychange", look);
}
