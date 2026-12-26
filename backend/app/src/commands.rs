//! The commands the frontend can call. Each one is a thin wrapper: lock the
//! vault, call the core, convert the error. TypeScript bindings for everything
//! here are generated into `src/lib/bindings.ts`.

#![expect(
    clippy::needless_pass_by_value,
    reason = "Tauri hands a command its arguments by value"
)]

use std::sync::{Arc, Mutex, MutexGuard};

use engine::agenda::Calendar;
use engine::audit::Activity;
use engine::backups::Backups;
use engine::events::{ConferenceStatus, Event, EventEdit, NewEvent};
use engine::feeds::{Feed, FeedEdit, NewFeed, Which};
use engine::reminders::Reminder;
use engine::settings::{AssistantAccess, Settings, TextSize, Theme, TimeFormat, WeekStart};
use engine::spaces::{Icon, Removed, Space};
use engine::tags::Color;
use engine::tasks::{NewTask, Task, TaskEdit};
use engine::trash::Trash;
use engine::{Status, Vault};
use tauri::{AppHandle, State};
use tauri_plugin_autostart::ManagerExt as _;
use tauri_plugin_dialog::DialogExt;
use zeroize::Zeroizing;

use crate::assistants::{self, AssistantSetup};
use crate::error::CommandError;
use crate::feeds::{self, Fetcher};
use crate::updates::{self, UpdateStatus, Updates};

pub(crate) struct AppState {
    /// Shared with the server for assistants, which runs beside the window.
    pub(crate) vault: Arc<Mutex<Vault>>,
    /// Makes the network requests for calendar feeds.
    pub(crate) fetcher: Fetcher,
    /// Set when the vault could not be started at launch (for example a
    /// database from a newer version). The UI shows it instead of the app.
    pub(crate) startup_error: Option<String>,
}

impl AppState {
    pub(crate) fn vault(&self) -> MutexGuard<'_, Vault> {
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
    state.vault().require_unlocked()?;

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

/// The audit log, newest first: up to `limit` entries older than the one
/// with id `before`, or the latest.
#[tauri::command(async)]
pub(crate) fn activity(
    state: State<'_, AppState>,
    before: Option<u32>,
    limit: u32,
) -> CommandResult<Vec<Activity>> {
    Ok(state.vault().activity(before, limit)?)
}

/// Where the automatic backups are kept and how recent the newest is.
#[tauri::command(async)]
pub(crate) fn backups(state: State<'_, AppState>) -> CommandResult<Backups> {
    Ok(state.vault().backups()?)
}

/// Asks where to save a backup and writes one there: the database as it is
/// now, still encrypted. Returns the path, or `null` if the user cancelled.
#[tauri::command(async)]
pub(crate) fn save_backup(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<Option<String>> {
    let name = state.vault().backup_file_name();
    let Some(chosen) = app
        .dialog()
        .file()
        .set_title("Save a backup")
        .set_file_name(name)
        .add_filter("Bydyk backup", &["db"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = chosen
        .into_path()
        .map_err(|e| engine::Error::Invalid(format!("that location can't be used: {e}")))?;

    state.vault().back_up_to(&path)?;
    log::info!("saved a backup where the user chose");
    Ok(Some(path.display().to_string()))
}

/// Asks which backup file to restore. Returns its path, or `null` if the
/// user cancelled. Nothing is restored yet; see [`restore_backup`].
#[tauri::command(async)]
pub(crate) fn pick_backup(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<Option<String>> {
    let folder = state.vault().backup_dir();
    let Some(chosen) = app
        .dialog()
        .file()
        .set_title("Choose a backup to restore")
        .set_directory(folder)
        .add_filter("Bydyk backup", &["db"])
        .blocking_pick_file()
    else {
        return Ok(None);
    };
    let path = chosen
        .into_path()
        .map_err(|e| engine::Error::Invalid(format!("that file can't be used: {e}")))?;
    Ok(Some(path.display().to_string()))
}

/// Replaces everything with the backup at `path`, after putting what is
/// there now aside in the backups folder.
#[tauri::command(async)]
pub(crate) fn restore_backup(state: State<'_, AppState>, path: String) -> CommandResult<Status> {
    let mut vault = state.vault();
    vault.restore_backup(std::path::Path::new(&path))?;
    log::info!("restored a backup");
    Ok(vault.status())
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

// Spaces.

/// Live spaces, Home first, with their tags and their open-task and
/// event counts.
#[tauri::command(async)]
pub(crate) fn list_spaces(state: State<'_, AppState>) -> CommandResult<Vec<Space>> {
    Ok(state.vault().spaces()?)
}

/// Adds a space at the end of the list, with the given icon or a folder and
/// a first tag named after it. Returns its id.
#[tauri::command(async)]
pub(crate) fn create_space(
    state: State<'_, AppState>,
    name: String,
    icon: Option<Icon>,
) -> CommandResult<String> {
    Ok(state.vault().create_space_with_icon(&name, icon)?)
}

#[tauri::command(async)]
pub(crate) fn set_space_icon(
    state: State<'_, AppState>,
    id: String,
    icon: Icon,
) -> CommandResult<()> {
    Ok(state.vault().set_space_icon(&id, icon)?)
}

#[tauri::command(async)]
pub(crate) fn rename_space(
    state: State<'_, AppState>,
    id: String,
    name: String,
) -> CommandResult<()> {
    Ok(state.vault().rename_space(&id, &name)?)
}

/// Moves a space to sit just before `before`, or to the end when it is `null`.
#[tauri::command(async)]
pub(crate) fn move_space(
    state: State<'_, AppState>,
    id: String,
    before: Option<String>,
) -> CommandResult<()> {
    Ok(state.vault().move_space(&id, before.as_deref())?)
}

/// Deletes a space with every task, event and calendar feed in it. Returns
/// how many went with it.
#[tauri::command(async)]
pub(crate) fn delete_space(state: State<'_, AppState>, id: String) -> CommandResult<Removed> {
    Ok(state.vault().delete_space(&id)?)
}

/// Brings back a deleted space and the tasks and events deleted with it.
#[tauri::command(async)]
pub(crate) fn restore_space(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.vault().restore_space(&id)?)
}

/// Switches a space on or off in the calendar.
#[tauri::command(async)]
pub(crate) fn set_space_visible(
    state: State<'_, AppState>,
    id: String,
    visible: bool,
) -> CommandResult<()> {
    Ok(state.vault().set_space_visible(&id, visible)?)
}

// Tags.

/// Adds a tag at the end of a space's tags, in the given color or the first
/// free one. Returns its id.
#[tauri::command(async)]
pub(crate) fn create_tag(
    state: State<'_, AppState>,
    space_id: String,
    name: String,
    color: Option<Color>,
) -> CommandResult<String> {
    Ok(state.vault().create_tag(&space_id, &name, color)?)
}

/// Renames and recolors a tag.
#[tauri::command(async)]
pub(crate) fn update_tag(
    state: State<'_, AppState>,
    id: String,
    name: String,
    color: Color,
) -> CommandResult<()> {
    Ok(state.vault().update_tag(&id, &name, color)?)
}

/// Moves a tag to sit just before `before` among its space's tags, or to
/// the end when it is `null`. The first tag is what new items get.
#[tauri::command(async)]
pub(crate) fn move_tag(
    state: State<'_, AppState>,
    id: String,
    before: Option<String>,
) -> CommandResult<()> {
    Ok(state.vault().move_tag(&id, before.as_deref())?)
}

/// Deletes a tag. Refused while it is the only tag of its space, or of any
/// task, event or calendar feed.
#[tauri::command(async)]
pub(crate) fn delete_tag(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.vault().delete_tag(&id)?)
}

/// Brings back a deleted tag, onto everything that carried it.
#[tauri::command(async)]
pub(crate) fn restore_tag(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.vault().restore_tag(&id)?)
}

// Agenda.

/// The days `from` to `to` (`YYYY-MM-DD`, inclusive) with their tasks and
/// events. A week or a month of the calendar: of every space that is
/// switched on, or of the one space given.
#[tauri::command(async)]
pub(crate) fn calendar(
    state: State<'_, AppState>,
    from: String,
    to: String,
    space_id: Option<String>,
) -> CommandResult<Calendar> {
    let vault = state.vault();
    Ok(match space_id {
        Some(space_id) => vault.space_calendar(&space_id, &from, &to)?,
        None => vault.calendar(&from, &to)?,
    })
}

// Tasks.

/// The tasks of one space in manual order, open ones first.
#[tauri::command(async)]
pub(crate) fn space_tasks(
    state: State<'_, AppState>,
    space_id: String,
    include_completed: bool,
) -> CommandResult<Vec<Task>> {
    Ok(state.vault().space_tasks(&space_id, include_completed)?)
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

/// Marks a task done or not done. `day` (`YYYY-MM-DD`) says which day of a
/// repeating task; without one it is today.
#[tauri::command(async)]
pub(crate) fn set_task_completed(
    state: State<'_, AppState>,
    id: String,
    completed: bool,
    day: Option<String>,
) -> CommandResult<()> {
    Ok(state
        .vault()
        .set_task_completed(&id, completed, day.as_deref())?)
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

/// Moves the time to work on a task to another day (`YYYY-MM-DD`), keeping
/// the time of day.
#[tauri::command(async)]
pub(crate) fn replan_task(
    state: State<'_, AppState>,
    id: String,
    date: String,
) -> CommandResult<()> {
    Ok(state.vault().replan_task(&id, &date)?)
}

/// Moves a task to sit just before `before` in its space, or to the end when it is `null`.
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

// Events.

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

// Feeds.

/// The calendar feeds subscribed to, with how their last fetch went. The
/// addresses themselves are not included.
#[tauri::command(async)]
pub(crate) fn list_feeds(state: State<'_, AppState>) -> CommandResult<Vec<Feed>> {
    Ok(state.vault().feeds()?)
}

/// Subscribes to a calendar feed and fetches it. A fetch that fails is
/// reported on the feed, not as an error here.
#[tauri::command(async)]
pub(crate) fn create_feed(state: State<'_, AppState>, feed: NewFeed) -> CommandResult<Feed> {
    let created = state.vault().create_feed(&feed)?;
    feeds::refresh(&state, Which::One(&created.id))?;
    let feeds = state.vault().feeds()?;
    Ok(feeds
        .into_iter()
        .find(|feed| feed.id == created.id)
        .unwrap_or(created))
}

/// Saves the feed dialog's form, fetching again if the address or the
/// user's email changed.
#[tauri::command(async)]
pub(crate) fn update_feed(
    state: State<'_, AppState>,
    id: String,
    edit: FeedEdit,
) -> CommandResult<Feed> {
    let email_before = state
        .vault()
        .feeds()?
        .into_iter()
        .find(|feed| feed.id == id)
        .map(|feed| feed.email);
    let updated = state.vault().update_feed(&id, &edit)?;
    // The user's answers are read at fetch time, with the email of the moment.
    if edit.url.is_some() || email_before.as_deref() != Some(updated.email.as_str()) {
        feeds::refresh(&state, Which::One(&id))?;
    }
    let feeds = state.vault().feeds()?;
    Ok(feeds
        .into_iter()
        .find(|feed| feed.id == id)
        .unwrap_or(updated))
}

/// Moves a feed to the Trash. Its events leave the calendar.
#[tauri::command(async)]
pub(crate) fn delete_feed(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.vault().delete_feed(&id)?)
}

#[tauri::command(async)]
pub(crate) fn restore_feed(state: State<'_, AppState>, id: String) -> CommandResult<()> {
    Ok(state.vault().restore_feed(&id)?)
}

/// Fetches every feed now, or one when `id` is given, and returns the feeds
/// with the outcome.
#[tauri::command(async)]
pub(crate) fn refresh_feeds(
    state: State<'_, AppState>,
    id: Option<String>,
) -> CommandResult<Vec<Feed>> {
    let which = id.as_deref().map_or(Which::All, Which::One);
    feeds::refresh(&state, which)?;
    Ok(state.vault().feeds()?)
}

// Trash.

/// Deleted spaces, events, tasks and calendar feeds that can still be restored.
#[tauri::command(async)]
pub(crate) fn trash(state: State<'_, AppState>) -> CommandResult<Trash> {
    Ok(state.vault().trash()?)
}

// Reminders.

/// The reminders that came due while Bydyk was not running and have not
/// been dismissed, oldest first.
#[tauri::command(async)]
pub(crate) fn missed_reminders(state: State<'_, AppState>) -> CommandResult<Vec<Reminder>> {
    Ok(state.vault().missed_reminders()?)
}

#[tauri::command(async)]
pub(crate) fn dismiss_missed_reminders(state: State<'_, AppState>) -> CommandResult<()> {
    Ok(state.vault().dismiss_missed_reminders()?)
}

/// Sets the time of day (`HH:MM`) a task or event without a time is
/// reminded about.
#[tauri::command(async)]
pub(crate) fn set_reminder_time(
    state: State<'_, AppState>,
    time: String,
) -> CommandResult<Settings> {
    Ok(state.vault().set_reminder_time(&time)?)
}

/// Sets the reminders the editors offer to set in one go, as minutes before.
#[tauri::command(async)]
pub(crate) fn set_reminder_preset(
    state: State<'_, AppState>,
    minutes: Vec<u32>,
) -> CommandResult<Settings> {
    Ok(state.vault().set_reminder_preset(&minutes)?)
}

/// Sets whether closing the window leaves Bydyk running in the tray or
/// menu bar, so reminders keep coming.
#[tauri::command(async)]
pub(crate) fn set_keep_running(
    state: State<'_, AppState>,
    keep_running: bool,
) -> CommandResult<Settings> {
    Ok(state.vault().set_keep_running(keep_running)?)
}

/// Whether Bydyk starts when the user logs in. `null` where that cannot be
/// set: a development build, which must not register itself with the system.
#[tauri::command(async)]
pub(crate) fn start_at_login(app: AppHandle) -> CommandResult<Option<bool>> {
    if cfg!(debug_assertions) {
        return Ok(None);
    }
    app.autolaunch()
        .is_enabled()
        .map(Some)
        .map_err(|e| CommandError::internal(format!("could not read the login setting: {e}")))
}

/// Makes Bydyk start, or stop starting, when the user logs in. The system
/// keeps this, not the database. Returns the setting as it now is.
#[tauri::command(async)]
pub(crate) fn set_start_at_login(app: AppHandle, enabled: bool) -> CommandResult<Option<bool>> {
    if cfg!(debug_assertions) {
        return Ok(None);
    }
    let launcher = app.autolaunch();
    let changed = if enabled {
        launcher.enable()
    } else {
        launcher.disable()
    };
    changed
        .map_err(|e| CommandError::internal(format!("could not change the login setting: {e}")))?;
    start_at_login(app)
}

// Updates.

/// The version running and any newer one found. `null` in a development
/// build, which never updates itself; then updating is not offered.
#[tauri::command(async)]
pub(crate) fn update_status(app: AppHandle, updates: State<'_, Updates>) -> Option<UpdateStatus> {
    (!cfg!(debug_assertions)).then(|| updates.status(&app))
}

/// Looks for a newer version now, whatever the setting says.
#[tauri::command]
pub(crate) async fn check_for_update(app: AppHandle) -> Option<UpdateStatus> {
    if cfg!(debug_assertions) {
        return None;
    }
    Some(updates::check(&app).await)
}

/// Installs the newer version found and restarts into it. Returns only if
/// that failed; the status then says why.
#[tauri::command]
pub(crate) async fn install_update(app: AppHandle) -> Option<UpdateStatus> {
    if cfg!(debug_assertions) {
        return None;
    }
    Some(updates::install(&app).await)
}

/// Sets whether Bydyk looks for a newer version by itself.
#[tauri::command(async)]
pub(crate) fn set_check_updates(
    state: State<'_, AppState>,
    check_updates: bool,
) -> CommandResult<Settings> {
    Ok(state.vault().set_check_updates(check_updates)?)
}

/// Sets what an assistant connected to Bydyk may do.
#[tauri::command(async)]
pub(crate) fn set_assistant_access(
    state: State<'_, AppState>,
    access: AssistantAccess,
) -> CommandResult<Settings> {
    Ok(state.vault().set_assistant_access(access)?)
}

/// The command an assistant's app has to be given to reach Bydyk.
#[tauri::command(async)]
pub(crate) fn assistant_setup() -> CommandResult<AssistantSetup> {
    Ok(assistants::setup().map_err(engine::Error::from)?)
}

// Settings.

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

/// Sets how many days before its deadline a task starts to show on today
/// when it has no start date of its own.
#[tauri::command(async)]
pub(crate) fn set_lead_days(state: State<'_, AppState>, days: u32) -> CommandResult<Settings> {
    Ok(state.vault().set_lead_days(days)?)
}

/// Sets whether times are written in 24-hour form or with AM and PM.
#[tauri::command(async)]
pub(crate) fn set_time_format(
    state: State<'_, AppState>,
    time_format: TimeFormat,
) -> CommandResult<Settings> {
    Ok(state.vault().set_time_format(time_format)?)
}

/// Sets how large everything in the window is drawn.
#[tauri::command(async)]
pub(crate) fn set_text_size(
    state: State<'_, AppState>,
    text_size: TextSize,
) -> CommandResult<Settings> {
    Ok(state.vault().set_text_size(text_size)?)
}

/// Sets the time zone offered for a task's or event's time, or clears it with `null`.
#[tauri::command(async)]
pub(crate) fn set_default_zone(
    state: State<'_, AppState>,
    zone: Option<String>,
) -> CommandResult<Settings> {
    Ok(state.vault().set_default_zone(zone.as_deref())?)
}
