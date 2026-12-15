//! Module 13 (docs/modules/13-android.md), the parts of its acceptance tests the core answers: the
//! first-run word bank default (5), no local Whisper on Android (6), a refused microphone (7) and
//! the voice help. The platform is a parameter, so these run on the desktop runners. The storage
//! paths (2, 3, 4) are in `parley-publik`'s `m13_android`; the layout (8, 9) is in the UI tests.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parley_core::app::{Config, Env, Parley};
use parley_core::audio::{
    Capture, CaptureError, Platform, Speaking, Take, mic_permission_message, no_voice_message,
};
use parley_core::content::Lang;
use parley_core::env::{Clock, FailingNet, Fs, FsError, SplitMix64};
use parley_core::error::ErrorCode;
use parley_core::settings::default_settings;

struct Clk;

impl Clock for Clk {
    fn now_ms(&self) -> i64 {
        1_800_000_000_000
    }

    fn utc_offset_minutes(&self) -> i32 {
        0
    }
}

/// Files under the data directory through `std::fs`.
struct DirFs(PathBuf);

fn fs_error(path: &Path, e: std::io::Error) -> FsError {
    if e.kind() == std::io::ErrorKind::NotFound {
        FsError::NotFound(path.to_path_buf())
    } else {
        FsError::Io(e.to_string())
    }
}

impl Fs for DirFs {
    fn read(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        std::fs::read(self.0.join(path)).map_err(|e| fs_error(path, e))
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        let full = self.0.join(path);
        if let Some(parent) = full.parent() {
            std::fs::create_dir_all(parent).map_err(|e| fs_error(path, e))?;
        }
        std::fs::write(full, bytes).map_err(|e| fs_error(path, e))
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), FsError> {
        std::fs::rename(self.0.join(from), self.0.join(to)).map_err(|e| fs_error(from, e))
    }

    fn remove(&self, path: &Path) -> Result<(), FsError> {
        std::fs::remove_file(self.0.join(path)).map_err(|e| fs_error(path, e))
    }
}

/// A microphone the system refuses.
struct Refused;

impl Capture for Refused {
    fn has_device(&self) -> bool {
        true
    }

    fn start(
        &self,
        _max_ms: u32,
        _on_level: Box<dyn FnMut(f32) + Send>,
        _on_limit: Box<dyn FnOnce() + Send>,
    ) -> Result<(), CaptureError> {
        Err(CaptureError::Permission)
    }

    fn stop(&self) -> Result<Take, CaptureError> {
        Err(CaptureError::NotRecording)
    }
}

fn app_on(platform: Platform, dir: &Path) -> Parley {
    Parley::new_on(
        Config {
            data_dir: dir.to_path_buf(),
            courses: BTreeMap::new(),
            packs_lock: String::new(),
        },
        Env {
            clock: Box::new(Clk),
            rng: Box::new(SplitMix64::new(13)),
            fs: Box::new(DirFs(dir.to_path_buf())),
            net: Box::new(FailingNet),
        },
        platform,
    )
}

const NO_LOCAL: &str = "Local speech recognition is not available on Android, so speaking checks use your AI provider.";

/// Acceptance 5: `default_settings(Android).answer_input` is `word_bank`; desktop is `typing`.
#[test]
fn t05_android_starts_with_the_word_bank() {
    assert_eq!(
        default_settings(Platform::Android).answer_input,
        "word_bank"
    );
    for desktop in [Platform::Windows, Platform::MacOs, Platform::Linux] {
        assert_eq!(default_settings(desktop).answer_input, "typing");
    }
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        app_on(Platform::Android, dir.path())
            .settings_get()
            .answer_input,
        "word_bank"
    );
    let desktop = tempfile::tempdir().unwrap();
    assert_eq!(
        app_on(Platform::Windows, desktop.path())
            .settings_get()
            .answer_input,
        "typing"
    );
}

/// Acceptance 5, continued: a learner's saved choice wins over the platform's first-run default.
#[test]
fn t05_a_saved_answer_input_is_kept_on_android() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_on(Platform::Android, dir.path());
    app.settings_set(&serde_json::json!({"answer_input": "typing"}))
        .expect("saved");
    let again = app_on(Platform::Android, dir.path());
    assert_eq!(again.settings_get().answer_input, "typing");
}

/// Acceptance 6: `whisper_models()` on Android is empty, and the status carries the notice;
/// a computer lists the registry and has no notice.
#[test]
fn t06_no_local_whisper_on_android() {
    let dir = tempfile::tempdir().unwrap();
    let app = app_on(Platform::Android, dir.path());
    assert!(app.whisper_models().is_empty());
    let status = app.speaking_status();
    assert_eq!(status.local_notice.as_deref(), Some(NO_LOCAL));
    assert!(!status.local_available);

    let desktop = tempfile::tempdir().unwrap();
    let app = app_on(Platform::Windows, desktop.path());
    assert!(!app.whisper_models().is_empty());
    assert_eq!(app.speaking_status().local_notice, None);
}

/// Acceptance 7: a refused microphone gives the Android message, which names **Can't speak now**.
#[test]
fn t07_a_refused_microphone_gives_the_android_message() {
    let message = "Parley needs the microphone for speaking exercises. Allow it in Android settings, or choose Can't speak now.";
    assert_eq!(mic_permission_message(Platform::Android), message);
    let dir = tempfile::tempdir().unwrap();
    let mut app = app_on(Platform::Android, dir.path());
    app.set_speaking(Speaking {
        capture: Arc::new(Refused),
        ..Speaking::default()
    });
    let error = app
        .mic_start(15, Box::new(|_| {}), Box::new(|| {}))
        .expect_err("refused");
    assert_eq!(error.code, ErrorCode::MicPermission);
    assert_eq!(error.message, message);
    assert!(error.message.contains("Can't speak now"));
}

/// The voice help on Android points at the text-to-speech settings.
#[test]
fn a_missing_voice_on_android_points_at_text_to_speech_settings() {
    let message = no_voice_message(Lang::Fr, Platform::Android);
    assert!(message.starts_with("No French voice is installed. On Android"));
    assert!(message.contains("Text-to-speech output"));
}

/// The commands the interface calls are the same on every platform: Android adds none.
#[test]
fn android_adds_no_command() {
    assert_eq!(
        parley_core::api::COMMANDS
            .iter()
            .filter(|c| c.contains("android"))
            .count(),
        0
    );
}
