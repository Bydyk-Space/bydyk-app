//! Events: things that happen on the calendar, from a meeting to a
//! multi-day conference.
//!
//! An event either covers whole days or runs from a start time to an end
//! time. Like a task's due date it is stored the way it was entered and
//! converted to the user's zone when read. Events do not repeat.
//!
//! An event has a type: meeting, appointment, conference or other. Only for
//! a conference does the conference status (attending, proposal submitted,
//! speaking, rejected) mean anything. The status is set by hand and nothing
//! else reads it.

use jiff::civil::{Date, Time};
use jiff::tz::TimeZone;
use rusqlite::{Connection, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::{Value as Json, json};

use crate::changes::Writer;
use crate::dates::{self, Due, Now};
use crate::error::{Error, Result};
use crate::ids::{INBOX_SPACE_ID, new_id};
use crate::{reminders, spaces, tags, tasks, text, trash};

const TABLE: &str = "events";
const MAX_TITLE_CHARS: usize = 500;
const MAX_LOCATION_CHARS: usize = 500;
const MAX_NOTES_CHARS: usize = 100_000;

const COLUMNS: &str = concat!(
    "e.id, e.space_id, e.title, e.notes, e.location,
     coalesce(e.start_date, ''), coalesce(e.end_date, ''), e.start_time, e.end_time, e.zone,
     e.event_type, e.conference_status,
     (SELECT count(*) FROM tasks t WHERE t.event_id = e.id AND t.deleted_at IS NULL),
     e.reminders, e.cfp_date, e.cfp_time, e.cfp_zone, ",
    tags::column!("e.id")
);

/// When an event happens, as entered.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct When {
    /// `YYYY-MM-DD`.
    pub start_date: String,
    /// `YYYY-MM-DD`. The last day; the same as `start_date` for a one-day event.
    pub end_date: String,
    /// `HH:MM`, 24-hour. Without times the event lasts all day.
    pub start_time: Option<String>,
    /// `HH:MM`, 24-hour. Set exactly when `start_time` is.
    pub end_time: Option<String>,
    /// IANA zone name the times are pinned to. Without one, the times mean
    /// those times wherever the user happens to be.
    pub zone: Option<String>,
}

/// An event's dates and times converted to the user's current time zone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct LocalWhen {
    /// `YYYY-MM-DD`.
    pub start_date: String,
    /// `YYYY-MM-DD`. The last day the event is shown on.
    pub end_date: String,
    /// `HH:MM`, 24-hour.
    pub start_time: Option<String>,
    /// `HH:MM`, 24-hour.
    pub end_time: Option<String>,
}

/// What sort of event it is.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum EventType {
    /// Anything that is none of the others.
    #[default]
    Other,
    Meeting,
    Appointment,
    /// The only type with a [`ConferenceStatus`].
    Conference,
}

impl EventType {
    fn as_str(self) -> &'static str {
        match self {
            EventType::Other => "other",
            EventType::Meeting => "meeting",
            EventType::Appointment => "appointment",
            EventType::Conference => "conference",
        }
    }

    /// Anything unrecognised (a value from a newer version) reads as the default.
    fn parse(text: &str) -> Self {
        match text {
            "meeting" => EventType::Meeting,
            "appointment" => EventType::Appointment,
            "conference" => EventType::Conference,
            _ => EventType::Other,
        }
    }
}

/// How the user stands with a conference. Changed only by the user.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum ConferenceStatus {
    /// Going, with no talk proposal in.
    #[default]
    Attending,
    /// A talk proposal has been sent to the call for papers.
    Submitted,
    /// The proposal was accepted.
    Speaking,
    /// The proposal was turned down.
    Rejected,
}

impl ConferenceStatus {
    fn as_str(self) -> &'static str {
        match self {
            ConferenceStatus::Attending => "attending",
            ConferenceStatus::Submitted => "submitted",
            ConferenceStatus::Speaking => "speaking",
            ConferenceStatus::Rejected => "rejected",
        }
    }

    /// Anything unrecognised (a value from a newer version) reads as the default.
    fn parse(text: &str) -> Self {
        match text {
            "submitted" => ConferenceStatus::Submitted,
            "speaking" => ConferenceStatus::Speaking,
            "rejected" => ConferenceStatus::Rejected,
            _ => ConferenceStatus::Attending,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Event {
    pub id: String,
    /// The space it was added to. An event stays in its space.
    pub space_id: String,
    /// The ids of its tags, in the order of the space's tags. At least one,
    /// except on an event that has only half arrived from another device.
    pub tags: Vec<String>,
    pub title: String,
    /// Plain text.
    pub notes: String,
    pub location: String,
    /// When it happens, as it was entered.
    pub when: When,
    /// When it happens in the user's current time zone.
    pub local: LocalWhen,
    pub event_type: EventType,
    /// Only meaningful for a conference.
    pub conference_status: ConferenceStatus,
    /// Tasks linked to the event, open or completed. They are deleted with it.
    pub task_count: u32,
    /// The event is over.
    pub past: bool,
    /// Minutes before it starts that a reminder is given, longest first.
    pub reminders: Vec<u32>,
    /// When a conference's call for proposals closes. Tasks that belong to
    /// the event can be due then; only meaningful for a conference.
    pub cfp: Option<Due>,
}

/// What is needed to add an event.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct NewEvent {
    pub title: String,
    /// Defaults to the Inbox.
    pub space_id: Option<String>,
    /// Tags of that space. Left empty, the event gets the space's first tag.
    pub tags: Vec<String>,
    pub when: When,
    pub location: Option<String>,
    /// Plain text.
    pub notes: Option<String>,
    pub event_type: EventType,
    /// Minutes before it starts that a reminder is given.
    pub reminders: Vec<u32>,
    /// When a conference's call for proposals closes.
    pub cfp: Option<Due>,
}

/// Everything the event editor can change. The whole form is sent; only the
/// fields that differ from what is stored are written.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct EventEdit {
    pub title: String,
    pub notes: String,
    pub location: String,
    /// Tags of the event's space; at least one.
    pub tags: Vec<String>,
    pub when: When,
    pub event_type: EventType,
    pub conference_status: ConferenceStatus,
    pub reminders: Vec<u32>,
    /// When a conference's call for proposals closes. Changing it moves the
    /// tasks that are due at the deadline.
    pub cfp: Option<Due>,
}

/// An event's start and end for one viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Span {
    first: Date,
    start_time: Option<Time>,
    end: Date,
    end_time: Option<Time>,
}

impl Span {
    /// The last day the event is shown on. An event that ends at midnight
    /// does not spill onto the day that starts then.
    fn last(&self) -> Date {
        if self.end_time == Some(Time::midnight()) && self.end > self.first {
            dates::add_days(self.end, -1)
        } else {
            self.end
        }
    }
}

impl When {
    /// Checks the parts are well formed and fit together.
    fn validate(&self) -> Result<()> {
        self.resolve(&TimeZone::UTC).map(|_| ())
    }

    fn resolve(&self, viewer: &TimeZone) -> Result<Span> {
        if self.start_time.is_some() != self.end_time.is_some() {
            return Err(Error::Invalid(
                "an event needs both a start time and an end time, or neither".into(),
            ));
        }
        let point = |date: &str, time: Option<&String>| {
            Due {
                date: date.to_string(),
                time: time.cloned(),
                zone: self.zone.clone(),
            }
            .resolve(viewer)
        };
        let (first, start_time) = point(&self.start_date, self.start_time.as_ref())?;
        let (end, end_time) = point(&self.end_date, self.end_time.as_ref())?;
        if (end, end_time) < (first, start_time) {
            return Err(Error::Invalid("an event can't end before it starts".into()));
        }
        Ok(Span {
            first,
            start_time,
            end,
            end_time,
        })
    }

    /// As [`When::resolve`], falling back to the dates and times as entered
    /// when the zone is one this system does not know, so the event still shows.
    fn resolve_leniently(&self, viewer: &TimeZone) -> Result<Span> {
        self.resolve(viewer).or_else(|_| {
            let unpinned = When {
                zone: None,
                ..self.clone()
            };
            unpinned.resolve(viewer)
        })
    }
}

/// An event as stored.
struct Stored {
    id: String,
    space_id: String,
    tags: Vec<String>,
    title: String,
    notes: String,
    location: String,
    when: When,
    event_type: EventType,
    conference_status: ConferenceStatus,
    task_count: u32,
    reminders: Vec<u32>,
    cfp: Option<Due>,
}

/// Where an event falls for the user right now: its days and times in their
/// zone, and whether it is over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Placement {
    /// The first and last day it is shown on.
    pub(crate) first: Date,
    pub(crate) last: Date,
    pub(crate) start_time: Option<Time>,
    /// The day and time it ends.
    pub(crate) end: Date,
    pub(crate) end_time: Option<Time>,
    pub(crate) past: bool,
}

impl Placement {
    pub(crate) fn local(&self) -> LocalWhen {
        LocalWhen {
            start_date: self.first.to_string(),
            end_date: self.last.to_string(),
            start_time: self.start_time.map(dates::format_time),
            end_time: self.end_time.map(dates::format_time),
        }
    }
}

/// Works out where `when` falls for the user. A zone this system does not
/// know falls back to the dates and times as entered.
pub(crate) fn place(when: &When, now: &Now) -> Result<Placement> {
    let span = when.resolve_leniently(now.zone())?;
    let last = span.last();
    let past = match span.end_time {
        Some(time) => span.end.to_datetime(time) <= now.civil(),
        None => last < now.today(),
    };
    Ok(Placement {
        first: span.first,
        last,
        start_time: span.start_time,
        end: span.end,
        end_time: span.end_time,
        past,
    })
}

/// A stored event resolved against the current moment.
pub(crate) struct Seen {
    pub(crate) event: Event,
    pub(crate) place: Placement,
}

// ---------------------------------------------------------------- reading

pub fn get(conn: &Connection, id: &str, now: &Now) -> Result<Event> {
    Ok(see(load(conn, id)?, now)?.event)
}

/// Every live event, the latest start first. Used to pick an event to link a task to.
pub fn list(conn: &Connection, now: &Now) -> Result<Vec<Event>> {
    let sql = format!(
        "SELECT {COLUMNS} FROM events e
          WHERE e.deleted_at IS NULL
          ORDER BY e.start_date DESC, e.start_time DESC, e.id DESC"
    );
    let mut statement = conn.prepare(&sql)?;
    let events = statement
        .query_map([], stored)?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter_map(|event| readable(event, now))
        .map(|seen| seen.event)
        .collect();
    Ok(events)
}

/// Live events that may touch the days `from..=to` in the user's zone.
pub(crate) fn between(conn: &Connection, from: Date, to: Date, now: &Now) -> Result<Vec<Seen>> {
    // A pinned time can land a day away from the stored date, so the query
    // takes a day's margin and the exact check is done on the resolved dates.
    let sql = format!(
        "SELECT {COLUMNS} FROM events e
          WHERE e.deleted_at IS NULL AND e.end_date >= ?1 AND e.start_date <= ?2"
    );
    let mut statement = conn.prepare(&sql)?;
    let events = statement
        .query_map(
            params![
                dates::add_days(from, -1).to_string(),
                dates::add_days(to, 1).to_string()
            ],
            stored,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter_map(|event| readable(event, now))
        .filter(|seen| seen.place.last >= from && seen.place.first <= to)
        .collect();
    Ok(events)
}

/// A conference's CFP deadline, resolved for the user's zone.
pub(crate) struct Deadline {
    pub(crate) event: Event,
    pub(crate) date: Date,
    pub(crate) time: Option<Time>,
    /// The deadline has gone by.
    pub(crate) past: bool,
}

/// The CFP deadlines of live conferences that fall on the days `from..=to`
/// in the user's zone.
pub(crate) fn deadlines(
    conn: &Connection,
    from: Date,
    to: Date,
    now: &Now,
) -> Result<Vec<Deadline>> {
    // A pinned time can land a day away from the stored date, so the query
    // takes a day's margin and the exact check is done on the resolved date.
    let sql = format!(
        "SELECT {COLUMNS} FROM events e
          WHERE e.deleted_at IS NULL AND e.event_type = 'conference'
            AND e.cfp_date >= ?1 AND e.cfp_date <= ?2"
    );
    let mut statement = conn.prepare(&sql)?;
    let deadlines = statement
        .query_map(
            params![
                dates::add_days(from, -1).to_string(),
                dates::add_days(to, 1).to_string()
            ],
            stored,
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?
        .into_iter()
        .filter_map(|event| readable(event, now))
        .filter_map(|seen| {
            let cfp = seen.event.cfp.as_ref()?;
            // A zone this system does not know: the date and time as entered.
            let (date, time) = cfp.resolve(now.zone()).ok().or_else(|| {
                let time = cfp.time.as_deref().and_then(|t| dates::parse_time(t).ok());
                Some((dates::parse_date(&cfp.date).ok()?, time))
            })?;
            let past = match time {
                Some(time) => date.at(time.hour(), time.minute(), 0, 0) <= now.civil(),
                None => date < now.today(),
            };
            Some(Deadline {
                event: seen.event,
                date,
                time,
                past,
            })
        })
        .filter(|deadline| deadline.date >= from && deadline.date <= to)
        .collect();
    Ok(deadlines)
}

/// Lists skip an event whose dates cannot be read (a row half-arrived from
/// another device) instead of failing as a whole.
fn readable(stored: Stored, now: &Now) -> Option<Seen> {
    let id = stored.id.clone();
    see(stored, now)
        .inspect_err(|e| log::warn!("skipping event {id}: {e}"))
        .ok()
}

fn see(stored: Stored, now: &Now) -> Result<Seen> {
    let place = place(&stored.when, now)
        .map_err(|e| Error::Internal(format!("the event's dates can't be read: {e}")))?;
    Ok(Seen {
        event: Event {
            id: stored.id,
            space_id: stored.space_id,
            tags: stored.tags,
            title: stored.title,
            notes: stored.notes,
            location: stored.location,
            local: place.local(),
            when: stored.when,
            event_type: stored.event_type,
            conference_status: stored.conference_status,
            task_count: stored.task_count,
            past: place.past,
            reminders: stored.reminders,
            cfp: stored.cfp,
        },
        place,
    })
}

fn load(conn: &Connection, id: &str) -> Result<Stored> {
    let sql = format!("SELECT {COLUMNS} FROM events e WHERE e.id = ?1 AND e.deleted_at IS NULL");
    conn.query_row(&sql, params![id], stored)
        .optional()?
        .ok_or(Error::NotFound("event"))
}

fn stored(row: &Row<'_>) -> rusqlite::Result<Stored> {
    let event_type: String = row.get(10)?;
    let conference_status: String = row.get(11)?;
    let task_count: i64 = row.get(12)?;
    Ok(Stored {
        id: row.get(0)?,
        space_id: row.get(1)?,
        tags: tags::decode(row.get(17)?),
        title: row.get(2)?,
        notes: row.get(3)?,
        location: row.get(4)?,
        when: When {
            start_date: row.get(5)?,
            end_date: row.get(6)?,
            start_time: row.get(7)?,
            end_time: row.get(8)?,
            zone: row.get(9)?,
        },
        event_type: EventType::parse(&event_type),
        conference_status: ConferenceStatus::parse(&conference_status),
        task_count: u32::try_from(task_count).unwrap_or(u32::MAX),
        reminders: reminders::decode(&row.get::<_, String>(13)?),
        cfp: match row.get::<_, Option<String>>(14)? {
            Some(date) => Some(Due {
                date,
                time: row.get(15)?,
                zone: row.get(16)?,
            }),
            None => None,
        },
    })
}

/// A live event's CFP deadline, if it has one.
pub(crate) fn cfp(conn: &Connection, id: &str) -> Result<Option<Due>> {
    Ok(load(conn, id)?.cfp)
}

/// Fails unless `id` is an event that has not been deleted.
pub(crate) fn require_live(conn: &Connection, id: &str) -> Result<()> {
    if is_live(conn, id)? {
        Ok(())
    } else {
        Err(Error::NotFound("event"))
    }
}

pub(crate) fn is_live(conn: &Connection, id: &str) -> Result<bool> {
    Ok(conn
        .query_row(
            "SELECT 1 FROM events WHERE id = ?1 AND deleted_at IS NULL",
            params![id],
            |_| Ok(()),
        )
        .optional()?
        .is_some())
}

// ---------------------------------------------------------------- writing

/// Adds an event. Returns its id.
pub(crate) fn create(writer: &mut Writer<'_>, new: &NewEvent, now: &Now) -> Result<String> {
    let title = clean_title(&new.title)?;
    let space_id = new.space_id.as_deref().unwrap_or(INBOX_SPACE_ID);
    spaces::require_live(writer.tx(), space_id)?;
    new.when.validate()?;
    let location = new.location.as_deref().unwrap_or_default().trim();
    check_location(location)?;
    let notes = new.notes.as_deref().unwrap_or_default();
    check_notes(notes)?;
    let reminders = reminders::clean(&new.reminders)?;
    if let Some(cfp) = &new.cfp {
        cfp.validate()?;
    }

    let id = new_id();
    let mut fields = vec![
        ("space_id", json!(space_id)),
        ("title", json!(title)),
        ("created_at", json!(now.millis())),
    ];
    // Empty values are the column defaults; writing them would only add noise to the log.
    fields.extend(
        when_fields(&new.when)
            .into_iter()
            .filter(|(_, value)| !value.is_null()),
    );
    if !location.is_empty() {
        fields.push(("location", json!(location)));
    }
    if !notes.is_empty() {
        fields.push(("notes", json!(notes)));
    }
    if new.event_type != EventType::default() {
        fields.push(("event_type", json!(new.event_type.as_str())));
    }
    if !reminders.is_empty() {
        fields.push(("reminders", json!(reminders::encode(&reminders))));
    }
    fields.extend(
        cfp_fields(new.cfp.as_ref())
            .into_iter()
            .filter(|(_, value)| !value.is_null()),
    );
    writer.set(TABLE, &id, &fields)?;
    tags::start(writer, &id, space_id, &new.tags)?;
    Ok(id)
}

/// Applies the editor's form, writing only the fields that changed. A new
/// CFP deadline moves the tasks that are due at it; their ids are returned.
pub(crate) fn update(writer: &mut Writer<'_>, id: &str, edit: &EventEdit) -> Result<Vec<String>> {
    let current = load(writer.tx(), id)?;
    let title = clean_title(&edit.title)?;
    let location = edit.location.trim();
    check_location(location)?;
    check_notes(&edit.notes)?;
    edit.when.validate()?;

    let mut fields: Vec<(&str, Json)> = Vec::new();
    if title != current.title {
        fields.push(("title", json!(title)));
    }
    if edit.notes != current.notes {
        fields.push(("notes", json!(edit.notes)));
    }
    if location != current.location {
        fields.push(("location", json!(location)));
    }
    if edit.tags != current.tags {
        tags::set(writer, id, &current.space_id, &edit.tags)?;
    }
    if edit.when != current.when {
        fields.extend(
            when_fields(&edit.when)
                .into_iter()
                .zip(when_fields(&current.when))
                .filter(|(after, before)| after != before)
                .map(|(after, _)| after),
        );
    }
    if edit.event_type != current.event_type {
        fields.push(("event_type", json!(edit.event_type.as_str())));
    }
    if edit.conference_status != current.conference_status {
        fields.push(("conference_status", json!(edit.conference_status.as_str())));
    }
    let reminders = reminders::clean(&edit.reminders)?;
    if reminders != current.reminders {
        fields.push(("reminders", json!(reminders::encode(&reminders))));
    }
    let cfp_changed = edit.cfp != current.cfp;
    if cfp_changed {
        if let Some(cfp) = &edit.cfp {
            cfp.validate()?;
        }
        fields.extend(
            cfp_fields(edit.cfp.as_ref())
                .into_iter()
                .zip(cfp_fields(current.cfp.as_ref()))
                .filter(|(after, before)| after != before)
                .map(|(after, _)| after),
        );
    }
    writer.set(TABLE, id, &fields)?;
    if cfp_changed {
        tasks::follow_cfp(writer, id, edit.cfp.as_ref())
    } else {
        Ok(Vec::new())
    }
}

/// Sets a conference's status.
pub(crate) fn set_conference_status(
    writer: &mut Writer<'_>,
    id: &str,
    status: ConferenceStatus,
) -> Result<()> {
    let current = load(writer.tx(), id)?;
    if current.event_type != EventType::Conference {
        return Err(Error::Invalid("only a conference has a status".into()));
    }
    if current.conference_status == status {
        return Ok(());
    }
    writer.set(TABLE, id, &[("conference_status", json!(status.as_str()))])
}

/// Deletes an event together with the tasks linked to it. Returns how many
/// tasks went with it.
pub(crate) fn delete(writer: &mut Writer<'_>, id: &str, now: &Now) -> Result<u32> {
    load(writer.tx(), id)?;
    let deleted = trash::deleted(now, &new_id());
    let removed = delete_with_tasks(writer, id, &deleted)?;
    Ok(removed)
}

/// Marks an event and its live tasks with `deleted`. Returns the task count.
pub(crate) fn delete_with_tasks(
    writer: &mut Writer<'_>,
    id: &str,
    deleted: &[(&str, Json)],
) -> Result<u32> {
    let task_ids = tasks::linked_ids(writer.tx(), id)?;
    for task_id in &task_ids {
        writer.set("tasks", task_id, deleted)?;
    }
    writer.set(TABLE, id, deleted)?;
    Ok(u32::try_from(task_ids.len()).unwrap_or(u32::MAX))
}

/// Undoes [`delete`]: brings back the event and the tasks that were deleted
/// with it. An event whose space has since been deleted returns to the Inbox.
pub(crate) fn restore(writer: &mut Writer<'_>, id: &str) -> Result<()> {
    let (space_id, deletion_id): (String, Option<String>) = writer
        .tx()
        .query_row(
            "SELECT space_id, deletion_id FROM events
              WHERE id = ?1 AND deleted_at IS NOT NULL AND purged_at IS NULL",
            params![id],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()?
        .ok_or(Error::NotFound("event"))?;

    writer.set(TABLE, id, &trash::restored())?;
    let space_id = if spaces::is_live(writer.tx(), &space_id)? {
        space_id
    } else {
        writer.set(TABLE, id, &[("space_id", json!(INBOX_SPACE_ID))])?;
        INBOX_SPACE_ID.to_string()
    };
    tags::fit(writer, id, &space_id)?;
    if let Some(deletion_id) = deletion_id {
        for task_id in tasks::deleted_together(writer.tx(), &deletion_id)? {
            tasks::restore(writer, &task_id)?;
        }
    }
    Ok(())
}

/// The five "when" columns, in a fixed order.
fn cfp_fields(cfp: Option<&Due>) -> [(&'static str, Json); 3] {
    [
        ("cfp_date", json!(cfp.map(|cfp| &cfp.date))),
        ("cfp_time", json!(cfp.and_then(|cfp| cfp.time.as_ref()))),
        ("cfp_zone", json!(cfp.and_then(|cfp| cfp.zone.as_ref()))),
    ]
}

fn when_fields(when: &When) -> [(&'static str, Json); 5] {
    [
        ("start_date", json!(when.start_date)),
        ("end_date", json!(when.end_date)),
        ("start_time", json!(when.start_time)),
        ("end_time", json!(when.end_time)),
        ("zone", json!(when.zone)),
    ]
}

fn clean_title(title: &str) -> Result<String> {
    text::required(title, "an event", "title", MAX_TITLE_CHARS)
}

fn check_location(location: &str) -> Result<()> {
    text::limit(location, MAX_LOCATION_CHARS, "the location is too long")
}

fn check_notes(notes: &str) -> Result<()> {
    text::limit(notes, MAX_NOTES_CHARS, "the notes are too long")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{TestDb, now};

    const NOW: &str = "2026-12-14T10:00:00+02:00[Europe/Kyiv]";

    fn when(start: &str, end: &str) -> When {
        let (start_date, start_time) = split(start);
        let (end_date, end_time) = split(end);
        When {
            start_date,
            end_date,
            start_time,
            end_time,
            zone: None,
        }
    }

    /// "2026-12-20 09:00" or "2026-12-20".
    fn split(text: &str) -> (String, Option<String>) {
        match text.split_once(' ') {
            Some((date, time)) => (date.to_string(), Some(time.to_string())),
            None => (text.to_string(), None),
        }
    }

    fn kyiv() -> TimeZone {
        TimeZone::get("Europe/Kyiv").expect("zone")
    }

    #[test]
    fn the_parts_of_when_must_fit_together() {
        assert!(when("2026-12-20", "2026-12-22").validate().is_ok());
        assert!(when("2026-12-20", "2026-12-20").validate().is_ok());
        assert!(
            when("2026-12-20 09:00", "2026-12-20 10:30")
                .validate()
                .is_ok()
        );
        assert!(
            when("2026-12-20 09:00", "2026-12-20 09:00")
                .validate()
                .is_ok(),
            "a moment with no length is allowed"
        );

        assert!(when("2026-12-22", "2026-12-20").validate().is_err());
        assert!(
            when("2026-12-20 10:00", "2026-12-20 09:00")
                .validate()
                .is_err()
        );
        assert!(when("2026-12-20 10:00", "2026-12-20").validate().is_err());
        assert!(when("2026-12-20", "2026-12-20 10:00").validate().is_err());
        assert!(when("2026-12-20", "soon").validate().is_err());

        let pinned_all_day = When {
            zone: Some("Europe/Kyiv".into()),
            ..when("2026-12-20", "2026-12-20")
        };
        assert!(pinned_all_day.validate().is_err(), "a zone needs times");
    }

    #[test]
    fn pinned_times_are_converted_and_can_change_the_day() {
        // 20:00 to 22:00 in San Francisco is 06:00 to 08:00 the next day in Kyiv.
        let talk = When {
            zone: Some("America/Los_Angeles".into()),
            ..when("2026-12-20 20:00", "2026-12-20 22:00")
        };
        let span = talk.resolve(&kyiv()).expect("valid");
        assert_eq!(span.first.to_string(), "2026-12-21");
        assert_eq!(span.last().to_string(), "2026-12-21");
        assert_eq!(
            span.start_time.map(dates::format_time).as_deref(),
            Some("06:00")
        );
        assert_eq!(
            span.end_time.map(dates::format_time).as_deref(),
            Some("08:00")
        );
    }

    #[test]
    fn an_event_ending_at_midnight_is_not_shown_on_the_next_day() {
        let party = when("2026-12-31 21:00", "2027-01-01 00:00");
        let span = party.resolve(&kyiv()).expect("valid");
        assert_eq!(span.last().to_string(), "2026-12-31");

        let later = when("2026-12-31 21:00", "2027-01-01 00:30");
        assert_eq!(
            later.resolve(&kyiv()).expect("valid").last().to_string(),
            "2027-01-01"
        );
    }

    #[test]
    fn an_unknown_zone_falls_back_to_the_times_as_entered() {
        let odd = When {
            zone: Some("Mars/Olympus".into()),
            ..when("2026-12-20 09:00", "2026-12-20 10:00")
        };
        assert!(odd.validate().is_err(), "it cannot be saved");
        let span = odd.resolve_leniently(&kyiv()).expect("still readable");
        assert_eq!(span.first.to_string(), "2026-12-20");
    }

    /// Sync merges per field, so an edit must not rewrite fields it did not change.
    #[test]
    fn an_edit_writes_only_the_fields_that_changed() {
        let mut db = TestDb::new();
        let now = now(NOW);
        let new = NewEvent {
            title: "Standup".into(),
            when: when("2026-12-20 09:00", "2026-12-20 09:15"),
            ..NewEvent::default()
        };
        let id = db.write(|w| create(w, &new, &now));
        assert_eq!(
            db.changed_columns(&id),
            [
                "space_id",
                "title",
                "created_at",
                "start_date",
                "end_date",
                "start_time",
                "end_time"
            ],
            "empty fields are left at their defaults"
        );
        let created = db.changed_columns(&id).len();

        let current = get(&db.conn, &id, &now).expect("event");
        let unchanged = EventEdit {
            title: current.title.clone(),
            notes: current.notes.clone(),
            location: current.location.clone(),
            tags: current.tags.clone(),
            when: current.when.clone(),
            event_type: current.event_type,
            conference_status: current.conference_status,
            reminders: current.reminders.clone(),
            cfp: current.cfp.clone(),
        };
        db.write(|w| update(w, &id, &unchanged));
        assert_eq!(db.changed_columns(&id).len(), created, "nothing changed");

        let mut longer = unchanged.clone();
        longer.when.end_time = Some("09:30".into());
        db.write(|w| update(w, &id, &longer));
        assert_eq!(db.changed_columns(&id)[created..], ["end_time"]);
    }

    #[test]
    fn only_a_conference_takes_a_status() {
        let mut db = TestDb::new();
        let now = now(NOW);
        let new = NewEvent {
            title: "Dentist".into(),
            when: when("2026-12-20", "2026-12-20"),
            ..NewEvent::default()
        };
        let id = db.write(|w| create(w, &new, &now));

        let tx = db.conn.transaction().expect("begin");
        let mut clock =
            crate::hlc::Clock::new("dddddddddddddddddddddddddddddddd", None).expect("clock");
        let refused = set_conference_status(
            &mut Writer::new(&tx, &mut clock),
            &id,
            ConferenceStatus::Speaking,
        );
        assert!(matches!(refused, Err(Error::Invalid(_))));
    }
}
