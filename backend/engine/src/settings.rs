//! Device-local settings. Stored in the encrypted database, never synced.

use jiff::civil::Time;
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};

pub(crate) const DEVICE_ID: &str = "device_id";
pub(crate) const RECOVERY_CODE_ACKNOWLEDGED: &str = "recovery_code_acknowledged";
const THEME: &str = "theme";
const HIDDEN_SPACES: &str = "hidden_spaces";
const DEFAULT_ZONE: &str = "default_zone";
const WEEK_START: &str = "week_start";
const TIME_FORMAT: &str = "time_format";
const LEAD_DAYS: &str = "lead_days";
const TEXT_SIZE: &str = "text_size";
const REMINDER_TIME: &str = "reminder_time";
const KEEP_RUNNING: &str = "keep_running";
const REMINDER_PRESET: &str = "reminder_preset";
const ASSISTANT_ACCESS: &str = "assistant_access";
const CHECK_UPDATES: &str = "check_updates";

/// When of a day an item without a time is reminded about, unless changed.
const DEFAULT_REMINDER_TIME: Time = Time::constant(9, 0, 0, 0);

/// The reminders the editors offer to set in one go, unless changed:
/// minutes before.
const DEFAULT_REMINDER_PRESET: [u32; 2] = [10, 1];

/// How long before its deadline work on a task starts, unless changed.
pub const DEFAULT_LEAD_DAYS: u32 = 7;
/// The longest lead that can be set.
pub const MAX_LEAD_DAYS: u32 = 60;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Theme {
    /// Follow the operating system.
    #[default]
    System,
    Light,
    Dark,
}

impl Theme {
    fn as_str(self) -> &'static str {
        match self {
            Theme::System => "system",
            Theme::Light => "light",
            Theme::Dark => "dark",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "system" => Some(Theme::System),
            "light" => Some(Theme::Light),
            "dark" => Some(Theme::Dark),
            _ => None,
        }
    }
}

/// The day the calendar's weeks begin on.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum WeekStart {
    #[default]
    Monday,
    Sunday,
    Saturday,
}

impl WeekStart {
    fn as_str(self) -> &'static str {
        match self {
            WeekStart::Monday => "monday",
            WeekStart::Sunday => "sunday",
            WeekStart::Saturday => "saturday",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "monday" => Some(WeekStart::Monday),
            "sunday" => Some(WeekStart::Sunday),
            "saturday" => Some(WeekStart::Saturday),
            _ => None,
        }
    }
}

/// How times of day are written.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum TimeFormat {
    /// 15:30
    #[default]
    TwentyFourHour,
    /// 3:30 pm
    TwelveHour,
}

impl TimeFormat {
    fn as_str(self) -> &'static str {
        match self {
            TimeFormat::TwentyFourHour => "24",
            TimeFormat::TwelveHour => "12",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "24" => Some(TimeFormat::TwentyFourHour),
            "12" => Some(TimeFormat::TwelveHour),
            _ => None,
        }
    }
}

/// How large everything in the window is drawn.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum TextSize {
    Small,
    #[default]
    Medium,
    Large,
}

impl TextSize {
    fn as_str(self) -> &'static str {
        match self {
            TextSize::Small => "small",
            TextSize::Medium => "medium",
            TextSize::Large => "large",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "small" => Some(TextSize::Small),
            "medium" => Some(TextSize::Medium),
            "large" => Some(TextSize::Large),
            _ => None,
        }
    }
}

/// What an assistant connected to Bydyk (an MCP client such as Claude) may
/// do with the tasks, events, spaces and tags.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum AssistantAccess {
    /// Nothing: every request is refused.
    #[default]
    Off,
    ReadOnly,
    ReadAndChange,
}

impl AssistantAccess {
    fn as_str(self) -> &'static str {
        match self {
            AssistantAccess::Off => "off",
            AssistantAccess::ReadOnly => "read_only",
            AssistantAccess::ReadAndChange => "read_and_change",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "off" => Some(AssistantAccess::Off),
            "read_only" => Some(AssistantAccess::ReadOnly),
            "read_and_change" => Some(AssistantAccess::ReadAndChange),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub theme: Theme,
    pub week_start: WeekStart,
    pub time_format: TimeFormat,
    pub text_size: TextSize,
    /// How many days before its deadline a task without a start date of its
    /// own begins to show on today.
    pub lead_days: u32,
    /// `HH:MM`: the time of day a task or event without a time is reminded
    /// about; its reminders are counted back from there.
    pub reminder_time: String,
    /// The reminders the editors offer to set in one go, as minutes before,
    /// longest first. Empty when the user wants no such shortcut.
    pub reminder_preset: Vec<u32>,
    /// Closing the window leaves Bydyk running, so reminders keep coming.
    pub keep_running: bool,
    /// Bydyk looks for a newer version by itself, at launch and once a day.
    pub check_updates: bool,
    /// What a connected assistant may do. Off until the user allows it.
    pub assistant_access: AssistantAccess,
    /// IANA zone name offered for a task's or event's time when one is first set.
    /// `None` leaves the zone empty, so the time follows the user.
    pub default_zone: Option<String>,
}

pub fn load(conn: &Connection) -> Result<Settings> {
    let theme = get(conn, THEME)?
        .and_then(|text| Theme::parse(&text))
        .unwrap_or_default();
    let week_start = get(conn, WEEK_START)?
        .and_then(|text| WeekStart::parse(&text))
        .unwrap_or_default();
    let time_format = get(conn, TIME_FORMAT)?
        .and_then(|text| TimeFormat::parse(&text))
        .unwrap_or_default();
    let text_size = get(conn, TEXT_SIZE)?
        .and_then(|text| TextSize::parse(&text))
        .unwrap_or_default();
    Ok(Settings {
        theme,
        week_start,
        time_format,
        text_size,
        lead_days: lead_days(conn)?,
        reminder_time: crate::dates::format_time(reminder_time(conn)?),
        reminder_preset: reminder_preset(conn)?,
        keep_running: keep_running(conn)?,
        check_updates: check_updates(conn)?,
        assistant_access: assistant_access(conn)?,
        default_zone: get(conn, DEFAULT_ZONE)?.filter(|zone| !zone.is_empty()),
    })
}

/// Sets or clears the default time zone. The name must be a zone this system knows.
pub fn set_default_zone(conn: &Connection, zone: Option<&str>) -> Result<()> {
    if let Some(zone) = zone {
        crate::dates::parse_zone(zone)?;
    }
    set(conn, DEFAULT_ZONE, zone.unwrap_or_default())
}

pub fn set_theme(conn: &Connection, theme: Theme) -> Result<()> {
    set(conn, THEME, theme.as_str())
}

pub fn set_week_start(conn: &Connection, week_start: WeekStart) -> Result<()> {
    set(conn, WEEK_START, week_start.as_str())
}

/// The days before a deadline that work starts by default.
pub(crate) fn lead_days(conn: &Connection) -> Result<u32> {
    Ok(get(conn, LEAD_DAYS)?
        .and_then(|text| text.parse().ok())
        .filter(|days| *days <= MAX_LEAD_DAYS)
        .unwrap_or(DEFAULT_LEAD_DAYS))
}

pub fn set_lead_days(conn: &Connection, days: u32) -> Result<()> {
    if days > MAX_LEAD_DAYS {
        return Err(Error::Invalid(format!(
            "work can start at most {MAX_LEAD_DAYS} days before a deadline"
        )));
    }
    set(conn, LEAD_DAYS, &days.to_string())
}

pub fn set_time_format(conn: &Connection, time_format: TimeFormat) -> Result<()> {
    set(conn, TIME_FORMAT, time_format.as_str())
}

/// The time of day an item without a time is reminded about.
pub(crate) fn reminder_time(conn: &Connection) -> Result<Time> {
    Ok(get(conn, REMINDER_TIME)?
        .and_then(|text| crate::dates::parse_time(&text).ok())
        .unwrap_or(DEFAULT_REMINDER_TIME))
}

/// Sets the time of day (`HH:MM`) an item without a time is reminded about.
pub fn set_reminder_time(conn: &Connection, time: &str) -> Result<()> {
    let time = crate::dates::parse_time(time)?;
    set(conn, REMINDER_TIME, &crate::dates::format_time(time))
}

fn reminder_preset(conn: &Connection) -> Result<Vec<u32>> {
    Ok(get(conn, REMINDER_PRESET)?.map_or_else(
        || DEFAULT_REMINDER_PRESET.to_vec(),
        |text| crate::reminders::decode(&text),
    ))
}

/// Sets the reminders the editors offer to set in one go; the same limits
/// apply as to an item's own.
pub fn set_reminder_preset(conn: &Connection, minutes: &[u32]) -> Result<()> {
    let cleaned = crate::reminders::clean(minutes)?;
    set(conn, REMINDER_PRESET, &crate::reminders::encode(&cleaned))
}

/// Whether closing the window leaves Bydyk running. It does unless turned off.
pub fn keep_running(conn: &Connection) -> Result<bool> {
    Ok(get(conn, KEEP_RUNNING)?.as_deref() != Some("no"))
}

pub fn set_keep_running(conn: &Connection, keep_running: bool) -> Result<()> {
    set(conn, KEEP_RUNNING, if keep_running { "yes" } else { "no" })
}

/// Whether Bydyk looks for a newer version by itself. It does unless turned off.
pub fn check_updates(conn: &Connection) -> Result<bool> {
    Ok(get(conn, CHECK_UPDATES)?.as_deref() != Some("no"))
}

pub fn set_check_updates(conn: &Connection, check_updates: bool) -> Result<()> {
    set(
        conn,
        CHECK_UPDATES,
        if check_updates { "yes" } else { "no" },
    )
}

/// What a connected assistant may do. Nothing unless the user allowed it.
pub fn assistant_access(conn: &Connection) -> Result<AssistantAccess> {
    Ok(get(conn, ASSISTANT_ACCESS)?
        .and_then(|text| AssistantAccess::parse(&text))
        .unwrap_or_default())
}

pub fn set_assistant_access(conn: &Connection, access: AssistantAccess) -> Result<()> {
    set(conn, ASSISTANT_ACCESS, access.as_str())
}

pub fn set_text_size(conn: &Connection, text_size: TextSize) -> Result<()> {
    set(conn, TEXT_SIZE, text_size.as_str())
}

pub(crate) fn get(conn: &Connection, key: &str) -> Result<Option<String>> {
    Ok(conn
        .query_row(
            "SELECT value FROM local_settings WHERE key = ?1",
            params![key],
            |row| row.get(0),
        )
        .optional()?)
}

pub(crate) fn set(conn: &Connection, key: &str, value: &str) -> Result<()> {
    conn.execute(
        "INSERT INTO local_settings (key, value) VALUES (?1, ?2)
         ON CONFLICT (key) DO UPDATE SET value = excluded.value",
        params![key, value],
    )?;
    Ok(())
}

/// Spaces switched off in the calendar, as a JSON array of ids.
pub(crate) fn hidden_spaces(conn: &Connection) -> Result<Vec<String>> {
    Ok(get(conn, HIDDEN_SPACES)?
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

pub(crate) fn set_space_hidden(conn: &Connection, space_id: &str, hidden: bool) -> Result<()> {
    let mut ids = hidden_spaces(conn)?;
    ids.retain(|id| id != space_id);
    if hidden {
        ids.push(space_id.to_string());
    }
    let text = serde_json::to_string(&ids).map_err(|e| Error::Internal(e.to_string()))?;
    set(conn, HIDDEN_SPACES, &text)
}
