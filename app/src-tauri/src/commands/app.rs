//! App-level commands: `app_start`, `app_info`, `file_pick`, `data_delete_all` and `cache_clear`;
//! `session_skip` is with the audio commands, and `update_check` is the last one here.

use parley_core::api::{AppInfo, CacheCleared, Launch};
use parley_core::app::nothing_was_deleted;
use parley_core::error::{AppError, ErrorCode};
use parley_core::update::UpdateStatus;
use tauri::{Manager, State};
use tauri_plugin_dialog::DialogExt;

use crate::state::AppState;

/// The first command of a launch. For an install signed in with publik (read from the credential
/// file on this computer, module 21) the first-launch screen is not shown and usage counting
/// starts. It also starts the AI service in the background (one `GET /wallet` while publik API is
/// the chosen provider, nothing otherwise), whose status arrives as `ai://status`. Async, with the
/// work on a blocking thread, so the window never waits for a lock an AI request holds.
#[tauri::command(rename_all = "snake_case")]
pub async fn app_start(app: tauri::AppHandle) -> Result<Launch, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let (launch, signed_in) = launch(&app.state::<AppState>())?;
        if signed_in {
            super::ai::start_usage_counting(&app);
        }
        super::ai::start(app.clone());
        Ok(launch)
    })
    .await
    .map_err(|_| AppError::new(ErrorCode::Storage, "Parley could not open its data file."))?
}

/// The launch the window gets (module 21; ADR-0018): the core's, which offers Sign in with publik
/// at every launch, with the gate not offered to an install signed in with publik (read from the
/// credential file on this computer, so it sends nothing). The `bool` says whether the install is
/// signed in, so usage counting starts.
pub fn launch(state: &AppState) -> Result<(Launch, bool), AppError> {
    let mut launch = state.with(|p| p.app_start())?;
    let signed_in = state.with_ai(|service| service.signed_in());
    if signed_in {
        launch.sign_in = false;
    }
    Ok((launch, signed_in))
}

#[tauri::command(rename_all = "snake_case")]
pub fn app_info(state: State<'_, AppState>) -> AppInfo {
    let mut info = state.with(|p| p.app_info());
    info.unreviewed = parley_core::api::unreviewed_units(&crate::bundled::review_files());
    info
}

/// The update check (module 14): one request for the repository's latest release, not followed,
/// when `update_check` is on and this is not a development build; a newer version is named, and
/// anything else (up to date, offline, the setting off) answers `available: null`. The request is
/// made on a blocking thread, outside the core's lock.
#[tauri::command(rename_all = "snake_case")]
pub async fn update_check(state: State<'_, AppState>) -> Result<UpdateStatus, AppError> {
    let enabled = state.with(|p| p.settings_get().update_check);
    tauri::async_runtime::spawn_blocking(move || {
        parley_core::update::update_status(
            &parley_publik::http::HttpNet::new(),
            enabled,
            cfg!(debug_assertions),
            parley_core::api::VERSION,
            env!("CARGO_PKG_REPOSITORY"),
        )
    })
    .await
    .map_err(|_| AppError::new(ErrorCode::Storage, "Parley could not check for updates."))
}

/// The native file dialog for a backup or a course pack, opened from Rust so the web view needs no
/// dialog permission: a save dialog for `backup_export` and `course_pack_export`, an open dialog for
/// `backup_import` and `course_pack_import`. A backup is offered as
/// `parley-backup-YYYY-MM-DD.json` (today's local date) in the documents folder; the learner can
/// still choose any name and place. The chosen path, or null when cancelled. Async, so the
/// blocking dialog never runs on the main thread.
#[tauri::command(rename_all = "snake_case")]
pub async fn file_pick(app: tauri::AppHandle, kind: String) -> Result<Option<String>, AppError> {
    let backup = || app.dialog().file().add_filter("Parley backup", &["json"]);
    let pack = || {
        app.dialog()
            .file()
            .add_filter("Parley course pack", &["json"])
    };
    let picked = match kind.as_str() {
        "backup_export" => {
            let name = app.state::<AppState>().with(|p| p.backup_file_name());
            let dialog = backup().set_file_name(name);
            let dialog = match app.path().document_dir() {
                Ok(documents) => dialog.set_directory(documents),
                Err(_) => dialog,
            };
            dialog.blocking_save_file()
        }
        "backup_import" => backup().blocking_pick_file(),
        "course_pack_export" => {
            let lang = app
                .state::<AppState>()
                .with(|p| p.settings_get().active_course)
                .unwrap_or_else(|| "course".into());
            pack()
                .set_file_name(format!("parley-course-{lang}.json"))
                .blocking_save_file()
        }
        "course_pack_import" => pack().blocking_pick_file(),
        "photo" => app
            .dialog()
            .file()
            .add_filter("Photo", &["jpg", "jpeg", "png", "webp"])
            .blocking_pick_file(),
        "media" => app
            .dialog()
            .file()
            .add_filter(
                "Audio or video",
                &[
                    "mp3", "m4a", "aac", "mp4", "m4v", "flac", "ogg", "oga", "wav", "mkv",
                ],
            )
            .blocking_pick_file(),
        other => {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                format!("Unknown value {other} for kind."),
            ));
        }
    };
    // On Android the picker gives `content://` addresses (crate::files).
    match picked {
        Some(picked) => crate::files::picked_path(&app, &kind, picked),
        None => Ok(None),
    }
}

/// Deletes the learner's data, then forgets the AI status (`publik-status.json` and what is held in
/// memory). The publik credential, outside the data directory, and the own key in the keychain are
/// kept. A delete that failed part way, once the progress was gone, forgets the status too; one
/// that removed nothing (the word not typed, or the data file in use) leaves it as it was. Async,
/// with the work on a blocking thread, so an AI request still running never holds up the window;
/// the two locks are taken one after the other, never together.
#[tauri::command(rename_all = "snake_case")]
pub async fn data_delete_all(app: tauri::AppHandle, confirm_text: String) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let deleted = state.with(|p| p.data_delete_all(&confirm_text));
        if !deleted.as_ref().is_err_and(nothing_was_deleted) {
            super::ai::forget(&state);
        }
        deleted
    })
    .await
    .map_err(|_| AppError::new(ErrorCode::Storage, "Parley could not write that file."))?
}

#[tauri::command(rename_all = "snake_case")]
pub fn cache_clear(state: State<'_, AppState>, kind: String) -> Result<CacheCleared, AppError> {
    state.with(|p| p.cache_clear(&kind))
}
