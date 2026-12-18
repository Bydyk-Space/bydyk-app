// The menu that opens on a right click (or the menu key) on a task or an
// event, in place of the webview's own. There is one for the whole window:
// whatever is clicked says what it offers, and the layout draws it.

import { completeTask, deleteTask, reopenTask } from "./actions.ts";
import { app } from "./app.svelte.ts";
import type { Task } from "./bindings.ts";

export type MenuItem = {
  label: string;
  run: () => void;
  /** Drawn as an action that removes something. */
  destructive?: boolean;
  /** Set apart from the items before it by a line. */
  separated?: boolean;
};

type Menu = { x: number; y: number; items: MenuItem[] };

export const menu = $state<{ open: Menu | null }>({ open: null });

/** Opens the menu where the pointer is; from the keyboard, under the element. */
export function openMenu(event: MouseEvent, items: MenuItem[]) {
  event.preventDefault();
  event.stopPropagation();
  let { clientX: x, clientY: y } = event;
  if (x === 0 && y === 0 && event.currentTarget instanceof HTMLElement) {
    const box = event.currentTarget.getBoundingClientRect();
    x = box.left;
    y = box.bottom;
  }
  menu.open = { x, y, items };
}

/**
 * A task's menu, wherever the task is shown: the quick way to change its
 * status. `day` is the day of a repeating task it is shown on.
 */
export function openTaskMenu(event: MouseEvent, task: Task, day: string | null = null) {
  openMenu(event, [
    {
      label: task.completed ? "Mark as not done" : "Mark as done",
      run: () => void (task.completed ? reopenTask(task, day) : completeTask(task, day)),
    },
    { label: "Edit…", run: () => (app.taskEditor = { mode: "edit", task }) },
    { label: "Delete", run: () => void deleteTask(task), destructive: true, separated: true },
  ]);
}
