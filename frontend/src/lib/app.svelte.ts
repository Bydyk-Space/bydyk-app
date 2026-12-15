// The frontend's view of the app: where the vault is (first run, locked,
// ready) plus the little data the shell needs. All rules live in Rust; this
// only calls commands and holds what they return.

import {
  commands,
  type CommandError,
  type ErrorCode,
  type Scope,
  type Settings,
  type Status,
  type Task,
  type Theme,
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
        return "That recovery code is valid, but it belongs to a different Daybook database.";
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

const THEME_HINT_KEY = "daybook.theme";

function applyTheme(theme: Theme) {
  const root = document.documentElement;
  if (theme === "system") {
    delete root.dataset.theme;
  } else {
    root.dataset.theme = theme;
  }
  try {
    localStorage.setItem(THEME_HINT_KEY, theme);
  } catch {
    // The hint only avoids a flash at startup; the setting is saved in Rust.
  }
}

/** A short message at the bottom of the window, optionally with an Undo action. */
export type Toast = {
  message: string;
  kind: "info" | "error";
  undo?: () => Promise<unknown>;
};

/** What the task dialog is doing: changing a task, or adding one that starts from these values. */
export type TaskEditorState =
  { mode: "edit"; task: Task } | { mode: "new"; scopeId: string | null; date: string | null };

class App {
  /** `null` until the first status arrives. */
  status = $state<Status | null>(null);
  /** Set when the app cannot run at all; shown instead of everything else. */
  fatal = $state<string | null>(null);
  scopes = $state<Scope[]>([]);
  settings = $state<Settings>({ theme: "system", defaultZone: null });
  /** Held only while the user has not yet confirmed saving it. */
  recoveryCode = $state<string | null>(null);
  /** Goes up after every change to the data; views reload when it does. */
  revision = $state(0);
  toast = $state<Toast | null>(null);
  /** Set while the task dialog is open. */
  taskEditor = $state<TaskEditorState | null>(null);

  async load() {
    if (!("__TAURI_INTERNALS__" in window)) {
      this.fatal = "Daybook runs inside its desktop window. Start it with `pnpm tauri dev`.";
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
    applyTheme(this.settings.theme);
  }

  /** Sets the zone offered for a task's time, or clears it with null. */
  async setDefaultZone(zone: string | null) {
    this.settings = await call(commands.setDefaultZone(zone));
  }

  /** Reloads the scope list and tells every view to reload its data. */
  async refresh() {
    if (this.status?.state !== "ready") return;
    this.scopes = await call(commands.listScopes());
    this.revision += 1;
  }

  notify(message: string, undo?: () => Promise<unknown>) {
    this.toast = { message, kind: "info", undo };
  }

  fail(error: unknown) {
    this.toast = { message: describeError(error), kind: "error" };
  }

  /** Takes a new status and, once ready, loads what the shell shows. */
  private async enter(status: Status) {
    if (status.state === "ready") {
      const [scopes, settings] = await Promise.all([
        call(commands.listScopes()),
        call(commands.getSettings()),
      ]);
      this.scopes = scopes;
      this.settings = settings;
      applyTheme(settings.theme);
      if (!status.recoveryCodeAcknowledged && this.recoveryCode === null) {
        this.recoveryCode = await call(commands.recoveryCode());
      }
    }
    this.status = status;
  }
}

export const app = new App();
