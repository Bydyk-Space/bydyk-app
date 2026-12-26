//! Assistants: Bydyk as a Model Context Protocol (MCP) server, so that an
//! assistant the user already has (Claude Desktop, Claude Code and other MCP
//! clients) can read and change tasks, events, spaces and tags.
//!
//! The running app is the server. It listens on a socket file in its data
//! folder, which only the user can open, and speaks MCP over each connection
//! in the protocol's stdio framing. An MCP client cannot open a socket
//! itself: it launches a command and talks over that command's standard
//! streams. That command is this same binary run as `bydyk mcp` (see
//! [`bridge`]), which does nothing but pass bytes between its standard
//! streams and the socket. So the app stays the only writer of the database
//! and the key never leaves it; Bydyk has to be running and unlocked.
//!
//! What an assistant may do is the user's choice in Settings, checked on
//! every request: nothing (the default), read only, or read and change.
//! Settings, backups, the recovery code and linked calendars' addresses are
//! not offered at all. What an assistant changes is recorded in the audit
//! log under its name, and deletions go to the Trash like the user's own.

#![expect(
    clippy::needless_pass_by_value,
    reason = "the SDK hands a tool its arguments by value"
)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::{Arc, Mutex, MutexGuard};

use engine::Vault;
use engine::dates::Due;
use engine::events::{Event, EventEdit, EventType, NewEvent, When};
use engine::settings::AssistantAccess;
use engine::spaces::Space;
use engine::tasks::{NewTask, Repeat, Task, TaskEdit};
use engine::{Error, Status};
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock};
use rmcp::service::RequestContext;
use rmcp::{RoleServer, ServerHandler, schemars, tool, tool_handler, tool_router};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::commands::AppState;

/// The argument that makes the binary a bridge to the running app.
pub const BRIDGE_ARGUMENT: &str = "mcp";

/// The app's identifier, which names its data folder. The bridge needs it
/// without starting Tauri; a test keeps it equal to `tauri.conf.json`.
const IDENTIFIER: &str = "app.bydyk";

const SOCKET_NAME: &str = "assistants.sock";

/// An assistant's name is kept in the audit log; this is as long as it gets.
const MAX_NAME_CHARS: usize = 60;

/// Tells the window that an assistant changed something, so it shows the
/// data afresh.
#[derive(Debug, Clone, Serialize, specta::Type, tauri_specta::Event)]
pub(crate) struct DataChanged;

/// What an MCP client is told to launch, for Settings to show.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct AssistantSetup {
    /// This binary's path.
    pub(crate) command: String,
    pub(crate) args: Vec<String>,
}

pub(crate) fn setup() -> std::io::Result<AssistantSetup> {
    Ok(AssistantSetup {
        command: std::env::current_exe()?.display().to_string(),
        args: vec![BRIDGE_ARGUMENT.to_string()],
    })
}

/// Where the app listens for assistants.
fn socket_path(data_dir: &Path) -> PathBuf {
    data_dir.join(SOCKET_NAME)
}

/// Starts listening for assistants, for as long as the app runs.
#[cfg(unix)]
pub(crate) fn serve(app: &AppHandle, data_dir: &Path) {
    use tauri_specta::Event as _;

    let window = app.clone();
    let assistant = Assistant {
        vault: Arc::clone(&app.state::<AppState>().vault),
        changed: Arc::new(move || {
            if let Err(e) = DataChanged.emit(&window) {
                log::warn!("could not tell the window that an assistant changed data: {e}");
            }
        }),
    };
    let path = socket_path(data_dir);
    tauri::async_runtime::spawn(async move {
        match bind(&path) {
            Ok(listener) => {
                log::info!("listening for assistants on {}", path.display());
                if let Err(e) = accept(listener, assistant).await {
                    log::warn!("assistants can no longer connect: {e}");
                }
            }
            Err(e) => log::warn!("assistants cannot connect: {e}"),
        }
    });
}

#[cfg(not(unix))]
pub(crate) fn serve(_app: &AppHandle, _data_dir: &Path) {
    log::info!("assistants cannot connect on this system yet");
}

/// Makes the socket at `path`, which only the user may connect to.
#[cfg(unix)]
fn bind(path: &Path) -> std::io::Result<tokio::net::UnixListener> {
    use std::os::unix::fs::PermissionsExt;

    // A socket file left by an earlier run would refuse the address.
    match std::fs::remove_file(path) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let listener = tokio::net::UnixListener::bind(path)?;
    // Whatever the folder allows.
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(listener)
}

/// Speaks MCP with everyone who connects, each on a task of its own.
#[cfg(unix)]
async fn accept(listener: tokio::net::UnixListener, assistant: Assistant) -> std::io::Result<()> {
    use rmcp::ServiceExt;

    loop {
        let (stream, _) = listener.accept().await?;
        let assistant = assistant.clone();
        tokio::spawn(async move {
            match assistant.serve(stream).await {
                Ok(running) => {
                    if let Err(e) = running.waiting().await {
                        log::debug!("an assistant's connection ended badly: {e}");
                    }
                }
                Err(e) => log::debug!("an assistant connected and did not start: {e}"),
            }
        });
    }
}

/// `bydyk mcp`: passes bytes between the standard streams and the running
/// app's socket until either side closes. This is what an MCP client
/// launches.
#[cfg(unix)]
#[expect(
    clippy::print_stderr,
    reason = "standard output carries the protocol; this is all a client's log gets"
)]
pub fn bridge() -> ExitCode {
    use std::io::Write as _;
    use std::net::Shutdown;
    use std::os::unix::net::UnixStream;

    let Some(app_data_dir) = dirs::data_dir().map(|dir| dir.join(IDENTIFIER)) else {
        eprintln!("bydyk: cannot tell where Bydyk keeps its data");
        return ExitCode::FAILURE;
    };
    let path = socket_path(&crate::data_dir(app_data_dir));
    let mut from_app = match UnixStream::connect(&path) {
        Ok(stream) => stream,
        Err(e) => {
            eprintln!(
                "bydyk: Bydyk is not running, so there is nothing to connect to ({e}). \
                 Open Bydyk and try again."
            );
            return ExitCode::FAILURE;
        }
    };
    let mut to_app = match from_app.try_clone() {
        Ok(stream) => stream,
        Err(e) => {
            eprintln!("bydyk: {e}");
            return ExitCode::FAILURE;
        }
    };

    // What the client writes goes to the app; when the client closes its
    // end, the app is told, and closes its own.
    std::thread::spawn(move || {
        let _ = std::io::copy(&mut std::io::stdin().lock(), &mut to_app);
        let _ = to_app.shutdown(Shutdown::Write);
    });
    let mut out = std::io::stdout().lock();
    let copied = std::io::copy(&mut from_app, &mut out).and_then(|_| out.flush());
    match copied {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("bydyk: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(not(unix))]
#[expect(
    clippy::print_stderr,
    reason = "standard output carries the protocol; this is all a client's log gets"
)]
pub fn bridge() -> ExitCode {
    eprintln!("bydyk: assistants cannot connect on this system yet");
    ExitCode::FAILURE
}

/// What a connected assistant works with.
#[derive(Clone)]
struct Assistant {
    vault: Arc<Mutex<Vault>>,
    /// Called after a change, so that the window shows the data afresh.
    changed: Arc<dyn Fn() + Send + Sync>,
}

/// What a tool answers: its result, or why it is refused.
type Reply = CallToolResult;

/// Why a request is refused, in words the assistant can pass on to the user.
fn refusal(vault: &Vault, changing: bool) -> Option<&'static str> {
    if !matches!(vault.status(), Status::Ready { .. }) {
        return Some(
            "Bydyk is locked or not set up yet. Open Bydyk and unlock it, then try again.",
        );
    }
    match vault.assistant_access() {
        AssistantAccess::Off => Some(
            "Bydyk does not let assistants in. The user can allow it in Bydyk under \
             Settings > Assistants.",
        ),
        AssistantAccess::ReadOnly if changing => Some(
            "Bydyk lets assistants read but not change anything. The user can allow changes \
             in Bydyk under Settings > Assistants.",
        ),
        AssistantAccess::ReadOnly | AssistantAccess::ReadAndChange => None,
    }
}

fn refuse(message: impl Into<String>) -> Reply {
    CallToolResult::error(vec![ContentBlock::text(message.into())])
}

fn answer<T: Serialize>(value: &T) -> Reply {
    match serde_json::to_string_pretty(value) {
        Ok(text) => CallToolResult::success(vec![ContentBlock::text(text)]),
        Err(e) => refuse(format!("Bydyk could not write its answer: {e}")),
    }
}

/// The name the client gave itself, for the audit log.
fn client_name(context: &RequestContext<RoleServer>) -> String {
    let name = context
        .client_info()
        .map_or_else(String::new, |info| info.title.unwrap_or(info.name));
    let name: String = name
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME_CHARS)
        .collect();
    let name = name.trim();
    if name.is_empty() {
        "An assistant".to_string()
    } else {
        name.to_string()
    }
}

/// One of a fixed set of choices, by the name the engine stores it under.
fn choice<T: DeserializeOwned>(what: &str, name: &str) -> engine::Result<T> {
    serde_json::from_value(serde_json::Value::String(name.to_string()))
        .map_err(|_| Error::Invalid(format!("{name:?} is not a {what}")))
}

/// A given text, with an empty one meaning "none".
fn given(text: String) -> Option<String> {
    (!text.trim().is_empty()).then_some(text)
}

/// A date with an optional time and zone after an edit: `date` replaces the
/// date (empty removes it all), `time` and `zone` replace theirs (empty
/// removes them). What is not given stays.
fn revised(
    current: Option<Due>,
    date: Option<String>,
    time: Option<String>,
    zone: Option<String>,
) -> engine::Result<Option<Due>> {
    let mut due = match (date, current) {
        (Some(date), _) if date.trim().is_empty() => return Ok(None),
        (Some(date), Some(current)) => Due { date, ..current },
        (Some(date), None) => Due {
            date,
            time: None,
            zone: None,
        },
        (None, Some(current)) => current,
        (None, None) if time.is_some() || zone.is_some() => {
            return Err(Error::Invalid("a time needs a date".into()));
        }
        (None, None) => return Ok(None),
    };
    if let Some(time) = time {
        due.time = given(time);
    }
    if let Some(zone) = zone {
        due.zone = given(zone);
    }
    if due.time.is_none() {
        due.zone = None;
    }
    Ok(Some(due))
}

fn space_of(vault: &Vault, id: &str) -> engine::Result<Space> {
    vault
        .spaces()?
        .into_iter()
        .find(|space| space.id == id)
        .ok_or(Error::NotFound("space"))
}

fn every_task(vault: &Vault, include_completed: bool) -> engine::Result<Vec<Task>> {
    let mut tasks = Vec::new();
    for space in vault.spaces()? {
        tasks.extend(vault.space_tasks(&space.id, include_completed)?);
    }
    Ok(tasks)
}

impl Assistant {
    fn vault(&self) -> MutexGuard<'_, Vault> {
        self.vault
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Answers from the data, if assistants may read it.
    fn read<T: Serialize>(&self, work: impl FnOnce(&Vault) -> engine::Result<T>) -> Reply {
        let vault = self.vault();
        if let Some(why) = refusal(&vault, false) {
            return refuse(why);
        }
        match work(&vault) {
            Ok(value) => answer(&value),
            Err(e) => refuse(e.to_string()),
        }
    }

    /// Changes the data, if assistants may, in the client's name; the window
    /// is then told to show the data afresh.
    fn change<T: Serialize>(
        &self,
        context: &RequestContext<RoleServer>,
        work: impl FnOnce(&mut Vault) -> engine::Result<T>,
    ) -> Reply {
        let done = {
            let mut vault = self.vault();
            if let Some(why) = refusal(&vault, true) {
                return refuse(why);
            }
            vault.as_assistant(&client_name(context), work)
        };
        match done {
            Ok(value) => {
                (self.changed)();
                answer(&value)
            }
            Err(e) => refuse(e.to_string()),
        }
    }
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct ListTasks {
    /// Only the tasks of the space with this id. Without it, every space's.
    space_id: Option<String>,
    /// Also list tasks that are done. Left out, only open tasks are listed.
    #[serde(default)]
    include_completed: bool,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct Days {
    /// The first day, as YYYY-MM-DD.
    from: String,
    /// The last day, as YYYY-MM-DD.
    to: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct ListEvents {
    /// Leave out events that end before this day (YYYY-MM-DD).
    from: Option<String>,
    /// Leave out events that start after this day (YYYY-MM-DD).
    to: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct Search {
    /// Words to look for in titles, notes and locations. Letter case does not matter.
    query: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct ById {
    /// The item's id, as the list and search tools give it.
    id: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct AddTask {
    title: String,
    /// The space to put it in, by id. Without it, the Home space.
    space_id: Option<String>,
    /// Ids of tags of that space. Without any, the space's first tag.
    #[serde(default)]
    tag_ids: Vec<String>,
    /// When it is due, as YYYY-MM-DD.
    due_date: Option<String>,
    /// The time it is due, as HH:MM (24-hour). Needs `due_date`.
    due_time: Option<String>,
    /// The IANA time zone `due_time` is in, such as "Europe/Kyiv". Without
    /// it the time means that time wherever the user is.
    due_zone: Option<String>,
    /// The day work on it starts (YYYY-MM-DD); it is not shown before then.
    start_date: Option<String>,
    /// The day the user means to work on it (YYYY-MM-DD), apart from the due date.
    work_date: Option<String>,
    /// The time to work on it, as HH:MM. Needs `work_date`.
    work_time: Option<String>,
    /// "daily", "weekdays" or "weekly": worked on anew each such day from
    /// `work_date` on. Needs `work_date`.
    repeat: Option<String>,
    notes: Option<String>,
    /// The id of an event this task belongs to.
    event_id: Option<String>,
    /// Reminders, as minutes before the task's time: 10, or 1440 for a day before.
    #[serde(default)]
    reminders: Vec<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct UpdateTask {
    id: String,
    title: Option<String>,
    /// Empty to remove the notes.
    notes: Option<String>,
    /// The tags it should carry, replacing those it has: ids of tags of its space.
    tag_ids: Option<Vec<String>>,
    /// YYYY-MM-DD, or empty to remove the due date and time.
    due_date: Option<String>,
    /// HH:MM, or empty to remove the time.
    due_time: Option<String>,
    /// An IANA time zone, or empty to remove it.
    due_zone: Option<String>,
    /// YYYY-MM-DD, or empty to remove it.
    start_date: Option<String>,
    /// YYYY-MM-DD, or empty to remove the day and time to work on it.
    work_date: Option<String>,
    /// HH:MM, or empty to remove the time.
    work_time: Option<String>,
    /// "daily", "weekdays" or "weekly", or empty to stop it repeating.
    repeat: Option<String>,
    /// An event's id, or empty to unlink the task from its event.
    event_id: Option<String>,
    /// Minutes before, replacing the reminders it has.
    reminders: Option<Vec<u32>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct CompleteTask {
    id: String,
    /// False marks it not done again. Left out, the task is marked done.
    completed: Option<bool>,
    /// For a repeating task, the day (YYYY-MM-DD) it was done; today without it.
    day: Option<String>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct AddEvent {
    title: String,
    /// The first day, as YYYY-MM-DD.
    start_date: String,
    /// The last day, as YYYY-MM-DD. Without it, the event is on one day.
    end_date: Option<String>,
    /// HH:MM (24-hour). Without both times, the event lasts all day.
    start_time: Option<String>,
    /// HH:MM. Needs `start_time`.
    end_time: Option<String>,
    /// The IANA time zone the times are in. Without it they mean those times
    /// wherever the user is.
    zone: Option<String>,
    /// The space to put it in, by id. Without it, the Home space.
    space_id: Option<String>,
    /// Ids of tags of that space. Without any, the space's first tag.
    #[serde(default)]
    tag_ids: Vec<String>,
    location: Option<String>,
    notes: Option<String>,
    /// "meeting", "appointment", "conference" or "other" (the default).
    event_type: Option<String>,
    /// Reminders, as minutes before it starts.
    #[serde(default)]
    reminders: Vec<u32>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct UpdateEvent {
    id: String,
    title: Option<String>,
    /// Empty to remove the notes.
    notes: Option<String>,
    /// Empty to remove the location.
    location: Option<String>,
    /// The tags it should carry, replacing those it has.
    tag_ids: Option<Vec<String>>,
    /// YYYY-MM-DD.
    start_date: Option<String>,
    /// YYYY-MM-DD.
    end_date: Option<String>,
    /// HH:MM, or empty (together with `end_time`) to make it last all day.
    start_time: Option<String>,
    /// HH:MM, or empty.
    end_time: Option<String>,
    /// An IANA time zone, or empty to remove it.
    zone: Option<String>,
    /// "meeting", "appointment", "conference" or "other".
    event_type: Option<String>,
    /// Minutes before, replacing the reminders it has.
    reminders: Option<Vec<u32>>,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct Named {
    name: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct Rename {
    id: String,
    name: String,
}

#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(crate = "rmcp::schemars")]
struct AddTag {
    /// The id of the space the tag belongs to.
    space_id: String,
    name: String,
}

#[derive(Debug, Serialize)]
struct Found {
    tasks: Vec<Task>,
    events: Vec<Event>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct Deleted {
    #[serde(rename = "deleted")]
    id: String,
    /// Tasks that went to the Trash with an event.
    #[serde(skip_serializing_if = "Option::is_none")]
    tasks_deleted_with_it: Option<u32>,
    note: &'static str,
}

const IN_TRASH: &str = "It is in Bydyk's Trash, where the user can restore it for 30 days.";

#[tool_router]
impl Assistant {
    #[tool(
        description = "List the user's spaces (such as Home or Work) with their tags and how much is in each. Tasks and events belong to a space and carry one or more of its tags. Use the ids given here with the other tools.",
        annotations(read_only_hint = true)
    )]
    fn list_spaces(&self) -> Reply {
        self.read(Vault::spaces)
    }

    #[tool(
        description = "List tasks, open ones unless asked otherwise, from one space or all. Dates are YYYY-MM-DD and times HH:MM.",
        annotations(read_only_hint = true)
    )]
    fn list_tasks(&self, Parameters(ask): Parameters<ListTasks>) -> Reply {
        self.read(|vault| match &ask.space_id {
            Some(space) => vault.space_tasks(space, ask.include_completed),
            None => every_task(vault, ask.include_completed),
        })
    }

    #[tool(
        description = "List the user's own events, the latest start first, optionally only those within a range of days. Events from linked calendars are not included: get_calendar shows those.",
        annotations(read_only_hint = true)
    )]
    fn list_events(&self, Parameters(ask): Parameters<ListEvents>) -> Reply {
        self.read(|vault| {
            let mut events = vault.events()?;
            events.retain(|event| {
                ask.from
                    .as_ref()
                    .is_none_or(|from| event.when.end_date >= *from)
                    && ask
                        .to
                        .as_ref()
                        .is_none_or(|to| event.when.start_date <= *to)
            });
            Ok(events)
        })
    }

    #[tool(
        description = "The calendar for a range of days: for each day, the tasks due or planned, the user's events, and events from linked calendars (which are read-only). This is the user's schedule as Bydyk shows it.",
        annotations(read_only_hint = true)
    )]
    fn get_calendar(&self, Parameters(days): Parameters<Days>) -> Reply {
        self.read(|vault| vault.calendar(&days.from, &days.to))
    }

    #[tool(
        description = "Find tasks (done ones included) and events whose title, notes or location contain the given text.",
        annotations(read_only_hint = true)
    )]
    fn search(&self, Parameters(ask): Parameters<Search>) -> Reply {
        let wanted = ask.query.trim().to_lowercase();
        if wanted.is_empty() {
            return refuse("Give some text to look for.");
        }
        self.read(|vault| {
            let has = |text: &str| text.to_lowercase().contains(&wanted);
            let mut tasks = every_task(vault, true)?;
            tasks.retain(|task| has(&task.title) || has(&task.notes));
            let mut events = vault.events()?;
            events.retain(|event| has(&event.title) || has(&event.notes) || has(&event.location));
            Ok(Found { tasks, events })
        })
    }

    #[tool(
        description = "Add a task. Only the title is required. Returns the task as saved.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn add_task(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(new): Parameters<AddTask>,
    ) -> Reply {
        self.change(&context, |vault| {
            let repeat = new
                .repeat
                .and_then(given)
                .map(|name| choice::<Repeat>("way to repeat", &name))
                .transpose()?;
            vault.create_task(&NewTask {
                title: new.title,
                space_id: new.space_id,
                tags: new.tag_ids,
                due: revised(None, new.due_date, new.due_time, new.due_zone)?,
                start_date: new.start_date.and_then(given),
                work: revised(None, new.work_date, new.work_time, None)?,
                repeat,
                notes: new.notes,
                event_id: new.event_id.and_then(given),
                reminders: new.reminders,
                due_at_cfp: false,
            })
        })
    }

    #[tool(
        description = "Change a task. Give only what should change; everything else stays as it is. Returns the task as saved.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    fn update_task(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(change): Parameters<UpdateTask>,
    ) -> Reply {
        self.change(&context, |vault| {
            let task = vault.task(&change.id)?;
            let repeat = match change.repeat {
                None => task.repeat,
                Some(name) => given(name)
                    .map(|name| choice::<Repeat>("way to repeat", &name))
                    .transpose()?,
            };
            let edit = TaskEdit {
                title: change.title.unwrap_or(task.title),
                notes: change.notes.unwrap_or(task.notes),
                tags: change.tag_ids.unwrap_or(task.tags),
                due: revised(task.due, change.due_date, change.due_time, change.due_zone)?,
                start_date: match change.start_date {
                    None => task.start_date,
                    Some(date) => given(date),
                },
                work: revised(task.work, change.work_date, change.work_time, None)?,
                repeat,
                event_id: match change.event_id {
                    None => task.event_id,
                    Some(id) => given(id),
                },
                reminders: change.reminders.unwrap_or(task.reminders),
                due_at_cfp: task.due_at_cfp,
            };
            vault.update_task(&change.id, &edit)
        })
    }

    #[tool(
        description = "Mark a task done, or not done again. Returns the task as it is then.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    fn complete_task(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(ask): Parameters<CompleteTask>,
    ) -> Reply {
        self.change(&context, |vault| {
            vault.set_task_completed(&ask.id, ask.completed.unwrap_or(true), ask.day.as_deref())?;
            vault.task(&ask.id)
        })
    }

    #[tool(
        description = "Delete a task. It goes to Bydyk's Trash, where the user can restore it for 30 days.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true
        )
    )]
    fn delete_task(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(ask): Parameters<ById>,
    ) -> Reply {
        self.change(&context, |vault| {
            vault.delete_task(&ask.id)?;
            Ok(Deleted {
                id: ask.id,
                tasks_deleted_with_it: None,
                note: IN_TRASH,
            })
        })
    }

    #[tool(
        description = "Add an event to the user's calendar: whole days, or from a start time to an end time. Returns the event as saved.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn add_event(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(new): Parameters<AddEvent>,
    ) -> Reply {
        self.change(&context, |vault| {
            let event_type = new
                .event_type
                .and_then(given)
                .map(|name| choice::<EventType>("type of event", &name))
                .transpose()?
                .unwrap_or_default();
            vault.create_event(&NewEvent {
                title: new.title,
                space_id: new.space_id,
                tags: new.tag_ids,
                when: When {
                    end_date: new
                        .end_date
                        .and_then(given)
                        .unwrap_or_else(|| new.start_date.clone()),
                    start_date: new.start_date,
                    start_time: new.start_time.and_then(given),
                    end_time: new.end_time.and_then(given),
                    zone: new.zone.and_then(given),
                },
                location: new.location,
                notes: new.notes,
                event_type,
                reminders: new.reminders,
                cfp: None,
            })
        })
    }

    #[tool(
        description = "Change an event. Give only what should change; everything else stays as it is. Returns the event as saved.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    fn update_event(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(change): Parameters<UpdateEvent>,
    ) -> Reply {
        self.change(&context, |vault| {
            let event = vault.event(&change.id)?;
            let event_type = match change.event_type.and_then(given) {
                None => event.event_type,
                Some(name) => choice::<EventType>("type of event", &name)?,
            };
            let was = event.when;
            let edit = EventEdit {
                title: change.title.unwrap_or(event.title),
                notes: change.notes.unwrap_or(event.notes),
                location: change.location.unwrap_or(event.location),
                tags: change.tag_ids.unwrap_or(event.tags),
                when: When {
                    start_date: change.start_date.and_then(given).unwrap_or(was.start_date),
                    end_date: change.end_date.and_then(given).unwrap_or(was.end_date),
                    start_time: change.start_time.map_or(was.start_time, given),
                    end_time: change.end_time.map_or(was.end_time, given),
                    zone: change.zone.map_or(was.zone, given),
                },
                event_type,
                conference_status: event.conference_status,
                reminders: change.reminders.unwrap_or(event.reminders),
                cfp: event.cfp,
            };
            vault.update_event(&change.id, &edit)
        })
    }

    #[tool(
        description = "Delete an event, together with the tasks linked to it. They go to Bydyk's Trash, where the user can restore them for 30 days.",
        annotations(
            read_only_hint = false,
            destructive_hint = true,
            idempotent_hint = true
        )
    )]
    fn delete_event(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(ask): Parameters<ById>,
    ) -> Reply {
        self.change(&context, |vault| {
            let tasks = vault.delete_event(&ask.id)?;
            Ok(Deleted {
                id: ask.id,
                tasks_deleted_with_it: Some(tasks),
                note: IN_TRASH,
            })
        })
    }

    #[tool(
        description = "Add a space: a place for the tasks and events of one part of life, such as Work. It gets a first tag of the same name. Returns the space.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn add_space(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(new): Parameters<Named>,
    ) -> Reply {
        self.change(&context, |vault| {
            let id = vault.create_space(&new.name)?;
            space_of(vault, &id)
        })
    }

    #[tool(
        description = "Rename a space. Returns the space.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    fn rename_space(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(ask): Parameters<Rename>,
    ) -> Reply {
        self.change(&context, |vault| {
            vault.rename_space(&ask.id, &ask.name)?;
            space_of(vault, &ask.id)
        })
    }

    #[tool(
        description = "Add a tag to a space. Returns the space with its tags.",
        annotations(read_only_hint = false, destructive_hint = false)
    )]
    fn add_tag(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(new): Parameters<AddTag>,
    ) -> Reply {
        self.change(&context, |vault| {
            vault.create_tag(&new.space_id, &new.name, None)?;
            space_of(vault, &new.space_id)
        })
    }

    #[tool(
        description = "Rename a tag, keeping its color. Returns its space with its tags.",
        annotations(
            read_only_hint = false,
            destructive_hint = false,
            idempotent_hint = true
        )
    )]
    fn rename_tag(
        &self,
        context: RequestContext<RoleServer>,
        Parameters(ask): Parameters<Rename>,
    ) -> Reply {
        self.change(&context, |vault| {
            let tag = vault
                .spaces()?
                .into_iter()
                .flat_map(|space| space.tags)
                .find(|tag| tag.id == ask.id)
                .ok_or(Error::NotFound("tag"))?;
            vault.update_tag(&ask.id, &ask.name, tag.color)?;
            space_of(vault, &tag.space_id)
        })
    }
}

#[tool_handler(
    name = "bydyk",
    instructions = "Bydyk is the user's own task manager and calendar, on their computer. Tasks and events live in spaces (such as Home or Work) and carry tags of their space. Start with list_spaces to learn the ids. Dates are YYYY-MM-DD, times HH:MM in 24-hour form, and a time without a zone means that time wherever the user is. What you can do is the user's choice in Bydyk's Settings: if a tool is refused, tell the user what it said. Deleted items go to Bydyk's Trash and can be restored there for 30 days."
)]
#[expect(clippy::unused_async_trait_impl, reason = "written by the SDK's macro")]
impl ServerHandler for Assistant {}

#[cfg(test)]
mod tests {
    use super::*;

    fn due(date: &str, time: Option<&str>, zone: Option<&str>) -> Due {
        Due {
            date: date.into(),
            time: time.map(Into::into),
            zone: zone.map(Into::into),
        }
    }

    /// The bridge finds the data folder by the identifier, without Tauri.
    #[test]
    fn the_identifier_is_the_one_in_the_configuration() {
        let config: serde_json::Value =
            serde_json::from_str(include_str!("../tauri.conf.json")).expect("tauri.conf.json");
        assert_eq!(config["identifier"], IDENTIFIER);
    }

    #[test]
    fn an_edit_changes_only_what_is_given_and_empty_removes() {
        let was = Some(due("2026-12-20", Some("15:30"), Some("Europe/Kyiv")));
        let some = |text: &str| Some(text.to_string());

        // Nothing given: nothing changes.
        assert_eq!(revised(was.clone(), None, None, None).expect("same"), was);
        // A new day keeps the time and zone.
        assert_eq!(
            revised(was.clone(), some("2026-12-22"), None, None).expect("moved"),
            Some(due("2026-12-22", Some("15:30"), Some("Europe/Kyiv")))
        );
        // No time: no zone either.
        assert_eq!(
            revised(was.clone(), None, some(""), None).expect("untimed"),
            Some(due("2026-12-20", None, None))
        );
        // An empty date removes it all.
        assert_eq!(revised(was, some(""), None, None).expect("removed"), None);
        // A time alone has nothing to attach to.
        assert!(revised(None, None, some("09:00"), None).is_err());
        assert_eq!(revised(None, None, None, None).expect("none"), None);
    }

    /// A client on the other end of the socket, speaking the protocol as
    /// text lines, the way a real one does through `bydyk mcp`.
    #[cfg(unix)]
    mod over_the_socket {
        use std::sync::atomic::{AtomicU32, Ordering};
        use std::time::Duration;

        use engine::keystore::MemoryKeyStore;
        use serde_json::{Value, json};
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines};
        use tokio::net::UnixStream;
        use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};

        use super::super::*;

        struct Client {
            dir: tempfile::TempDir,
            vault: Arc<Mutex<Vault>>,
            /// How often the window was told that something changed.
            changes: Arc<AtomicU32>,
            lines: Lines<BufReader<OwnedReadHalf>>,
            write: OwnedWriteHalf,
            sent: u64,
            /// Sent with every request, for a client that does not start
            /// with `initialize`.
            meta: Option<Value>,
        }

        /// A Bydyk with one task, allowing assistants `access`, and a client
        /// connected to it that has not said anything yet.
        async fn connect(access: AssistantAccess) -> Client {
            let dir = tempfile::tempdir().expect("tempdir");
            let mut vault = Vault::new(dir.path().join("data"), MemoryKeyStore::new());
            vault.start().expect("start");
            vault.create(None).expect("create");
            vault.set_assistant_access(access).expect("access");
            vault
                .create_task(&NewTask {
                    title: "Water the plants".into(),
                    ..NewTask::default()
                })
                .expect("task");
            let vault = Arc::new(Mutex::new(vault));
            let changes = Arc::new(AtomicU32::new(0));
            let counted = Arc::clone(&changes);
            let assistant = Assistant {
                vault: Arc::clone(&vault),
                changed: Arc::new(move || {
                    counted.fetch_add(1, Ordering::SeqCst);
                }),
            };

            let path = socket_path(dir.path());
            let listener = bind(&path).expect("bind");
            tokio::spawn(accept(listener, assistant));
            let (read, write) = UnixStream::connect(&path)
                .await
                .expect("connect")
                .into_split();
            Client {
                dir,
                vault,
                changes,
                lines: BufReader::new(read).lines(),
                write,
                sent: 0,
                meta: None,
            }
        }

        impl Client {
            async fn send(&mut self, message: &Value) {
                let mut line = message.to_string();
                line.push('\n');
                self.write.write_all(line.as_bytes()).await.expect("write");
            }

            /// Sends a request and waits for its answer: the `result`, or
            /// the whole message when it is an error.
            async fn request(&mut self, method: &str, mut params: Value) -> Value {
                self.sent += 1;
                let id = self.sent;
                if let Some(meta) = &self.meta {
                    params["_meta"] = meta.clone();
                }
                self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))
                    .await;
                loop {
                    let line =
                        tokio::time::timeout(Duration::from_secs(10), self.lines.next_line())
                            .await
                            .expect("an answer in time")
                            .expect("read")
                            .expect("the connection stays open");
                    let message: Value = serde_json::from_str(&line).expect("a JSON message");
                    if message["id"] == id {
                        return message.get("result").cloned().unwrap_or(message);
                    }
                }
            }

            /// The handshake of clients from before the 2026-07-28 protocol.
            async fn initialize(&mut self) -> Value {
                let hello = self
                    .request(
                        "initialize",
                        json!({
                            "protocolVersion": "2025-06-18",
                            "capabilities": {},
                            "clientInfo": {"name": "test-client", "title": "Test Client", "version": "1.0"},
                        }),
                    )
                    .await;
                self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))
                    .await;
                hello
            }

            /// Calls a tool: whether it was refused, and what it said.
            async fn call(&mut self, tool: &str, arguments: Value) -> (bool, String) {
                let result = self
                    .request("tools/call", json!({"name": tool, "arguments": arguments}))
                    .await;
                let text = result["content"][0]["text"]
                    .as_str()
                    .unwrap_or_else(|| panic!("no text in {result}"))
                    .to_string();
                (result["isError"] == true, text)
            }

            /// Calls a tool that must work and answer with JSON.
            async fn ask(&mut self, tool: &str, arguments: Value) -> Value {
                let (refused, text) = self.call(tool, arguments).await;
                assert!(!refused, "{tool} was refused: {text}");
                serde_json::from_str(&text).expect("JSON from the tool")
            }

            fn changes(&self) -> u32 {
                self.changes.load(Ordering::SeqCst)
            }
        }

        #[tokio::test]
        async fn a_client_is_greeted_and_offered_the_tools() {
            let mut client = connect(AssistantAccess::ReadOnly).await;
            let hello = client.initialize().await;
            assert_eq!(hello["serverInfo"]["name"], "bydyk");
            assert_eq!(hello["serverInfo"]["version"], env!("CARGO_PKG_VERSION"));
            assert!(hello["capabilities"]["tools"].is_object(), "{hello}");

            let listed = client.request("tools/list", json!({})).await;
            let mut names: Vec<&str> = listed["tools"]
                .as_array()
                .expect("tools")
                .iter()
                .map(|tool| tool["name"].as_str().expect("name"))
                .collect();
            names.sort_unstable();
            assert_eq!(
                names,
                [
                    "add_event",
                    "add_space",
                    "add_tag",
                    "add_task",
                    "complete_task",
                    "delete_event",
                    "delete_task",
                    "get_calendar",
                    "list_events",
                    "list_spaces",
                    "list_tasks",
                    "rename_space",
                    "rename_tag",
                    "search",
                    "update_event",
                    "update_task",
                ]
            );
            // Each says what it takes and whether it only reads.
            let add_task = listed["tools"]
                .as_array()
                .expect("tools")
                .iter()
                .find(|tool| tool["name"] == "add_task")
                .expect("add_task");
            assert_eq!(add_task["inputSchema"]["required"], json!(["title"]));
            assert_eq!(add_task["annotations"]["readOnlyHint"], false);
        }

        #[tokio::test]
        async fn nothing_is_given_until_the_user_allows_it() {
            let mut client = connect(AssistantAccess::Off).await;
            client.initialize().await;
            for (tool, arguments) in [
                ("list_spaces", json!({})),
                ("list_tasks", json!({})),
                ("search", json!({"query": "plants"})),
                ("add_task", json!({"title": "Sneak in"})),
            ] {
                let (refused, said) = client.call(tool, arguments).await;
                assert!(refused, "{tool} answered: {said}");
                assert!(said.contains("Settings > Assistants"), "{said}");
                assert!(!said.contains("Water the plants"), "{said}");
            }
            assert_eq!(client.changes(), 0);
        }

        #[tokio::test]
        async fn reading_alone_lets_nothing_change() {
            let mut client = connect(AssistantAccess::ReadOnly).await;
            client.initialize().await;
            let tasks = client.ask("list_tasks", json!({})).await;
            assert_eq!(tasks[0]["title"], "Water the plants");
            let id = tasks[0]["id"].as_str().expect("id").to_string();

            for (tool, arguments) in [
                ("add_task", json!({"title": "Sneak in"})),
                ("update_task", json!({"id": id, "title": "Changed"})),
                ("complete_task", json!({"id": id})),
                ("delete_task", json!({"id": id})),
                ("add_space", json!({"name": "Mine now"})),
            ] {
                let (refused, said) = client.call(tool, arguments).await;
                assert!(refused, "{tool} answered: {said}");
                assert!(said.contains("read but not change"), "{said}");
            }
            let tasks = client.ask("list_tasks", json!({})).await;
            assert_eq!(tasks.as_array().expect("tasks").len(), 1);
            assert_eq!(tasks[0]["title"], "Water the plants");
            assert_eq!(client.changes(), 0);
        }

        #[tokio::test]
        async fn with_changes_allowed_a_task_is_added_edited_done_and_deleted() {
            let mut client = connect(AssistantAccess::ReadAndChange).await;
            client.initialize().await;

            let added = client
                .ask(
                    "add_task",
                    json!({"title": "Call the dentist", "due_date": "2027-01-12", "due_time": "15:30"}),
                )
                .await;
            let id = added["id"].as_str().expect("id").to_string();
            assert_eq!(added["title"], "Call the dentist");
            assert_eq!(added["due"]["date"], "2027-01-12");
            assert_eq!(added["due"]["time"], "15:30");
            assert_eq!(client.changes(), 1);

            // Only what is given changes.
            let moved = client
                .ask(
                    "update_task",
                    json!({"id": id, "due_date": "2027-01-14", "notes": "Ask about X-rays"}),
                )
                .await;
            assert_eq!(moved["title"], "Call the dentist");
            assert_eq!(moved["due"]["date"], "2027-01-14");
            assert_eq!(moved["due"]["time"], "15:30");
            assert_eq!(moved["notes"], "Ask about X-rays");
            let untimed = client
                .ask("update_task", json!({"id": id, "due_time": ""}))
                .await;
            assert_eq!(untimed["due"]["date"], "2027-01-14");
            assert_eq!(untimed["due"]["time"], Value::Null);

            let found = client.ask("search", json!({"query": "x-RAYS"})).await;
            assert_eq!(found["tasks"][0]["id"], id.as_str());
            let days = client
                .ask(
                    "get_calendar",
                    json!({"from": "2027-01-14", "to": "2027-01-14"}),
                )
                .await;
            assert!(days.to_string().contains("Call the dentist"), "{days}");

            let done = client.ask("complete_task", json!({"id": id})).await;
            assert_eq!(done["completed"], true);
            let open = client.ask("list_tasks", json!({})).await;
            assert!(!open.to_string().contains("Call the dentist"), "{open}");

            let deleted = client.ask("delete_task", json!({"id": id})).await;
            assert!(deleted["note"].as_str().expect("note").contains("Trash"));
            let all = client
                .ask("list_tasks", json!({"include_completed": true}))
                .await;
            assert!(!all.to_string().contains("Call the dentist"), "{all}");
            // It is in the Trash, where the user can bring it back.
            let trash = client.vault.lock().expect("vault").trash().expect("trash");
            assert!(
                format!("{trash:?}").contains("Call the dentist"),
                "{trash:?}"
            );

            // What it did is in the audit log under the name it gave, and
            // the window was told each time.
            assert_eq!(client.changes(), 5);
            let log = client
                .vault
                .lock()
                .expect("vault")
                .activity(None, 5)
                .expect("log");
            assert_eq!(log.len(), 5);
            for entry in &log {
                assert_eq!(entry.actor.as_deref(), Some("Test Client"), "{entry:?}");
            }
        }

        #[tokio::test]
        async fn events_spaces_and_tags_can_be_added_and_changed() {
            let mut client = connect(AssistantAccess::ReadAndChange).await;
            client.initialize().await;

            let space = client.ask("add_space", json!({"name": "Work"})).await;
            let space_id = space["id"].as_str().expect("id").to_string();
            let tagged = client
                .ask("add_tag", json!({"space_id": space_id, "name": "Talks"}))
                .await;
            let tag = tagged["tags"]
                .as_array()
                .expect("tags")
                .iter()
                .find(|tag| tag["name"] == "Talks")
                .expect("the tag")["id"]
                .as_str()
                .expect("id")
                .to_string();
            let renamed = client
                .ask("rename_tag", json!({"id": tag, "name": "Speaking"}))
                .await;
            assert!(renamed.to_string().contains("Speaking"), "{renamed}");

            let event = client
                .ask(
                    "add_event",
                    json!({
                        "title": "Rust meetup",
                        "start_date": "2027-02-03",
                        "start_time": "18:00",
                        "end_time": "20:00",
                        "space_id": space_id,
                        "tag_ids": [tag],
                        "event_type": "meeting",
                    }),
                )
                .await;
            let id = event["id"].as_str().expect("id").to_string();
            assert_eq!(event["when"]["endDate"], "2027-02-03");
            assert_eq!(event["eventType"], "meeting");
            assert_eq!(event["tags"], json!([tag]));

            let moved = client
                .ask(
                    "update_event",
                    json!({"id": id, "location": "Room 4", "start_time": "19:00"}),
                )
                .await;
            assert_eq!(moved["location"], "Room 4");
            assert_eq!(moved["when"]["startTime"], "19:00");
            assert_eq!(moved["when"]["endTime"], "20:00");

            let listed = client
                .ask(
                    "list_events",
                    json!({"from": "2027-02-01", "to": "2027-02-28"}),
                )
                .await;
            assert_eq!(listed[0]["id"], id.as_str());
            let none = client
                .ask("list_events", json!({"from": "2027-03-01"}))
                .await;
            assert_eq!(none, json!([]));

            // What the engine refuses comes back in its own words.
            let (refused, said) = client
                .call(
                    "add_event",
                    json!({"title": "Odd", "start_date": "2027-02-03", "event_type": "party"}),
                )
                .await;
            assert!(refused);
            assert_eq!(said, "\"party\" is not a type of event");

            let deleted = client.ask("delete_event", json!({"id": id})).await;
            assert_eq!(deleted["tasksDeletedWithIt"], 0);
        }

        /// A client of the 2026-07-28 protocol says who it is with every
        /// request and never sends `initialize`.
        #[tokio::test]
        async fn a_client_of_the_new_protocol_needs_no_handshake() {
            let mut client = connect(AssistantAccess::ReadAndChange).await;
            client.meta = Some(json!({
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": {},
                "io.modelcontextprotocol/clientInfo": {"name": "modern-client", "version": "2.0"},
            }));

            let found = client.request("server/discover", json!({})).await;
            assert!(
                found["supportedVersions"]
                    .as_array()
                    .is_some_and(|versions| versions.contains(&json!("2026-07-28"))),
                "{found}"
            );
            let added = client
                .ask("add_task", json!({"title": "From the future"}))
                .await;
            assert_eq!(added["title"], "From the future");
            let log = client
                .vault
                .lock()
                .expect("vault")
                .activity(None, 1)
                .expect("log");
            assert_eq!(log[0].actor.as_deref(), Some("modern-client"));
        }

        #[tokio::test]
        async fn only_the_user_may_open_the_socket() {
            use std::os::unix::fs::PermissionsExt;

            let client = connect(AssistantAccess::Off).await;
            let mode = std::fs::metadata(socket_path(client.dir.path()))
                .expect("the socket")
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn choices_go_by_their_stored_names() {
        assert!(matches!(
            choice::<Repeat>("way to repeat", "weekdays"),
            Ok(Repeat::Weekdays)
        ));
        assert!(matches!(
            choice::<EventType>("type of event", "meeting"),
            Ok(EventType::Meeting)
        ));
        let refused = choice::<Repeat>("way to repeat", "yearly").expect_err("not a choice");
        assert_eq!(refused.to_string(), "\"yearly\" is not a way to repeat");
    }
}
