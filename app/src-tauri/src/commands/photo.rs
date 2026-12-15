//! Photo vocabulary (docs/modules/12-photo-vocabulary-and-your-media.md): `photo_vocab` and
//! `photo_save`.
//!
//! The picture is read from the path the learner picked through `file_pick`, prepared and sent on a
//! blocking thread with nothing locked, and dropped; nothing of it is written anywhere (I13). A
//! client is asked for only when a provider is chosen, so nothing reaches any provider before the
//! learner has chosen one (I9, I12); the AI status is emitted after the call.

use std::path::PathBuf;

use parley_core::api::{PhotoResult, PhotoSaved, PhotoWordIn};
use parley_core::app::AiAccess;
use parley_core::error::AppError;
use tauri::{AppHandle, Manager, State};

use super::ai::unfinished;
use super::lesson::emit_status;
use crate::state::AppState;

/// The chosen provider's client, or None when no provider is chosen.
fn chat_access(state: &AppState) -> Option<AiAccess> {
    let ai = state.with(|p| p.settings_get().ai);
    (ai.provider != "unset").then(|| state.with_ai(|service| service.client(&ai)))
}

/// The words in the photo at `image_path`, ticked when the model was at least half sure.
#[tauri::command(rename_all = "snake_case")]
pub async fn photo_vocab(
    app: AppHandle,
    lang: String,
    image_path: String,
) -> Result<PhotoResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let ai = chat_access(&state);
        let job = state.with(|p| p.photo_vocab_begin(&lang, &PathBuf::from(&image_path), ai))?;
        let found = job.run();
        emit_status(&app, &state);
        found
    })
    .await
    .map_err(|_| unfinished())?
}

/// **Save to my words**: the ticked words become vocabulary items with new cards.
#[tauri::command(rename_all = "snake_case")]
pub fn photo_save(
    state: State<'_, AppState>,
    lang: String,
    words: Vec<PhotoWordIn>,
) -> Result<PhotoSaved, AppError> {
    state.with(|p| p.photo_save(&lang, &words))
}
