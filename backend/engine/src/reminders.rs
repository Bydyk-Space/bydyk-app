//! Reminders: which notifications are due, and which were missed.
//!
//! A task or an event carries a short list of reminders, each a number of
//! minutes before it is due or starts; a task with a time to work on it is
//! reminded about that time and not about its deadline; a calendar feed carries one for all
//! of its events. Nothing is scheduled ahead: the shell asks every few
//! seconds what has come due ([`take`]), and each reminder is logged as it
//! is handed out so it is given once. One that came due while Bydyk was
//! not running is handed out as missed, to be listed instead of announced.
//!
//! An item with a date but no time is reminded about at a set time of day
//! (see `Settings::reminder_time`), counted back from there.

use jiff::civil::{Date, Time};
use rusqlite::{Connection, params};
use serde::{Deserialize, Serialize};

use crate::dates::{self, LocalDue, Now};
use crate::error::{Error, Result};
use crate::settings::{self, TimeFormat};
use crate::{events, feeds, tags, tasks};

/// The most reminders one task or event can have.
pub const MAX_PER_ITEM: usize = 5;
/// The longest a reminder can come before its item: four weeks.
pub const MAX_MINUTES: u32 = 28 * 24 * 60;
/// A reminder this late is still announced; later than that it was missed.
const GRACE_MINUTES: i64 = 5;
/// A reminder that came due longer ago than this is let go.
const LOOK_BACK_DAYS: i32 = 7;
/// Dealt-with reminders are forgotten after this long.
const KEEP_LOG_DAYS: i64 = 60;
const MINUTE_MILLIS: i64 = 60 * 1000;
const DAY_MILLIS: i64 = 24 * 60 * MINUTE_MILLIS;

/// What a reminder is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Task,
    Event,
    /// An event from a calendar feed.
    External,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Task => "task",
            Kind::Event => "event",
            Kind::External => "external",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "task" => Some(Kind::Task),
            "event" => Some(Kind::Event),
            "external" => Some(Kind::External),
            _ => None,
        }
    }
}

/// A reminder that has come due.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Reminder {
    pub kind: Kind,
    /// The task or event. For a feed's event, the feed.
    pub item_id: String,
    pub space_id: String,
    /// The tags the item carries now.
    pub tags: Vec<String>,
    pub title: String,
    /// When the task is due or the event starts, in the user's zone. Without
    /// a time for an item that has none.
    pub local: LocalDue,
    /// A line saying when, ready to show: "Due today at 15:00".
    pub summary: String,
    /// It came due while Bydyk was not running.
    pub missed: bool,
}

/// One reminder of one item, before it is known whether it was given.
struct Candidate {
    key: String,
    kind: Kind,
    item_id: String,
    space_id: String,
    title: String,
    starts_at: i64,
    all_day: bool,
    due_at: i64,
    /// For a task: the reminder is for the time to work on it.
    planned: bool,
}

// ------------------------------------------------------- an item's own list

/// Checks and tidies an item's reminders: no repeats, longest first.
pub(crate) fn clean(minutes: &[u32]) -> Result<Vec<u32>> {
    let mut cleaned = minutes.to_vec();
    cleaned.sort_unstable_by(|a, b| b.cmp(a));
    cleaned.dedup();
    if cleaned.len() > MAX_PER_ITEM {
        return Err(Error::Invalid(format!(
            "at most {MAX_PER_ITEM} reminders can be set"
        )));
    }
    cleaned.iter().try_for_each(|minutes| check(*minutes))?;
    Ok(cleaned)
}

/// Fails if a reminder comes too long before its item.
pub(crate) fn check(minutes: u32) -> Result<()> {
    if minutes > MAX_MINUTES {
        return Err(Error::Invalid(
            "a reminder can come at most four weeks before".into(),
        ));
    }
    Ok(())
}

/// The reminders as stored on a task or an event.
pub(crate) fn encode(minutes: &[u32]) -> String {
    let parts: Vec<String> = minutes.iter().map(u32::to_string).collect();
    format!("[{}]", parts.join(","))
}

/// Reads what [`encode`] wrote. Anything unreadable (say, written by a newer
/// version) counts as no reminders.
pub(crate) fn decode(text: &str) -> Vec<u32> {
    serde_json::from_str::<Vec<u32>>(text)
        .ok()
        .and_then(|minutes| clean(&minutes).ok())
        .unwrap_or_default()
}

// ---------------------------------------------------------------- reading

/// The reminders that have come due and were not handed out before, oldest
/// first. Each is logged, so the next call does not return it again.
pub fn take(conn: &Connection, now: &Now) -> Result<Vec<Reminder>> {
    let time_format = settings::load(conn)?.time_format;
    let late = now.millis() - GRACE_MINUTES * MINUTE_MILLIS;
    let mut taken = Vec::new();
    for candidate in unlogged(conn, now)? {
        let missed = candidate.due_at < late;
        log(conn, &candidate, missed)?;
        taken.push(reminder(conn, &candidate, missed, time_format, now)?);
    }
    conn.execute(
        "DELETE FROM reminder_log WHERE missed = 0 AND due_at < ?1",
        params![now.millis() - KEEP_LOG_DAYS * DAY_MILLIS],
    )?;
    Ok(taken)
}

/// The reminders that came due while Bydyk was not running and have not
/// been dismissed, oldest first.
pub fn missed(conn: &Connection, now: &Now) -> Result<Vec<Reminder>> {
    let time_format = settings::load(conn)?.time_format;
    let mut statement = conn.prepare(
        "SELECT key, kind, item_id, space_id, title, starts_at, all_day, due_at, planned
           FROM reminder_log WHERE missed = 1 ORDER BY starts_at, key",
    )?;
    let rows = statement
        .query_map([], |row| {
            let kind: String = row.get(1)?;
            Ok(Candidate {
                key: row.get(0)?,
                kind: Kind::parse(&kind).unwrap_or(Kind::Task),
                item_id: row.get(2)?,
                space_id: row.get(3)?,
                title: row.get(4)?,
                starts_at: row.get(5)?,
                all_day: row.get(6)?,
                due_at: row.get(7)?,
                planned: row.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    rows.iter()
        .map(|candidate| reminder(conn, candidate, true, time_format, now))
        .collect()
}

/// Marks every missed reminder as seen.
pub fn dismiss_missed(conn: &Connection) -> Result<()> {
    conn.execute("UPDATE reminder_log SET missed = 0 WHERE missed = 1", [])?;
    Ok(())
}

/// Logs, without announcing them, the reminders of one item that are
/// already past. Called when an item is saved: a reminder set for a moment
/// that has gone by is not news, and neither are those of a task reopened
/// after its time.
pub(crate) fn settle(conn: &Connection, kind: Kind, item_id: &str, now: &Now) -> Result<()> {
    for candidate in unlogged(conn, now)? {
        if candidate.kind == kind && candidate.item_id == item_id {
            log(conn, &candidate, false)?;
        }
    }
    Ok(())
}

/// Logs, without announcing them, all reminders that are already past.
/// Called when the time of day for items without a time changes, which
/// moves the moments their reminders are for.
pub(crate) fn settle_all(conn: &Connection, now: &Now) -> Result<()> {
    for candidate in unlogged(conn, now)? {
        log(conn, &candidate, false)?;
    }
    Ok(())
}

/// Every reminder that has come due within the look-back and is not logged.
fn unlogged(conn: &Connection, now: &Now) -> Result<Vec<Candidate>> {
    let mut known = conn.prepare("SELECT 1 FROM reminder_log WHERE key = ?1")?;
    let mut fresh = Vec::new();
    for candidate in due(conn, now)? {
        if !known.exists(params![candidate.key])? {
            fresh.push(candidate);
        }
    }
    fresh.sort_by(|a, b| (a.due_at, &a.key).cmp(&(b.due_at, &b.key)));
    Ok(fresh)
}

/// Every reminder whose moment lies between the look-back and now, logged or
/// not: of open tasks, of events, and of feed events the user has not declined.
fn due(conn: &Connection, now: &Now) -> Result<Vec<Candidate>> {
    let time_of_day = settings::reminder_time(conn)?;
    let mut found = Vec::new();

    found.extend(of_tasks(conn, time_of_day, now)?);

    // An item that starts up to the longest reminder from now can be due
    // already; one that started before the look-back cannot be any more.
    let ahead = i32::try_from(MAX_MINUTES / (24 * 60)).unwrap_or(i32::MAX);
    let from = dates::add_days(now.today(), -LOOK_BACK_DAYS - 1);
    let to = dates::add_days(now.today(), ahead + 1);
    for seen in events::between(conn, from, to, now)? {
        let event = &seen.event;
        let item = Item {
            kind: Kind::Event,
            id: &event.id,
            occurrence: "",
            space_id: &event.space_id,
            title: &event.title,
            starts: (seen.place.first, seen.place.start_time),
            planned: false,
        };
        found.extend(
            event
                .reminders
                .iter()
                .filter_map(|minutes| item.due(*minutes, time_of_day, now)),
        );
    }
    for seen in feeds::between(conn, from, to, now)? {
        let Some(minutes) = seen.reminder else {
            continue;
        };
        let event = &seen.event;
        let item = Item {
            kind: Kind::External,
            id: &event.feed_id,
            // A feed's events get new ids on every fetch; its own id for the
            // event holds, and a repeating event has it on every date.
            occurrence: &seen.uid,
            space_id: &event.space_id,
            title: &event.title,
            starts: (seen.place.first, seen.place.start_time),
            planned: false,
        };
        found.extend(item.due(minutes, time_of_day, now));
    }
    Ok(found)
}

/// The reminders of open tasks whose moment lies between the look-back and now.
fn of_tasks(conn: &Connection, time_of_day: Time, now: &Now) -> Result<Vec<Candidate>> {
    let mut found = Vec::new();
    for seen in tasks::dated(conn, false, now)? {
        let task = &seen.task;
        if task.repeat.is_some() {
            // Each of its days not yet done, at the time to work on it.
            let from = dates::add_days(now.today(), -LOOK_BACK_DAYS - 1);
            let to = dates::add_days(
                now.today(),
                i32::try_from(MAX_MINUTES / (24 * 60)).unwrap_or(i32::MAX) + 1,
            );
            for each in seen.occurrences(from, to, now) {
                if each.done {
                    continue;
                }
                let day = each.day.to_string();
                let item = Item {
                    kind: Kind::Task,
                    id: &task.id,
                    occurrence: &day,
                    space_id: &task.space_id,
                    title: &task.title,
                    starts: each.local,
                    planned: true,
                };
                found.extend(
                    task.reminders
                        .iter()
                        .filter_map(|minutes| item.due(*minutes, time_of_day, now)),
                );
            }
            continue;
        }
        // The time to work on it comes before the deadline.
        let Some(starts) = seen.work.or(seen.local) else {
            continue;
        };
        let item = Item {
            kind: Kind::Task,
            id: &task.id,
            occurrence: "",
            space_id: &task.space_id,
            title: &task.title,
            starts,
            planned: seen.work.is_some(),
        };
        found.extend(
            task.reminders
                .iter()
                .filter_map(|minutes| item.due(*minutes, time_of_day, now)),
        );
    }
    Ok(found)
}

/// Something that can be reminded about.
struct Item<'a> {
    kind: Kind,
    /// The task or event; for a feed's event, the feed.
    id: &'a str,
    /// Tells apart the dates of a repeating feed event; empty otherwise.
    occurrence: &'a str,
    space_id: &'a str,
    title: &'a str,
    /// When it is due or starts, in the user's zone.
    starts: (Date, Option<Time>),
    /// For a task: `starts` is the time to work on it, not its deadline.
    planned: bool,
}

impl Item<'_> {
    /// The reminder `minutes` before, if its moment lies between the
    /// look-back and now.
    fn due(&self, minutes: u32, time_of_day: Time, now: &Now) -> Option<Candidate> {
        let (date, time) = self.starts;
        let starts_at = instant(date, time.unwrap_or(time_of_day), now)?;
        let due_at = starts_at - i64::from(minutes) * MINUTE_MILLIS;
        let earliest = now.millis() - i64::from(LOOK_BACK_DAYS) * DAY_MILLIS;
        if due_at > now.millis() || due_at < earliest {
            return None;
        }
        Some(Candidate {
            key: format!(
                "{}:{}:{}:{minutes}:{starts_at}",
                self.kind.as_str(),
                self.id,
                self.occurrence
            ),
            kind: self.kind,
            item_id: self.id.to_string(),
            space_id: self.space_id.to_string(),
            title: self.title.to_string(),
            starts_at,
            all_day: time.is_none(),
            due_at,
            planned: self.planned,
        })
    }
}

fn log(conn: &Connection, candidate: &Candidate, missed: bool) -> Result<()> {
    conn.execute(
        "INSERT OR IGNORE INTO reminder_log
                (key, kind, item_id, space_id, title, starts_at, all_day, due_at, missed, planned)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
        params![
            candidate.key,
            candidate.kind.as_str(),
            candidate.item_id,
            candidate.space_id,
            candidate.title,
            candidate.starts_at,
            candidate.all_day,
            candidate.due_at,
            missed,
            candidate.planned
        ],
    )?;
    Ok(())
}

// ---------------------------------------------------------------- wording

fn reminder(
    conn: &Connection,
    candidate: &Candidate,
    missed: bool,
    time_format: TimeFormat,
    now: &Now,
) -> Result<Reminder> {
    let (date, time) = local(candidate.starts_at, now);
    let time = (!candidate.all_day).then_some(time);
    Ok(Reminder {
        kind: candidate.kind,
        tags: tags::of(conn, &candidate.item_id)?,
        item_id: candidate.item_id.clone(),
        space_id: candidate.space_id.clone(),
        title: candidate.title.clone(),
        local: LocalDue {
            date: date.to_string(),
            time: time.map(dates::format_time),
        },
        summary: summary(candidate, date, time, time_format, now),
        missed,
    })
}

/// "Due today at 15:00", "Planned for today at 15:00", "Starts tomorrow",
/// "Started Fri, Dec 11 at 3:00 pm".
fn summary(
    candidate: &Candidate,
    date: Date,
    time: Option<Time>,
    time_format: TimeFormat,
    now: &Now,
) -> String {
    let passed = match time {
        Some(time) => date.to_datetime(time) < now.civil(),
        None => date < now.today(),
    };
    let verb = match (candidate.kind, candidate.planned, passed) {
        (Kind::Task, true, false) => "Planned for",
        (Kind::Task, true, true) => "Was planned for",
        (Kind::Task, false, false) => "Due",
        (Kind::Task, false, true) => "Was due",
        (_, _, false) => "Starts",
        (_, _, true) => "Started",
    };
    let day = match dates::days_between(now.today(), date) {
        0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        -1 => "yesterday".to_string(),
        _ => date.strftime("%a, %b %-d").to_string(),
    };
    match time {
        Some(time) => format!("{verb} {day} at {}", clock(time, time_format)),
        None => format!("{verb} {day}"),
    }
}

/// A time of day the way the user has chosen to read them.
fn clock(time: Time, time_format: TimeFormat) -> String {
    match time_format {
        TimeFormat::TwentyFourHour => dates::format_time(time),
        TimeFormat::TwelveHour => {
            let half = if time.hour() < 12 { "am" } else { "pm" };
            let hour = match time.hour() % 12 {
                0 => 12,
                hour => hour,
            };
            format!("{hour}:{:02} {half}", time.minute())
        }
    }
}

// ------------------------------------------------------------------ time

/// The moment a date and time in the user's zone stand for, in Unix
/// milliseconds. `None` for one that cannot be placed.
fn instant(date: Date, time: Time, now: &Now) -> Option<i64> {
    date.to_datetime(time)
        .to_zoned_datetime(now.zone().clone())
        .ok()
        .map(|moment| moment.timestamp().as_millisecond())
}

/// The date and time of a moment in the user's zone.
fn local(millis: i64, now: &Now) -> (Date, Time) {
    jiff::Timestamp::from_millisecond(millis).map_or((now.today(), Time::midnight()), |moment| {
        let zoned = moment.to_zoned_datetime(now.zone().clone());
        (zoned.date(), zoned.time())
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_items_reminders_are_tidied_and_bounded() {
        assert_eq!(clean(&[10, 1440, 10, 0]).expect("clean"), [1440, 10, 0]);
        assert!(matches!(clean(&[1, 2, 3, 4, 5, 6]), Err(Error::Invalid(_))));
        assert!(matches!(clean(&[MAX_MINUTES + 1]), Err(Error::Invalid(_))));
        assert_eq!(decode(&encode(&[60, 5])), [60, 5]);
        assert_eq!(decode("not a list"), [] as [u32; 0]);
    }
}
