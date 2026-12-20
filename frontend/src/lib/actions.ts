// Everything the UI can do to the data. Each action calls a command, reloads
// what is on screen, and reports failure as a message instead of throwing, so
// components can call these straight from event handlers.

import { app, call } from "./app.svelte.ts";
import {
  commands,
  type Color,
  type Event,
  type EventEdit,
  type Feed,
  type FeedEdit,
  type Icon,
  type NewEvent,
  type NewFeed,
  type NewTask,
  type Space,
  type ConferenceStatus,
  type Tag,
  type Task,
  type TaskEdit,
} from "./bindings.ts";

/** Runs a change and reloads. Resolves to whether it succeeded. */
async function change(work: () => Promise<void>): Promise<boolean> {
  let ok = true;
  try {
    await work();
  } catch (error) {
    app.fail(error);
    ok = false;
  }
  try {
    await app.refresh();
  } catch (error) {
    app.fail(error);
  }
  return ok;
}

const quoted = (text: string) => `“${text}”`;
const counted = (count: number, one: string, many: string) =>
  count === 1 ? `its ${one}` : `its ${count} ${many}`;

// ------------------------------------------------------------------- tasks

export function addTask(task: NewTask) {
  return change(async () => {
    await call(commands.createTask(task));
  });
}

export function saveTask(id: string, edit: TaskEdit) {
  return change(async () => {
    await call(commands.updateTask(id, edit));
  });
}

/** `day` (`YYYY-MM-DD`) says which day of a repeating task; without one it is today. */
export function completeTask(task: Task, day: string | null = null) {
  return change(async () => {
    await call(commands.setTaskCompleted(task.id, true, day));
    app.notify(`Completed ${quoted(task.title)}`, () => reopenTask(task, day));
  });
}

export function reopenTask(task: Task, day: string | null = null) {
  return change(async () => {
    await call(commands.setTaskCompleted(task.id, false, day));
  });
}

export function deleteTask(task: Task) {
  return change(async () => {
    await call(commands.deleteTask(task.id));
    app.notify(`Deleted ${quoted(task.title)}`, () => restoreTask(task.id));
  });
}

export function restoreTask(id: string) {
  return change(async () => {
    await call(commands.restoreTask(id));
  });
}

/** Moves a task to another day (`YYYY-MM-DD`), or clears its due date. */
export function rescheduleTask(id: string, date: string | null) {
  return change(async () => {
    await call(commands.rescheduleTask(id, date));
  });
}

/** Moves the time to work on a task to another day (`YYYY-MM-DD`). */
export function replanTask(id: string, date: string) {
  return change(async () => {
    await call(commands.replanTask(id, date));
  });
}

/** Moves a task to sit just before `before` in its space, or to the end. */
export function moveTask(id: string, before: string | null) {
  return change(async () => {
    await call(commands.moveTask(id, before));
  });
}

// ------------------------------------------------------------------ events

export function addEvent(event: NewEvent) {
  return change(async () => {
    await call(commands.createEvent(event));
  });
}

export function saveEvent(id: string, edit: EventEdit) {
  return change(async () => {
    await call(commands.updateEvent(id, edit));
  });
}

/** Deletes an event and the tasks linked to it; Undo brings all of them back. */
export function deleteEvent(event: Event) {
  return change(async () => {
    const tasks = await call(commands.deleteEvent(event.id));
    const withTasks = tasks === 0 ? "" : ` and ${counted(tasks, "task", "tasks")}`;
    app.notify(`Deleted ${quoted(event.title)}${withTasks}`, () => restoreEvent(event.id));
  });
}

export function restoreEvent(id: string) {
  return change(async () => {
    await call(commands.restoreEvent(id));
  });
}

/** Sets a conference's status. */
export function setConferenceStatus(id: string, status: ConferenceStatus) {
  return change(async () => {
    await call(commands.setConferenceStatus(id, status));
  });
}

// ------------------------------------------------------------------- feeds

/** Subscribes to a calendar feed and fetches it. Resolves to the feed, or null if it was refused. */
export async function addFeed(feed: NewFeed): Promise<Feed | null> {
  let added: Feed | null = null;
  await change(async () => {
    added = await call(commands.createFeed(feed));
  });
  return added;
}

export function saveFeed(id: string, edit: FeedEdit) {
  return change(async () => {
    await call(commands.updateFeed(id, edit));
  });
}

/** Removes a feed and its events from the calendar; Undo brings them back. */
export function deleteFeed(feed: Feed) {
  return change(async () => {
    await call(commands.deleteFeed(feed.id));
    app.notify(`Removed ${quoted(feed.name)}`, () => restoreFeed(feed.id));
  });
}

export function restoreFeed(id: string) {
  return change(async () => {
    await call(commands.restoreFeed(id));
  });
}

/** Fetches every feed now, or just one. */
export function refreshFeeds(id: string | null = null) {
  return change(async () => {
    await call(commands.refreshFeeds(id));
  });
}

// ------------------------------------------------------------------ spaces

/** Resolves to the new space's id, or null if it could not be created. */
export async function createSpace(name: string, icon: Icon): Promise<string | null> {
  let id: string | null = null;
  await change(async () => {
    id = await call(commands.createSpace(name, icon));
  });
  return id;
}

export function setSpaceIcon(id: string, icon: Icon) {
  return change(async () => {
    await call(commands.setSpaceIcon(id, icon));
  });
}

export function renameSpace(id: string, name: string) {
  return change(async () => {
    await call(commands.renameSpace(id, name));
  });
}

/** Moves a space to sit just before `before`, or to the end. */
export function moveSpace(id: string, before: string | null) {
  return change(async () => {
    await call(commands.moveSpace(id, before));
  });
}

export function deleteSpace(space: Space) {
  return change(async () => {
    const removed = await call(commands.deleteSpace(space.id));
    const parts = [
      removed.tasks > 0 ? counted(removed.tasks, "task", "tasks") : null,
      removed.events > 0 ? counted(removed.events, "event", "events") : null,
      removed.feeds > 0 ? counted(removed.feeds, "calendar", "calendars") : null,
    ].filter((part) => part !== null);
    const withContents = parts.length > 0 ? ` and ${parts.join(", ")}` : "";
    app.notify(`Deleted ${quoted(space.name)}${withContents}`, () => restoreSpace(space.id));
  });
}

export function restoreSpace(id: string) {
  return change(async () => {
    await call(commands.restoreSpace(id));
  });
}

export function setSpaceVisible(id: string, visible: boolean) {
  return change(async () => {
    await call(commands.setSpaceVisible(id, visible));
  });
}

// -------------------------------------------------------------------- tags

/** Adds a tag to a space, in the first color no tag has. */
export function addTag(spaceId: string, name: string) {
  return change(async () => {
    await call(commands.createTag(spaceId, name, null));
  });
}

export function saveTag(tag: Tag, name: string, color: Color) {
  return change(async () => {
    await call(commands.updateTag(tag.id, name, color));
  });
}

/** Moves a tag to sit just before `before` among its space's tags, or to the end. */
export function moveTag(id: string, before: string | null) {
  return change(async () => {
    await call(commands.moveTag(id, before));
  });
}

export function deleteTag(tag: Tag) {
  return change(async () => {
    await call(commands.deleteTag(tag.id));
    app.notify(`Deleted the tag ${quoted(tag.name)}`, () => restoreTag(tag.id));
  });
}

export function restoreTag(id: string) {
  return change(async () => {
    await call(commands.restoreTag(id));
  });
}
