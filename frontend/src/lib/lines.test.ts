import { describe, expect, it } from "vitest";

import type { Entry, Event, ExternalEvent, Task } from "./bindings.ts";
import type { EventEntry } from "./events.ts";
import { blocks, isTimed, lines, type Day } from "./lines.ts";

// Only what the layout reads matters here; the rest of each record is left out.
const event = (id: string) => ({ id }) as Event;

function timed(id: string, starts: string, ends: string): EventEntry {
  return { kind: "event", event: event(id), day: 1, days: 1, starts, ends, lane: null };
}

function allDay(id: string, lane: number | null = null, day = 1, days = 1): Entry {
  return { kind: "event", event: event(id), day, days, starts: null, ends: null, lane };
}

function task(id: string): Entry {
  return { kind: "task", task: { id } as Task, planned: false, working: false };
}

/** Each block as "id start-end column/columns", in the order they come out. */
function placed(entries: Entry[]): string[] {
  return blocks(entries).map(
    (block) => `${block.key} ${block.start}-${block.end} ${block.column}/${block.columns}`,
  );
}

describe("isTimed", () => {
  it("takes an event with set times within one day", () => {
    expect(isTimed(timed("a", "09:00", "10:00"))).toBe(true);
  });

  it("takes an event from a calendar feed the same way", () => {
    const entry: Entry = {
      kind: "external",
      event: { id: "x" } as ExternalEvent,
      day: 1,
      days: 1,
      starts: "09:00",
      ends: "10:00",
    };
    expect(isTimed(entry)).toBe(true);
  });

  it("leaves what lasts all day to the row above the grid", () => {
    expect(isTimed(allDay("a"))).toBe(false);
    // A day of a longer event, even one with times.
    expect(isTimed({ ...timed("b", "09:00", "10:00"), day: 1, days: 2 })).toBe(false);
    // An event that starts on this day and ends on another has no end here.
    expect(isTimed({ ...timed("c", "22:00", "23:00"), ends: null })).toBe(false);
    expect(isTimed(task("t"))).toBe(false);
    expect(isTimed({ kind: "deadline", event: event("d"), time: "13:59", past: false })).toBe(
      false,
    );
  });
});

describe("blocks", () => {
  it("places events by their minutes since midnight, earliest first", () => {
    expect(placed([timed("late", "14:00", "15:00"), timed("early", "09:30", "10:15")])).toEqual([
      "early 570-615 0/1",
      "late 840-900 0/1",
    ]);
  });

  it("keeps only the events that have a place on the grid", () => {
    expect(placed([task("t"), allDay("a"), timed("b", "09:00", "10:00")])).toEqual([
      "b 540-600 0/1",
    ]);
  });

  it("draws a short event half an hour long", () => {
    expect(placed([timed("a", "09:00", "09:10")])).toEqual(["a 540-570 0/1"]);
    // One that ends before it starts is as good as without length.
    expect(placed([timed("b", "09:00", "08:00")])).toEqual(["b 540-570 0/1"]);
  });

  it("puts two that overlap side by side", () => {
    expect(placed([timed("a", "09:00", "10:00"), timed("b", "09:30", "10:30")])).toEqual([
      "a 540-600 0/2",
      "b 570-630 1/2",
    ]);
  });

  it("does not count one that starts as another ends as overlapping", () => {
    expect(placed([timed("a", "09:00", "10:00"), timed("b", "10:00", "11:00")])).toEqual([
      "a 540-600 0/1",
      "b 600-660 0/1",
    ]);
  });

  it("puts the longer of two that start together first", () => {
    expect(placed([timed("short", "09:00", "09:30"), timed("long", "09:00", "11:00")])).toEqual([
      "long 540-660 0/2",
      "short 540-570 1/2",
    ]);
  });

  it("gives three that overlap a third of the width each", () => {
    expect(
      placed([
        timed("a", "15:00", "16:00"),
        timed("b", "15:30", "16:30"),
        timed("c", "15:45", "16:00"),
      ]),
    ).toEqual(["a 900-960 0/3", "b 930-990 1/3", "c 945-975 2/3"]);
  });

  it("uses a column again once it is free, and shares the width through a chain", () => {
    // c overlaps b only, but a, b and c hang together, so all are half wide.
    expect(
      placed([
        timed("a", "09:00", "10:00"),
        timed("b", "09:30", "10:30"),
        timed("c", "10:00", "11:00"),
      ]),
    ).toEqual(["a 540-600 0/2", "b 570-630 1/2", "c 600-660 0/2"]);
  });

  it("lays out groups apart from each other on their own", () => {
    expect(
      placed([
        timed("a", "09:00", "10:00"),
        timed("b", "09:00", "10:00"),
        timed("alone", "13:00", "14:00"),
      ]),
    ).toEqual(["a 540-600 0/2", "b 540-600 1/2", "alone 780-840 0/1"]);
  });

  it("counts the length a short event is drawn at as taken", () => {
    // a ends at 09:05 but is drawn until 09:30, where b would sit on it.
    expect(placed([timed("a", "09:00", "09:05"), timed("b", "09:10", "09:40")])).toEqual([
      "a 540-570 0/2",
      "b 550-580 1/2",
    ]);
  });
});

describe("lines", () => {
  /** Each line as its key, starred when it only holds a lane open. */
  const keys = (days: Day[], index: number) =>
    lines(days, index).map((line) => (line.standIn ? `${line.key}*` : line.key));
  const day = (date: string, entries: Entry[]): Day => ({ date, entries });

  it("lists a day's entries in order, each under its own key", () => {
    const cfp: Entry = { kind: "deadline", event: event("conf"), time: null, past: false };
    const days = [day("2026-12-14", [allDay("conf", 0), cfp, task("t")])];
    expect(keys(days, 0)).toEqual(["conf", "cfp:conf", "t"]);
  });

  it("holds a lane open on a day that has nothing in it", () => {
    // "long" has lane 1 on both days; "top" fills lane 0 on the first only.
    const days = [
      day("2026-12-14", [allDay("top", 0), allDay("long", 1, 1, 2)]),
      day("2026-12-15", [allDay("long", 1, 2, 2), task("t")]),
    ];
    expect(keys(days, 0)).toEqual(["top", "long"]);
    expect(keys(days, 1)).toEqual(["lane-0*", "long", "t"]);
    // The unseen copy is of what fills the lane nearby, for its height.
    expect(lines(days, 1)[0]?.entry).toBe(days[0]?.entries[0]);
  });

  it("looks for what fills a lane only within the same week", () => {
    const week = (start: number, entries: Entry[][]): Day[] =>
      Array.from({ length: 7 }, (_, at) => day(`day-${start + at}`, entries[at] ?? []));
    const days = [...week(0, [[allDay("top", 0)]]), ...week(7, [[allDay("next", 1)]])];
    // Lane 0 is empty all through the second week: nothing to hold open.
    expect(keys(days, 7)).toEqual(["next"]);
  });

  it("answers with nothing for a day that is not there", () => {
    expect(lines([], 3)).toEqual([]);
  });
});
