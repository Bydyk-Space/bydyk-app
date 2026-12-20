//! Calendar feeds: calendars kept somewhere else, subscribed to by address
//! and shown read-only next to Bydyk's own events.
//!
//! Three things are stored:
//!
//! * the subscription (name, address, space): the user's own data, written
//!   through [`Writer`] like everything else that will sync;
//! * the feed's events as last fetched, unfolded into one row per date by
//!   [`crate::ics`]: a cache that every device builds for itself;
//! * when the feed was last fetched and whether that worked.
//!
//! Fetching is the shell's job, because it needs the network. The engine
//! says which feeds are due ([`requests`]) and takes what came back
//! ([`record`]).

use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::changes::Writer;
use crate::dates::{self, Now};
use crate::error::{Error, Result};
use crate::events::{self, LocalWhen, Placement, When};
use crate::ids::{INBOX_SPACE_ID, new_id};
use crate::{ics, reminders, spaces, tags, text, trash};

const TABLE: &str = "feeds";
const MAX_NAME_CHARS: usize = 80;
const MAX_URL_CHARS: usize = 2000;
const MAX_ERROR_CHARS: usize = 300;
const MAX_EMAIL_CHARS: usize = 254;

/// A feed is fetched again once this long has passed since the last try.
pub const REFRESH_MINUTES: u32 = 30;
/// A fetch keeps the events from this many days back...
const DAYS_BACK: i32 = 370;
/// ...to this many days ahead. Repeating events are unfolded up to there.
const DAYS_AHEAD: i32 = 550;
const MINUTE_MILLIS: i64 = 60 * 1000;

/// A subscription and how its last fetch went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct Feed {
    pub id: String,
    /// The user's name for it, else the calendar's own, else where it comes from.
    pub name: String,
    /// The space it was added to. A feed stays in its space.
    pub space_id: String,
    /// The ids of its tags, which its events are shown with; at least one.
    pub tags: Vec<String>,
    /// The server the feed comes from. The full address is a secret and is
    /// not handed out.
    pub host: String,
    /// How many events are stored from the last fetch that worked.
    pub events: u32,
    /// Minutes since the last fetch that worked; `None` if none has yet.
    pub minutes_since_update: Option<u32>,
    /// Why the last try failed, if it did. What was fetched before is kept.
    pub error: Option<String>,
    /// The user's email address in this calendar, when they gave one. Empty
    /// otherwise, and the calendar's owner is worked out from the feed.
    pub email: String,
    /// Minutes before each of its events starts that a reminder is given;
    /// `None` for no reminders.
    pub reminder: Option<u32>,
}

/// The user's answer to an invitation.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Response {
    Accepted,
    Declined,
    Tentative,
    /// Invited, not answered yet.
    Pending,
}

impl Response {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Declined => "declined",
            Self::Tentative => "tentative",
            Self::Pending => "pending",
        }
    }

    fn parse(text: &str) -> Option<Self> {
        match text {
            "accepted" => Some(Self::Accepted),
            "declined" => Some(Self::Declined),
            "tentative" => Some(Self::Tentative),
            "pending" => Some(Self::Pending),
            _ => None,
        }
    }
}

/// What is needed to subscribe to a feed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct NewFeed {
    /// `https://`, `http://` or `webcal://`.
    pub url: String,
    /// Left empty, the calendar's own name is used once it has been fetched.
    pub name: Option<String>,
    /// Defaults to the Inbox.
    pub space_id: Option<String>,
    /// Tags of that space. Left empty, the feed gets the space's first tag.
    pub tags: Vec<String>,
    /// The user's email address in this calendar, to find their answers to
    /// invitations. Left empty, the calendar's owner is worked out.
    pub email: Option<String>,
    /// Minutes before each of its events starts that a reminder is given.
    pub reminder: Option<u32>,
}

/// What can be changed about a subscription.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct FeedEdit {
    pub name: String,
    /// Tags of the feed's space; at least one.
    pub tags: Vec<String>,
    /// A new address, or `None` to keep the current one.
    pub url: Option<String>,
    /// The user's email address in this calendar; empty for none. A change
    /// shows in the events once the feed is next fetched.
    pub email: String,
    /// Minutes before each of its events starts that a reminder is given;
    /// `None` for no reminders.
    pub reminder: Option<u32>,
}

/// An event from a feed. It cannot be changed in Bydyk.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub struct ExternalEvent {
    /// Identifies the event until the feed is next fetched.
    pub id: String,
    pub feed_id: String,
    pub feed_name: String,
    /// The feed's space.
    pub space_id: String,
    /// The feed's tags.
    pub tags: Vec<String>,
    pub title: String,
    pub location: String,
    /// The feed's description of the event, as plain text.
    pub notes: String,
    /// When it happens in the user's current time zone.
    pub local: LocalWhen,
    /// The event is over.
    pub past: bool,
    /// The user's answer to the invitation, when the feed tells.
    pub response: Option<Response>,
}

/// A feed to fetch. Holds the address, so it stays inside the backend.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Request {
    pub id: String,
    pub url: String,
}

/// Which feeds to fetch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Which<'a> {
    /// Those not tried in the last [`REFRESH_MINUTES`].
    Due,
    /// Every feed, now.
    All,
    /// This one, now.
    One(&'a str),
}

/// A feed's event resolved against the current moment.
pub(crate) struct Seen {
    pub(crate) event: ExternalEvent,
    pub(crate) place: Placement,
    /// The feed's own id for the event; the same on every date of a repeating one.
    pub(crate) uid: String,
    /// The feed's reminder, in minutes before the event starts.
    pub(crate) reminder: Option<u32>,
}

// ---------------------------------------------------------------- reading

/// Live feeds in the order they were added.
pub fn list(conn: &Connection, now: &Now) -> Result<Vec<Feed>> {
    let mut statement = conn.prepare(concat!(
        "SELECT f.id, f.name, f.space_id, f.url, s.fetched_at, s.error,
                (SELECT count(*) FROM feed_events e WHERE e.feed_id = f.id), f.email,
                f.reminder_minutes, ",
        tags::column!("f.id"),
        " FROM feeds f LEFT JOIN feed_state s ON s.feed_id = f.id
          WHERE f.deleted_at IS NULL
          ORDER BY f.created_at, f.id",
    ))?;
    let feeds = statement
        .query_map([], |row| {
            let name: String = row.get(1)?;
            let url: String = row.get(3)?;
            let fetched_at: Option<i64> = row.get(4)?;
            let events: i64 = row.get(6)?;
            let host = host_of(&url).to_string();
            Ok(Feed {
                id: row.get(0)?,
                name: if name.is_empty() { host.clone() } else { name },
                space_id: row.get(2)?,
                tags: tags::decode(row.get(9)?),
                host,
                events: u32::try_from(events).unwrap_or(u32::MAX),
                minutes_since_update: fetched_at.map(|at| {
                    let minutes = now.millis().saturating_sub(at).max(0) / MINUTE_MILLIS;
                    u32::try_from(minutes).unwrap_or(u32::MAX)
                }),
                error: row.get(5)?,
                email: row.get(7)?,
                reminder: row.get(8)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(feeds)
}

pub fn get(conn: &Connection, id: &str, now: &Now) -> Result<Feed> {
    list(conn, now)?
        .into_iter()
        .find(|feed| feed.id == id)
        .ok_or(Error::NotFound("feed"))
}

/// The feeds to fetch, with their addresses.
pub fn requests(conn: &Connection, which: Which<'_>, now: &Now) -> Result<Vec<Request>> {
    let stale_before = now.millis() - i64::from(REFRESH_MINUTES) * MINUTE_MILLIS;
    let (only_id, tried_before) = match which {
        Which::Due => (None, Some(stale_before)),
        Which::All => (None, None),
        Which::One(id) => (Some(id), None),
    };
    let mut statement = conn.prepare(
        "SELECT f.id, f.url
           FROM feeds f LEFT JOIN feed_state s ON s.feed_id = f.id
          WHERE f.deleted_at IS NULL
            AND (?1 IS NULL OR f.id = ?1)
            AND (?2 IS NULL OR s.attempted_at IS NULL OR s.attempted_at < ?2)
          ORDER BY f.created_at, f.id",
    )?;
    let requests = statement
        .query_map(params![only_id, tried_before], |row| {
            Ok(Request {
                id: row.get(0)?,
                url: row.get(1)?,
            })
        })?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    Ok(requests)
}

/// Whether a feed has yet to be fetched for the first time.
pub(crate) fn never_fetched(conn: &Connection, id: &str) -> Result<bool> {
    let fetched: Option<i64> = conn
        .query_row(
            "SELECT fetched_at FROM feed_state WHERE feed_id = ?1",
            params![id],
            |row| row.get(0),
        )
        .optional()?
        .flatten();
    Ok(fetched.is_none())
}

/// The events of live feeds that may touch the days `from..=to` in the user's
/// zone. Invitations the user declined are left out: they are not going.
pub(crate) fn between(
    conn: &Connection,
    from: jiff::civil::Date,
    to: jiff::civil::Date,
    now: &Now,
) -> Result<Vec<Seen>> {
    // A time given in UTC can land a day away from the stored date, so the
    // query takes a day's margin and the exact check is done after converting.
    let mut statement = conn.prepare(concat!(
        "SELECT e.id, e.feed_id, f.name, f.url, f.space_id, e.title, e.location, e.notes,
                e.start_date, e.end_date, e.start_time, e.end_time, e.zone, e.response,
                e.uid, f.reminder_minutes, ",
        tags::column!("f.id"),
        " FROM feed_events e JOIN feeds f ON f.id = e.feed_id AND f.deleted_at IS NULL
          WHERE e.end_date >= ?1 AND e.start_date <= ?2
            AND (e.response IS NULL OR e.response <> 'declined')",
    ))?;
    let rows = statement
        .query_map(
            params![
                dates::add_days(from, -1).to_string(),
                dates::add_days(to, 1).to_string()
            ],
            |row| {
                let row_id: i64 = row.get(0)?;
                let feed_name: String = row.get(2)?;
                let url: String = row.get(3)?;
                let when = When {
                    start_date: row.get(8)?,
                    end_date: row.get(9)?,
                    start_time: row.get(10)?,
                    end_time: row.get(11)?,
                    zone: row.get(12)?,
                };
                let response: Option<String> = row.get(13)?;
                let event = ExternalEvent {
                    id: format!("feed-{row_id}"),
                    feed_id: row.get(1)?,
                    feed_name: if feed_name.is_empty() {
                        host_of(&url).to_string()
                    } else {
                        feed_name
                    },
                    space_id: row.get(4)?,
                    tags: tags::decode(row.get(16)?),
                    title: row.get(5)?,
                    location: row.get(6)?,
                    notes: row.get(7)?,
                    // Filled in below, once the times are converted.
                    local: LocalWhen {
                        start_date: String::new(),
                        end_date: String::new(),
                        start_time: None,
                        end_time: None,
                    },
                    past: false,
                    response: response.as_deref().and_then(Response::parse),
                };
                let uid: String = row.get(14)?;
                let reminder: Option<u32> = row.get(15)?;
                Ok((event, when, uid, reminder))
            },
        )?
        .collect::<rusqlite::Result<Vec<_>>>()?;

    Ok(rows
        .into_iter()
        .filter_map(|(mut event, when, uid, reminder)| {
            let place = events::place(&when, now).ok()?;
            event.local = place.local();
            event.past = place.past;
            Some(Seen {
                event,
                place,
                uid,
                reminder,
            })
        })
        .filter(|seen| seen.place.last >= from && seen.place.first <= to)
        .collect())
}

// ---------------------------------------------------------------- writing

/// Subscribes to a feed. Returns its id. Nothing is fetched here.
pub(crate) fn create(writer: &mut Writer<'_>, new: &NewFeed, now: &Now) -> Result<String> {
    let url = clean_url(&new.url)?;
    let name = clean_name(new.name.as_deref().unwrap_or_default())?;
    let email = clean_email(new.email.as_deref().unwrap_or_default())?;
    let space_id = new.space_id.as_deref().unwrap_or(INBOX_SPACE_ID);
    spaces::require_live(writer.tx(), space_id)?;

    let id = new_id();
    let mut fields = vec![
        ("space_id", json!(space_id)),
        ("url", json!(url)),
        ("created_at", json!(now.millis())),
    ];
    if !name.is_empty() {
        fields.push(("name", json!(name)));
    }
    if !email.is_empty() {
        fields.push(("email", json!(email)));
    }
    if let Some(minutes) = new.reminder {
        reminders::check(minutes)?;
        fields.push(("reminder_minutes", json!(minutes)));
    }
    writer.set(TABLE, &id, &fields)?;
    tags::start(writer, &id, space_id, &new.tags)?;
    Ok(id)
}

/// Applies the feed dialog's form, writing only what changed. A new address
/// drops what was fetched from the old one.
pub(crate) fn update(writer: &mut Writer<'_>, id: &str, edit: &FeedEdit) -> Result<()> {
    let Stored {
        name: current_name,
        space_id: current_space,
        url: current_url,
        email: current_email,
        reminder: current_reminder,
    } = load(writer.tx(), id)?;
    let name = clean_name(&edit.name)?;
    let email = clean_email(&edit.email)?;

    let mut fields = Vec::new();
    // Saving the form untouched must not turn a borrowed name (the
    // calendar's own, or the host) into a chosen one.
    let shown = if current_name.is_empty() {
        host_of(&current_url)
    } else {
        &current_name
    };
    if name != shown {
        fields.push(("name", json!(name)));
    }
    if edit.tags != tags::of(writer.tx(), id)? {
        tags::set(writer, id, &current_space, &edit.tags)?;
    }
    if let Some(url) = &edit.url {
        let url = clean_url(url)?;
        if url != current_url {
            fields.push(("url", json!(url)));
            forget_fetched(writer.tx(), id)?;
        }
    }
    if email != current_email {
        fields.push(("email", json!(email)));
    }
    if edit.reminder != current_reminder {
        if let Some(minutes) = edit.reminder {
            reminders::check(minutes)?;
        }
        fields.push(("reminder_minutes", json!(edit.reminder)));
    }
    writer.set(TABLE, id, &fields)
}

pub(crate) fn delete(writer: &mut Writer<'_>, id: &str, now: &Now) -> Result<()> {
    load(writer.tx(), id)?;
    writer.set(TABLE, id, &trash::deleted(now, &new_id()))
}

/// Undoes [`delete`]. A feed whose space has since been deleted returns to the Inbox.
pub(crate) fn restore(writer: &mut Writer<'_>, id: &str) -> Result<()> {
    let space_id: String = writer
        .tx()
        .query_row(
            "SELECT space_id FROM feeds
              WHERE id = ?1 AND deleted_at IS NOT NULL AND purged_at IS NULL",
            params![id],
            |row| row.get(0),
        )
        .optional()?
        .ok_or(Error::NotFound("feed"))?;
    writer.set(TABLE, id, &trash::restored())?;
    let space_id = if spaces::is_live(writer.tx(), &space_id)? {
        space_id
    } else {
        writer.set(TABLE, id, &[("space_id", json!(INBOX_SPACE_ID))])?;
        INBOX_SPACE_ID.to_string()
    };
    tags::fit(writer, id, &space_id)
}

/// Takes what fetching a feed gave: the feed's text, or why it could not be
/// had. Text that reads as a calendar replaces everything stored for the
/// feed; anything else is noted as the feed's error and what was stored
/// before stays. A feed that no longer exists is ignored.
pub(crate) fn record(
    writer: &mut Writer<'_>,
    id: &str,
    fetched: std::result::Result<&str, &str>,
    now: &Now,
) -> Result<()> {
    let Ok(Stored { name, email, .. }) = load(writer.tx(), id) else {
        return Ok(());
    };
    let me = Some(email.as_str()).filter(|email| !email.is_empty());
    let today = now.today();
    let read = fetched.map_err(str::to_string).and_then(|body| {
        ics::read(
            body,
            me,
            dates::add_days(today, -DAYS_BACK),
            dates::add_days(today, DAYS_AHEAD),
        )
        .map_err(|e| e.to_string())
    });

    match read {
        Ok(feed) => {
            let tx = writer.tx();
            tx.execute("DELETE FROM feed_events WHERE feed_id = ?1", params![id])?;
            let mut insert = tx.prepare(
                "INSERT INTO feed_events
                        (feed_id, uid, title, location, notes,
                         start_date, end_date, start_time, end_time, zone, response)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
            )?;
            for occurrence in &feed.occurrences {
                let when = &occurrence.when;
                insert.execute(params![
                    id,
                    occurrence.uid,
                    occurrence.title,
                    occurrence.location,
                    occurrence.notes,
                    when.start_date,
                    when.end_date,
                    when.start_time,
                    when.end_time,
                    when.zone,
                    occurrence.response.map(Response::as_str),
                ])?;
            }
            drop(insert);
            note(tx, id, now, None)?;
            if feed.unreadable > 0 {
                log::warn!("feed {id}: {} events could not be read", feed.unreadable);
            }

            // A feed the user has not named takes the calendar's own name.
            if name.is_empty()
                && let Some(own) = feed.name
                && let Ok(own) = clean_name(&own.chars().take(MAX_NAME_CHARS).collect::<String>())
                && !own.is_empty()
            {
                writer.set(TABLE, id, &[("name", json!(own))])?;
            }
        }
        Err(reason) => {
            let reason: String = reason.chars().take(MAX_ERROR_CHARS).collect();
            note(writer.tx(), id, now, Some(&reason))?;
        }
    }
    Ok(())
}

/// Removes everything fetched for a feed. Used when it is erased from the
/// Trash or its address changes.
pub(crate) fn forget_fetched(conn: &Connection, id: &str) -> Result<()> {
    conn.execute("DELETE FROM feed_events WHERE feed_id = ?1", params![id])?;
    conn.execute("DELETE FROM feed_state WHERE feed_id = ?1", params![id])?;
    Ok(())
}

/// Records a try at fetching: now, and whether it failed.
fn note(conn: &Connection, id: &str, now: &Now, error: Option<&str>) -> Result<()> {
    conn.execute(
        "INSERT INTO feed_state (feed_id, attempted_at, fetched_at, error)
         VALUES (?1, ?2, CASE WHEN ?3 IS NULL THEN ?2 END, ?3)
         ON CONFLICT (feed_id) DO UPDATE SET
             attempted_at = excluded.attempted_at,
             fetched_at = coalesce(excluded.fetched_at, feed_state.fetched_at),
             error = excluded.error",
        params![id, now.millis(), error],
    )?;
    Ok(())
}

/// A live feed as stored.
struct Stored {
    name: String,
    space_id: String,
    url: String,
    email: String,
    reminder: Option<u32>,
}

fn load(conn: &Connection, id: &str) -> Result<Stored> {
    conn.query_row(
        "SELECT name, space_id, url, email, reminder_minutes
               FROM feeds WHERE id = ?1 AND deleted_at IS NULL",
        params![id],
        |row| {
            Ok(Stored {
                name: row.get(0)?,
                space_id: row.get(1)?,
                url: row.get(2)?,
                email: row.get(3)?,
                reminder: row.get(4)?,
            })
        },
    )
    .optional()?
    .ok_or(Error::NotFound("feed"))
}

/// An optional name: trimmed, possibly empty, not too long.
fn clean_name(name: &str) -> Result<String> {
    let name = name.trim();
    text::limit(
        name,
        MAX_NAME_CHARS,
        &format!("a feed name can be at most {MAX_NAME_CHARS} characters"),
    )?;
    Ok(name.to_string())
}

/// An optional email address: trimmed, in lower case, possibly empty. Only
/// its rough shape is checked; it is compared with a feed, never written to.
fn clean_email(email: &str) -> Result<String> {
    let email = email.trim().to_lowercase();
    if email.is_empty() {
        return Ok(email);
    }
    let shaped = email
        .split_once('@')
        .is_some_and(|(name, server)| !name.is_empty() && !server.is_empty());
    if !shaped || email.chars().any(char::is_whitespace) || email.chars().count() > MAX_EMAIL_CHARS
    {
        return Err(Error::Invalid("that isn't an email address".into()));
    }
    Ok(email)
}

/// Checks an address is one a calendar can be fetched from and puts it in
/// the form it is fetched in. `webcal://` is how calendar apps write
/// "subscribe to this"; the calendar itself is served over HTTPS.
fn clean_url(url: &str) -> Result<String> {
    let url = url.trim();
    let invalid = |why: &str| {
        Err(Error::Invalid(format!(
            "that isn't a calendar address: {why}"
        )))
    };
    if url.chars().count() > MAX_URL_CHARS {
        return invalid("it is too long");
    }
    if url.chars().any(char::is_whitespace) {
        return invalid("it has a space in it");
    }
    let lower = url.to_ascii_lowercase();
    let (scheme, rest) = if lower.starts_with("webcal://") {
        ("https://", url.get("webcal://".len()..))
    } else if lower.starts_with("https://") {
        ("https://", url.get("https://".len()..))
    } else if lower.starts_with("http://") {
        ("http://", url.get("http://".len()..))
    } else {
        return invalid("it should start with https://, http:// or webcal://");
    };
    let url = format!("{scheme}{}", rest.unwrap_or_default());
    if host_of(&url).is_empty() {
        return invalid("it has no server name");
    }
    Ok(url)
}

/// The server part of an address, without any user name or port: the one
/// piece of it that is safe to show.
fn host_of(url: &str) -> &str {
    let after_scheme = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default();
    let host = authority
        .rsplit_once('@')
        .map_or(authority, |(_, host)| host);
    host.split(':').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_are_checked_and_webcal_becomes_https() {
        assert_eq!(
            clean_url("  webcal://calendar.example.com/a/b.ics?key=1 ").expect("valid"),
            "https://calendar.example.com/a/b.ics?key=1"
        );
        assert_eq!(
            clean_url("HTTPS://Calendar.Example.com/x.ics").expect("valid"),
            "https://Calendar.Example.com/x.ics"
        );
        assert!(clean_url("http://intranet/cal.ics").is_ok());

        for bad in [
            "",
            "calendar.example.com/x.ics",
            "ftp://example.com/x.ics",
            "file:///etc/passwd",
            "https://",
            "https:///x.ics",
            "https://example.com/my calendar.ics",
        ] {
            assert!(matches!(clean_url(bad), Err(Error::Invalid(_))), "{bad:?}");
        }
    }

    #[test]
    fn only_the_server_name_of_an_address_is_shown() {
        assert_eq!(
            host_of("https://calendar.google.com/calendar/ical/secret/basic.ics"),
            "calendar.google.com"
        );
        assert_eq!(
            host_of("https://user:password@example.com:8443/x"),
            "example.com"
        );
        assert_eq!(host_of("http://intranet?token=abc"), "intranet");
        assert_eq!(host_of(""), "");
    }
}
