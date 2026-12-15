//! Acceptance tests of module 21 that need the desktop crate (docs/modules/21-publik-sign-in.md,
//! Scope 1 and 3, Interfaces; ADR-0018): the launch the window gets offers the gate at every launch
//! and clears it only for an install signed in with publik, read from the credential file on this
//! computer; what signing in changes once publik says the install is claimed chooses no AI provider
//! and gives a status without the key; and the two flows behind the commands, Sign in with publik
//! and Get a plan, show publik's page inside the app (a stand-in for the child window here) and
//! never open the browser unless publik gives no inside page.
//!
//! The commands themselves need a Tauri runtime, so these tests call the functions the commands
//! marshal into, over an `AppState` built from a temporary folder, `FailingNet` and a publik folder
//! of the test's own. A fake server stands where publik API would be, so a request would be seen,
//! and none is expected: both read only what is on this computer.

#[path = "../../../crates/parley-publik/tests/fake.rs"]
mod fake;

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use fake::{Fake, Reply};
use parley_app::commands::ai::{answer_signed_in, get_plan_flow, sign_in_flow};
use parley_app::commands::app::launch;
use parley_app::state::AppState;
use parley_core::api::{Launch, VERSION};
use parley_core::app::{Config, Env, Parley};
use parley_core::env::{Clock, FailingNet, SplitMix64};
use parley_core::error::{AppError, ErrorCode};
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
fn scope1_a_recorded_answer_is_no_way_past_the_gate() {
    // ADR-0018: the record of an earlier sign-in, or of the old Use Parley without signing in,
    // lets an install that is not signed in nowhere; only the credential does.
    let rig = Rig::new();
    assert!(
        rig.launch().0.sign_in,
        "a fresh profile is offered the screen"
    );
    ok(rig.state.with(|p| p.publik_sign_in_offered()));
    assert!(rig.sign_in_offered());
    for (claim_state, with_key, screen) in [
        ("anonymous", true, true),
        ("claimed", false, true),
        ("claimed", true, false),
    ] {
        rig.write_credential(&credential(&rig.publik.url(), claim_state, with_key));
        assert_eq!(
            rig.launch().0.sign_in,
            screen,
            "recorded, then {claim_state} (key: {with_key})"
        );
    }
    assert_eq!(rig.publik.count(), 0, "a launch sends nothing");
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
    assert!(
        rig.sign_in_offered(),
        "publik.sign_in_offered records the sign-in"
    );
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

    // Signed out later (Disconnect forgets the key): the gate comes back, whatever was recorded.
    rig.write_credential(&credential(&rig.publik.url(), "claimed", false));
    let (launch, signed_in) = rig.launch();
    assert!(!signed_in, "an install without its key is not signed in");
    assert!(
        launch.sign_in,
        "the record of a sign-in is not a way past the gate (ADR-0018)"
    );

    assert_eq!(rig.publik.count(), 0, "nothing is sent");
    assert_eq!(rig.publik.connections(), 0);
}

// ---------------------------------------------------------------------------------------------
// ADR-0018: Sign in with publik and Get a plan show publik's page inside the app.
// ---------------------------------------------------------------------------------------------

/// The pages a flow was asked to show inside the app, and the links it was asked to open in the
/// browser, with what the page "returns" (`done` or `closed`).
#[derive(Default)]
struct Pages {
    shown: RefCell<Vec<String>>,
    opened: RefCell<Vec<String>>,
}

impl Pages {
    fn show(&self, url: &str) -> &'static str {
        self.shown.borrow_mut().push(url.to_string());
        "done"
    }

    fn open(&self, url: &str) -> Result<(), AppError> {
        self.opened.borrow_mut().push(url.to_string());
        Ok(())
    }
}

fn wallet(rig: &Rig, claim_state: &str, extra: Value) -> Reply {
    let mut body = json!({"claim_state": claim_state, "balance_micros": 0});
    for (key, value) in extra.as_object().expect("an object") {
        body[key] = json!(
            value
                .as_str()
                .unwrap_or_default()
                .replace("{BASE}", &rig.publik.url())
        );
    }
    Reply::json(200, &body)
}

#[test]
fn adr18_signing_in_shows_the_page_inside_the_app_then_reads_the_wallet_again_and_never_opens_the_browser()
 {
    let rig = Rig::new();
    rig.write_credential(&credential(&rig.publik.url(), "anonymous", true));
    // The press reads the wallet (with the page to show), the page closes, the wallet is read
    // again and now says claimed.
    rig.publik.on(
        "GET",
        "/wallet",
        wallet(
            &rig,
            "anonymous",
            json!({"embed_url": "{BASE}/embed/claim/t1"}),
        ),
    );
    rig.publik
        .on("GET", "/wallet", wallet(&rig, "claimed", json!({})));
    let pages = Pages::default();

    let step = ok(sign_in_flow(&rig.state, &|url| pages.show(url)));

    assert_eq!(step.state, "signed_in");
    assert_eq!(
        *pages.shown.borrow(),
        vec![format!("{}/embed/claim/t1", rig.publik.url())],
        "publik's own page, shown inside the app"
    );
    assert!(
        pages.opened.borrow().is_empty(),
        "the browser is never opened"
    );
    assert_eq!(rig.publik.count_of("GET", "/wallet"), 2);
    assert!(
        rig.state.with_ai(|s| s.signed_in()),
        "the credential now says claimed"
    );
    assert_eq!(
        rig.provider(),
        "unset",
        "signing in chooses no provider (I12)"
    );
}

#[test]
fn adr18_a_window_closed_before_signing_in_is_a_waiting_step_and_the_gate_stays() {
    let rig = Rig::new();
    rig.write_credential(&credential(&rig.publik.url(), "anonymous", true));
    rig.publik.on(
        "GET",
        "/wallet",
        wallet(
            &rig,
            "anonymous",
            json!({"embed_url": "{BASE}/embed/claim/t1"}),
        ),
    );
    let pages = Pages::default();

    let step = ok(sign_in_flow(&rig.state, &|url| pages.show(url)));

    assert_eq!(step.state, "waiting");
    assert_eq!(pages.shown.borrow().len(), 1);
    assert!(!rig.state.with_ai(|s| s.signed_in()));
    assert!(
        rig.launch().0.sign_in,
        "the next launch shows the gate again"
    );
}

#[test]
fn adr18_nothing_is_shown_when_publik_is_unreachable_or_already_says_signed_in() {
    // Unreachable: no key and no credential, and nothing answers.
    let rig = Rig::new();
    let pages = Pages::default();
    let step = ok(sign_in_flow(&rig.state, &|url| pages.show(url)));
    assert_ne!(step.state, "waiting");
    assert!(pages.shown.borrow().is_empty());

    // Already claimed: signed in at once, no page.
    let rig = Rig::new();
    rig.write_credential(&credential(&rig.publik.url(), "anonymous", true));
    rig.publik
        .on("GET", "/wallet", wallet(&rig, "claimed", json!({})));
    let pages = Pages::default();
    let step = ok(sign_in_flow(&rig.state, &|url| pages.show(url)));
    assert_eq!(step.state, "signed_in");
    assert!(pages.shown.borrow().is_empty());
    assert!(pages.opened.borrow().is_empty());
}

#[test]
fn adr18_get_a_plan_shows_the_402_s_plan_page_inside_the_app_and_reads_the_wallet_after() {
    let rig = Rig::new();
    rig.write_credential(&credential(&rig.publik.url(), "claimed", true));
    rig.publik.on(
        "GET",
        "/wallet",
        Reply::json(
            200,
            &json!({"claim_state": "claimed", "balance_micros": 5_000_000}),
        ),
    );
    let plan = format!("{}/embed/plan/t1", rig.publik.url());
    let pages = Pages::default();

    let status = ok(get_plan_flow(
        &rig.state,
        Some(&plan),
        &|url| pages.show(url),
        &|url| pages.open(url),
    ));

    assert_eq!(*pages.shown.borrow(), vec![plan]);
    assert!(
        pages.opened.borrow().is_empty(),
        "the browser is not opened"
    );
    assert_eq!(
        rig.publik.count_of("GET", "/wallet"),
        1,
        "one read, after the page closed"
    );
    assert_eq!(
        status.balance_micros,
        Some(5_000_000),
        "the status has the new balance"
    );
    assert!(!serde_json::to_string(&status).expect("JSON").contains(KEY));
}

#[test]
fn adr18_get_a_plan_without_the_402_s_page_reads_the_wallet_at_the_press() {
    let rig = Rig::new();
    rig.write_credential(&credential(&rig.publik.url(), "claimed", true));
    rig.publik.on(
        "GET",
        "/wallet",
        wallet(
            &rig,
            "claimed",
            json!({"plan_embed_url": "{BASE}/embed/plan/fresh"}),
        ),
    );
    let pages = Pages::default();

    ok(get_plan_flow(
        &rig.state,
        None,
        &|url| pages.show(url),
        &|url| pages.open(url),
    ));

    assert_eq!(
        *pages.shown.borrow(),
        vec![format!("{}/embed/plan/fresh", rig.publik.url())]
    );
    assert!(pages.opened.borrow().is_empty());
}

#[test]
fn adr18_get_a_plan_opens_the_browser_only_when_publik_gives_no_inside_page() {
    let rig = Rig::new();
    rig.write_credential(&credential(&rig.publik.url(), "claimed", true));
    rig.publik.on(
        "GET",
        "/wallet",
        Reply::json(
            200,
            &json!({"claim_state": "claimed", "balance_micros": 0, "top_up_url": "https://publikhq.com/wallet/add-credit"}),
        ),
    );
    let pages = Pages::default();

    ok(get_plan_flow(
        &rig.state,
        None,
        &|url| pages.show(url),
        &|url| pages.open(url),
    ));

    assert!(pages.shown.borrow().is_empty(), "no page inside the app");
    assert_eq!(
        *pages.opened.borrow(),
        vec!["https://publikhq.com/wallet/add-credit".to_string()],
        "the top-up link, in the browser"
    );
}

#[test]
fn adr18_a_page_the_interface_names_that_is_not_publik_s_is_never_shown_or_opened() {
    let rig = Rig::new();
    rig.write_credential(&credential(&rig.publik.url(), "claimed", true));
    rig.publik.on(
        "GET",
        "/wallet",
        Reply::json(200, &json!({"claim_state": "claimed", "balance_micros": 0})),
    );
    let pages = Pages::default();

    let error = get_plan_flow(
        &rig.state,
        Some("https://elsewhere.example/embed/plan/x"),
        &|url| pages.show(url),
        &|url| pages.open(url),
    )
    .expect_err("no page of publik's and no link to open");

    assert_eq!(error.code, ErrorCode::NotFound);
    assert!(pages.shown.borrow().is_empty());
    assert!(pages.opened.borrow().is_empty());
}
