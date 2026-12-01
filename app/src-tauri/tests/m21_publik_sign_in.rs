//! Acceptance tests of module 21 that need the desktop crate (docs/modules/21-publik-sign-in.md,
//! Scope 1 and 3, Interfaces): the launch the window gets clears the first-launch screen for an
//! install signed in with publik, read from the credential file on this computer; and what signing
//! in changes once publik says the install is claimed answers the screen for good, chooses no AI
//! provider, and gives a status without the key.
//!
//! The commands themselves need a Tauri runtime, so these tests call the two functions the commands
//! marshal into, over an `AppState` built from a temporary folder, `FailingNet` and a publik folder
//! of the test's own. A fake server stands where publik API would be, so a request would be seen,
//! and none is expected: both read only what is on this computer.

#[path = "../../../crates/parley-publik/tests/fake.rs"]
mod fake;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use fake::Fake;
use parley_app::commands::ai::answer_signed_in;
use parley_app::commands::app::launch;
use parley_app::state::AppState;
use parley_core::api::{Launch, VERSION};
use parley_core::app::{Config, Env, Parley};
use parley_core::env::{Clock, FailingNet, SplitMix64};
use parley_core::error::AppError;
use parley_publik::keychain::MemoryKeychain;
use parley_publik::publik::PublikEnv;
use parley_publik::service::{AiService, AiServiceConfig};
use serde_json::{Value, json};

const KEY: &str = "pk_live_desktop";
const TOKEN: &str = "pat_parley_test";
const INSTALL_ID: &str = "5f0c8a52-6e0b-4c55-9a3e-2a3f1d9b7c11";

/// 2026-11-26 12:00 UTC: any fixed time will do, the launch reads no date-dependent state here.
struct FixedClock;

impl Clock for FixedClock {
    fn now_ms(&self) -> i64 {
        1_795_694_400_000
    }

    fn utc_offset_minutes(&self) -> i32 {
        0
    }
}

/// The desktop app's state over a temporary folder: the bundled course, `FailingNet`, and an AI
/// service whose publik base URL is the fake's. The state is the first field, so it is dropped
/// before the folder is removed.
struct Rig {
    state: AppState,
    credential_path: PathBuf,
    publik: Fake,
    _dir: tempfile::TempDir,
}

impl Rig {
    fn new() -> Rig {
        let dir = tempfile::tempdir().expect("a temporary directory");
        let data_dir = dir.path().join("data");
        fs::create_dir_all(&data_dir).expect("the data folder");
        let publik = Fake::start();
        let publik_dir = dir.path().join("publik");
        let credential_path = publik_dir.join("apps").join("parley.json");
        let parley = Parley::new(
            Config {
                data_dir: data_dir.clone(),
                courses: parley_app::bundled::courses(),
                packs_lock: parley_app::bundled::PACKS_LOCK.to_string(),
            },
            Env {
                clock: Box::new(FixedClock),
                rng: Box::new(SplitMix64::new(21)),
                fs: Box::new(parley_app::env::DirFs::new(data_dir.clone())),
                net: Box::new(FailingNet),
            },
        );
        let ai = AiService::new(AiServiceConfig {
            data_dir,
            publik: PublikEnv {
                base_url: Some(publik.url()),
                app_token: Some(TOKEN.to_string()),
                credential_path: credential_path.clone(),
                publik_dir,
                ..PublikEnv::default()
            },
            keychain: Box::new(MemoryKeychain::default()),
            rng: Box::new(SplitMix64::new(21)),
            backoff: [Duration::ZERO; 2],
            app_version: VERSION.to_string(),
        });
        Rig {
            state: AppState::from_parts(parley, ai),
            credential_path,
            publik,
            _dir: dir,
        }
    }

    /// Writes the credential file as provisioning leaves it, with this claim state.
    fn write_credential(&self, credential: &Value) {
        let parent = self.credential_path.parent().expect("apps/ has a parent");
        fs::create_dir_all(parent).expect("the publik apps folder");
        fs::write(&self.credential_path, credential.to_string()).expect("the credential file");
    }

    fn launch(&self) -> (Launch, bool) {
        ok(launch(&self.state))
    }

    fn sign_in_offered(&self) -> bool {
        self.state.with(|p| p.settings_get().publik.sign_in_offered)
    }

    fn provider(&self) -> String {
        self.state.with(|p| p.settings_get().ai.provider)
    }
}

/// A credential file with the contract's fields (docs/PUBLIK-CONTRACT.md §5), with this claim
/// state, and with or without the install key (module 06's **Disconnect** removes it).
fn credential(base_url: &str, claim_state: &str, with_key: bool) -> Value {
    let mut credential = json!({
        "base_url": base_url,
        "install_id": INSTALL_ID,
        "claim_url": "https://publikhq.com/claim/5f0c8a52",
        "claim_state": claim_state,
    });
    if with_key {
        credential["key"] = json!(KEY);
    }
    credential
}

#[track_caller]
fn ok<T>(result: Result<T, AppError>) -> T {
    match result {
        Ok(value) => value,
        Err(e) => panic!("unexpected {}: {} ({:?})", e.code, e.message, e.action),
    }
}

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{} could not be read: {e}", path.display()));
    serde_json::from_str(&text).expect("the credential file is JSON")
}

// ---------------------------------------------------------------------------------------------
// Scope 1, Interfaces: `app_start` in the core sets `sign_in` to `!publik.sign_in_offered`; the
// desktop command clears it when `AiService::signed_in()` is true ("Signed in" means the credential
// file holds a key and says `claimed`, Design notes). It makes no network call.
// ---------------------------------------------------------------------------------------------

#[test]
fn scope1_a_signed_in_install_gets_no_first_launch_screen_and_nothing_is_sent() {
    /// A credential file on this computer (none, or its claim state and whether it holds the
    /// key), and what the launch then gives.
    struct Case {
        name: &'static str,
        file: Option<(&'static str, bool)>,
        screen: bool,
        signed_in: bool,
    }
    let cases = [
        Case {
            name: "no credential file",
            file: None,
            screen: true,
            signed_in: false,
        },
        Case {
            name: "anonymous, with its key",
            file: Some(("anonymous", true)),
            screen: true,
            signed_in: false,
        },
        Case {
            name: "claimed, with its key",
            file: Some(("claimed", true)),
            screen: false,
            signed_in: true,
        },
        Case {
            name: "claimed, its key forgotten by Disconnect",
            file: Some(("claimed", false)),
            screen: true,
            signed_in: false,
        },
    ];
    for Case {
        name,
        file,
        screen,
        signed_in,
    } in cases
    {
        let rig = Rig::new();
        if let Some((claim_state, with_key)) = file {
            rig.write_credential(&credential(&rig.publik.url(), claim_state, with_key));
        }
        let (launch, found_signed_in) = rig.launch();
        assert_eq!(launch.sign_in, screen, "{name}: Launch.sign_in");
        assert_eq!(found_signed_in, signed_in, "{name}: signed in");
        assert!(
            !launch.onboarded,
            "{name}: a fresh profile is not onboarded"
        );
        assert!(
            !rig.sign_in_offered(),
            "{name}: launching answers nothing; the screen is answered only by a button"
        );
        assert_eq!(rig.publik.count(), 0, "{name}: no request at launch");
        assert_eq!(
            rig.publik.connections(),
            0,
            "{name}: no connection at launch"
        );
    }
}

#[test]
fn scope1_the_screen_answered_stays_answered_whatever_the_credential() {
    let rig = Rig::new();
    assert!(
        rig.launch().0.sign_in,
        "a fresh profile is offered the screen"
    );
    ok(rig.state.with(|p| p.publik_sign_in_offered()));
    for (claim_state, with_key) in [("anonymous", true), ("claimed", true), ("claimed", false)] {
        rig.write_credential(&credential(&rig.publik.url(), claim_state, with_key));
        assert!(
            !rig.launch().0.sign_in,
            "answered, then {claim_state} (key: {with_key}): no screen"
        );
    }
    assert_eq!(rig.publik.count(), 0);
}

// ---------------------------------------------------------------------------------------------
// Scope 3 and 5, Interfaces: on `signed_in` both sign-in commands mark the screen answered
// (`publik_sign_in_offered`), start usage counting and emit `ai://status`. Signing in never
// changes `ai.provider` (I12), and the status holds no key (I1, acceptance test 15).
// ---------------------------------------------------------------------------------------------

#[test]
fn scope3_signing_in_answers_the_screen_for_good_chooses_no_provider_and_emits_no_key() {
    let rig = Rig::new();
    assert_eq!(
        rig.provider(),
        "unset",
        "a fresh profile has chosen no provider"
    );
    // The credential as a successful check leaves it: claimed, with the install key.
    rig.write_credential(&credential(&rig.publik.url(), "claimed", true));

    let status = ok(answer_signed_in(&rig.state));

    assert!(status.signed_in, "the status emitted says signed in");
    assert_eq!(
        status.provider, "unset",
        "the status shows no provider chosen"
    );
    assert_eq!(rig.provider(), "unset", "ai.provider is unchanged (I12)");
    assert!(rig.sign_in_offered(), "publik.sign_in_offered becomes true");
    let emitted = serde_json::to_string(&status).expect("the status serialises");
    assert!(
        !emitted.contains(KEY),
        "the key is not in ai://status: {emitted}"
    );
    assert!(
        !emitted.contains("pk_"),
        "no pk_ key in ai://status: {emitted}"
    );
    assert_eq!(
        read_json(&rig.credential_path)["key"],
        KEY,
        "the credential file keeps the install key"
    );

    // Signed out later (Disconnect forgets the key): the answered screen does not come back.
    rig.write_credential(&credential(&rig.publik.url(), "claimed", false));
    let (launch, signed_in) = rig.launch();
    assert!(!signed_in, "an install without its key is not signed in");
    assert!(
        !launch.sign_in,
        "the first-launch screen was answered by signing in"
    );

    assert_eq!(rig.publik.count(), 0, "nothing is sent");
    assert_eq!(rig.publik.connections(), 0);
}
