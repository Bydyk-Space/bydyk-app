//! The commands the frontend can call. Each one is a thin wrapper: lock the
//! vault, call the core, convert the error. TypeScript bindings for everything
//! here are generated into `src/lib/bindings.ts`.

#![expect(
    clippy::needless_pass_by_value,
    reason = "Tauri hands a command its arguments by value"
)]

use std::sync::{Mutex, MutexGuard};

use engine::agenda::{Calendar, Upcoming};
use engine::events::{ConferenceStatus, Event, EventEdit, NewEvent};
use engine::scopes::{Removed, Scope};
use engine::settings::{Settings, Theme, WeekStart};
use engine::tasks::{NewTask, Task, TaskEdit};
use engine::trash::Trash;
use engine::{Status, Vault};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use zeroize::Zeroizing;

use crate::error::CommandError;

pub(crate) struct AppState {
    pub(crate) vault: Mutex<Vault>,
    /// Set when the vault could not be started at launch (for example a
    /// database from a newer version). The UI shows it instead of the app.
    pub(crate) startup_error: Option<String>,
}

impl AppState {
    fn vault(&self) -> MutexGuard<'_, Vault> {
        self.vault
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

type CommandResult<T> = Result<T, CommandError>;

/// Where the app is: first run, locked or ready.
#[tauri::command(async)]
pub(crate) fn app_status(state: State<'_, AppState>) -> CommandResult<Status> {
    if let Some(message) = &state.startup_error {
        return Err(CommandError::startup(message.clone()));
    }
    let status = state.vault().status();
    log::debug!("status requested by the window: {status:?}");
    Ok(status)
}

/// First-run setup. Returns the recovery code. `passphrase` is needed only
/// when the status said `needsPassphrase`.
#[tauri::command(async)]
pub(crate) fn create_vault(
    state: State<'_, AppState>,
    passphrase: Option<String>,
) -> CommandResult<String> {
    let passphrase = passphrase.map(Zeroizing::new);
    let code = state
        .vault()
        .create(passphrase.as_ref().map(|p| p.as_str()))?;
    log::info!("vault created");
    Ok(code)
}

#[tauri::command(async)]
pub(crate) fn unlock_with_passphrase(
    state: State<'_, AppState>,
    passphrase: String,
) -> CommandResult<Status> {
    let passphrase = Zeroizing::new(passphrase);
    let mut vault = state.vault();
    vault.unlock_with_passphrase(&passphrase)?;
    log::info!("unlocked with the passphrase");
    Ok(vault.status())
}

/// Restores access with the recovery code. `new_passphrase` is needed only
/// when the status said `needsPassphrase`.
#[tauri::command(async)]
pub(crate) fn unlock_with_recovery_code(
    state: State<'_, AppState>,
    code: String,
    new_passphrase: Option<String>,
) -> CommandResult<Status> {
    let code = Zeroizing::new(code);
    let new_passphrase = new_passphrase.map(Zeroizing::new);
    let mut vault = state.vault();
    vault.unlock_with_recovery_code(&code, new_passphrase.as_ref().map(|p| p.as_str()))?;
    log::info!("unlocked with the recovery code");
    Ok(vault.status())
}

/// The recovery code, for showing it again. Fails while locked.
#[tauri::command(async)]
pub(crate) fn recovery_code(state: State<'_, AppState>) -> CommandResult<String> {
    Ok(state.vault().recovery_code()?)
}

/// Asks where to save the recovery code and writes it there as a text file.
/// Returns the path, or `null` if the user cancelled.
#[tauri::command(async)]
pub(crate) fn save_recovery_code(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<Option<String>> {
    // Fail before showing a dialog if there is nothing to save.
    state.vault().recovery_code()?;

    let Some(chosen) = app
        .dialog()
        .file()
        .set_title("Save recovery code")
        .set_file_name(engine::recovery::FILE_NAME)
        .add_filter("Text", &["txt"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = chosen
        .into_path()
        .map_err(|e| engine::Error::Invalid(format!("that location can't be used: {e}")))?;

    state.vault().save_recovery_code(&path)?;
    log::info!("recovery code saved to a file");
    Ok(Some(path.display().to_string()))
}

/// Records that the user has saved the recovery code.
#[tauri::command(async)]
pub(crate) fn acknowledge_recovery_code(state: State<'_, AppState>) -> CommandResult<Status> {
    let mut vault = state.vault();
    vault.acknowledge_recovery_code()?;
    Ok(vault.status())
}

/// Records an error that happened in the window, so it ends up in the log
/// file with everything else instead of vanishing with the webview console.
#[tauri::command(async)]
pub(crate) fn report_frontend_error(message: String) {
    const MAX_CHARS: usize = 2000;
    let shortened: String = message.chars().take(MAX_CHARS).collect();
    log::error!("in the window: {shortened}");
}

// ------------------------------------------------------------------ scopes

/// Live scopes, the Inbox first, with their open-task and event counts.
#[tauri::command(async)]
pub(crate) fn list_scopes(state: State<'_, AppState>) -> CommandResult<Vec<Scope>> {
    Ok(state.vault().scopes()?)
}

/// Adds a scope at the end of the list. Returns its id.
#[tauri::command(async)]
pub(crate) fn create_scope(state: State<'_, AppState>, name: String) -> CommandResult<String> {
    Ok(state.vault().create_scope(&name)?)
}

#[tauri::command(async)]
pub(crate) fn rename_scope(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> CommandResult<()> {
    Ok(state.vault().rename_scope(&id, &name)?)
}

/// Moves a scope to sit just before `before`, or to the end when it is `null`.
#[tauri::command(async)]
pub(crate) fn move_scope(
    state: State<'_, AppState>,
    id: String,
    before: Option<String>,
) -> CommandResult<()> {
    Ok(state.vault().move_scope(&id, before.as_deref())?)
}

/// Deletes a scope with every task and event in it. Returns how many went with it.
#[tauri::command(async)]
pub(crate) fn delete_scope(state: State<'_, AppState>, id: String) -> CommandResult<Removed> {
    Ok(state.vault().delete_scope(&id)?)
}

/// Brings back a deleted scope and the tasks and events deleted with it.
#[tauri::command(async)]
pub(crate) fn restore_scope(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.vault().restore_scope(&id)?)
}

/// Switches a scope on or off in the upcoming list and the calendar.
#[tauri::command(async)]
pub(crate) fn set_scope_visible(
    state: State<'_, AppState>,
    id: String,
    visible: bool,
) -> CommandResult<()> {
    Ok(state.vault().set_scope_visible(&id, visible)?)
}

// ------------------------------------------------------------------ agenda

/// Overdue tasks, then today and the next seven days with their tasks and events.
#[tauri::command(async)]
pub(crate) fn upcoming(state: State<'_, AppState>) -> CommandResult<Upcoming> {
    Ok(state.vault().upcoming()?)
}

/// The days `from` to `to` (`YYYY-MM-DD`, inclusive) with their tasks and events.
#[tauri::command(async)]
pub(crate) fn calendar(
    state: State<'_, AppState>,
    from: String,
    to: String,
) -> CommandResult<Calendar> {
    Ok(state.vault().calendar(&from, &to)?)
}

// ------------------------------------------------------------------- tasks

/// The tasks of one scope in manual order, open ones first.
#[tauri::command(async)]
pub(crate) fn scope_tasks(
    state: State<'_, AppState>,
    scope_id: String,
    include_completed: bool,
) -> CommandResult<Vec<Task>> {
    Ok(state.vault().scope_tasks(&scope_id, include_completed)?)
}

#[tauri::command(async)]
pub(crate) fn create_task(state: State<'_, AppState>, task: NewTask) -> CommandResult<Task> {
    Ok(state.vault().create_task(&task)?)
}

/// Saves the task editor's form. Only fields that changed are written.
#[tauri::command(async)]
pub(crate) fn update_task(
    state: State<'_, AppState>,
    id: String,
    edit: TaskEdit,
) -> CommandResult<Task> {
    Ok(state.vault().update_task(&id, &edit)?)
}

#[tauri::command(async)]
pub(crate) fn set_task_completed(
    state: State<'_, AppState>,
    id: String,
    completed: bool,
) -> CommandResult<()> {
    Ok(state.vault().set_task_completed(&id, completed)?)
}

/// Moves a task to another day (`YYYY-MM-DD`) keeping its time, or clears
/// the due date when `date` is `null`.
#[tauri::command(async)]
pub(crate) fn reschedule_task(
    state: State<'_, AppState>,
    id: String,
    date: Option<String>,
) -> CommandResult<()> {
    Ok(state.vault().reschedule_task(&id, date.as_deref())?)
}

/// Moves a task to sit just before `before` in its scope, or to the end when it is `null`.
#[tauri::command(async)]
pub(crate) fn move_task(
    state: State<'_, AppState>,
    id: String,
    before: Option<String>,
) -> CommandResult<()> {
    Ok(state.vault().move_task(&id, before.as_deref())?)
}

/// Moves a task to the Trash.
#[tauri::command(async)]
pub(crate) fn delete_task(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.vault().delete_task(&id)?)
}

#[tauri::command(async)]
pub(crate) fn restore_task(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.vault().restore_task(&id)?)
}

// ------------------------------------------------------------------ events

/// Every event, the latest start first.
#[tauri::command(async)]
pub(crate) fn list_events(state: State<'_, AppState>) -> CommandResult<Vec<Event>> {
    Ok(state.vault().events()?)
}

/// The tasks linked to an event, open ones first.
#[tauri::command(async)]
pub(crate) fn event_tasks(
    state: State<'_, AppState>,
    event_id: String,
) -> CommandResult<Vec<Task>> {
    Ok(state.vault().event_tasks(&event_id)?)
}

#[tauri::command(async)]
pub(crate) fn create_event(state: State<'_, AppState>, event: NewEvent) -> CommandResult<Event> {
    Ok(state.vault().create_event(&event)?)
}

/// Saves the event editor's form. Only fields that changed are written.
#[tauri::command(async)]
pub(crate) fn update_event(
    state: State<'_, AppState>,
    id: String,
    edit: EventEdit,
) -> CommandResult<Event> {
    Ok(state.vault().update_event(&id, &edit)?)
}

/// Sets a conference's status: attending, submitted, speaking or rejected.
#[tauri::command(async)]
pub(crate) fn set_conference_status(
    state: State<'_, AppState>,
    id: String,
    status: ConferenceStatus,
) -> CommandResult<()> {
    Ok(state.vault().set_conference_status(&id, status)?)
}

/// Moves an event and the tasks linked to it to the Trash. Returns how many
/// tasks went with it.
#[tauri::command(async)]
pub(crate) fn delete_event(state: State<'_, AppState>, id: String) -> CommandResult<u32> {
    Ok(state.vault().delete_event(&id)?)
}

/// Brings back a deleted event and the tasks deleted with it.
#[tauri::command(async)]
pub(crate) fn restore_event(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.vault().restore_event(&id)?)
}

// ------------------------------------------------------------------- trash

/// Deleted scopes, events and tasks that can still be restored.
#[tauri::command(async)]
pub(crate) fn trash(state: State<'_, AppState>) -> CommandResult<Trash> {
    Ok(state.vault().trash()?)
}

// ---------------------------------------------------------------- settings

#[tauri::command(async)]
pub(crate) fn get_settings(state: State<'_, AppState>) -> CommandResult<Settings> {
    Ok(state.vault().settings()?)
}

#[tauri::command(async)]
pub(crate) fn set_theme(state: State<'_, AppState>, theme: Theme) -> CommandResult<Settings> {
    Ok(state.vault().set_theme(theme)?)
}

/// Sets the day the calendar's weeks begin on.
#[tauri::command(async)]
pub(crate) fn set_week_start(
    state: State<'_, AppState>,
    week_start: WeekStart,
) -> CommandResult<Settings> {
    Ok(state.vault().set_week_start(week_start)?)
}

/// Sets the time zone offered for a task's or event's time, or clears it with `null`.
#[tauri::command(async)]
pub(crate) fn set_default_zone(
    state: State<'_, AppState>,
    zone: Option<String>,
) -> CommandResult<Settings> {
    Ok(state.vault().set_default_zone(zone.as_deref())?)
}
