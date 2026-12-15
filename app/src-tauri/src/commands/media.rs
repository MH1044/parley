//! Your media (docs/modules/12-photo-vocabulary-and-your-media.md): `media_import`,
//! `media_transcribe`, `media_list`, `media_get`, `media_translate`, `media_translate_all`,
//! `media_save_sentence` and `media_play`.
//!
//! A file is opened (decoded) and transcribed on blocking threads with no lock held; the service is
//! locked only to check, to write a chunk's sentences and to read the result, so a long
//! transcription never freezes the window. `media://progress` is emitted after each chunk and each
//! translation, and the AI status after each paid call. A client is asked for only when a
//! provider is chosen (I9, I12); a local transcription is never quietly replaced by a provider.

use std::path::PathBuf;

use parley_core::api::{
    AddedWord, MEDIA_PROGRESS_EVENT, MediaPlan, MediaProgress, MediaSummary, Transcript,
    TranslateAllResult,
};
use parley_core::app::{AiAccess, SaveBegin, TranslateBegin, TranslateJob};
use parley_core::error::AppError;
use tauri::{AppHandle, Emitter, Manager, State};

use super::ai::unfinished;
use super::lesson::emit_status;
use crate::state::AppState;

/// The chosen provider's client for chat, or None when no provider is chosen.
fn chat_access(state: &AppState) -> Option<AiAccess> {
    let ai = state.with(|p| p.settings_get().ai);
    (ai.provider != "unset").then(|| state.with_ai(|service| service.client(&ai)))
}

/// The client for a transcription, or None when none may be asked for: the local model was
/// chosen, here or in Settings > Speaking, or no provider that transcribes is chosen.
fn transcribe_access(state: &AppState, local: bool) -> Option<AiAccess> {
    let settings = state.with(|p| p.settings_get());
    let wanted = !local
        && settings.speaking.transcriber == "provider"
        && matches!(settings.ai.provider.as_str(), "publik" | "own_key");
    wanted.then(|| state.with_ai(|service| service.client(&settings.ai)))
}

fn emit_progress(app: &AppHandle, progress: &MediaProgress) {
    // A window that cannot hear the event still gets the command's result.
    let _ = app.emit(MEDIA_PROGRESS_EVENT, progress);
}

/// Imports the file at `path`: its audio is decoded and planned into chunks. A long file with a
/// metered provider returns the confirmation to show before `media_transcribe`.
#[tauri::command(rename_all = "snake_case")]
pub async fn media_import(
    app: AppHandle,
    lang: String,
    path: String,
) -> Result<MediaPlan, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let opener = state.with(|p| p.media_opener());
        let path = PathBuf::from(path);
        let opened = opener.open(&path);
        state.with(|p| p.media_import_opened(&lang, &path, opened))
    })
    .await
    .map_err(|_| unfinished())?
}

/// Transcribes a file chunk by chunk, resuming at the first chunk not done (**Continue**).
#[tauri::command(rename_all = "snake_case")]
pub async fn media_transcribe(
    app: AppHandle,
    media_id: String,
    confirmed: bool,
    local: bool,
) -> Result<MediaProgress, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let ai = transcribe_access(&state, local);
        let paid = ai.is_some();
        let job = state.with(|p| p.media_transcribe_begin(&media_id, confirmed, local, ai))?;
        let mut last = MediaProgress {
            media_id: media_id.clone(),
            kind: "transcribe".into(),
            done: job.next_chunk(),
            total: job.total(),
            cost_line: None,
        };
        if job.next_chunk() >= job.total() {
            return Ok(last);
        }
        let file = job.open()?;
        for chunk in job.next_chunk()..job.total() {
            let outcome = job.run_chunk(&*file, chunk);
            let step = state.with(|p| p.media_chunk_complete(&job, chunk, outcome));
            if paid {
                emit_status(&app, &state);
            }
            last = step?;
            emit_progress(&app, &last);
        }
        Ok(last)
    })
    .await
    .map_err(|_| unfinished())?
}

#[tauri::command(rename_all = "snake_case")]
pub fn media_list(state: State<'_, AppState>, lang: String) -> Result<Vec<MediaSummary>, AppError> {
    state.with(|p| p.media_list(&lang))
}

#[tauri::command(rename_all = "snake_case")]
pub fn media_get(state: State<'_, AppState>, media_id: String) -> Result<Transcript, AppError> {
    state.with(|p| p.media_get(&media_id))
}

/// Runs one translation job with nothing locked and stores its result.
fn translate_job(
    app: &AppHandle,
    state: &AppState,
    job: &TranslateJob,
) -> Result<String, AppError> {
    let outcome = job.run();
    let text = state.with(|p| p.media_translate_complete(job, outcome));
    emit_status(app, state);
    text
}

/// A sentence in English; a stored translation makes no request.
#[tauri::command(rename_all = "snake_case")]
pub async fn media_translate(app: AppHandle, media_id: String, n: u32) -> Result<String, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let ai = chat_access(&state);
        match state.with(|p| p.media_translate_begin(&media_id, n, ai))? {
            TranslateBegin::Done(text) => Ok(text),
            TranslateBegin::Pending(job) => translate_job(&app, &state, &job),
        }
    })
    .await
    .map_err(|_| unfinished())?
}

/// **Translate all**: every untranslated sentence in turn; above ten calls with a metered provider
/// it needs `confirmed`. Stops at the first failure, keeping what was translated.
#[tauri::command(rename_all = "snake_case")]
pub async fn media_translate_all(
    app: AppHandle,
    media_id: String,
    confirmed: bool,
) -> Result<TranslateAllResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let todo = state.with(|p| p.media_translate_all_plan(&media_id, confirmed))?;
        let total = todo.len() as u32;
        let mut translated = 0;
        for n in todo {
            let ai = chat_access(&state);
            if let TranslateBegin::Pending(job) =
                state.with(|p| p.media_translate_begin(&media_id, n, ai))?
            {
                translate_job(&app, &state, &job)?;
            }
            translated += 1;
            emit_progress(
                &app,
                &MediaProgress {
                    media_id: media_id.clone(),
                    kind: "translate".into(),
                    done: translated,
                    total,
                    cost_line: None,
                },
            );
        }
        Ok(TranslateAllResult { translated })
    })
    .await
    .map_err(|_| unfinished())?
}

/// Saves a sentence as an item of the learner's own; a sentence with no translation yet is
/// translated first (one P11 request).
#[tauri::command(rename_all = "snake_case")]
pub async fn media_save_sentence(
    app: AppHandle,
    media_id: String,
    n: u32,
) -> Result<AddedWord, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let ai = chat_access(&state);
        match state.with(|p| p.media_save_sentence_begin(&media_id, n, ai))? {
            SaveBegin::Done(added) => Ok(added),
            SaveBegin::Translate(job) => {
                translate_job(&app, &state, &job)?;
                state.with(|p| p.media_save_sentence_stored(&media_id, n))
            }
        }
    })
    .await
    .map_err(|_| unfinished())?
}

/// **Play from here**: the original file from the sentence's start.
#[tauri::command(rename_all = "snake_case")]
pub async fn media_play(app: AppHandle, media_id: String, n: u32) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.with(|p| p.media_play(&media_id, n))
    })
    .await
    .map_err(|_| unfinished())?
}
