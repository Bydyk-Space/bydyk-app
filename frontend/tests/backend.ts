// Stands in for the Rust backend, so the frontend can be tested in a plain
// browser: the app's commands are answered from what a test hands over.
// The records are typed by the generated bindings, so they cannot fall out
// of step with what the real backend sends.

import type { Page } from "@playwright/test";

import type {
  Activity,
  Backups,
  Day,
  Entry,
  Event,
  ExternalEvent,
  Settings,
  Space,
  Status,
  Task,
  UpdateStatus,
} from "../src/lib/bindings.ts";

const SPACE = "space-work";
/** The space's second tag; its first is named after it, as every space's is. */
export const URGENT = "tag-urgent";

export const space: Space = {
  id: SPACE,
  name: "Work",
  icon: "briefcase",
  tags: [
    { id: SPACE, spaceId: SPACE, name: "Work", color: "steel", items: 0, onlyTagOf: 0 },
    { id: URGENT, spaceId: SPACE, name: "Urgent", color: "rose", items: 0, onlyTagOf: 0 },
  ],
  isHome: true,
  visible: true,
  openTasks: 0,
  events: 0,
  feeds: 0,
};

export const settings: Settings = {
  theme: "light",
  weekStart: "monday",
  timeFormat: "twentyFourHour",
  textSize: "medium",
  leadDays: 7,
  reminderTime: "09:00",
  reminderPreset: [10, 1],
  keepRunning: true,
  checkUpdates: true,
  assistantAccess: "off",
  defaultZone: null,
};

type Times = { date: string; starts?: string; ends?: string; until?: string };

/** One of the app's own events, as the calendar lists it on its first day. */
export function ownEvent(title: string, at: Times, more: Partial<Event> = {}): Entry {
  const when = {
    startDate: at.date,
    endDate: at.until ?? at.date,
    startTime: at.starts ?? null,
    endTime: at.ends ?? null,
  };
  const event: Event = {
    id: `event-${title}`,
    spaceId: SPACE,
    tags: [SPACE],
    title,
    notes: "",
    location: "",
    when: { ...when, zone: null },
    local: when,
    eventType: "other",
    conferenceStatus: "attending",
    taskCount: 0,
    past: false,
    reminders: [],
    cfp: null,
    ...more,
  };
  return { kind: "event", event, day: 1, days: 1, starts: when.startTime, ends: when.endTime };
}

/** One of the app's tasks, as the calendar lists it on the day it is due. */
export function ownTask(title: string, date: string, more: Partial<Task> = {}): Entry {
  const due = { date, time: null, zone: null };
  const task: Task = {
    id: `task-${title}`,
    spaceId: SPACE,
    tags: [SPACE],
    title,
    notes: "",
    due,
    localDue: { date, time: null },
    startDate: null,
    work: null,
    localWork: null,
    repeat: null,
    completed: false,
    overdue: false,
    deferred: false,
    eventId: null,
    eventTitle: null,
    reminders: [],
    dueAtCfp: false,
    ...more,
  };
  return { kind: "task", task, planned: false, working: false };
}

/** An event from a linked calendar. */
export function feedEvent(title: string, at: Times): Entry {
  const event: ExternalEvent = {
    id: `feed-event-${title}`,
    feedId: "feed",
    feedName: "Team calendar",
    spaceId: SPACE,
    tags: [SPACE],
    title,
    location: "",
    notes: "",
    local: {
      startDate: at.date,
      endDate: at.date,
      startTime: at.starts ?? null,
      endTime: at.ends ?? null,
    },
    past: false,
    response: null,
  };
  return { kind: "external", event, day: 1, days: 1, starts: at.starts, ends: at.ends };
}

const backups: Backups = { folder: "/backups", lastDaily: null, daily: 0 };

/** Why the stand-in for the backend refuses to update. */
export const UPDATE_FAILS = "GitHub could not be reached; you may be offline.";

/**
 * Answers the app's commands in `page` from now on. `days` are the days
 * that have something on them; every other day asked for is empty. `update`
 * is what the updater reports; without it, updating is not offered, as in a
 * development build. Installing an update always fails with `UPDATE_FAILS`.
 * `activity` is the audit log, newest first.
 */
export async function mockBackend(
  page: Page,
  {
    today,
    days,
    settings: chosen = settings,
    update = null,
    activity = [],
  }: {
    today: string;
    days: Day[];
    settings?: Settings;
    update?: UpdateStatus | null;
    activity?: Activity[];
  },
) {
  const status: Status = { state: "ready", recoveryCodeAcknowledged: true };
  await page.addInitScript(
    ({ today, days, settings, spaces, status, update, backups, updateFails, activity }) => {
      const entriesOn = new Map(days.map((day) => [day.date, day.entries]));
      const two = (value: number) => String(value).padStart(2, "0");
      let current = settings;
      const answers: Record<string, (args: Record<string, unknown>) => unknown> = {
        app_status: () => status,
        get_settings: () => current,
        list_spaces: () => spaces,
        missed_reminders: () => [],
        backups: () => backups,
        activity: ({ before, limit }) =>
          activity
            .filter((entry) => before === null || entry.id < (before as number))
            .slice(0, limit as number),
        // As in a development build: not something the app can set.
        start_at_login: () => null,
        update_status: () => update,
        check_for_update: () => update && { ...update, checked: true },
        install_update: () => update && { ...update, error: updateFails },
        set_check_updates: ({ checkUpdates }) =>
          (current = { ...current, checkUpdates: checkUpdates === true }),
        set_assistant_access: ({ access }) =>
          (current = { ...current, assistantAccess: access as Settings["assistantAccess"] }),
        assistant_setup: () => ({
          command: "/Applications/Bydyk.app/Contents/MacOS/bydyk",
          args: ["mcp"],
        }),
        calendar: ({ from, to }) => {
          const out = [];
          const day = new Date(`${from}T00:00:00`);
          for (;;) {
            const date = `${day.getFullYear()}-${two(day.getMonth() + 1)}-${two(day.getDate())}`;
            if (date > (to ?? "")) break;
            out.push({ date, entries: entriesOn.get(date) ?? [] });
            day.setDate(day.getDate() + 1);
          }
          return { today, days: out };
        },
        // A problem the app reports about itself fails the test that sees it.
        report_frontend_error: ({ message }) => console.error(`reported by the app: ${message}`),
      };
      // Events from the backend: the page's listeners are kept here, for
      // `emitFromBackend` to call.
      const callbacks = new Map<number, (event: unknown) => void>();
      const listeners = new Map<string, number[]>();
      answers["plugin:event|listen"] = ({ event, handler }) => {
        const name = event as string;
        listeners.set(name, [...(listeners.get(name) ?? []), handler as number]);
        return handler;
      };
      answers["plugin:event|unlisten"] = ({ event, eventId }) => {
        const name = event as string;
        listeners.set(
          name,
          (listeners.get(name) ?? []).filter((id) => id !== eventId),
        );
        return null;
      };
      // How often each command was called, for `timesAsked`.
      const asked = new Map<string, number>();
      Object.assign(window, {
        __TAURI_INTERNALS__: {
          invoke: async (command: string, args?: Record<string, unknown>) => {
            asked.set(command, (asked.get(command) ?? 0) + 1);
            const answer = answers[command];
            if (answer) return answer(args ?? {});
            console.error(`a command the test does not answer: ${command}`);
            throw { code: "internal", message: `not answered in this test: ${command}` };
          },
          transformCallback: (callback: (event: unknown) => void) => {
            const id = callbacks.size + 1;
            callbacks.set(id, callback);
            return id;
          },
        },
        __TAURI_EVENT_PLUGIN_INTERNALS__: { unregisterListener: () => {} },
        __backend: {
          asked: (command: string) => asked.get(command) ?? 0,
          listens: (event: string) => (listeners.get(event) ?? []).length > 0,
          emit: (event: string) => {
            for (const id of listeners.get(event) ?? []) {
              callbacks.get(id)?.({ event, id, payload: null });
            }
          },
        },
      });
    },
    {
      today,
      days,
      settings: chosen,
      spaces: [space],
      status,
      update,
      backups,
      updateFails: UPDATE_FAILS,
      activity,
    },
  );
}

type Backend = {
  asked(command: string): number;
  listens(event: string): boolean;
  emit(event: string): void;
};

/** How many times the page has called `command` so far. */
export function timesAsked(page: Page, command: string): Promise<number> {
  return page.evaluate(
    (command) => (window as unknown as { __backend: Backend }).__backend.asked(command),
    command,
  );
}

/**
 * Sends `event` to the page as the backend would, once the page listens
 * for it. Events carry no payload here.
 */
export async function emitFromBackend(page: Page, event: string) {
  await page.waitForFunction(
    (event) => (window as unknown as { __backend: Backend }).__backend.listens(event),
    event,
  );
  await page.evaluate(
    (event) => (window as unknown as { __backend: Backend }).__backend.emit(event),
    event,
  );
}

/** Collects what goes wrong in the page, for a test to check at its end. */
export function problemsOf(page: Page): string[] {
  const problems: string[] = [];
  page.on("console", (message) => {
    if (message.type() === "error") problems.push(message.text());
  });
  page.on("pageerror", (error) => problems.push(error.message));
  return problems;
}
