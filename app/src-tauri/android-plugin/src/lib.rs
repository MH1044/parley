//! Parley's Android side (docs/modules/13-android.md): the two things only the activity can do.
//!
//! - **The microphone prompt.** cpal opens the microphone natively, so the web view's own
//!   permission prompt never appears; Android's `RECORD_AUDIO` runtime prompt is asked for here
//!   before the first take.
//! - **Forgetting publik's sign-in.** On Android publik's sign-in page loads in the app's one web
//!   view (there are no child windows), which keeps cookies; they are removed once the page ends,
//!   as the desktop's incognito child window keeps nothing.
//!
//! On every other platform [`init`] is an empty plugin and `Android` is never managed.
//!
//! Every call blocks until the activity answers, and the activity answers on Android's main
//! thread, so a call must come from a worker thread, never from the main thread.

#[cfg(target_os = "android")]
use tauri::Manager;
use tauri::Runtime;
use tauri::plugin::{Builder, TauriPlugin};

/// The plugin: on Android it registers the Kotlin class and manages `Android`.
pub fn init<R: Runtime>() -> TauriPlugin<R> {
    Builder::new("parley-android")
        .setup(|app, api| {
            #[cfg(target_os = "android")]
            {
                let handle = api.register_android_plugin("org.parley.android", "ParleyPlugin")?;
                app.manage(Android(handle));
            }
            #[cfg(not(target_os = "android"))]
            let _ = (app, api);
            Ok(())
        })
        .build()
}

/// The activity's side of the app. Managed on Android only.
#[cfg(target_os = "android")]
pub struct Android<R: Runtime>(tauri::plugin::PluginHandle<R>);

#[cfg(target_os = "android")]
impl<R: Runtime> Android<R> {
    /// Whether the app may use the microphone, asking the learner with Android's prompt when it has
    /// not been answered yet. A prompt that could not be shown counts as a refusal.
    pub fn microphone_allowed(&self) -> bool {
        #[derive(serde::Deserialize)]
        struct States {
            microphone: Option<String>,
        }
        let ask = |command: &str| {
            self.0
                .run_mobile_plugin::<States>(
                    command,
                    serde_json::json!({ "permissions": ["microphone"] }),
                )
                .ok()
                .and_then(|states| states.microphone)
        };
        match ask("checkPermissions").as_deref() {
            Some("granted") => true,
            _ => ask("requestPermissions").as_deref() == Some("granted"),
        }
    }

    /// Removes every cookie of the web view (the app itself keeps none).
    pub fn clear_cookies(&self) {
        let _ = self
            .0
            .run_mobile_plugin::<serde_json::Value>("clearCookies", serde_json::json!({}));
    }
}

/// The activity's side of the app, when this is the Android build.
#[cfg(target_os = "android")]
pub fn android<R: Runtime, M: Manager<R>>(manager: &M) -> Option<tauri::State<'_, Android<R>>> {
    manager.try_state::<Android<R>>()
}
