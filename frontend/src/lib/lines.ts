// How a day's entries are laid out in the calendar: in lanes, so an event of
// several days lines up across its days, and on a time grid, so events sit
// at their hours.

import type { Calendar, Entry } from "./bindings.ts";
import type { EventEntry, ExternalEntry } from "./events.ts";
import { minutesOf } from "./dates.ts";

const WEEK = 7;

export type Day = Calendar["days"][number];
/** One line of a day: an entry, or (`standIn`) an unseen copy that only holds its lane open. */
export type Line = { entry: Entry; standIn: boolean; key: string };

const laneOf = (entry: Entry) =>
  entry.kind === "event" || entry.kind === "external" ? (entry.lane ?? null) : null;

// A conference can be on a day both as itself and as its CFP deadline.
const keyOf = (entry: Entry) =>
  entry.kind === "task"
    ? entry.task.id
    : entry.kind === "deadline"
      ? `cfp:${entry.event.id}`
      : entry.event.id;

/**
 * The lines of the day at `index`. An event of several days keeps one lane,
 * a place from the top, on each of its days in a week. Where a day has an
 * entry in a lane but nothing in a lane above it, that place is held open by
 * an unseen copy of whatever fills the lane on the nearest day, which gives
 * it the right height.
 */
export function lines(all: Day[], index: number): Line[] {
  const start = index - (index % WEEK);
  const week = all.slice(start, start + WEEK);
  const nearest = (lane: number) =>
    week
      .map((day, at) => ({
        entry: day.entries.find((entry) => laneOf(entry) === lane),
        away: Math.abs(start + at - index),
      }))
      .filter((found) => found.entry !== undefined)
      .sort((a, b) => a.away - b.away)[0]?.entry;

  const out: Line[] = [];
  let next = 0;
  for (const entry of all[index]?.entries ?? []) {
    const lane = laneOf(entry);
    for (; lane !== null && next < lane; next += 1) {
      const filler = nearest(next);
      if (filler) out.push({ entry: filler, standIn: true, key: `lane-${next}` });
    }
    if (lane !== null) next = lane + 1;
    out.push({ entry, standIn: false, key: keyOf(entry) });
  }
  return out;
}

/** An event that starts and ends at set times within one day. */
type Timed = (EventEntry | ExternalEntry) & { starts: string; ends: string };

/** Whether an entry has a place on the time grid; the others last all day. */
export function isTimed(entry: Entry): entry is Timed {
  return (
    (entry.kind === "event" || entry.kind === "external") &&
    entry.days === 1 &&
    !!entry.starts &&
    !!entry.ends
  );
}

/** An event on the time grid: when it runs, and where it sits among those it overlaps. */
export type Block = {
  entry: Timed;
  key: string;
  /** Minutes since midnight. */
  start: number;
  end: number;
  /** Its column among the events it overlaps, from 0, and how many columns they take. */
  column: number;
  columns: number;
};

/** The shortest an event is drawn, so that it can still be read and clicked. */
const SHORTEST = 30;

/**
 * Places a day's timed events side by side where they overlap: each takes
 * the first column that is free when it starts, and events that overlap,
 * directly or through others, share the width equally.
 */
export function blocks(entries: Entry[]): Block[] {
  const timed = entries
    .filter(isTimed)
    .map((entry) => {
      const start = minutesOf(entry.starts);
      return { entry, key: keyOf(entry), start, end: Math.max(minutesOf(entry.ends), start) };
    })
    .sort((a, b) => a.start - b.start || b.end - a.end);

  const out: Block[] = [];
  let group: Block[] = [];
  /** When each column of the group is free again. */
  let free: number[] = [];
  const close = () => {
    for (const block of group) block.columns = free.length;
    group = [];
    free = [];
  };
  for (const item of timed) {
    // Drawn at least `SHORTEST` long, so that is what must not overlap.
    const until = Math.max(item.end, item.start + SHORTEST);
    if (group.length > 0 && free.every((end) => end <= item.start)) close();
    let column = free.findIndex((end) => end <= item.start);
    if (column === -1) column = free.length;
    free[column] = until;
    const block = { ...item, end: until, column, columns: 1 };
    group.push(block);
    out.push(block);
  }
  close();
  return out;
}
