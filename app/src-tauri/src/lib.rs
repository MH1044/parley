//! Parley's desktop shell: a thin Tauri layer that owns the app state, turns commands into calls
//! into `parley-core`, and emits events. All learning logic lives in the core (docs/ARCHITECTURE.md
//! §3). The web view never holds a key and never touches the filesystem on its own; it only
//! sends intents and renders results, picks files through `file_pick`, which opens the native
//! dialog from Rust, and opens publik API's links through `ai_open_link`, which opens the core's own
//! copy of the link from Rust, so the window's capability stays `core:default`. publik's sign-in
//! and plan pages (`publik_sign_in_start`, `publik_get_plan`) open inside the app, in a child window
//! of the main one (`gate`), never in the browser.

pub mod bundled;
pub mod commands;
pub mod env;
pub mod files;
pub mod gate;
pub mod state;

use std::sync::Arc;

use parley_core::api::AUDIO_ENDED_EVENT;
use tauri::{Emitter, Manager, RunEvent};

/// Opens the window: the app state over the app data directory with the computer's speakers and
/// voices (whose end of a clip or utterance is the `audio://ended` event) and its microphone, the
/// dialog plugin for `file_pick`, the notification plugin and the once-a-minute check of the daily
/// reminder (module 20), and every command of `parley_core::api::COMMANDS`. Only one copy
/// runs: a second launch brings this window to the front and exits. Quitting stops a take in
/// progress and removes the takes unless the learner keeps them.
#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default();
    // One copy at a time. Two copies would share the data folder and `parley.sqlite3`, and on
    // Windows a file one copy has open cannot be renamed or removed by the other, so Delete
    // everything and Restore could not do their work. The plugin comes first, so a second copy is
    // found and ended before anything else of it starts (its store is never opened).
    #[cfg(desktop)]
    let builder = builder.plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
        show_main_window(app);
    }));
    // Android: the app's own plugin (the microphone prompt, clearing publik's sign-in cookies) and
    // the fs plugin, whose Rust side reads the picker's `content://` files; the web view is
    // granted none of its commands.
    #[cfg(target_os = "android")]
    let builder = builder
        .plugin(tauri_plugin_parley_android::init())
        .plugin(tauri_plugin_fs::init());
    let app = builder
        .plugin(tauri_plugin_dialog::init())
        // Watches the main web view while publik's page shows in it (Android; empty elsewhere).
        .plugin(gate::plugin())
        // The daily reminder's notification (module 20), sent from Rust only.
        .plugin(tauri_plugin_notification::init())
        .setup(|app| {
            let data_dir = app.path().app_data_dir()?;
            // A directory that cannot be created shows the data-file screen at app_start.
            let _ = std::fs::create_dir_all(&data_dir);
            let state = state::AppState::new(data_dir.clone());
            let handle = app.handle().clone();
            let ended: Arc<dyn Fn() + Send + Sync> = Arc::new(move || {
                // A window that cannot hear the event only keeps its Stop button longer.
                let _ = handle.emit(AUDIO_ENDED_EVENT, ());
            });
            state.with(|p| {
                p.set_audio(state::desktop_audio(ended));
                p.set_speaking(state::desktop_speaking());
                // Android's picker gives `content://` addresses, copied for each read (files).
                #[cfg(target_os = "android")]
                p.set_media_opener(Arc::new(parley_audio::ContentMedia::new(
                    Box::new(files::android::Copier(app.handle().clone())),
                    data_dir.join("cache"),
                )));
                #[cfg(not(target_os = "android"))]
                p.set_media_opener(Arc::new(parley_audio::FileMedia));
            });
            app.manage(state);
            // The daily reminder: checked once a minute while Parley runs (module 20).
            commands::reminder::start(app.handle().clone());
            Ok(())
        })
        .invoke_handler(after_setup(tauri::generate_handler![
            commands::app::app_start,
            commands::app::app_info,
            commands::app::file_pick,
            commands::app::data_delete_all,
            commands::app::cache_clear,
            commands::settings::settings_get,
            commands::settings::settings_set,
            commands::course::course_list,
            commands::course::course_start,
            commands::pack::pack_status,
            commands::pack::pack_download,
            commands::path::path_get,
            commands::path::skill_get,
            commands::placement::placement_start,
            commands::placement::placement_answer,
            commands::lesson::lesson_start,
            commands::lesson::review_start,
            commands::lesson::exercise_submit,
            commands::lesson::exercise_i_was_right,
            commands::lesson::lesson_finish,
            commands::stats::stats_get,
            commands::backup::backup_export,
            commands::backup::backup_import,
            commands::ai::ai_status,
            commands::ai::ai_consent_accept,
            commands::ai::ai_consent_decline,
            commands::ai::ai_set_own_key,
            commands::ai::ai_clear_own_key,
            commands::ai::ai_local_probe,
            commands::ai::ai_set_local,
            commands::ai::ai_check_connection,
            commands::ai::ai_disconnect_publik,
            commands::ai::ai_reconnect_publik,
            commands::ai::ai_open_link,
            commands::lesson::lesson_use_course_pack,
            commands::lesson::course_pack_export,
            commands::lesson::course_pack_import,
            commands::lesson::ai_lesson_checks,
            commands::lesson::exercise_check,
            commands::lesson::explain_answer,
            commands::audio::voices_list,
            commands::audio::tts_play,
            commands::audio::tts_stop,
            commands::audio::tts_prefetch,
            commands::audio::audio_status,
            commands::audio::session_skip,
            commands::mic::mic_start,
            commands::mic::mic_stop,
            commands::mic::recording_play,
            commands::speak::speak_check,
            commands::models::whisper_models,
            commands::models::whisper_download,
            commands::speak::speaking_status,
            commands::ai::publik_sign_in_start,
            commands::ai::publik_sign_in_check,
            commands::ai::publik_get_plan,
            commands::lesson::explain_notes,
            commands::placement::placement_choose,
            commands::lesson::lesson_quit,
            commands::lesson::exercise_dont_know,
            commands::lesson::practice_start,
            commands::lesson::exercise_right_this_once,
            commands::lesson::speak_self_check,
            commands::conversation::scenario_list,
            commands::conversation::conversation_start,
            commands::conversation::conversation_get,
            commands::conversation::conversation_transcribe,
            commands::conversation::conversation_turn,
            commands::conversation::conversation_end,
            commands::conversation::conversation_add_word,
            commands::photo::photo_vocab,
            commands::photo::photo_save,
            commands::media::media_import,
            commands::media::media_transcribe,
            commands::media::media_list,
            commands::media::media_get,
            commands::media::media_translate,
            commands::media::media_translate_all,
            commands::media::media_save_sentence,
            commands::media::media_play,
            commands::app::update_check,
            commands::audio::dialogue_say,
        ]))
        .build(tauri::generate_context!())
        .expect("Parley could not open its window");
    app.run(|handle, event| {
        if let RunEvent::Exit = event
            && let Some(state) = handle.try_state::<state::AppState>()
        {
            state.with(|p| p.on_exit());
        }
    });
}

/// The command handler, which on a phone first waits for the app state. On Android the web view
/// starts with the activity, not after `setup`, so its first commands can arrive while `setup` is
/// still building the state (seconds in a debug build); they wait for it, at most 30 seconds,
/// instead of failing. On the desktop the window opens after `setup`, so nothing waits.
fn after_setup(
    handler: impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static,
) -> impl Fn(tauri::ipc::Invoke) -> bool + Send + Sync + 'static {
    move |invoke| {
        #[cfg(mobile)]
        {
            let app = invoke.message.webview_ref().app_handle().clone();
            let mut waited = std::time::Duration::ZERO;
            let step = std::time::Duration::from_millis(50);
            while app.try_state::<state::AppState>().is_none()
                && waited < std::time::Duration::from_secs(30)
            {
                std::thread::sleep(step);
                waited += step;
            }
        }
        handler(invoke)
    }
}

/// What a second launch does in the copy already running: its window comes to the front,
/// restored if it was minimised and shown if it was hidden. Each step is best effort; a window
/// that cannot be raised is still open.
#[cfg(desktop)]
fn show_main_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.unminimize();
        let _ = window.show();
        let _ = window.set_focus();
    }
}
