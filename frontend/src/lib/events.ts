// Display helpers for events. Which day an event falls on and whether it is
// over are decided in Rust; this only words what Rust returned.

import type { ConferenceStatus, Entry, Event, EventType } from "./bindings.ts";
import { dateRange } from "./dates.ts";

/** One line of a day that is an event. */
export type EventEntry = Extract<Entry, { kind: "event" }>;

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

export function conferenceStatusLabel(status: ConferenceStatus): string {
  return conferenceStatuses.find((option) => option.value === status)?.label ?? status;
}

/** The times to show next to an event on one of its days: "09:00–10:30", "from 18:00", "until 12:00" or nothing. */
export function entryTime(entry: EventEntry): string {
  if (entry.starts && entry.ends) {
    return entry.starts === entry.ends ? entry.starts : `${entry.starts}–${entry.ends}`;
  }
  if (entry.starts) return `from ${entry.starts}`;
  if (entry.ends) return `until ${entry.ends}`;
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
  return event.local.startTime ? `${days}, ${event.local.startTime}` : days;
}
