# 13: Android

## Goal

Parley runs on Android phones with the same course, progress format and features as the desktop,
adapted to touch: word bank answers by default, Android voices, the microphone permission asked
when first needed, and transcription through the provider. A debug APK builds in CI.

## Depends on

12. iOS is ADR-0010 (Proposed, the maintainer's choice) and is not part of this module, so it does
not stop for it; the release signing key is a maintainer step at module 14.

## Scope

- Tauri mobile Android target (`cargo tauri android init` output under `app/src-tauri/gen/android/`),
  minimum SDK as Tauri 2 requires (verify here), permissions `INTERNET` and `RECORD_AUDIO`.
- Publik credential and the own key in app-private storage (contract adaptation 3): the credential at
  `<app data>/publik/apps/parley.json`, mode 0600; the own key in `<app data>/secrets/own-key.json`,
  mode 0600; `SECURITY.md` updated.
- `device_name` sends "Android phone" only when the learner opts in.
- Android TTS through `tts`; microphone through `cpal`'s Android backend (verify AAudio support here).
- The `RECORD_AUDIO` runtime request on the first speaking exercise or spoken turn; the denial path.
- Local Whisper off on Android: the transcriber is always the provider; the Speaking settings say so.
- First-run default `answer_input = word_bank` on Android.
- Layout below 600 px wide: bottom navigation, full-width exercise controls, touch targets of at
  least 48 dp; the system back button asks before leaving a lesson.
- Photo and media picking through the system picker; a `content://` media file is copied to
  `cache/` for decoding and deleted straight after.
- CI job `android`: `cargo tauri android build --debug` on `ubuntu-latest`.

## Files

- `app/src-tauri/gen/android/**`, `app/src-tauri/tauri.conf.json` (mobile section),
  `app/src-tauri/capabilities/mobile.json`
- `crates/parley-publik/src/providers.rs` (Android storage paths), `crates/parley-core/src/settings.rs`
  (platform defaults), `crates/parley-audio/src/{capture.rs,os_tts.rs}` (Android paths)
- `app/src/layout/{BottomNav,useNarrow}.tsx`; `.github/workflows/ci.yml` (android job)
- `crates/parley-core/tests/m13_android.rs`, `app/src/layout/*.test.tsx`

## Interfaces

- `fn credential_location(platform: Platform, data_dir: &Path) -> PathBuf` (Android: app-private;
  desktop: the contract's `credential_path()`).
- `fn default_settings(platform: Platform) -> Settings`.
- `whisper_models()` on Android returns an empty list and the notice below.

Messages: "Parley needs the microphone for speaking exercises. Allow it in Android settings, or
choose Can't speak now."; "Local speech recognition is not available on Android, so speaking
checks use your AI provider."; "Leave this lesson? Your answers so far are saved." with **Leave**
and **Stay**.

## Out of scope

- iOS (ADR-0010); Play Store listing and signing (maintainer, 14); a camera capture screen (the
  system picker offers the camera where available); local Whisper on Android.

## Design notes

- The Android WebView renders the same React app; narrow layout is chosen by width, not platform,
  so it is testable in Vitest.
- Decisions (2026-12-15):
  - `Platform` (already the core's way to tell the OS-specific help messages apart) gains `Android`;
    `Platform::current()` is a compile-time fact. `Parley::new_on(config, env, platform)` is `new`
    for a chosen platform, which is how tests run Android on a desktop runner.
  - `default_settings(platform)` is in `settings.rs`; a first run (no `settings.json`, or one that
    cannot be read) takes it, a saved file is never changed by it.
  - `whisper_models()` returns an empty list on Android, and `speaking_status` carries
    `local_notice` (the message of the spec), which the Speaking settings show in place of the
    generic line. No command was added, so the three command lists are unchanged.
  - `credential_location`, `keychain_for`, `publik_env_for` and `device_label_for` are in
    `parley-publik/src/platform.rs`, not in `publik.rs`, which stays the reference module's own
    layout. On Android `publik_dir` is `<app data>/publik`, so the credential, the telemetry id and
    the consent file are all app-private. The own key is `FileKeychain` (`secrets/own-key.json`,
    written to a part file with mode 0600 and renamed). `OsKeychain` and the `keyring` dependency
    are not built for Android.
  - The microphone refusal on Android is the spec's message, which names **Can't speak now**; the
    refusal is `CaptureError::Permission`, which `parley-audio` already derives from the backend.
    cpal 0.18 has an AAudio backend for Android (verified in its sources); the OS voices are `tts`'s
    Android backend (verified: it depends on `jni` and `ndk-context`).
  - The "side navigation" of the acceptance test is the path header's action bar (`SideNav`); on a
    narrow window the same buttons are drawn in `BottomNav` instead, so no behaviour is duplicated.
    `useNarrow` reads `window.innerWidth` (below 600) and follows `resize`.
  - The system Back button reaches the web view as a history step. `BackGuard` keeps one sentinel
    history entry on top while a lesson or a story is open, asks "Leave this lesson? Your answers so
    far are saved." on the step, and puts the sentinel back; **Leave** saves exactly as Quit does.
    It is in the lesson and the story, not in role-play, whose own **Leave for now** saves a
    summary.
  - `content://` files: `ContentMedia` (parley-audio) wraps `FileMedia`, copies through a
    `ContentCopier` into `cache/import-N.<ext>`, decodes, and deletes the copy on every path out
    (a drop guard), for `open` and for `clip`. Tests use a fake copier.
  - The Gradle project is not committed: CI generates it (`tauri android init --ci`) and
    `scripts/android/patch-manifest.py` adds INTERNET, RECORD_AUDIO, a non-required microphone
    feature and `allowBackup="false"`. Minimum SDK 26 (Android 8.0) is set in `tauri.conf.json`
    (`bundle.android.minSdkVersion`): Tauri 2 needs 24, but cpal's only Android backend is AAudio,
    whose `libaaudio.so` first ships in API 26, so a build for 24 cannot link the microphone.
  - `parley_app` is a `staticlib`, `cdylib` and `rlib`, and `run` is the mobile entry point.

## Acceptance tests

Code tests in `crates/parley-core/tests/m13_android.rs` (platform passed as a parameter, so they run
on the desktop CI runners); UI tests in `app/src/layout/*.test.tsx`; the build in the CI `android`
job; a manual checklist on an emulator or device.

1. The CI `android` job builds a debug APK.
2. `credential_location(Android, D)` → `D/publik/apps/parley.json`; desktop → `credential_path()`.
3. Setting an own key with `Platform::Android` writes `secrets/own-key.json` with mode 0600, and
   `settings.json` contains no key.
4. With the device-name opt-in off, the provisioning body has no `device_name`; with it on, exactly
   "Android phone".
5. `default_settings(Android).answer_input` = `word_bank`; desktop = `typing`.
6. `whisper_models()` on Android → empty with "Local speech recognition is not available on Android,
   so speaking checks use your AI provider."
7. A denied microphone permission (fake) → the microphone message and **Can't speak now**.
8. At a mocked width of 390 px the bottom navigation renders and the side navigation does not; at
   1024 px the reverse.
9. A back event during a lesson shows "Leave this lesson? Your answers so far are saved." with
   **Leave** and **Stay**.
10. A `content://` media import (fake file system) leaves no copy in `cache/` after decoding.
11. Manual (emulator): onboarding, a word-bank lesson, an Android voice, the permission prompt on the
    first speaking exercise, a conversation turn, a photo from the picker.

## Status

In progress (2026-12-15). Done and tested on this machine: `Platform::Android` and its messages,
the word bank default, no local Whisper and its notice, the app-private credential and own-key
files, the device label, the `content://` copy-and-delete, the narrow layout with the bottom
navigation, the back-button question, the mobile capability, the manifest patch script and the CI
`android` job (acceptance tests 2 to 10).

Left, and why:

- Acceptance 1 and 11 (the debug APK builds in CI; the manual emulator run). This machine has the
  Android SDK platform 35 and build tools, and JDK 17, but no NDK, no emulator and no Tauri CLI, and
  `tauri android init` needs the NDK, so no Android build or run was possible here. The CI job is
  written but has not been seen to pass; its first run may need small fixes (NDK path variable,
  Gradle).
- The runtime `RECORD_AUDIO` request on the first speaking exercise. The permission is declared and
  a refusal reaches the learner as the message above, but the Kotlin side that shows Android's
  prompt before the first take (a small Tauri plugin, or a `MainActivity` hook) needs the generated
  project to write and test.
- The `ContentCopier` that reads a `content://` address through the activity's content resolver
  (the Rust side and its tests are done; the Android implementation needs JNI and a device).
- TLS on Android: reqwest verifies certificates with `rustls-platform-verifier`, which on Android
  needs its Kotlin component added to Gradle and one `init` call at start-up (its README), or a
  switch of root store. To be decided and tested with the first emulator run.
- Opening publik's sign-in page in a second window (`gate.rs`) is a desktop feature; Android
  allows one web view, so the sign-in gate's page needs an in-window version on Android. The gate
  is skippable, so Android still starts.
