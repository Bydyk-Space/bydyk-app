//! Device-local settings. Stored in the encrypted database, never synced.

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};

use crate::error::Result;

pub(crate) const DEVICE_ID: &str = "device_id";
pub(crate) const RECOVERY_CODE_ACKNOWLEDGED: &str = "recovery_code_acknowledged";
const THEME: &str = "theme";
const HIDDEN_SCOPES: &str = "hidden_scopes";
const DEFAULT_ZONE: &str = "default_zone";
const WEEK_START: &str = "week_start";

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

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Settings {
    pub theme: Theme,
    pub week_start: WeekStart,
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
    Ok(Settings {
        theme,
        week_start,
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

/// Scopes switched off in the upcoming list, as a JSON array of ids.
pub(crate) fn hidden_scopes(conn: &Connection) -> Result<Vec<String>> {
    Ok(get(conn, HIDDEN_SCOPES)?
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default())
}

pub(crate) fn set_scope_hidden(conn: &Connection, scope_id: &str, hidden: bool) -> Result<()> {
    let mut ids = hidden_scopes(conn)?;
    ids.retain(|id| id != scope_id);
    if hidden {
        ids.push(scope_id.to_string());
    }
    let text = serde_json::to_string(&ids).map_err(|e| crate::Error::Internal(e.to_string()))?;
    set(conn, HIDDEN_SCOPES, &text)
}
