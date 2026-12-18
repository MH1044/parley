//! The AI commands (docs/modules/06-publik-and-providers.md, Commands and events): provider choice,
//! consent, the own key, the local model, the connection check, publik API's links, and the status;
//! and Sign in with publik (docs/modules/21-publik-sign-in.md): `publik_sign_in_start` and
//! `publik_sign_in_check`, with usage counting for a signed-in install, and `publik_get_plan`
//! (ADR-0018); publik's sign-in and plan pages open inside the app, never in the browser.
//!
//! Each command marshals into `parley_publik::service::AiService` and nothing more. The work runs
//! on a blocking thread, never on the window's main thread or the async runtime, because most of it
//! reaches the network. Every command that changes the status emits it as `ai://status`. Nothing
//! returned or emitted holds a key: the interface receives `AiStatus` and `SignInStep`, which have
//! no key field (invariant I1).

use std::sync::Arc;

use parley_core::ai::{AiStatus, ConnectionCheck, LocalModel};
use parley_core::api::{AI_STATUS_EVENT, SignInStep};
use parley_core::error::{AppError, ErrorCode};
use parley_core::settings::AiSettings;
use parley_publik::service::{AiService, OwnKeyInput, PlanPage};
use tauri::{AppHandle, Emitter, Manager};

use crate::state::AppState;

/// The error of an AI command whose work stopped before it finished.
pub fn unfinished() -> AppError {
    AppError::new(
        ErrorCode::ProviderError,
        "Parley could not finish that AI request.",
    )
}

/// The error of a link the browser did not open.
pub fn link_not_opened() -> AppError {
    AppError::new(
        ErrorCode::NotFound,
        "Parley could not open the link in your browser.",
    )
}

/// The settings patch of the AI fields `after` changed from `before`, or None when nothing
/// changed. Only those fields are written, onto the settings as they are when they are saved, so a
/// switch the learner turned while an AI request ran (Fresh lessons, Stories) is kept.
pub fn changed_fields(before: &AiSettings, after: &AiSettings) -> Option<serde_json::Value> {
    let (Ok(serde_json::Value::Object(old)), Ok(serde_json::Value::Object(new))) =
        (serde_json::to_value(before), serde_json::to_value(after))
    else {
        return None;
    };
    let changed: serde_json::Map<String, serde_json::Value> = new
        .into_iter()
        .filter(|(key, value)| old.get(key) != Some(value))
        .collect();
    (!changed.is_empty()).then(|| serde_json::json!({ "ai": changed }))
}

/// Runs `f` on a blocking thread with the AI service and the AI settings; saves the AI fields `f`
/// changed, and emits the status when `emit` is set.
///
/// All of it happens while the AI service is locked, and the settings are read after the lock is
/// taken, so two overlapping AI commands cannot both start from the same settings and lose one
/// change. The settings lock is taken only briefly inside it (to read and to save), always in that
/// order, AI service first; no command takes them the other way round.
async fn with_ai<T: Send + 'static>(
    app: AppHandle,
    emit: bool,
    f: impl FnOnce(&mut AiService, &mut AiSettings) -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        state.with_ai(|service| {
            let before = state.with(|p| p.settings_get().ai);
            let mut ai = before.clone();
            let result = f(service, &mut ai);
            if let Some(patch) = changed_fields(&before, &ai) {
                state.with(|p| p.settings_set(&patch))?;
            }
            if emit {
                let status = service.status(&ai, false);
                // A window that cannot hear the event still gets the result.
                let _ = app.emit(AI_STATUS_EVENT, &status);
            }
            result
        })
    })
    .await
    .map_err(|_| unfinished())?
}

/// Start-up (`app_start`): the service's start, on a thread of its own so the first screen never
/// waits for the network; the status arrives as `ai://status`.
pub fn start(app: AppHandle) {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let status = state.with_ai(|service| {
            let ai = state.with(|p| p.settings_get().ai);
            service.on_start(&ai)
        });
        // The wallet read may have found the install signed in (module 21).
        if status.signed_in {
            start_usage_counting(&app);
        }
        let _ = app.emit(AI_STATUS_EVENT, &status);
    });
}

/// "Delete everything" (`data_delete_all`): forgets the AI status once the data is gone. Called
/// after the settings lock is released, never inside it.
pub fn forget(state: &AppState) {
    state.with_ai(|service| service.forget_status());
}

/// The status; with `refresh` (Settings > AI opening), one wallet refresh while publik API is the
/// chosen provider. The status is also emitted, so every view showing it stays current. An install
/// found signed in (the learner may have signed in through the first-run card's link) starts usage
/// counting, once per run (module 21).
#[tauri::command(rename_all = "snake_case")]
pub async fn ai_status(app: AppHandle, refresh: bool) -> Result<AiStatus, AppError> {
    let status = with_ai(app.clone(), true, move |service, ai| {
        Ok(service.status(ai, refresh))
    })
    .await?;
    if status.signed_in {
        run_blocking(app, |app| {
            start_usage_counting(app);
            Ok(())
        })
        .await?;
    }
    Ok(status)
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_consent_accept(app: AppHandle) -> Result<AiStatus, AppError> {
    with_ai(app, true, |service, ai| service.consent_accept(ai)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_consent_decline(app: AppHandle) -> Result<AiStatus, AppError> {
    with_ai(app, false, |service, ai| Ok(service.consent_decline(ai))).await
}

#[tauri::command(rename_all = "snake_case")]
#[allow(clippy::too_many_arguments)]
pub async fn ai_set_own_key(
    app: AppHandle,
    base_url: String,
    key: String,
    chat_model: String,
    transcribe_model: Option<String>,
    speech_model: Option<String>,
    speech_voice: Option<String>,
) -> Result<AiStatus, AppError> {
    let input = OwnKeyInput {
        base_url,
        key,
        chat_model,
        transcribe_model,
        speech_model,
        speech_voice,
    };
    with_ai(app, true, move |service, ai| {
        service.set_own_key(ai, &input)
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_clear_own_key(app: AppHandle) -> Result<AiStatus, AppError> {
    with_ai(app, true, |service, ai| service.clear_own_key(ai)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_local_probe(app: AppHandle, base_url: String) -> Result<Vec<LocalModel>, AppError> {
    with_ai(app, true, move |service, _| service.local_probe(&base_url)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_set_local(
    app: AppHandle,
    base_url: String,
    chat_model: Option<String>,
) -> Result<AiStatus, AppError> {
    with_ai(app, true, move |service, ai| {
        service.set_local(ai, &base_url, chat_model.as_deref())
    })
    .await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_check_connection(app: AppHandle) -> Result<ConnectionCheck, AppError> {
    with_ai(app, true, |service, ai| service.check_connection(ai)).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_disconnect_publik(app: AppHandle) -> Result<AiStatus, AppError> {
    with_ai(app, true, |service, ai| Ok(service.disconnect_publik(ai))).await
}

#[tauri::command(rename_all = "snake_case")]
pub async fn ai_reconnect_publik(app: AppHandle) -> Result<AiStatus, AppError> {
    with_ai(app, true, |service, ai| service.reconnect_publik(ai)).await
}

/// Opens the claim, top-up or add-credit link of the status in the browser. It takes only the
/// kind: the URL is the core's own copy, never one from the interface. Opened from Rust, so the
/// web view needs no opener permission.
#[tauri::command(rename_all = "snake_case")]
pub async fn ai_open_link(app: AppHandle, kind: String) -> Result<(), AppError> {
    // The releases page (module 14) is the repository's own, not a publik link.
    if kind == "releases" {
        return open_in_browser(&parley_core::update::releases_url(env!(
            "CARGO_PKG_REPOSITORY"
        )));
    }
    let url = with_ai(app, false, move |service, ai| {
        service.status(ai, false);
        service.link_url(&kind)
    })
    .await?;
    open_in_browser(&url)
}

/// Opens a URL the core holds (never one from the interface) in the browser, from Rust.
fn open_in_browser(url: &str) -> Result<(), AppError> {
    let lower = url.to_ascii_lowercase();
    if !(lower.starts_with("https://") || lower.starts_with("http://")) {
        return Err(AppError::new(
            ErrorCode::NotFound,
            "This link is not available yet.",
        ));
    }
    tauri_plugin_opener::open_url(url, None::<&str>).map_err(|_| link_not_opened())
}

/// Starts usage counting for a signed-in install (module 21), once per run: the switch **Count
/// my use for publik** is read from the settings before each event. The AI service is locked only
/// while the thread starts; the counting thread takes the settings lock briefly, on its own.
pub fn start_usage_counting(app: &AppHandle) {
    let handle = app.clone();
    let count_use: Arc<dyn Fn() -> bool + Send + Sync> = Arc::new(move || {
        handle
            .try_state::<AppState>()
            .is_some_and(|state| state.with(|p| p.settings_get().publik.count_use))
    });
    app.state::<AppState>()
        .with_ai(|service| service.start_usage_counting(count_use));
}

/// What signing in changes once publik says the install is claimed (module 21): the first-launch
/// screen is answered and does not return, and the status to emit. No AI provider is chosen and
/// nothing is sent. Called with no lock held.
pub fn answer_signed_in(state: &AppState) -> Result<AiStatus, AppError> {
    state.with(|p| p.publik_sign_in_offered())?;
    let ai = state.with(|p| p.settings_get().ai);
    Ok(state.with_ai(|service| service.status(&ai, false)))
}

/// What signing in does once publik says the install is claimed: the first-launch screen is
/// answered, usage counting starts, and the status is emitted. Called with no lock held.
fn after_signed_in(app: &AppHandle) -> Result<(), AppError> {
    let status = answer_signed_in(&app.state::<AppState>())?;
    start_usage_counting(app);
    let _ = app.emit(AI_STATUS_EVENT, &status);
    Ok(())
}

/// **Sign in with publik** (module 21; ADR-0018): the steps of one press. Provisions this install
/// when it has no key and reads the wallet once; while the learner is not signed in, `show` puts
/// publik's sign-in page inside the app and returns when it ends (the page reached `/embed/done`,
/// or the learner closed it); then the wallet is read again. `show` stands for the child window of
/// [`crate::gate::show`]. No lock is held while it runs. Chooses no AI provider.
pub fn sign_in_flow(
    state: &AppState,
    show: &dyn Fn(&str) -> &'static str,
) -> Result<SignInStep, AppError> {
    let ai = state.with(|p| p.settings_get().ai);
    let (step, page) = state.with_ai(|service| service.sign_in_start(&ai));
    match (step.state.as_str(), page) {
        ("waiting", Some(url)) => {
            show(&url);
            Ok(state.with_ai(|service| service.sign_in_check()))
        }
        _ => Ok(step),
    }
}

/// **Get a plan** (ADR-0018): the steps of one press. `show` puts the plan page inside the app
/// (the 402's own page when the interface passes it back, else the page of a wallet read now) and
/// returns when it ends; `open` is the browser, used only when publik gives no inside page. Then
/// the wallet is read again, and the status is returned.
pub fn get_plan_flow(
    state: &AppState,
    inside_url: Option<&str>,
    show: &dyn Fn(&str) -> &'static str,
    open: &dyn Fn(&str) -> Result<(), AppError>,
) -> Result<AiStatus, AppError> {
    match state.with_ai(|service| service.plan_page(inside_url))? {
        PlanPage::Inside(url) => {
            show(&url);
        }
        PlanPage::Browser(url) => open(&url)?,
    }
    let ai = state.with(|p| p.settings_get().ai);
    Ok(state.with_ai(|service| service.after_plan(&ai)))
}

/// **Sign in with publik** (module 21; ADR-0018): [`sign_in_flow`] with publik's page in a child
/// window of the main window. The window waits on a blocking thread, so the main window stays
/// alive, and the system browser never opens.
#[tauri::command(rename_all = "snake_case")]
pub async fn publik_sign_in_start(app: AppHandle) -> Result<SignInStep, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let step = sign_in_flow(&state, &|url| crate::gate::show(&app, url));
        // On Android the page showed in the main web view: back to the app once the wallet has
        // been read, so the app's page starts again knowing whether the install is signed in.
        let step = step.and_then(|step| {
            if step.is_signed_in() {
                after_signed_in(&app)?;
            } else {
                let ai = state.with(|p| p.settings_get().ai);
                let status = state.with_ai(|service| service.status(&ai, false));
                let _ = app.emit(AI_STATUS_EVENT, &status);
            }
            Ok(step)
        });
        crate::gate::return_to_app(&app);
        step
    })
    .await
    .map_err(|_| unfinished())?
}

/// One sign-in check: one `GET /wallet`.
#[tauri::command(rename_all = "snake_case")]
pub async fn publik_sign_in_check(app: AppHandle) -> Result<SignInStep, AppError> {
    let step = with_ai(app.clone(), false, |service, _| Ok(service.sign_in_check())).await?;
    if step.is_signed_in() {
        run_blocking(app, after_signed_in).await?;
    }
    Ok(step)
}

/// **Get a plan** (ADR-0018), pressed on a 402: [`get_plan_flow`] with publik's plan page in the
/// child window. It takes the 402's inside page when the interface has one (checked again against
/// publik's origin in the core, so only a publik page opens); nothing else from the interface
/// is opened. The browser opens only when publik gives no inside page.
#[tauri::command(rename_all = "snake_case")]
pub async fn publik_get_plan(
    app: AppHandle,
    inside_url: Option<String>,
) -> Result<AiStatus, AppError> {
    tauri::async_runtime::spawn_blocking(move || {
        let state = app.state::<AppState>();
        let status = get_plan_flow(
            &state,
            inside_url.as_deref(),
            &|url| crate::gate::show(&app, url),
            &open_in_browser,
        );
        crate::gate::return_to_app(&app);
        let status = status?;
        if status.signed_in {
            start_usage_counting(&app);
        }
        let _ = app.emit(AI_STATUS_EVENT, &status);
        Ok(status)
    })
    .await
    .map_err(|_| unfinished())?
}

/// Runs `f` on a blocking thread.
async fn run_blocking(
    app: AppHandle,
    f: fn(&AppHandle) -> Result<(), AppError>,
) -> Result<(), AppError> {
    tauri::async_runtime::spawn_blocking(move || f(&app))
        .await
        .map_err(|_| unfinished())?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::AI_BACKOFF;
    use std::time::Duration;

    #[test]
    fn the_desktop_only_messages() {
        let unfinished = unfinished();
        assert_eq!(
            (
                unfinished.code,
                unfinished.message.as_str(),
                unfinished.action
            ),
            (
                ErrorCode::ProviderError,
                "Parley could not finish that AI request.",
                None
            )
        );
        let not_opened = link_not_opened();
        assert_eq!(
            (
                not_opened.code,
                not_opened.message.as_str(),
                not_opened.action
            ),
            (
                ErrorCode::NotFound,
                "Parley could not open the link in your browser.",
                None
            )
        );
    }

    #[test]
    fn own_key_and_local_calls_wait_one_then_four_seconds_between_tries() {
        assert_eq!(AI_BACKOFF, [Duration::from_secs(1), Duration::from_secs(4)]);
    }

    #[test]
    fn only_the_fields_a_command_changed_are_saved() {
        let before = AiSettings::default();
        assert_eq!(changed_fields(&before, &before), None);
        let mut after = before.clone();
        after.provider = "local".into();
        after.local.chat_model = Some("llama3.1:8b".into());
        let patch = changed_fields(&before, &after).unwrap();
        assert_eq!(patch["ai"]["provider"], serde_json::json!("local"));
        assert_eq!(
            patch["ai"]["local"]["chat_model"],
            serde_json::json!("llama3.1:8b")
        );
        let mut keys: Vec<&String> = patch["ai"].as_object().unwrap().keys().collect();
        keys.sort();
        assert_eq!(
            keys,
            ["local", "provider"],
            "fresh_lessons is left as it is"
        );
    }
}
