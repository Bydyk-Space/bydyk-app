//! Bydyk's desktop shell: a window, the OS keychain and the command bridge
//! around the engine. No rules live here.

mod assistants;
mod backups;
mod commands;
mod error;
mod feeds;
mod keychain;
mod reminders;
mod updates;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use engine::Vault;
use engine::keystore::KeyStore;
use specta_typescript::Typescript;
use tauri::image::Image;
use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WindowEvent};
use tauri_plugin_autostart::MacosLauncher;
use tauri_plugin_log::{RotationStrategy, Target, TargetKind, TimezoneStrategy};
use tauri_specta::{Builder, ErrorHandlingMode, collect_commands, collect_events};

pub use crate::assistants::{BRIDGE_ARGUMENT, bridge as assistant_bridge};
use crate::commands::AppState;

/// The keychain entry's service name. Changing it orphans every user's key.
const KEYCHAIN_SERVICE: &str = "app.bydyk";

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
            commands::activity,
            commands::backups,
            commands::save_backup,
            commands::pick_backup,
            commands::restore_backup,
            commands::report_frontend_error,
            commands::list_spaces,
            commands::create_space,
            commands::rename_space,
            commands::set_space_icon,
            commands::move_space,
            commands::delete_space,
            commands::restore_space,
            commands::set_space_visible,
            commands::create_tag,
            commands::update_tag,
            commands::move_tag,
            commands::delete_tag,
            commands::restore_tag,
            commands::calendar,
            commands::space_tasks,
            commands::create_task,
            commands::update_task,
            commands::set_task_completed,
            commands::reschedule_task,
            commands::replan_task,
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
            commands::set_reminder_time,
            commands::set_reminder_preset,
            commands::set_keep_running,
            commands::start_at_login,
            commands::set_start_at_login,
            commands::missed_reminders,
            commands::dismiss_missed_reminders,
            commands::set_default_zone,
            commands::update_status,
            commands::check_for_update,
            commands::install_update,
            commands::set_check_updates,
            commands::set_assistant_access,
            commands::assistant_setup,
        ])
        .events(collect_events![
            assistants::DataChanged,
            updates::ShowUpdates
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
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_autostart::init(
            MacosLauncher::LaunchAgent,
            Some(vec![STARTED_AT_LOGIN]),
        ))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(bridge.invoke_handler())
        // Closing the window leaves Bydyk running, so reminders keep
        // coming, unless the user turned that off or there is no open vault.
        .on_window_event(|window, event| {
            if let WindowEvent::CloseRequested { api, .. } = event
                && window.state::<AppState>().vault().keeps_running()
            {
                api.prevent_close();
                if let Err(e) = window.hide() {
                    log::warn!("could not hide the window: {e}");
                }
            }
        })
        .setup(move |app| {
            bridge.mount_events(app)?;

            // Keep the bindings in step with the commands while developing.
            #[cfg(debug_assertions)]
            if let Err(e) = export_bindings(&bindings_path()) {
                log::warn!("could not export TypeScript bindings: {e}");
            }

            let data_dir = data_dir(app.path().app_data_dir()?);
            log::info!(
                "Bydyk {} starting; data in {}",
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
                vault: Arc::new(Mutex::new(vault)),
                fetcher: feeds::Fetcher::new(),
                startup_error,
            });
            app.manage(updates::Updates::default());
            feeds::keep_fresh(app.handle().clone());
            reminders::keep_watch(app.handle().clone());
            backups::keep_daily(app.handle().clone());
            updates::keep_checking(app.handle().clone());
            assistants::serve(app.handle(), &data_dir);

            if let Err(e) = tray(app.handle()) {
                log::warn!("no tray icon: {e}");
            }
            #[cfg(target_os = "macos")]
            if let Err(e) = app_menu(app.handle()) {
                log::warn!("no Check for Updates in the app menu: {e}");
            }
            // The window is created hidden. Started by the system at login,
            // Bydyk stays in the background if it may; otherwise it shows.
            let in_background = std::env::args().any(|arg| arg == STARTED_AT_LOGIN)
                && app.state::<AppState>().vault().keeps_running();
            if !in_background {
                show_window(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while running Bydyk")
        .run(|app, event| {
            // macOS: a click on the Dock icon while the window is hidden.
            #[cfg(target_os = "macos")]
            if let RunEvent::Reopen { .. } = event {
                show_window(app);
            }
            #[cfg(not(target_os = "macos"))]
            let (_, _): (&AppHandle, RunEvent) = (app, event);
        });
}

/// The argument the system passes when it starts Bydyk at login.
const STARTED_AT_LOGIN: &str = "--started-at-login";
const WINDOW: &str = "main";
const TRAY_OPEN: &str = "open";
const TRAY_QUIT: &str = "quit";

/// Shows the window and brings it to the front.
fn show_window(app: &AppHandle) {
    let Some(window) = app.get_webview_window(WINDOW) else {
        log::warn!("there is no window to show");
        return;
    };
    let shown = window
        .show()
        .and_then(|()| window.unminimize())
        .and_then(|()| window.set_focus());
    if let Err(e) = shown {
        log::warn!("could not show the window: {e}");
    }
}

/// The gray of the tray icon where the system does not color it itself.
const TRAY_TONE: u8 = 0x40;

/// The app's icon as a one-tone silhouette, for the tray or menu bar, where
/// a colored icon stands out among the system's own. Only its shape is kept:
/// every pixel takes `tone` and keeps its transparency.
fn silhouette(icon: &Image<'_>, tone: u8) -> Image<'static> {
    let (pixels, _) = icon.rgba().as_chunks::<4>();
    let toned = pixels
        .iter()
        .flat_map(|&[.., alpha]| [tone, tone, tone, alpha])
        .collect();
    Image::new_owned(toned, icon.width(), icon.height())
}

/// The icon in the tray or menu bar: the way back to a closed window, and
/// the way to really quit. Its menu opens on any click on macOS, as menus
/// there do; elsewhere a left click opens the window. It goes by the app's
/// name, which is "Bydyk Dev" under `pnpm dev` (see `tauri.dev.conf.json`).
fn tray(app: &AppHandle) -> tauri::Result<()> {
    let name = &app.package_info().name;
    let open = MenuItem::with_id(app, TRAY_OPEN, format!("Open {name}"), true, None::<&str>)?;
    let quit = MenuItem::with_id(app, TRAY_QUIT, format!("Quit {name}"), true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &quit])?;

    let mut tray = TrayIconBuilder::with_id(WINDOW)
        .tooltip(name)
        .menu(&menu)
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_menu_event(|app, event| match event.id().as_ref() {
            TRAY_OPEN => show_window(app),
            TRAY_QUIT => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if cfg!(not(target_os = "macos"))
                && let TrayIconEvent::Click {
                    button: MouseButton::Left,
                    button_state: MouseButtonState::Up,
                    ..
                } = event
            {
                show_window(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        // macOS takes the shape as a template and colors it to suit the menu
        // bar, dark or light, like the system's own icons.
        tray = tray.icon_templated(silhouette(icon, TRAY_TONE));
    }
    tray.build(app)?;
    Ok(())
}

/// The macOS app menu: the system's usual one, with "Check for Updates…" just
/// under "About Bydyk". It opens Settings on its updates and checks at once.
/// Development builds never update themselves, so they keep the usual menu.
#[cfg(target_os = "macos")]
fn app_menu(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::MenuItemKind;
    use tauri_specta::Event as _;

    const CHECK_FOR_UPDATES: &str = "check-for-updates";

    if cfg!(debug_assertions) {
        return Ok(());
    }
    let menu = Menu::default(app)?;
    let Some(MenuItemKind::Submenu(app_submenu)) = menu.items()?.into_iter().next() else {
        log::warn!("the default menu has no app menu to add Check for Updates to");
        return Ok(());
    };
    let check = MenuItem::with_id(
        app,
        CHECK_FOR_UPDATES,
        "Check for Updates…",
        true,
        None::<&str>,
    )?;
    // Position 0 is "About Bydyk".
    app_submenu.insert(&check, 1)?;
    app.set_menu(menu)?;
    app.on_menu_event(|app, event| {
        if event.id().as_ref() == CHECK_FOR_UPDATES {
            show_window(app);
            if let Err(e) = updates::ShowUpdates.emit(app) {
                log::warn!("could not ask the window to check for updates: {e}");
            }
        }
    });
    Ok(())
}

/// Debug builds keep their data apart, so developing never touches real data.
pub(crate) fn data_dir(app_data_dir: PathBuf) -> PathBuf {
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
    if std::env::var("BYDYK_KEYSTORE").as_deref() == Ok("os") {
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
    fn the_tray_icon_is_one_tone_and_keeps_its_shape() {
        let colored = Image::new_owned(vec![255, 0, 0, 255, 10, 200, 90, 40, 9, 9, 9, 0], 3, 1);
        let toned = silhouette(&colored, 64);
        assert_eq!(
            toned.rgba(),
            [64, 64, 64, 255, 64, 64, 64, 40, 64, 64, 64, 0]
        );
        assert_eq!((toned.width(), toned.height()), (3, 1));
    }

    #[test]
    fn export_bindings_to_the_frontend() {
        let changed = export_bindings(&bindings_path()).expect("export");
        if changed {
            println!("bindings.ts was out of date and has been regenerated");
        }
    }
}
