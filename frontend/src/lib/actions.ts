// Everything the UI can do to the data. Each action calls a command, reloads
// what is on screen, and reports failure as a message instead of throwing, so
// components can call these straight from event handlers.

import { app, call } from "./app.svelte.ts";
import {
  commands,
  type Event,
  type EventEdit,
  type NewEvent,
  type NewTask,
  type Scope,
  type ConferenceStatus,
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

export function completeTask(task: Task) {
  return change(async () => {
    await call(commands.setTaskCompleted(task.id, true));
    app.notify(`Completed ${quoted(task.title)}`, () => reopenTask(task));
  });
}

export function reopenTask(task: Task) {
  return change(async () => {
    await call(commands.setTaskCompleted(task.id, false));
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

/** Moves a task to sit just before `before` in its scope, or to the end. */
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

// ------------------------------------------------------------------ scopes

/** Resolves to the new scope's id, or null if it could not be created. */
export async function createScope(name: string): Promise<string | null> {
  let id: string | null = null;
  await change(async () => {
    id = await call(commands.createScope(name));
  });
  return id;
}

export function renameScope(id: string, name: string) {
  return change(async () => {
    await call(commands.renameScope(id, name));
  });
}

/** Moves a scope to sit just before `before`, or to the end. */
export function moveScope(id: string, before: string | null) {
  return change(async () => {
    await call(commands.moveScope(id, before));
  });
}

export function deleteScope(scope: Scope) {
  return change(async () => {
    const removed = await call(commands.deleteScope(scope.id));
    const parts = [
      removed.tasks > 0 ? counted(removed.tasks, "task", "tasks") : null,
      removed.events > 0 ? counted(removed.events, "event", "events") : null,
    ].filter((part) => part !== null);
    const withContents = parts.length > 0 ? ` and ${parts.join(" and ")}` : "";
    app.notify(`Deleted ${quoted(scope.name)}${withContents}`, () => restoreScope(scope.id));
  });
}

export function restoreScope(id: string) {
  return change(async () => {
    await call(commands.restoreScope(id));
  });
}

export function setScopeVisible(id: string, visible: boolean) {
  return change(async () => {
    await call(commands.setScopeVisible(id, visible));
  });
}
