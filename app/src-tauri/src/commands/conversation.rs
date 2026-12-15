//! Conversation role-play (docs/modules/11-conversation-roleplay.md, Commands and events):
//! `scenario_list`, `conversation_start`, `conversation_get`, `conversation_transcribe`,
//! `conversation_turn`, `conversation_end` and `conversation_add_word`.
//!
//! A turn and a summary run in three steps so the AI call holds no lock: begun with the service
//! locked, the call made on a blocking thread with nothing locked, completed with the service
//! locked again. A turn streams: the reply as far as it has been read is emitted as
//! `conversation://delta`, provisional until the command returns, and a turn whose answer could
//! not be used emits `conversation://withdrawn`. A client is asked for only when a provider is
//! chosen, so nothing reaches any provider before the learner has chosen one (invariants I9 and
//! I12); the AI status is emitted after every call.

use parley_core::ai::{ConversationState, ConversationSummary, TurnResult};
use parley_core::api::{
    AddedWord, CONVERSATION_DELTA_EVENT, CONVERSATION_WITHDRAWN_EVENT, ConversationDelta,
    ConversationWithdrawn, ScenarioList, Transcribed,
};
use parley_core::app::{AiAccess, ConversationEnd, ConversationTranscribe};
use parley_core::error::AppError;
use tauri::{AppHandle, Emitter, Manager, State};

use super::ai::unfinished;
use super::lesson::emit_status;
use crate::state::AppState;

/// The chosen provider's client for a conversation, or None when no provider is chosen. The
/// settings are read first; the AI service is locked only while the client is built.
fn chat_access(state: &AppState) -> Option<AiAccess> {
    let ai = state.with(|p| p.settings_get().ai);
    (ai.provider != "unset").then(|| state.with_ai(|service| service.client(&ai)))
}

/// The chosen provider's client for a spoken turn's transcription, or None when none may be asked
/// for (the local model, or a transcriber that is not the provider).
fn transcribe_access(state: &AppState, local: bool) -> Option<AiAccess> {
    let settings = state.with(|p| p.settings_get());
    let wanted = !local
        && settings.speaking.transcriber == "provider"
        && matches!(settings.ai.provider.as_str(), "publik" | "own_key");
    wanted.then(|| state.with_ai(|service| service.client(&settings.ai)))
}

/// The scenarios of a language, with each unfinished conversation, and whether a conversation can
/// be started.
#[tauri::command(rename_all = "snake_case")]
pub fn scenario_list(state: State<'_, AppState>, lang: String) -> Result<ScenarioList, AppError> {
    let ai = chat_access(&state);
    state.with(|p| p.scenario_list(&lang, ai))
}

/// Starts a conversation; its opening is stored and no AI call is made.
#[tauri::command(rename_all = "snake_case")]
pub fn conversation_start(
    state: State<'_, AppState>,
    lang: String,
    scenario_id: String,
) -> Result<ConversationState, AppError> {
    let ai = chat_access(&state);
    state.with(|p| p.conversation_start(&lang, &scenario_id, ai))
}

/// A conversation as it stands, to resume it.
#[tauri::command(rename_all = "snake_case")]
pub fn conversation_get(
    state: State<'_, AppState>,
    conversation_id: String,
) -> Result<ConversationState, AppError> {
    state.with(|p| p.conversation_get(&conversation_id))
}

/// What the learner said in the take `recording_id`, as text for the input.
#[tauri::command(rename_all = "snake_case")]
pub async fn conversation_transcribe(
    app: AppHandle,
    conversation_id: String,
    recording_id: String,
    local: bool,
) -> Result<Transcribed, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let ai = transcribe_access(&state, local);
        let asked = ai.is_some();
        match state
            .with(|p| p.conversation_transcribe_begin(&conversation_id, &recording_id, local, ai))?
        {
            ConversationTranscribe::Done(done) => Ok(done),
            ConversationTranscribe::Pending(job) => {
                let provider = job.request().is_some();
                let outcome = job.run();
                let result = state.with(|p| p.conversation_transcribe_complete(job, outcome));
                if asked && provider {
                    emit_status(&app, &state);
                }
                result
            }
        }
    })
    .await
    .map_err(|_| unfinished())?
}

/// One turn: the learner's text (or what they said, `spoken`) and the partner's streamed answer.
#[tauri::command(rename_all = "snake_case")]
pub async fn conversation_turn(
    app: AppHandle,
    conversation_id: String,
    text: String,
    spoken: bool,
) -> Result<TurnResult, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let ai = chat_access(&state);
        let job = state.with(|p| p.conversation_turn_begin(&conversation_id, &text, spoken, ai))?;
        let streamed = app.clone();
        let id = conversation_id.clone();
        let outcome = job.run(&mut |reply| {
            // A window that cannot hear the event still gets the command's result.
            let _ = streamed.emit(
                CONVERSATION_DELTA_EVENT,
                ConversationDelta {
                    conversation_id: id.clone(),
                    text: reply.to_string(),
                },
            );
        });
        let result = state.with(|p| p.conversation_turn_complete(job, outcome));
        if result.is_err() {
            let _ = app.emit(
                CONVERSATION_WITHDRAWN_EVENT,
                ConversationWithdrawn { conversation_id },
            );
        }
        emit_status(&app, &state);
        result
    })
    .await
    .map_err(|_| unfinished())?
}

/// Ends the conversation: its XP is credited once and its summary is made. Called again after a
/// summary that could not be had, it is **Summarise again**.
#[tauri::command(rename_all = "snake_case")]
pub async fn conversation_end(
    app: AppHandle,
    conversation_id: String,
) -> Result<ConversationSummary, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let ai = chat_access(&state);
        match state.with(|p| p.conversation_end_begin(&conversation_id, ai))? {
            ConversationEnd::Done(summary) => Ok(*summary),
            ConversationEnd::Pending(job) => {
                let outcome = job.run();
                let summary = state.with(|p| p.conversation_end_complete(*job, outcome));
                emit_status(&app, &state);
                summary
            }
        }
    })
    .await
    .map_err(|_| unfinished())?
}

/// **Add to reviews** on a new word of a partner's turn.
#[tauri::command(rename_all = "snake_case")]
pub fn conversation_add_word(
    state: State<'_, AppState>,
    conversation_id: String,
    turn: u32,
    word: String,
) -> Result<AddedWord, AppError> {
    state.with(|p| p.conversation_add_word(&conversation_id, turn, &word))
}
