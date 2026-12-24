//! Bringing Bydyk up to date. Tauri's updater plugin reads the manifest of
//! the latest release on GitHub (`plugins.updater` in `tauri.conf.json`),
//! checks the download against the public key built into the app, replaces
//! the app and restarts it. A download that does not carry a signature made
//! with the matching private key is never installed.
//!
//! A check sends nothing but the request itself. Development builds never
//! look for updates and never replace themselves.

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, SystemTime};

use serde::Serialize;
use tauri::{AppHandle, Manager};
use tauri_plugin_updater::{Error, Update, UpdaterExt};

use crate::commands::AppState;

/// How long after launch the first check is made, so it does not slow the
/// window's first moments...
const FIRST_CHECK: Duration = Duration::from_secs(30);
/// ...how often the background thread wakes to see whether a check is due...
const LOOK_EVERY: Duration = Duration::from_hours(1);
/// ...and how long after a check the next one is. Counted on the wall clock,
/// so time asleep counts too.
const CHECK_EVERY: Duration = Duration::from_hours(24);
/// How long one request, the manifest or the download, may take.
const TIMEOUT: Duration = Duration::from_secs(120);

/// What the last check found. One per app.
#[derive(Default)]
pub(crate) struct Updates(Mutex<Found>);

#[derive(Default)]
struct Found {
    update: Option<Update>,
    /// A check has succeeded since launch.
    checked: bool,
    /// Why the last check or install failed, worded to be shown.
    error: Option<String>,
}

/// Tells the window to open Settings on its updates and look for a newer
/// version: what "Check for Updates…" in the macOS app menu does.
#[derive(Debug, Clone, Serialize, specta::Type, tauri_specta::Event)]
pub(crate) struct ShowUpdates;

/// Where Bydyk stands, for the window.
#[derive(Debug, Clone, Serialize, specta::Type)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UpdateStatus {
    /// The version running now.
    pub(crate) current: String,
    /// A newer version that can be installed, once a check has found one.
    pub(crate) available: Option<String>,
    /// Whether a check has succeeded since launch, so "up to date" can be said.
    pub(crate) checked: bool,
    /// Why the last check or update failed, worded to be shown.
    pub(crate) error: Option<String>,
}

impl Updates {
    fn found(&self) -> MutexGuard<'_, Found> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn status(&self, app: &AppHandle) -> UpdateStatus {
        let found = self.found();
        UpdateStatus {
            current: app.package_info().version.to_string(),
            available: found.update.as_ref().map(|update| update.version.clone()),
            checked: found.checked,
            error: found.error.clone(),
        }
    }
}

/// Asks for the latest release and remembers whether it is newer.
pub(crate) async fn check(app: &AppHandle) -> UpdateStatus {
    let checked = match app.updater_builder().timeout(TIMEOUT).build() {
        Ok(updater) => updater.check().await,
        Err(e) => Err(e),
    };
    let updates = app.state::<Updates>();
    {
        let mut found = updates.found();
        match checked {
            Ok(update) => {
                match &update {
                    Some(update) => log::info!("Bydyk {} is available", update.version),
                    None => log::info!("Bydyk is up to date"),
                }
                found.update = update;
                found.checked = true;
                found.error = None;
            }
            Err(e) => {
                log::warn!("could not check for a new version: {e}");
                found.error = Some(describe(&e));
            }
        }
    }
    updates.status(app)
}

/// Downloads the version found, puts it in place of this one and restarts
/// into it. Returns only if that failed, with the reason in the status.
pub(crate) async fn install(app: &AppHandle) -> UpdateStatus {
    let updates = app.state::<Updates>();
    let Some(update) = updates.found().update.clone() else {
        return updates.status(app);
    };
    log::info!("updating to Bydyk {}", update.version);
    match update.download_and_install(|_, _| {}, || {}).await {
        Ok(()) => {
            log::info!("Bydyk {} is in place; restarting", update.version);
            app.restart()
        }
        Err(e) => {
            log::error!("could not update to Bydyk {}: {e}", update.version);
            updates.found().error = Some(describe(&e));
            updates.status(app)
        }
    }
}

/// Words a failure for the window. The full error goes to the log.
fn describe(error: &Error) -> String {
    match error {
        Error::Reqwest(_) | Error::Network(_) => {
            "GitHub could not be reached; you may be offline.".to_string()
        }
        Error::ReleaseNotFound
        | Error::TargetNotFound(_)
        | Error::TargetsNotFound(_)
        | Error::Serialization(_)
        | Error::Semver(_) => "No usable release information was found.".to_string(),
        Error::Minisign(_) | Error::Base64(_) | Error::SignatureUtf8(_) => {
            "The download was not signed by Bydyk's key, so it was not installed.".to_string()
        }
        Error::AuthenticationFailed => "Permission to replace Bydyk was not given.".to_string(),
        _ => "Something went wrong; the details are in Bydyk's log.".to_string(),
    }
}

/// Looks for a newer version at launch and then once a day, while the user
/// lets it. Finding one only remembers it; installing is the user's call.
pub(crate) fn keep_checking(app: AppHandle) {
    if cfg!(debug_assertions) {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("updates".to_string())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK);
            let mut last: Option<SystemTime> = None;
            loop {
                let due = last.is_none_or(|at| !at.elapsed().is_ok_and(|e| e < CHECK_EVERY));
                // Locked or not set up, the choice cannot be read: no check.
                if due && app.state::<AppState>().vault().checks_updates() {
                    tauri::async_runtime::block_on(check(&app));
                    last = Some(SystemTime::now());
                }
                std::thread::sleep(LOOK_EVERY);
            }
        });
    if let Err(e) = spawned {
        log::error!("Bydyk will not look for new versions by itself: {e}");
    }
}
