//! The daily backup. The engine makes it and knows whether today's exists;
//! this only asks now and then for as long as the app runs.

use std::time::Duration;

use tauri::{AppHandle, Manager};

use crate::commands::AppState;

/// How long after launch the first check is made, so it does not slow the
/// window's first moments...
const FIRST_CHECK: Duration = Duration::from_secs(60);
/// ...and how often after that. Bydyk can run for days in the tray.
const CHECK_EVERY: Duration = Duration::from_hours(1);

pub(crate) fn keep_daily(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("backups".to_string())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK);
            loop {
                let made = app.state::<AppState>().vault().back_up_daily();
                match made {
                    Ok(true) => log::info!("made today's backup"),
                    // Locked or not set up yet: nothing to back up.
                    Ok(false) | Err(engine::Error::Locked) => {}
                    Err(e) => log::warn!("could not make today's backup: {e}"),
                }
                std::thread::sleep(CHECK_EVERY);
            }
        });
    if let Err(e) = spawned {
        log::error!("daily backups will not be made: {e}");
    }
}
