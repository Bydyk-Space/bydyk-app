// The frontend's view of the app: where the vault is (first run, locked,
// ready) plus the little data the shell needs. All rules live in Rust; this
// only calls commands and holds what they return.

import { setMode } from "mode-watcher";
import { toast } from "svelte-sonner";

import {
  commands,
  type AssistantAccess,
  type CommandError,
  type ErrorCode,
  type Event,
  type ExternalEvent,
  type Space,
  type Settings,
  type Status,
  type Task,
  type Theme,
  type TextSize,
  type TimeFormat,
  type UpdateStatus,
  type WeekStart,
} from "./bindings.ts";

/** A failed command, carrying the stable code from Rust. */
export class AppError extends Error {
  readonly code: ErrorCode;

  constructor(error: CommandError) {
    super(error.message);
    this.name = "AppError";
    this.code = error.code;
  }
}

type CommandResult<T> = { status: "ok"; data: T } | { status: "error"; error: CommandError };

/** Unwraps a command result, turning a failure into a thrown `AppError`. */
export async function call<T>(result: Promise<CommandResult<T>>): Promise<T> {
  const settled = await result;
  if (settled.status === "ok") return settled.data;
  throw new AppError(settled.error);
}

/** Text for an error caught from a command, safe to show to the user. */
export function describeError(error: unknown): string {
  if (error instanceof AppError) {
    switch (error.code) {
      case "invalidRecoveryCode":
        return "That isn't a valid recovery code. Check for a mistyped or missing character.";
      case "wrongKey":
        return "That recovery code is valid, but it belongs to a different Bydyk database.";
      case "wrongPassphrase":
        return "That passphrase isn't correct.";
      case "passphraseTooShort":
        return "Use a passphrase of at least 8 characters.";
      default:
        return error.message;
    }
  }
  return error instanceof Error ? error.message : String(error);
}

/** How long a message stays before it goes away by itself. */
const TOAST_MS = 8000;

/**
 * Keeps a dialog open when the click that landed outside it was on a message,
 * so Undo can be used without losing what is open. For a dialog's
 * `onInteractOutside`.
 */
export function keepOpenForToast(event: PointerEvent) {
  if (event.target instanceof Element && event.target.closest("[data-sonner-toaster]")) {
    event.preventDefault();
  }
}

/** What the task dialog is doing: changing a task, or adding one that starts from these values. */
export type TaskEditorState =
  | { mode: "edit"; task: Task }
  | {
      mode: "new";
      spaceId: string | null;
      date: string | null;
      eventId?: string;
      /** The tags to start with; without them, the space's first tag. */
      tags?: string[];
    };

/** What the event dialog is doing: changing an event, or adding one that starts on `date` in a space. */
export type EventEditorState =
  { mode: "edit"; event: Event } | { mode: "new"; date: string | null; spaceId?: string | null };

class App {
  /** `null` until the first status arrives. */
  status = $state<Status | null>(null);
  /** Set when the app cannot run at all; shown instead of everything else. */
  fatal = $state<string | null>(null);
  spaces = $state<Space[]>([]);
  settings = $state<Settings>({
    theme: "system",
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
  });
  /** Held only while the user has not yet confirmed saving it. */
  recoveryCode = $state<string | null>(null);
  /** Goes up after every change to the data; views reload when it does. */
  revision = $state(0);
  /** Set while the task dialog is open. */
  taskEditor = $state<TaskEditorState | null>(null);
  /** Set while the event dialog is open. */
  eventEditor = $state<EventEditorState | null>(null);
  /** The id of the space whose settings dialog is open, if any. */
  spaceSettings = $state<string | null>(null);
  /** The event from a calendar feed whose details are being shown, if any. */
  externalEvent = $state<ExternalEvent | null>(null);
  /** The version running and any newer one found; null where updating is not offered. */
  update = $state<UpdateStatus | null>(null);
  /** Set while a check for a new version runs at the user's request. */
  checkingForUpdate = $state(false);
  /** Set while the new version is downloaded and put in place. */
  updating = $state(false);

  async load() {
    if (!("__TAURI_INTERNALS__" in window)) {
      this.fatal = "Bydyk runs inside its desktop window. Start it with `pnpm tauri dev`.";
      return;
    }
    try {
      await this.enter(await call(commands.appStatus()));
    } catch (error) {
      this.fatal = describeError(error);
    }
  }

  async createVault(passphrase: string | null) {
    this.recoveryCode = await call(commands.createVault(passphrase));
    await this.enter(await call(commands.appStatus()));
  }

  async unlockWithPassphrase(passphrase: string) {
    await this.enter(await call(commands.unlockWithPassphrase(passphrase)));
  }

  async unlockWithRecoveryCode(code: string, newPassphrase: string | null) {
    await this.enter(await call(commands.unlockWithRecoveryCode(code, newPassphrase)));
  }

  /** Opens a save dialog. Resolves to the saved path, or null if cancelled. */
  async saveRecoveryCode(): Promise<string | null> {
    return call(commands.saveRecoveryCode());
  }

  async acknowledgeRecoveryCode() {
    this.status = await call(commands.acknowledgeRecoveryCode());
    this.recoveryCode = null;
  }

  async setTheme(theme: Theme) {
    this.settings = await call(commands.setTheme(theme));
    setMode(this.settings.theme);
  }

  async setWeekStart(weekStart: WeekStart) {
    this.settings = await call(commands.setWeekStart(weekStart));
  }

  /** Sets how many days before its deadline a task starts to show on today. */
  async setLeadDays(days: number) {
    this.settings = await call(commands.setLeadDays(days));
  }

  async setTimeFormat(timeFormat: TimeFormat) {
    this.settings = await call(commands.setTimeFormat(timeFormat));
  }

  async setTextSize(textSize: TextSize) {
    this.settings = await call(commands.setTextSize(textSize));
  }

  /** Sets the time of day (`HH:MM`) items without a time are reminded about. */
  async setReminderTime(time: string) {
    this.settings = await call(commands.setReminderTime(time));
  }

  /** Sets the reminders the editors offer to set in one go, as minutes before. */
  async setReminderPreset(minutes: number[]) {
    this.settings = await call(commands.setReminderPreset(minutes));
  }

  /** Sets whether closing the window leaves Bydyk running for reminders. */
  async setKeepRunning(keepRunning: boolean) {
    this.settings = await call(commands.setKeepRunning(keepRunning));
  }

  /** Sets what an assistant connected to Bydyk may do. */
  async setAssistantAccess(access: AssistantAccess) {
    this.settings = await call(commands.setAssistantAccess(access));
  }

  /** Sets whether Bydyk looks for a new version by itself. */
  async setCheckUpdates(checkUpdates: boolean) {
    this.settings = await call(commands.setCheckUpdates(checkUpdates));
  }

  /** Reads what the last check for a new version found. */
  async loadUpdate() {
    this.update = await commands.updateStatus();
  }

  /** Looks for a new version now. */
  async checkForUpdate() {
    this.checkingForUpdate = true;
    try {
      this.update = await commands.checkForUpdate();
    } finally {
      this.checkingForUpdate = false;
    }
  }

  /** Installs the new version found; Bydyk restarts into it, so this returns only on failure. */
  async installUpdate() {
    this.updating = true;
    try {
      this.update = await commands.installUpdate();
    } finally {
      this.updating = false;
    }
  }

  /** Sets the zone offered for a task's or event's time, or clears it with null. */
  async setDefaultZone(zone: string | null) {
    this.settings = await call(commands.setDefaultZone(zone));
  }

  /** Replaces everything with the backup at `path`, then loads it all afresh. */
  async restoreBackup(path: string) {
    await this.enter(await call(commands.restoreBackup(path)));
    this.revision += 1;
  }

  /** Reloads the space list and tells every view to reload its data. */
  async refresh() {
    if (this.status?.state !== "ready") return;
    this.spaces = await call(commands.listSpaces());
    this.revision += 1;
    await this.loadUpdate();
  }

  /** Shows a short message at the bottom of the window, optionally with an Undo action. */
  notify(message: string, undo?: () => Promise<unknown>) {
    toast(message, {
      duration: TOAST_MS,
      action: undo ? { label: "Undo", onClick: () => void undo() } : undefined,
    });
  }

  fail(error: unknown) {
    toast.error(describeError(error), { duration: TOAST_MS });
  }

  /** Takes a new status and, once ready, loads what the shell shows. */
  private async enter(status: Status) {
    if (status.state === "ready") {
      const [spaces, settings, update] = await Promise.all([
        call(commands.listSpaces()),
        call(commands.getSettings()),
        commands.updateStatus(),
      ]);
      this.update = update;
      this.spaces = spaces;
      this.settings = settings;
      setMode(settings.theme);
      if (!status.recoveryCodeAcknowledged && this.recoveryCode === null) {
        this.recoveryCode = await call(commands.recoveryCode());
      }
    }
    this.status = status;
  }
}

export const app = new App();
