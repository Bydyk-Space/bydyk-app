//! The vault: one user's encrypted Daybook data and the key that opens it.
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

use crate::agenda::{self, Calendar, Upcoming};
use crate::changes::{self, Writer};
use crate::dates::Now;
use crate::error::{Error, Result};
use crate::events::{self, ConferenceStatus, Event, EventEdit, NewEvent};
use crate::hlc::{self, Clock};
use crate::keyfile::{self, KdfParams, KeyFile};
use crate::keys::RootKey;
use crate::keystore::KeyStore;
use crate::scopes::{self, Removed, Scope};
use crate::settings::{self, Settings, Theme, WeekStart};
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
        }
    }

    /// Overrides the cost of passphrase stretching. Tests use this to stay fast.
    #[must_use]
    pub fn with_kdf_params(mut self, params: KdfParams) -> Self {
        self.key_file = KeyFile::new(self.key_file.path()).with_params(params);
        self
    }

    pub fn database_path(&self) -> PathBuf {
        self.data_dir.join("daybook.db")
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
        Ok(code)
    }

    pub fn unlock_with_passphrase(&mut self, passphrase: &str) -> Result<()> {
        if self.open.is_some() {
            return Ok(());
        }
        let key = self.key_file.read(passphrase)?;
        self.open_with(key, false)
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
        let key = recovery::decode(code)?;

        // Check the key really opens this database before storing it anywhere.
        drop(db::open(&self.database_path(), &key.database_key())?);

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
        self.open_with(key, true)
    }

    /// The recovery code, for showing again. Only available while unlocked.
    pub fn recovery_code(&self) -> Result<String> {
        Ok(recovery::encode(&self.opened()?.root_key))
    }

    /// Saves the recovery code as a text file at `path`. Only available while unlocked.
    pub fn save_recovery_code(&self, path: &Path) -> Result<()> {
        recovery::save(path, &self.recovery_code()?)
    }

    pub fn acknowledge_recovery_code(&mut self) -> Result<()> {
        let open = self.opened_mut()?;
        settings::set(&open.conn, settings::RECOVERY_CODE_ACKNOWLEDGED, "1")?;
        open.recovery_code_acknowledged = true;
        Ok(())
    }

    /// Pins the current moment and time zone. Tests use this; pass `None`
    /// to go back to the system clock.
    pub fn set_now(&mut self, now: Option<Now>) {
        self.fixed_now = now;
    }

    fn now(&self) -> Now {
        self.fixed_now.clone().unwrap_or_else(Now::system)
    }

    // ------------------------------------------------------------- scopes

    pub fn scopes(&self) -> Result<Vec<Scope>> {
        scopes::list(&self.opened()?.conn)
    }

    pub fn create_scope(&mut self, name: &str) -> Result<String> {
        let now = self.now();
        self.write(|w| scopes::create(w, name, &now))
    }

    pub fn rename_scope(&mut self, id: &str, name: &str) -> Result<()> {
        self.write(|w| scopes::rename(w, id, name))
    }

    /// Moves a scope to sit just before `before`, or to the end.
    pub fn move_scope(&mut self, id: &str, before: Option<&str>) -> Result<()> {
        self.write(|w| scopes::move_before(w, id, before))
    }

    /// Deletes a scope with every task and event in it. Returns how many went with it.
    pub fn delete_scope(&mut self, id: &str) -> Result<Removed> {
        let now = self.now();
        self.write(|w| scopes::delete(w, id, &now))
    }

    /// Brings back a deleted scope and the tasks and events deleted with it.
    pub fn restore_scope(&mut self, id: &str) -> Result<()> {
        self.write(|w| scopes::restore(w, id))
    }

    /// Switches a scope on or off in the upcoming list and the calendar. A
    /// device-local setting.
    pub fn set_scope_visible(&mut self, id: &str, visible: bool) -> Result<()> {
        let conn = &self.opened()?.conn;
        scopes::require_live(conn, id)?;
        settings::set_scope_hidden(conn, id, !visible)
    }

    // -------------------------------------------------------------- tasks

    pub fn task(&self, id: &str) -> Result<Task> {
        tasks::get(&self.opened()?.conn, id, &self.now())
    }

    /// Overdue tasks, then today and the next seven days.
    pub fn upcoming(&self) -> Result<Upcoming> {
        let conn = &self.opened()?.conn;
        let hidden = settings::hidden_scopes(conn)?;
        agenda::upcoming(conn, &hidden, &self.now())
    }

    /// The days `from..=to` (`YYYY-MM-DD`) with their tasks and events.
    pub fn calendar(&self, from: &str, to: &str) -> Result<Calendar> {
        let conn = &self.opened()?.conn;
        let hidden = settings::hidden_scopes(conn)?;
        agenda::calendar(conn, &hidden, from, to, &self.now())
    }

    pub fn scope_tasks(&self, scope_id: &str, include_completed: bool) -> Result<Vec<Task>> {
        let conn = &self.opened()?.conn;
        scopes::require_live(conn, scope_id)?;
        tasks::in_scope(conn, scope_id, include_completed, &self.now())
    }

    pub fn create_task(&mut self, new: &NewTask) -> Result<Task> {
        let now = self.now();
        let id = self.write(|w| tasks::create(w, new, &now))?;
        self.task(&id)
    }

    pub fn update_task(&mut self, id: &str, edit: &TaskEdit) -> Result<Task> {
        self.write(|w| tasks::update(w, id, edit))?;
        self.task(id)
    }

    pub fn set_task_completed(&mut self, id: &str, completed: bool) -> Result<()> {
        let now = self.now();
        self.write(|w| tasks::set_completed(w, id, completed, &now))
    }

    /// Moves a task to another day (`YYYY-MM-DD`), or clears its due date.
    pub fn reschedule_task(&mut self, id: &str, date: Option<&str>) -> Result<()> {
        self.write(|w| tasks::reschedule(w, id, date))
    }

    /// Moves a task to sit just before `before` in its scope, or to the end.
    pub fn move_task(&mut self, id: &str, before: Option<&str>) -> Result<()> {
        self.write(|w| tasks::move_before(w, id, before))
    }

    pub fn delete_task(&mut self, id: &str) -> Result<()> {
        let now = self.now();
        self.write(|w| tasks::delete(w, id, &now))
    }

    pub fn restore_task(&mut self, id: &str) -> Result<()> {
        self.write(|w| tasks::restore(w, id))
    }

    // ------------------------------------------------------------- events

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
        let id = self.write(|w| events::create(w, new, &now))?;
        self.event(&id)
    }

    pub fn update_event(&mut self, id: &str, edit: &EventEdit) -> Result<Event> {
        self.write(|w| events::update(w, id, edit))?;
        self.event(id)
    }

    /// Sets a conference's status.
    pub fn set_conference_status(&mut self, id: &str, status: ConferenceStatus) -> Result<()> {
        self.write(|w| events::set_conference_status(w, id, status))
    }

    /// Deletes an event and the tasks linked to it. Returns how many tasks went with it.
    pub fn delete_event(&mut self, id: &str) -> Result<u32> {
        let now = self.now();
        self.write(|w| events::delete(w, id, &now))
    }

    /// Brings back a deleted event and the tasks deleted with it.
    pub fn restore_event(&mut self, id: &str) -> Result<()> {
        self.write(|w| events::restore(w, id))
    }

    // -------------------------------------------------------------- trash

    pub fn trash(&self) -> Result<Trash> {
        trash::list(&self.opened()?.conn, &self.now())
    }

    /// Erases the content of everything that has been in the Trash too long.
    /// Returns how many items were erased.
    pub fn purge_expired(&mut self) -> Result<u32> {
        let now = self.now();
        self.write(|w| trash::purge_expired(w, &now))
    }

    // ----------------------------------------------------------- settings

    pub fn settings(&self) -> Result<Settings> {
        settings::load(&self.opened()?.conn)
    }

    pub fn set_theme(&mut self, theme: Theme) -> Result<Settings> {
        let open = self.opened()?;
        settings::set_theme(&open.conn, theme)?;
        settings::load(&open.conn)
    }

    pub fn set_week_start(&mut self, week_start: WeekStart) -> Result<Settings> {
        let open = self.opened()?;
        settings::set_week_start(&open.conn, week_start)?;
        settings::load(&open.conn)
    }

    pub fn set_default_zone(&mut self, zone: Option<&str>) -> Result<Settings> {
        let open = self.opened()?;
        settings::set_default_zone(&open.conn, zone)?;
        settings::load(&open.conn)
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
        Ok(())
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
