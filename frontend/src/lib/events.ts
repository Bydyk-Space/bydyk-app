// Display helpers for events. Which day an event falls on and whether it is
// over are decided in Rust; this only words what Rust returned.

import type { ConferenceStatus, Entry, Event, EventType, LocalWhen, Response } from "./bindings.ts";
import { clock, clockRange } from "./clock.ts";
import { dateRange, shortDate } from "./dates.ts";

/** One line of a day that is one of Daybook's own events. */
export type EventEntry = Extract<Entry, { kind: "event" }>;
/** One line of a day that is an event from a calendar feed. */
export type ExternalEntry = Extract<Entry, { kind: "external" }>;

/** The types an event can have, in the order they are offered. */
export const eventTypes: { value: EventType; label: string }[] = [
  { value: "meeting", label: "Meeting" },
  { value: "appointment", label: "Appointment" },
  { value: "conference", label: "Conference" },
  { value: "other", label: "Other" },
];

export function eventTypeLabel(type: EventType): string {
  return eventTypes.find((option) => option.value === type)?.label ?? type;
}

/** A conference's statuses, in the order they usually follow one another. */
export const conferenceStatuses: { value: ConferenceStatus; label: string }[] = [
  { value: "attending", label: "Attending" },
  { value: "submitted", label: "CFP submitted" },
  { value: "speaking", label: "Speaking" },
  { value: "rejected", label: "CFP rejected" },
];

/** The user's answer to an invitation from a calendar feed, in words. */
export function responseLabel(response: Response): string {
  const labels: Record<Response, string> = {
    accepted: "Accepted",
    declined: "Declined",
    tentative: "Maybe",
    pending: "Not answered yet",
  };
  return labels[response];
}

export function conferenceStatusLabel(status: ConferenceStatus): string {
  return conferenceStatuses.find((option) => option.value === status)?.label ?? status;
}

/** The times to show next to an event on one of its days: "09:00–10:30", "from 18:00", "until 12:00" or nothing. */
export function entryTime(entry: EventEntry | ExternalEntry): string {
  if (entry.starts && entry.ends) return clockRange(entry.starts, entry.ends);
  if (entry.starts) return `from ${clock(entry.starts)}`;
  if (entry.ends) return `until ${clock(entry.ends)}`;
  return "";
}

/** What to say about an event when hovering over it: its title, then its type or conference status. */
export function eventSummary(event: Event): string {
  if (event.eventType === "conference") {
    return `${event.title} · Conference, ${conferenceStatusLabel(event.conferenceStatus).toLowerCase()}`;
  }
  return event.eventType === "other"
    ? event.title
    : `${event.title} · ${eventTypeLabel(event.eventType)}`;
}

/** "16–18 Dec" or "16 Dec, 09:00": when an event is, in local time, for lists that are not grouped by day. */
export function eventDates(event: Event, today: string): string {
  const days = dateRange(event.local.startDate, event.local.endDate, today);
  return event.local.startTime ? `${days}, ${clock(event.local.startTime)}` : days;
}

/** "Mon, Dec 14 · 18:00–18:30", "Dec 15 – 17" or "Mon, Dec 14 18:00 – Tue, Dec 15 02:00": the whole of when an event is, in local time. */
export function whenText(local: LocalWhen, today: string): string {
  if (!local.startTime || !local.endTime) return dateRange(local.startDate, local.endDate, today);
  if (local.startDate === local.endDate) {
    return `${shortDate(local.startDate, today)} · ${clockRange(local.startTime, local.endTime)}`;
  }
  return `${shortDate(local.startDate, today)} ${clock(local.startTime)} – ${shortDate(local.endDate, today)} ${clock(local.endTime)}`;
}

/** "just now", "5 min ago", "3 h ago" or "2 days ago". */
export function minutesAgo(minutes: number): string {
  if (minutes < 1) return "just now";
  if (minutes < 60) return `${minutes} min ago`;
  if (minutes < 48 * 60) return `${Math.floor(minutes / 60)} h ago`;
  return `${Math.floor(minutes / (24 * 60))} days ago`;
}
