//! Daybook's desktop shell: a window, the OS keychain and the command bridge
//! around the engine. No rules live here.

mod commands;
mod error;
mod feeds;
mod keychain;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use engine::Vault;
use engine::keystore::KeyStore;
use specta_typescript::Typescript;
use tauri::Manager;
use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};
use tauri_specta::{Builder, ErrorHandlingMode, collect_commands};

use crate::commands::AppState;

/// The keychain entry's service name. Changing it orphans every user's key.
const KEYCHAIN_SERVICE: &str = "app.daybook";

const BINDINGS_HEADER: &str = "// Generated from the Rust commands by tauri-specta. Do not edit.\n// Regenerate with `pnpm bindings`.\n";

fn bridge() -> Builder<tauri::Wry> {
    Builder::<tauri::Wry>::new()
        .commands(collect_commands![
            commands::app_status,
            commands::create_vault,
            commands::unlock_with_passphrase,
            commands::unlock_with_recovery_code,
            commands::recovery_code,
            commands::save_recovery_code,
            commands::acknowledge_recovery_code,
            commands::report_frontend_error,
            commands::list_spaces,
            commands::create_space,
            commands::rename_space,
            commands::set_space_color,
            commands::move_space,
            commands::delete_space,
            commands::restore_space,
            commands::set_space_visible,
            commands::calendar,
            commands::space_tasks,
            commands::create_task,
            commands::update_task,
            commands::set_task_completed,
            commands::reschedule_task,
            commands::move_task,
            commands::delete_task,
            commands::restore_task,
            commands::list_events,
            commands::event_tasks,
            commands::create_event,
            commands::update_event,
            commands::set_conference_status,
            commands::delete_event,
            commands::restore_event,
            commands::list_feeds,
            commands::create_feed,
            commands::update_feed,
            commands::delete_feed,
            commands::restore_feed,
            commands::refresh_feeds,
            commands::trash,
            commands::get_settings,
            commands::set_theme,
            commands::set_week_start,
            commands::set_time_format,
            commands::set_text_size,
            commands::set_lead_days,
            commands::set_default_zone,
        ])
        // Commands resolve to `{ status: "ok", data } | { status: "error", error }`
        // so the error type reaches TypeScript too.
        .error_handling(ErrorHandlingMode::Result)
        // One TypeScript type per Rust type, used for both arguments and
        // results. Optional fields are `T | null` and always present.
        .disable_serde_phases()
}

/// Writes the TypeScript bindings, touching the file only when they changed.
/// Returns whether the file was updated.
pub fn export_bindings(target: &Path) -> Result<bool, String> {
    let fresh = target.with_extension("ts.new");
    bridge()
        .export(Typescript::default().header(BINDINGS_HEADER), &fresh)
        .map_err(|e| e.to_string())?;
    let new = std::fs::read(&fresh).map_err(|e| e.to_string())?;
    if std::fs::read(target).is_ok_and(|current| current == new) {
        std::fs::remove_file(&fresh).map_err(|e| e.to_string())?;
        return Ok(false);
    }
    std::fs::rename(&fresh, target).map_err(|e| e.to_string())?;
    Ok(true)
}

pub fn bindings_path() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../frontend/src/lib/bindings.ts")
}

/// Starts the app and blocks until it exits.
///
/// # Panics
///
/// If the Tauri runtime cannot start, for example when no display is available.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
#[expect(
    clippy::expect_used,
    reason = "nothing can run without the Tauri runtime; exiting with its message is the right outcome"
)]
pub fn run() {
    let bridge = bridge();

    tauri::Builder::default()
        .plugin(logging())
        .plugin(tauri_plugin_dialog::init())
        .plugin(window_state())
        .invoke_handler(bridge.invoke_handler())
        .setup(move |app| {
            bridge.mount_events(app)?;

            // Keep the bindings in step with the commands while developing.
            #[cfg(debug_assertions)]
            if let Err(e) = export_bindings(&bindings_path()) {
                log::warn!("could not export TypeScript bindings: {e}");
            }

            let data_dir = data_dir(app.path().app_data_dir()?);
            log::info!(
                "Daybook {} starting; data in {}",
                app.package_info().version,
                data_dir.display()
            );

            let mut vault = Vault::new(&data_dir, keystore(&data_dir));
            let startup_error = match vault.start() {
                Ok(status) => {
                    log::info!("vault status at launch: {status:?}");
                    None
                }
                Err(e) => {
                    log::error!("could not start the vault: {e}");
                    Some(e.to_string())
                }
            };
            app.manage(AppState {
                vault: Mutex::new(vault),
                fetcher: feeds::Fetcher::new(),
                startup_error,
            });
            feeds::keep_fresh(app.handle().clone());
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("error while running Daybook");
}

/// Debug builds keep their data apart, so developing never touches real data.
fn data_dir(app_data_dir: PathBuf) -> PathBuf {
    if cfg!(debug_assertions) {
        app_data_dir.join("dev")
    } else {
        app_data_dir
    }
}

#[cfg(not(debug_assertions))]
fn keystore(_data_dir: &Path) -> Box<dyn KeyStore> {
    Box::new(keychain::OsKeyStore::new(KEYCHAIN_SERVICE))
}

/// See [`keychain::DevFileKeyStore`] for why debug builds default to a file.
#[cfg(debug_assertions)]
fn keystore(data_dir: &Path) -> Box<dyn KeyStore> {
    if std::env::var("DAYBOOK_KEYSTORE").as_deref() == Ok("os") {
        Box::new(keychain::OsKeyStore::new(format!("{KEYCHAIN_SERVICE}.dev")))
    } else {
        log::warn!("debug build: the key is kept in a plain file, not the system keychain");
        Box::new(keychain::DevFileKeyStore::new(
            data_dir.join("dev-root.key"),
        ))
    }
}

/// Remembers the window's size, position and whether it was maximized or
/// full screen when it closes, and opens it that way next time. Debug builds
/// keep their own record, like their own data.
fn window_state<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    use tauri_plugin_window_state::StateFlags;

    let file = if cfg!(debug_assertions) {
        "window-state-dev.json"
    } else {
        "window-state.json"
    };
    tauri_plugin_window_state::Builder::default()
        .with_state_flags(
            StateFlags::SIZE
                | StateFlags::POSITION
                | StateFlags::MAXIMIZED
                | StateFlags::FULLSCREEN,
        )
        .with_filename(file)
        .build()
}

/// A local log file with rotation. Nothing leaves the machine.
fn logging<R: tauri::Runtime>() -> tauri::plugin::TauriPlugin<R> {
    let level = if cfg!(debug_assertions) {
        log::LevelFilter::Debug
    } else {
        log::LevelFilter::Info
    };
    tauri_plugin_log::Builder::new()
        .clear_targets()
        .target(Target::new(TargetKind::LogDir { file_name: None }))
        .target(Target::new(TargetKind::Stdout))
        .level(level)
        .timezone_strategy(TimezoneStrategy::UseLocal)
        .max_file_size(2_000_000)
        .rotation_strategy(RotationStrategy::KeepSome(5))
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Regenerates `src/lib/bindings.ts`. CI runs this and then fails if the
    /// file in the repository differs, so the bindings cannot go stale.
    #[test]
    fn export_bindings_to_the_frontend() {
        let changed = export_bindings(&bindings_path()).expect("export");
        if changed {
            println!("bindings.ts was out of date and has been regenerated");
        }
    }
}
