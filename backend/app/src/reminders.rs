//! Giving reminders as system notifications. The engine decides which are
//! due and words them; this asks it every few seconds and shows what comes
//! back. A reminder that came due while the app was not running is not
//! shown here: the window lists those when it opens.
//!
//! Titles are the user's own words, so they are never logged.

use std::time::Duration;

use engine::reminders::Reminder;
use tauri::{AppHandle, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::commands::AppState;

/// How long after launch the first check is made...
const FIRST_CHECK: Duration = Duration::from_secs(3);
/// ...and how often after that. A reminder is at most this late.
const CHECK_EVERY: Duration = Duration::from_secs(20);

/// Gives reminders for as long as the app runs, window open or not.
pub(crate) fn keep_watch(app: AppHandle) {
    let spawned = std::thread::Builder::new()
        .name("reminders".to_string())
        .spawn(move || {
            std::thread::sleep(FIRST_CHECK);
            loop {
                let taken = app.state::<AppState>().vault().take_reminders();
                match taken {
                    Ok(taken) => announce(&app, &taken),
                    // Locked or not set up yet: nothing to remind about.
                    Err(engine::Error::Locked) => {}
                    Err(e) => log::warn!("could not check for reminders: {e}"),
                }
                std::thread::sleep(CHECK_EVERY);
            }
        });
    if let Err(e) = spawned {
        log::error!("reminders will not be given: {e}");
    }
}

fn announce(app: &AppHandle, taken: &[Reminder]) {
    let (missed, due): (Vec<_>, Vec<_>) = taken.iter().partition(|reminder| reminder.missed);
    if !missed.is_empty() {
        log::info!(
            "{} reminders came due while Daybook was not running",
            missed.len()
        );
    }
    for reminder in due {
        let shown = app
            .notification()
            .builder()
            .title(&reminder.title)
            .body(&reminder.summary)
            .show();
        match shown {
            Ok(()) => log::debug!("gave a reminder"),
            Err(e) => log::warn!("could not show a reminder: {e}"),
        }
    }
}
