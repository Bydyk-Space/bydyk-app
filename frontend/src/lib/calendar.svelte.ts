// What the calendar is showing. Kept outside the page so that going to a
// scope and back returns to the same week or month.

import { localToday } from "./dates.ts";

export type CalendarView = "week" | "month";

export const calendar = $state<{
  view: CalendarView;
  /** `YYYY-MM-DD`: any day of the week or month on screen. */
  date: string;
}>({ view: "week", date: localToday() });
