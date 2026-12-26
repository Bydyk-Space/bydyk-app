//! The vault: one user's encrypted Bydyk data and the key that opens it.
//!
//! A vault is in one of three states (see [`Status`]):
//!
//! * **first run**: nothing exists yet; [`Vault::create`] makes the key and the
//!   database and returns the recovery code;
//! * **locked**: the database exists but the key is not at hand, either
//!   because there is no keychain and a passphrase is needed, or because the
//!   keychain entry is gone and the recovery code is needed;
//! * **ready**: the database is open.
//!
//! The key is always stored (keychain or passphrase-protected file) before the
//! database is created, so a database never exists without a way back in.

use std::path::{Path, PathBuf};

use rusqlite::Connection;
use serde::{Deserialize, Serialize};

use crate::agenda::{self, Calendar};
use crate::audit::{self, Action, Activity, Note};
use crate::backups::{self, Backups};
use crate::changes::{self, Writer};
use crate::dates::Now;
use crate::error::{Error, Result};
use crate::events::{self, ConferenceStatus, Event, EventEdit, NewEvent};
use crate::feeds::{self, Feed, FeedEdit, NewFeed};
use crate::hlc::{self, Clock};
use crate::keyfile::{self, KdfParams, KeyFile};
use crate::keys::RootKey;
use crate::keystore::KeyStore;
use crate::reminders::{self, Kind, Reminder};
use crate::settings::{self, AssistantAccess, Settings, TextSize, Theme, TimeFormat, WeekStart};
use crate::spaces::{self, Removed, Space};
use crate::tags;
use crate::tasks::{self, NewTask, Task, TaskEdit};
use crate::trash::{self, Trash};
use crate::{db, migrations, recovery};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(
    tag = "state",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Status {
    FirstRun {
        /// No keychain on this system: setting up needs a passphrase.
        needs_passphrase: bool,
    },
    Locked {
        unlock: Unlock,
        /// No keychain on this system: restoring with the recovery code also
        /// needs a new passphrase to protect the key from then on.
        needs_passphrase: bool,
    },
    Ready {
        /// Whether the user has confirmed they saved the recovery code.
        recovery_code_acknowledged: bool,
    },
}

/// What the user has to provide to unlock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "camelCase")]
pub enum Unlock {
    Passphrase,
    RecoveryCode,
}

pub struct Vault {
    data_dir: PathBuf,
    keystore: Box<dyn KeyStore>,
    key_file: KeyFile,
    open: Option<Open>,
    /// A fixed "now", for tests. Normally the system clock is used.
    fixed_now: Option<Now>,
    /// Unlock attempts that failed since the last one that worked. They go
    /// into the audit log once it is open.
    failed_unlocks: u32,
    /// The assistant acting just now, for the audit log; `None` for the user.
    actor: Option<String>,
}

struct Open {
    conn: Connection,
    clock: Clock,
    root_key: RootKey,
    recovery_code_acknowledged: bool,
}

impl Vault {
    pub fn new(data_dir: impl Into<PathBuf>, keystore: impl KeyStore + 'static) -> Self {
        let data_dir = data_dir.into();
        let key_file = KeyFile::new(data_dir.join("key.json"));
        Self {
            data_dir,
            keystore: Box::new(keystore),
            key_file,
            open: None,
            fixed_now: None,
            failed_unlocks: 0,
            actor: None,
        }
    }

    /// Overrides the cost of passphrase stretching. Tests use this to stay fast.
    #[must_use]
    pub fn with_kdf_params(mut self, params: KdfParams) -> Self {
        self.key_file = KeyFile::new(self.key_file.path()).with_params(params);
        self
    }

    pub fn database_path(&self) -> PathBuf {
        self.data_dir.join("bydyk.db")
    }

    pub fn backup_dir(&self) -> PathBuf {
        self.data_dir.join("backups")
    }

    /// Called once at launch: opens the database if the keychain has the key.
    pub fn start(&mut self) -> Result<Status> {
        if self.open.is_none() && self.database_exists() && self.keystore.is_available() {
            match self.keystore.load() {
                Ok(Some(key)) => match self.open_with(key, false) {
                    Ok(()) => {}
                    Err(Error::WrongKey) => {
                        log::warn!("the key in the keychain does not open this database");
                    }
                    Err(e) => return Err(e),
                },
                Ok(None) => log::info!("no key in the keychain; the recovery code is needed"),
                Err(e) => log::warn!("could not read the keychain: {e}"),
            }
        }
        Ok(self.status())
    }

    pub fn status(&self) -> Status {
        let needs_passphrase = !self.keystore.is_available();
        match &self.open {
            Some(open) => Status::Ready {
                recovery_code_acknowledged: open.recovery_code_acknowledged,
            },
            None if !self.database_exists() => Status::FirstRun { needs_passphrase },
            None => Status::Locked {
                unlock: if self.key_file.exists() {
                    Unlock::Passphrase
                } else {
                    Unlock::RecoveryCode
                },
                needs_passphrase,
            },
        }
    }

    /// First-run setup. Returns the recovery code to show the user.
    ///
    /// `passphrase` is used only when there is no keychain, and is then required.
    pub fn create(&mut self, passphrase: Option<&str>) -> Result<String> {
        if self.open.is_some() || self.database_exists() {
            return Err(Error::AlreadySetUp);
        }
        std::fs::create_dir_all(&self.data_dir)?;

        let key = if self.keystore.is_available() {
            // A key left over from an earlier installation is reused, which
            // keeps any backups of that installation readable.
            if let Some(existing) = self.keystore.load()? {
                existing
            } else {
                let key = RootKey::generate()?;
                self.store_in_keychain(&key)?;
                key
            }
        } else {
            let passphrase = passphrase.ok_or(Error::PassphraseRequired)?;
            let key = RootKey::generate()?;
            self.key_file.write(&key, passphrase)?;
            key
        };

        let code = recovery::encode(&key);
        self.open_with(key, false)?;
        self.note(&Note::new(Action::VaultCreated));
        Ok(code)
    }

    pub fn unlock_with_passphrase(&mut self, passphrase: &str) -> Result<()> {
        if self.open.is_some() {
            return Ok(());
        }
        let key = self
            .key_file
            .read(passphrase)
            .inspect_err(|e| self.count_failure(e))?;
        self.open_with(key, false)?;
        self.note_unlock(Action::UnlockedWithPassphrase);
        Ok(())
    }

    /// Restores access with the recovery code and stores the key again.
    ///
    /// `new_passphrase` is used only when there is no keychain, and is then required.
    pub fn unlock_with_recovery_code(
        &mut self,
        code: &str,
        new_passphrase: Option<&str>,
    ) -> Result<()> {
        if self.open.is_some() {
            return Ok(());
        }
        if !self.database_exists() {
            return Err(Error::Internal("there is no database to unlock".into()));
        }
        let key = recovery::decode(code).inspect_err(|e| self.count_failure(e))?;

        // Check the key really opens this database before storing it anywhere.
        drop(
            db::open(&self.database_path(), &key.database_key())
                .inspect_err(|e| self.count_failure(e))?,
        );

        if self.keystore.is_available() {
            self.store_in_keychain(&key)?;
        } else {
            let passphrase = new_passphrase.ok_or(Error::PassphraseRequired)?;
            keyfile::check_passphrase(passphrase)?;
            self.key_file.write(&key, passphrase)?;
        }

        // Needing the recovery code usually means the database has moved to
        // another machine. Give it a fresh device id so two machines never
        // stamp changes under the same one.
        self.open_with(key, true)?;
        self.note_unlock(Action::UnlockedWithRecoveryCode);
        Ok(())
    }

    /// The recovery code, for showing again. Only available while unlocked.
    /// Recorded in the audit log, as it is the key to everything.
    pub fn recovery_code(&self) -> Result<String> {
        let code = recovery::encode(&self.opened()?.root_key);
        self.note(&Note::new(Action::RecoveryCodeShown));
        Ok(code)
    }

    /// Fails while locked, when there is no recovery code to show or save.
    pub fn require_unlocked(&self) -> Result<()> {
        self.opened().map(|_| ())
    }

    /// Saves the recovery code as a text file at `path`. Only available while unlocked.
    pub fn save_recovery_code(&self, path: &Path) -> Result<()> {
        recovery::save(path, &recovery::encode(&self.opened()?.root_key))?;
        self.note(&Note::new(Action::RecoveryCodeSaved).fact("file", &path.display()));
        Ok(())
    }

    pub fn acknowledge_recovery_code(&mut self) -> Result<()> {
        let open = self.opened_mut()?;
        settings::set(&open.conn, settings::RECOVERY_CODE_ACKNOWLEDGED, "1")?;
        open.recovery_code_acknowledged = true;
        self.note(&Note::new(Action::RecoveryCodeAcknowledged));
        Ok(())
    }

    /// Runs `work` on behalf of the assistant called `name`: what it changes
    /// is recorded in the audit log as done by that assistant.
    pub fn as_assistant<T>(&mut self, name: &str, work: impl FnOnce(&mut Self) -> T) -> T {
        self.actor = Some(name.to_string());
        let done = work(self);
        self.actor = None;
        done
    }

    /// The audit log, newest first: up to `limit` entries before the one
    /// with id `before`, or the latest.
    pub fn activity(&self, before: Option<u32>, limit: u32) -> Result<Vec<Activity>> {
        audit::list(&self.opened()?.conn, before, limit, &self.now())
    }

    /// Pins the current moment and time zone. Tests use this; pass `None`
    /// to go back to the system clock.
    pub fn set_now(&mut self, now: Option<Now>) {
        self.fixed_now = now;
    }

    fn now(&self) -> Now {
        self.fixed_now.clone().unwrap_or_else(Now::system)
    }

    // Spaces.

    pub fn spaces(&self) -> Result<Vec<Space>> {
        spaces::list(&self.opened()?.conn)
    }

    /// Adds a space, with a first tag named after it.
    pub fn create_space(&mut self, name: &str) -> Result<String> {
        let now = self.now();
        self.act(
            |id: &String| Note::on(Action::SpaceCreated, "spaces", id),
            |w| spaces::create(w, name, None, &now),
        )
    }

    /// Adds a space with the given icon, or with a folder.
    pub fn create_space_with_icon(
        &mut self,
        name: &str,
        icon: Option<spaces::Icon>,
    ) -> Result<String> {
        let now = self.now();
        self.act(
            |id: &String| Note::on(Action::SpaceCreated, "spaces", id),
            |w| spaces::create(w, name, icon, &now),
        )
    }

    pub fn set_space_icon(&mut self, id: &str, icon: spaces::Icon) -> Result<()> {
        self.act(
            |()| Note::on(Action::SpaceEdited, "spaces", id),
            |w| spaces::set_icon(w, id, icon),
        )
    }

    pub fn rename_space(&mut self, id: &str, name: &str) -> Result<()> {
        self.act(
            |()| Note::on(Action::SpaceEdited, "spaces", id),
            |w| spaces::rename(w, id, name),
        )
    }

    /// Moves a space to sit just before `before`, or to the end.
    pub fn move_space(&mut self, id: &str, before: Option<&str>) -> Result<()> {
        self.write(|w| spaces::move_before(w, id, before))
    }

    /// Deletes a space with every task, event and calendar feed in it.
    /// Returns how many went with it.
    pub fn delete_space(&mut self, id: &str) -> Result<Removed> {
        let now = self.now();
        self.act(
            |removed: &Removed| {
                Note::on(Action::SpaceDeleted, "spaces", id)
                    .count("tasks", removed.tasks)
                    .count("events", removed.events)
                    .count("feeds", removed.feeds)
            },
            |w| spaces::delete(w, id, &now),
        )
    }

    /// Brings back a deleted space and the tasks and events deleted with it.
    pub fn restore_space(&mut self, id: &str) -> Result<()> {
        self.act(
            |()| Note::on(Action::SpaceRestored, "spaces", id),
            |w| spaces::restore(w, id),
        )
    }

    // Tags.

    /// Adds a tag to a space, in the given color or the first free one.
    pub fn create_tag(
        &mut self,
        space_id: &str,
        name: &str,
        color: Option<tags::Color>,
    ) -> Result<String> {
        let now = self.now();
        self.act(
            |id: &String| Note::on(Action::TagCreated, "tags", id),
            |w| tags::create(w, space_id, name, color, &now),
        )
    }

    /// Renames and recolors a tag.
    pub fn update_tag(&mut self, id: &str, name: &str, color: tags::Color) -> Result<()> {
        self.act(
            |()| Note::on(Action::TagEdited, "tags", id),
            |w| tags::update(w, id, name, color),
        )
    }

    /// Moves a tag to sit just before `before` among its space's tags, or to the end.
    pub fn move_tag(&mut self, id: &str, before: Option<&str>) -> Result<()> {
        self.write(|w| tags::move_before(w, id, before))
    }

    /// Deletes a tag, unless something would be left without one.
    pub fn delete_tag(&mut self, id: &str) -> Result<()> {
        let now = self.now();
        self.act(
            |()| Note::on(Action::TagDeleted, "tags", id),
            |w| tags::delete(w, id, &now),
        )
    }

    /// Brings back a deleted tag, onto everything that carried it.
    pub fn restore_tag(&mut self, id: &str) -> Result<()> {
        self.act(
            |()| Note::on(Action::TagRestored, "tags", id),
            |w| tags::restore(w, id),
        )
    }

    /// Switches a space on or off in the calendar. A device-local setting.
    pub fn set_space_visible(&mut self, id: &str, visible: bool) -> Result<()> {
        let conn = &self.opened()?.conn;
        spaces::require_live(conn, id)?;
        let shown = !settings::hidden_spaces(conn)?
            .iter()
            .any(|hidden| hidden == id);
        if shown == visible {
            return Ok(());
        }
        let tx = conn.unchecked_transaction()?;
        settings::set_space_hidden(&tx, id, !visible)?;
        let action = if visible {
            Action::SpaceShown
        } else {
            Action::SpaceHidden
        };
        let note = Note::on(action, "spaces", id).by(self.actor.as_deref());
        audit::record_plain(&tx, &note, &self.now())?;
        tx.commit()?;
        Ok(())
    }

    // Tasks.

    pub fn task(&self, id: &str) -> Result<Task> {
        tasks::get(&self.opened()?.conn, id, &self.now())
    }

    /// The days `from..=to` (`YYYY-MM-DD`) with their tasks and events, from
    /// the spaces that are switched on.
    pub fn calendar(&self, from: &str, to: &str) -> Result<Calendar> {
        let conn = &self.opened()?.conn;
        let hidden = settings::hidden_spaces(conn)?;
        let shown = agenda::Shown {
            hidden_spaces: &hidden,
            lead_days: settings::lead_days(conn)?,
        };
        agenda::calendar(conn, &shown, from, to, &self.now())
    }

    /// The same days with only one space's tasks and events, whether or not
    /// that space is switched on.
    pub fn space_calendar(&self, space_id: &str, from: &str, to: &str) -> Result<Calendar> {
        let conn = &self.opened()?.conn;
        spaces::require_live(conn, space_id)?;
        let others: Vec<String> = spaces::list(conn)?
            .into_iter()
            .map(|space| space.id)
            .filter(|id| id != space_id)
            .collect();
        let shown = agenda::Shown {
            hidden_spaces: &others,
            lead_days: settings::lead_days(conn)?,
        };
        agenda::calendar(conn, &shown, from, to, &self.now())
    }

    pub fn space_tasks(&self, space_id: &str, include_completed: bool) -> Result<Vec<Task>> {
        let conn = &self.opened()?.conn;
        spaces::require_live(conn, space_id)?;
        tasks::in_space(conn, space_id, include_completed, &self.now())
    }

    pub fn create_task(&mut self, new: &NewTask) -> Result<Task> {
        let now = self.now();
        let id = self.act(
            |id: &String| Note::on(Action::TaskCreated, "tasks", id),
            |w| tasks::create(w, new, &now),
        )?;
        self.settle_reminders(Kind::Task, &id)?;
        self.task(&id)
    }

    pub fn update_task(&mut self, id: &str, edit: &TaskEdit) -> Result<Task> {
        self.act(
            |()| Note::on(Action::TaskEdited, "tasks", id),
            |w| tasks::update(w, id, edit),
        )?;
        self.settle_reminders(Kind::Task, id)?;
        self.task(id)
    }

    /// Marks a task done or not done; a repeating one for `day`
    /// (`YYYY-MM-DD`), or for today without one.
    pub fn set_task_completed(
        &mut self,
        id: &str,
        completed: bool,
        day: Option<&str>,
    ) -> Result<()> {
        let now = self.now();
        let action = if completed {
            Action::TaskCompleted
        } else {
            Action::TaskReopened
        };
        self.act(
            |()| Note::on(action, "tasks", id),
            |w| tasks::set_completed(w, id, completed, day, &now),
        )?;
        self.settle_reminders(Kind::Task, id)
    }

    /// Moves a task to another day (`YYYY-MM-DD`), or clears its due date.
    pub fn reschedule_task(&mut self, id: &str, date: Option<&str>) -> Result<()> {
        self.act(
            |()| Note::on(Action::TaskEdited, "tasks", id),
            |w| tasks::reschedule(w, id, date),
        )?;
        self.settle_reminders(Kind::Task, id)
    }

    /// Moves the time to work on a task to another day (`YYYY-MM-DD`).
    pub fn replan_task(&mut self, id: &str, date: &str) -> Result<()> {
        self.act(
            |()| Note::on(Action::TaskEdited, "tasks", id),
            |w| tasks::replan(w, id, date),
        )?;
        self.settle_reminders(Kind::Task, id)
    }

    /// Moves a task to sit just before `before` in its space, or to the end.
    pub fn move_task(&mut self, id: &str, before: Option<&str>) -> Result<()> {
        self.write(|w| tasks::move_before(w, id, before))
    }

    pub fn delete_task(&mut self, id: &str) -> Result<()> {
        let now = self.now();
        self.act(
            |()| Note::on(Action::TaskDeleted, "tasks", id),
            |w| tasks::delete(w, id, &now),
        )
    }

    pub fn restore_task(&mut self, id: &str) -> Result<()> {
        self.act(
            |()| Note::on(Action::TaskRestored, "tasks", id),
            |w| tasks::restore(w, id),
        )
    }

    // Events.

    pub fn event(&self, id: &str) -> Result<Event> {
        events::get(&self.opened()?.conn, id, &self.now())
    }

    /// Every event, the latest start first.
    pub fn events(&self) -> Result<Vec<Event>> {
        events::list(&self.opened()?.conn, &self.now())
    }

    /// The tasks linked to an event, open ones first.
    pub fn event_tasks(&self, event_id: &str) -> Result<Vec<Task>> {
        let conn = &self.opened()?.conn;
        events::require_live(conn, event_id)?;
        tasks::for_event(conn, event_id, &self.now())
    }

    pub fn create_event(&mut self, new: &NewEvent) -> Result<Event> {
        let now = self.now();
        let id = self.act(
            |id: &String| Note::on(Action::EventCreated, "events", id),
            |w| events::create(w, new, &now),
        )?;
        self.settle_reminders(Kind::Event, &id)?;
        self.event(&id)
    }

    pub fn update_event(&mut self, id: &str, edit: &EventEdit) -> Result<Event> {
        let moved = self.act(
            |moved: &Vec<String>| {
                Note::on(Action::EventEdited, "events", id)
                    .count("tasksMoved", u32::try_from(moved.len()).unwrap_or(u32::MAX))
            },
            |w| events::update(w, id, edit),
        )?;
        self.settle_reminders(Kind::Event, id)?;
        // Tasks that moved with the CFP deadline.
        for task in &moved {
            self.settle_reminders(Kind::Task, task)?;
        }
        self.event(id)
    }

    /// Sets a conference's status.
    pub fn set_conference_status(&mut self, id: &str, status: ConferenceStatus) -> Result<()> {
        self.act(
            |()| Note::on(Action::EventEdited, "events", id),
            |w| events::set_conference_status(w, id, status),
        )
    }

    /// Deletes an event and the tasks linked to it. Returns how many tasks went with it.
    pub fn delete_event(&mut self, id: &str) -> Result<u32> {
        let now = self.now();
        self.act(
            |tasks: &u32| Note::on(Action::EventDeleted, "events", id).count("tasks", *tasks),
            |w| events::delete(w, id, &now),
        )
    }

    /// Brings back a deleted event and the tasks deleted with it.
    pub fn restore_event(&mut self, id: &str) -> Result<()> {
        self.act(
            |()| Note::on(Action::EventRestored, "events", id),
            |w| events::restore(w, id),
        )
    }

    // Feeds.

    /// The calendar feeds subscribed to, with how their last fetch went.
    pub fn feeds(&self) -> Result<Vec<Feed>> {
        feeds::list(&self.opened()?.conn, &self.now())
    }

    /// Subscribes to a calendar feed. Nothing is fetched yet: fetch it with
    /// [`Vault::feed_requests`] and [`Vault::record_feed`].
    pub fn create_feed(&mut self, new: &NewFeed) -> Result<Feed> {
        let now = self.now();
        let id = self.act(
            |id: &String| Note::on(Action::FeedCreated, "feeds", id),
            |w| feeds::create(w, new, &now),
        )?;
        feeds::get(&self.opened()?.conn, &id, &now)
    }

    pub fn update_feed(&mut self, id: &str, edit: &FeedEdit) -> Result<Feed> {
        self.act(
            |()| Note::on(Action::FeedEdited, "feeds", id),
            |w| feeds::update(w, id, edit),
        )?;
        self.settle_reminders(Kind::External, id)?;
        feeds::get(&self.opened()?.conn, id, &self.now())
    }

    pub fn delete_feed(&mut self, id: &str) -> Result<()> {
        let now = self.now();
        self.act(
            |()| Note::on(Action::FeedDeleted, "feeds", id),
            |w| feeds::delete(w, id, &now),
        )
    }

    pub fn restore_feed(&mut self, id: &str) -> Result<()> {
        self.act(
            |()| Note::on(Action::FeedRestored, "feeds", id),
            |w| feeds::restore(w, id),
        )
    }

    /// The feeds to fetch, with their addresses. The addresses are secrets:
    /// they are for making the request and nothing else.
    pub fn feed_requests(&self, which: feeds::Which<'_>) -> Result<Vec<feeds::Request>> {
        feeds::requests(&self.opened()?.conn, which, &self.now())
    }

    /// Takes the outcome of fetching a feed: its text, or a message fit to
    /// show saying why it could not be fetched.
    pub fn record_feed(
        &mut self,
        id: &str,
        fetched: std::result::Result<&str, &str>,
    ) -> Result<()> {
        let now = self.now();
        // The events a feed brings the first time are not news that was missed.
        let first = feeds::never_fetched(&self.opened()?.conn, id)?;
        self.write(|w| feeds::record(w, id, fetched, &now))?;
        if first {
            self.settle_reminders(Kind::External, id)?;
        }
        Ok(())
    }

    // Trash.

    pub fn trash(&self) -> Result<Trash> {
        trash::list(&self.opened()?.conn, &self.now())
    }

    /// Erases the content of everything that has been in the Trash too long.
    /// Returns how many items were erased.
    pub fn purge_expired(&mut self) -> Result<u32> {
        let now = self.now();
        self.act(
            |erased: &u32| Note::new(Action::TrashPurged).count("items", *erased),
            |w| trash::purge_expired(w, &now),
        )
    }

    // Settings.

    pub fn settings(&self) -> Result<Settings> {
        settings::load(&self.opened()?.conn)
    }

    pub fn set_theme(&mut self, theme: Theme) -> Result<Settings> {
        self.change_settings(|conn| settings::set_theme(conn, theme))
    }

    pub fn set_week_start(&mut self, week_start: WeekStart) -> Result<Settings> {
        self.change_settings(|conn| settings::set_week_start(conn, week_start))
    }

    /// Sets how many days before a deadline work on a task starts by default.
    pub fn set_lead_days(&mut self, days: u32) -> Result<Settings> {
        self.change_settings(|conn| settings::set_lead_days(conn, days))
    }

    pub fn set_time_format(&mut self, time_format: TimeFormat) -> Result<Settings> {
        self.change_settings(|conn| settings::set_time_format(conn, time_format))
    }

    pub fn set_text_size(&mut self, text_size: TextSize) -> Result<Settings> {
        self.change_settings(|conn| settings::set_text_size(conn, text_size))
    }

    pub fn set_default_zone(&mut self, zone: Option<&str>) -> Result<Settings> {
        self.change_settings(|conn| settings::set_default_zone(conn, zone))
    }

    pub fn set_reminder_time(&mut self, time: &str) -> Result<Settings> {
        let now = self.now();
        self.change_settings(|conn| {
            settings::set_reminder_time(conn, time)?;
            reminders::settle_all(conn, &now)
        })
    }

    pub fn set_reminder_preset(&mut self, minutes: &[u32]) -> Result<Settings> {
        self.change_settings(|conn| settings::set_reminder_preset(conn, minutes))
    }

    pub fn set_keep_running(&mut self, keep_running: bool) -> Result<Settings> {
        self.change_settings(|conn| settings::set_keep_running(conn, keep_running))
    }

    /// Whether closing the window should leave the app running. A vault that
    /// is locked or not set up has no reminders to stay for.
    pub fn keeps_running(&self) -> bool {
        self.opened()
            .and_then(|open| settings::keep_running(&open.conn))
            .unwrap_or(false)
    }

    /// Sets what a connected assistant may do.
    pub fn set_assistant_access(&mut self, access: AssistantAccess) -> Result<Settings> {
        self.change_settings(|conn| settings::set_assistant_access(conn, access))
    }

    /// What a connected assistant may do: nothing while Bydyk is locked or
    /// not set up.
    pub fn assistant_access(&self) -> AssistantAccess {
        self.opened()
            .and_then(|open| settings::assistant_access(&open.conn))
            .unwrap_or_default()
    }

    pub fn set_check_updates(&mut self, check_updates: bool) -> Result<Settings> {
        self.change_settings(|conn| settings::set_check_updates(conn, check_updates))
    }

    /// Whether Bydyk may look for a newer version by itself. Without an open
    /// vault the user's choice cannot be read, so it does not.
    pub fn checks_updates(&self) -> bool {
        self.opened()
            .and_then(|open| settings::check_updates(&open.conn))
            .unwrap_or(false)
    }

    // Reminders.

    /// The reminders that have come due since the last call, oldest first.
    /// Those marked missed came due while Bydyk was not running.
    pub fn take_reminders(&mut self) -> Result<Vec<Reminder>> {
        let now = self.now();
        let open = self.opened_mut()?;
        let tx = open.conn.transaction()?;
        let taken = reminders::take(&tx, &now)?;
        tx.commit()?;
        Ok(taken)
    }

    /// The missed reminders not yet dismissed, oldest first.
    pub fn missed_reminders(&self) -> Result<Vec<Reminder>> {
        reminders::missed(&self.opened()?.conn, &self.now())
    }

    pub fn dismiss_missed_reminders(&mut self) -> Result<()> {
        reminders::dismiss_missed(&self.opened()?.conn)
    }

    /// After an item is saved: its reminders for moments already gone by are
    /// not given.
    fn settle_reminders(&self, kind: Kind, item_id: &str) -> Result<()> {
        reminders::settle(&self.opened()?.conn, kind, item_id, &self.now())
    }

    // Backups.

    /// Where the automatic backups are and how recent the newest is.
    pub fn backups(&self) -> Result<Backups> {
        self.opened()?;
        Ok(backups::status(&self.backup_dir()))
    }

    /// The name offered for a backup the user saves themselves.
    pub fn backup_file_name(&self) -> String {
        backups::file_name(self.now().today())
    }

    /// Saves a backup at `target`: the database as it is now, encrypted with
    /// the same key.
    pub fn back_up_to(&self, target: &Path) -> Result<()> {
        let db_path = self.database_path();
        if same_file(target, &db_path) {
            return Err(Error::Invalid(
                "a backup cannot be saved over the database itself".into(),
            ));
        }
        backups::copy(&self.opened()?.conn, &db_path, target)?;
        self.note(&Note::new(Action::BackupSaved).fact("file", &target.display()));
        Ok(())
    }

    /// Makes today's backup in the backups folder if there is none yet.
    /// Returns whether one was made.
    pub fn back_up_daily(&self) -> Result<bool> {
        let made = backups::daily(
            &self.opened()?.conn,
            &self.database_path(),
            &self.backup_dir(),
            self.now().today(),
        )?;
        Ok(made.is_some())
    }

    /// Replaces everything with the backup at `source`, which this vault's
    /// key must open. What was there is first copied to the backups folder;
    /// if the backup cannot be used, nothing changes.
    pub fn restore_backup(&mut self, source: &Path) -> Result<()> {
        let now = self.now();
        let db_path = self.database_path();
        let open = self.opened()?;
        if same_file(source, &db_path) {
            return Err(Error::Invalid(
                "that is the database in use, not a backup of it".into(),
            ));
        }
        let key = open.root_key.clone();
        let device_id = settings::get(&open.conn, settings::DEVICE_ID)?;
        // The log is this device's, not the backup's: it carries over.
        let log = audit::take(&open.conn)?;

        let staged = self.data_dir.join("restore.tmp");
        let from_device = backups::stage(source, &staged, &key.database_key())?;
        let aside = match backups::before_restore(&open.conn, &db_path, &self.backup_dir()) {
            Ok(aside) => aside,
            Err(e) => {
                backups::discard(&staged);
                return Err(e);
            }
        };

        // Closed, the database can be replaced.
        self.open = None;
        for suffix in ["-wal", "-shm"] {
            let _ = std::fs::remove_file(backups::beside(&db_path, suffix));
        }
        // A backup from another machine gets a device id of its own here,
        // so two machines never stamp changes under the same one.
        let restored = std::fs::rename(&staged, &db_path)
            .map_err(Error::from)
            .and_then(|()| self.open_with(key.clone(), from_device != device_id));
        if let Err(e) = restored {
            log::error!("the restore failed, putting back what was there: {e}");
            self.open = None;
            backups::discard(&staged);
            std::fs::copy(&aside, &db_path)?;
            self.open_with(key, false)?;
            return Err(e);
        }

        // The restore is done; a log that cannot be carried over does not undo it.
        if let Err(e) = audit::put(&self.opened()?.conn, &log) {
            log::warn!("could not carry the audit log over to the restored database: {e}");
        }
        self.note(&Note::new(Action::BackupRestored).fact("file", &source.display()));

        // The backup knows nothing of the reminders given since it was made;
        // those already past are not news.
        reminders::settle_all(&self.opened()?.conn, &now)
    }

    /// Runs edits to synced data in one transaction. Everything written through
    /// the [`Writer`] is recorded in the change log; if `edit` fails, nothing is kept.
    pub fn write<T>(&mut self, edit: impl FnOnce(&mut Writer<'_>) -> Result<T>) -> Result<T> {
        let open = self.opened_mut()?;
        let tx = open.conn.transaction()?;
        let value = edit(&mut Writer::new(&tx, &mut open.clock))?;
        tx.commit()?;
        Ok(value)
    }

    /// Runs edits like [`Vault::write`] and records them in the audit log in
    /// the same transaction; `note` says what the action was, given what the
    /// edits returned.
    fn act<T>(
        &mut self,
        note: impl FnOnce(&T) -> Note,
        edit: impl FnOnce(&mut Writer<'_>) -> Result<T>,
    ) -> Result<T> {
        let now = self.now();
        let actor = self.actor.clone();
        self.write(|w| {
            let value = edit(w)?;
            audit::record(w, note(&value).by(actor.as_deref()), &now)?;
            Ok(value)
        })
    }

    /// Records an action that changed no synced data. It has already
    /// happened by now, so a log that cannot be written is reported and does
    /// not fail it.
    fn note(&self, note: &Note) {
        let written = self
            .opened()
            .and_then(|open| audit::record_plain(&open.conn, note, &self.now()));
        if let Err(e) = written {
            log::warn!("could not write to the audit log: {e}");
        }
    }

    /// Records an unlock, after the failed attempts that came before it.
    fn note_unlock(&mut self, action: Action) {
        let failed = std::mem::take(&mut self.failed_unlocks);
        if failed > 0 {
            self.note(&Note::new(Action::UnlockFailed).fact("attempts", &failed));
        }
        self.note(&Note::new(action));
    }

    /// Counts an unlock attempt that failed because what was given was wrong.
    fn count_failure(&mut self, error: &Error) {
        if matches!(
            error,
            Error::WrongPassphrase | Error::InvalidRecoveryCode | Error::WrongKey
        ) {
            self.failed_unlocks = self.failed_unlocks.saturating_add(1);
        }
    }

    /// Changes settings through `set` and records what changed.
    fn change_settings(&mut self, set: impl FnOnce(&Connection) -> Result<()>) -> Result<Settings> {
        let now = self.now();
        let open = self.opened_mut()?;
        let tx = open.conn.transaction()?;
        let before = settings::load(&tx)?;
        set(&tx)?;
        let after = settings::load(&tx)?;
        audit::record_settings(&tx, &before, &after, &now)?;
        tx.commit()?;
        Ok(after)
    }

    fn database_exists(&self) -> bool {
        self.database_path().is_file()
    }

    fn opened(&self) -> Result<&Open> {
        self.open.as_ref().ok_or(Error::Locked)
    }

    fn opened_mut(&mut self) -> Result<&mut Open> {
        self.open.as_mut().ok_or(Error::Locked)
    }

    fn store_in_keychain(&self, key: &RootKey) -> Result<()> {
        self.keystore.store(key)?;
        // Read it back: a keychain that accepts a key and then cannot return
        // it would leave a database nobody can reopen without the recovery code.
        match self.keystore.load()? {
            Some(stored) if stored.as_bytes() == key.as_bytes() => Ok(()),
            _ => Err(Error::KeyStore(
                "the keychain did not return the key that was just stored".into(),
            )),
        }
    }

    fn open_with(&mut self, root_key: RootKey, new_device: bool) -> Result<()> {
        let path = self.database_path();
        let mut conn = db::open(&path, &root_key.database_key())?;
        let report = migrations::migrate(&mut conn, &path, &self.backup_dir())?;
        if report.from != report.to {
            log::info!("database schema {} -> {}", report.from, report.to);
        }

        let device_id = match settings::get(&conn, settings::DEVICE_ID)? {
            Some(existing) if !new_device => existing,
            _ => {
                let fresh = hlc::new_device_id();
                settings::set(&conn, settings::DEVICE_ID, &fresh)?;
                fresh
            }
        };
        let clock = Clock::new(device_id, changes::latest_stamp(&conn)?.as_ref())?;
        let recovery_code_acknowledged =
            settings::get(&conn, settings::RECOVERY_CODE_ACKNOWLEDGED)?.as_deref() == Some("1");

        self.open = Some(Open {
            conn,
            clock,
            root_key,
            recovery_code_acknowledged,
        });

        // Housekeeping that must not stop the vault from opening.
        match self.purge_expired() {
            Ok(0) => {}
            Ok(erased) => log::info!(
                "erased {erased} items from the Trash after {} days",
                trash::RETENTION_DAYS
            ),
            Err(e) => log::warn!("could not empty old items from the Trash: {e}"),
        }
        match audit::prune(&self.opened()?.conn, &self.now()) {
            Ok(0) => {}
            Ok(pruned) => log::info!(
                "deleted {pruned} audit log entries older than {} days",
                audit::RETENTION_DAYS
            ),
            Err(e) => log::warn!("could not prune the audit log: {e}"),
        }
        Ok(())
    }
}

/// Whether two paths name the same existing file.
fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

impl std::fmt::Debug for Vault {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Vault")
            .field("data_dir", &self.data_dir)
            .field("status", &self.status())
            .finish_non_exhaustive()
    }
}
