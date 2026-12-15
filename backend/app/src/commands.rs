//! The commands the frontend can call. Each one is a thin wrapper: lock the
//! vault, call the core, convert the error. TypeScript bindings for everything
//! here are generated into `src/lib/bindings.ts`.

#![expect(
    clippy::needless_pass_by_value,
    reason = "Tauri hands a command its arguments by value"
)]

use std::sync::{Mutex, MutexGuard};

use engine::scopes::Scope;
use engine::settings::{Settings, Theme};
use engine::{Status, Vault};
use tauri::{AppHandle, State};
use tauri_plugin_dialog::DialogExt;
use zeroize::Zeroizing;

use crate::error::CommandError;

pub(crate) struct AppState {
    pub(crate) vault: Mutex<Vault>,
    /// Set when the vault could not be started at launch (for example a
    /// database from a newer version). The UI shows it instead of the app.
    pub(crate) startup_error: Option<String>,
}

impl AppState {
    fn vault(&self) -> MutexGuard<'_, Vault> {
        self.vault
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

type CommandResult<T> = Result<T, CommandError>;

/// Where the app is: first run, locked or ready.
#[tauri::command(async)]
pub(crate) fn app_status(state: State<'_, AppState>) -> CommandResult<Status> {
    if let Some(message) = &state.startup_error {
        return Err(CommandError::startup(message.clone()));
    }
    let status = state.vault().status();
    log::debug!("status requested by the window: {status:?}");
    Ok(status)
}

/// First-run setup. Returns the recovery code. `passphrase` is needed only
/// when the status said `needsPassphrase`.
#[tauri::command(async)]
pub(crate) fn create_vault(
    state: State<'_, AppState>,
    passphrase: Option<String>,
) -> CommandResult<String> {
    let passphrase = passphrase.map(Zeroizing::new);
    let code = state
        .vault()
        .create(passphrase.as_ref().map(|p| p.as_str()))?;
    log::info!("vault created");
    Ok(code)
}

#[tauri::command(async)]
pub(crate) fn unlock_with_passphrase(
    state: State<'_, AppState>,
    passphrase: String,
) -> CommandResult<Status> {
    let passphrase = Zeroizing::new(passphrase);
    let mut vault = state.vault();
    vault.unlock_with_passphrase(&passphrase)?;
    log::info!("unlocked with the passphrase");
    Ok(vault.status())
}

/// Restores access with the recovery code. `new_passphrase` is needed only
/// when the status said `needsPassphrase`.
#[tauri::command(async)]
pub(crate) fn unlock_with_recovery_code(
    state: State<'_, AppState>,
    code: String,
    new_passphrase: Option<String>,
) -> CommandResult<Status> {
    let code = Zeroizing::new(code);
    let new_passphrase = new_passphrase.map(Zeroizing::new);
    let mut vault = state.vault();
    vault.unlock_with_recovery_code(&code, new_passphrase.as_ref().map(|p| p.as_str()))?;
    log::info!("unlocked with the recovery code");
    Ok(vault.status())
}

/// The recovery code, for showing it again. Fails while locked.
#[tauri::command(async)]
pub(crate) fn recovery_code(state: State<'_, AppState>) -> CommandResult<String> {
    Ok(state.vault().recovery_code()?)
}

/// Asks where to save the recovery code and writes it there as a text file.
/// Returns the path, or `null` if the user cancelled.
#[tauri::command(async)]
pub(crate) fn save_recovery_code(
    app: AppHandle,
    state: State<'_, AppState>,
) -> CommandResult<Option<String>> {
    // Fail before showing a dialog if there is nothing to save.
    state.vault().recovery_code()?;

    let Some(chosen) = app
        .dialog()
        .file()
        .set_title("Save recovery code")
        .set_file_name(engine::recovery::FILE_NAME)
        .add_filter("Text", &["txt"])
        .blocking_save_file()
    else {
        return Ok(None);
    };
    let path = chosen
        .into_path()
        .map_err(|e| engine::Error::Invalid(format!("that location can't be used: {e}")))?;

    state.vault().save_recovery_code(&path)?;
    log::info!("recovery code saved to a file");
    Ok(Some(path.display().to_string()))
}

/// Records that the user has saved the recovery code.
#[tauri::command(async)]
pub(crate) fn acknowledge_recovery_code(state: State<'_, AppState>) -> CommandResult<Status> {
    let mut vault = state.vault();
    vault.acknowledge_recovery_code()?;
    Ok(vault.status())
}

#[tauri::command(async)]
pub(crate) fn list_scopes(state: State<'_, AppState>) -> CommandResult<Vec<Scope>> {
    Ok(state.vault().scopes()?)
}

#[tauri::command(async)]
pub(crate) fn get_settings(state: State<'_, AppState>) -> CommandResult<Settings> {
    Ok(state.vault().settings()?)
}

#[tauri::command(async)]
pub(crate) fn set_theme(state: State<'_, AppState>, theme: Theme) -> CommandResult<Settings> {
    Ok(state.vault().set_theme(theme)?)
}
