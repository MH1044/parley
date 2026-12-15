//! Acceptance tests of module 21, Sign in with publik, in the publik crate
//! (docs/modules/21-publik-sign-in.md, Acceptance tests 3 to 15): signing in through `AiService`
//! (provisioning, the one wallet read and the checks), the failures the screen shows, no provider
//! chosen, usage counting with its opt-outs and its shared install ID, invariant I9 for a signed-in
//! install, the built-app self-test with its wallet read, the strings publik's scan reads in the
//! module file, and invariant I1 over everything signing in and usage counting give the interface.
//!
//! All HTTP goes to the fake server of `fake.rs` on 127.0.0.1, or to a listener here that hangs up
//! without answering; no test reaches publikhq.com. Every `PublikEnv` is built in the test, with a
//! fake's address as its base URL, a temporary credential path and publik folder, and the test app
//! token; the process environment is never read. Expected values come from the spec (Scope,
//! Interfaces, Messages), docs/adr/0016-publik-sign-in-at-first-launch.md,
//! docs/PUBLIK-CONTRACT.md and docs/PUBLIK-INTEGRATION.md; the telemetry body is the one scope 7
//! gives field by field. Each test names the acceptance test it covers.

mod fake;

use std::ffi::OsStr;
use std::fs;
use std::io::Read;
use std::net::{Shutdown, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use fake::{Fake, Reply, closed_url, repo_root};
use parley_core::ai::{AiError, AiStatus, Cache, JudgeRequest, ProviderKind, request_judgement};
use parley_core::api::SignInStep;
use parley_core::content::{Cefr, Lang};
use parley_core::env::{Clock, SplitMix64};
use parley_core::grading::Direction;
use parley_core::settings::{AiSettings, LocalSettings, OwnKeySettings};
use parley_publik::keychain::MemoryKeychain;
use parley_publik::publik::{self, PublikEnv};
use parley_publik::service::{AiService, AiServiceConfig, PlanPage};
use serde_json::{Value, json};

const KEY: &str = "pk_live_a";
const TOKEN: &str = "pat_parley_test";
const INSTALL_ID: &str = "5f0c8a52-6e0b-4c55-9a3e-2a3f1d9b7c11";
/// The version every crate shares; the self-test is given it, and usage counting sends it.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The claim link of the 201 and of the credential file.
const CREDENTIAL_CLAIM_URL: &str = "https://publikhq.com/claim/5f0c8a52";
/// The claim link a wallet answer carries.
const WALLET_CLAIM_URL: &str = "https://publikhq.com/claim/5f0c8a52?from=wallet";
/// The page inside the app that claim links are read as: `/claim/` becomes `/embed/claim/`.
const WALLET_EMBED_URL: &str = "https://publikhq.com/embed/claim/5f0c8a52?from=wallet";
const CREDENTIAL_EMBED_URL: &str = "https://publikhq.com/embed/claim/5f0c8a52";

// The literal paths of scope 9, under a base URL that ends in /api/v1.
const INSTALLS: &str = "/api/v1/installs";
const WALLET: &str = "/api/v1/wallet";
const TELEMETRY: &str = "/api/v1/telemetry";
const LOCAL_CHAT: &str = "/v1/chat/completions";
const LOCAL_MODEL: &str = "llama3.1:8b";

// The spec's messages (Messages, the ones marked core).
const NOT_REACHABLE: &str = "publik is not reachable. Check your connection.";
const NO_TOKEN: &str = "This build has no publik API app token.";
const PUBLIK_ERROR: &str = "The model provider failed.";

fn answered(code: u16) -> String {
    format!("publik answered {code}. Try again later.")
}

// ---------------------------------------------------------------------------------------------
// Helpers.
// ---------------------------------------------------------------------------------------------

/// A clock fixed at 2026-11-28T12:00:00Z, for the AI cache.
struct FixedClock;

impl Clock for FixedClock {
    fn now_ms(&self) -> i64 {
        1_795_867_200_000
    }

    fn utc_offset_minutes(&self) -> i32 {
        0
    }
}

fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir().expect("a temporary directory")
}

fn read_text(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_else(|e| panic!("{} could not be read: {e}", path.display()))
}

fn read_json(path: &Path) -> Value {
    serde_json::from_str(&read_text(path))
        .unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

fn write_json(path: &Path, value: &Value) {
    fs::create_dir_all(path.parent().expect("a parent folder")).expect("the folder is created");
    fs::write(path, serde_json::to_string_pretty(value).expect("JSON"))
        .expect("the file is written");
}

/// A fake's base URL as publik's API base: `http://127.0.0.1:<port>/api/v1`.
fn api_base(fake: &Fake) -> String {
    format!("{}/api/v1", fake.url())
}

/// A `PublikEnv` under `dir`: the publik folder `<dir>/publik` holding `apps/parley.json`, the test
/// app token, and `base_url` as `PUBLIK_API_BASE_URL`, so provisioning, the wallet and usage
/// counting all go to a fake.
fn penv(dir: &Path, base_url: &str) -> PublikEnv {
    let publik_dir = dir.join("publik");
    PublikEnv {
        base_url: Some(base_url.to_string()),
        app_token: Some(TOKEN.to_string()),
        credential_path: publik_dir.join("apps").join("parley.json"),
        publik_dir,
        ..PublikEnv::default()
    }
}

/// A credential file as provisioning writes it (the contract's fields), with this claim state.
fn credential(base_url: &str, claim_state: &str) -> Value {
    json!({
        "key": KEY,
        "base_url": base_url,
        "install_id": INSTALL_ID,
        "claim_url": CREDENTIAL_CLAIM_URL,
        "claim_state": claim_state,
        "add_credit_url": "https://publikhq.com/wallet/add-credit",
        "cost_sentence": "A typical use costs about $0.01 on publik-balanced and $0.001 on publik-fast.",
        "balance_micros": 0,
    })
}

/// A `POST /installs` 201 for a fresh install, with or without a claim link.
fn installs_201(base_url: &str, claim_url: Option<&str>) -> Reply {
    let mut body = json!({
        "key": KEY,
        "key_id": "key_a",
        "base_url": base_url,
        "install_id": INSTALL_ID,
        "claim_state": "anonymous",
        "balance_micros": 0,
        "wallet": {
            "balance_micros": 0,
            "add_credit_url": "https://publikhq.com/wallet/add-credit",
            "top_up_url": "https://publikhq.com/claim/5f0c8a52?from=wallet",
            "claim_state": "anonymous",
        },
        "disclosure": {"version": 1, "cost": "A typical use costs about $0.01 on publik-balanced and $0.001 on publik-fast.", "data_path": "Your prompts go through publik's servers to the model."},
    });
    if let Some(url) = claim_url {
        body["claim_url"] = json!(url);
    }
    Reply::json(201, &body)
}

/// `GET /wallet` for an install not signed in yet, with the claim link the learner opens.
fn anonymous_wallet() -> Reply {
    Reply::json(
        200,
        &json!({"balance_micros": 0, "claim_state": "anonymous", "claim_url": WALLET_CLAIM_URL}),
    )
}

/// `GET /wallet` for an install not signed in yet, with no claim link.
fn anonymous_wallet_without_link() -> Reply {
    Reply::json(
        200,
        &json!({"balance_micros": 0, "claim_state": "anonymous"}),
    )
}

/// `GET /wallet` once the learner signed in in the browser.
fn claimed_wallet() -> Reply {
    Reply::json(
        200,
        &json!({"balance_micros": 50_000, "claim_state": "claimed", "add_credit_url": "https://publikhq.com/wallet/add-credit"}),
    )
}

/// An accepted usage event.
fn accepted() -> Reply {
    Reply::json(202, &json!({"ok": true}))
}

fn settings(provider: &str) -> AiSettings {
    AiSettings {
        provider: provider.to_string(),
        ..AiSettings::default()
    }
}

fn own_key_settings() -> AiSettings {
    AiSettings {
        provider: "own_key".into(),
        own_key: OwnKeySettings {
            base_url: Some("https://own.example.invalid/v1".into()),
            chat_model: Some("gpt-own-mini".into()),
            ..OwnKeySettings::default()
        },
        ..AiSettings::default()
    }
}

fn local_settings(base_url: &str) -> AiSettings {
    AiSettings {
        provider: "local".into(),
        local: LocalSettings {
            base_url: base_url.to_string(),
            chat_model: Some(LOCAL_MODEL.to_string()),
        },
        ..AiSettings::default()
    }
}

/// The AI service of one app over a temporary folder. The service is the first field, so it is
/// dropped (and its counting thread told to end) before the folder is removed.
struct Rig {
    service: AiService,
    env: PublikEnv,
    dir: tempfile::TempDir,
}

impl Rig {
    /// A service whose `PublikEnv` is `penv(dir, base_url)` changed by `tweak`.
    fn new(base_url: &str, tweak: impl FnOnce(&mut PublikEnv)) -> Rig {
        let dir = tempdir();
        let mut env = penv(dir.path(), base_url);
        tweak(&mut env);
        let service = AiService::new(AiServiceConfig {
            data_dir: dir.path().join("data"),
            publik: env.clone(),
            keychain: Box::new(MemoryKeychain::default()),
            rng: Box::new(SplitMix64::new(21)),
            backoff: [Duration::ZERO; 2],
            app_version: VERSION.to_string(),
        });
        Rig { service, env, dir }
    }

    /// A service started with a credential file of this claim state on disk.
    fn with_credential(
        base_url: &str,
        claim_state: &str,
        tweak: impl FnOnce(&mut PublikEnv),
    ) -> Rig {
        let dir = tempdir();
        let mut env = penv(dir.path(), base_url);
        tweak(&mut env);
        write_json(&env.credential_path, &credential(base_url, claim_state));
        let service = AiService::new(AiServiceConfig {
            data_dir: dir.path().join("data"),
            publik: env.clone(),
            keychain: Box::new(MemoryKeychain::default()),
            rng: Box::new(SplitMix64::new(21)),
            backoff: [Duration::ZERO; 2],
            app_version: VERSION.to_string(),
        });
        Rig { service, env, dir }
    }

    fn credential(&self) -> Value {
        read_json(&self.env.credential_path)
    }

    fn telemetry_file(&self) -> PathBuf {
        self.env.publik_dir.join("telemetry.json")
    }
}

/// Waits up to `limit` for `done`, checking every 20 ms.
#[track_caller]
fn wait_until(what: &str, limit: Duration, mut done: impl FnMut() -> bool) {
    let start = Instant::now();
    while !done() {
        assert!(start.elapsed() < limit, "waited {limit:?} for {what}");
        thread::sleep(Duration::from_millis(20));
    }
}

/// The event names of the usage events a fake received at `path`, in order.
fn events(fake: &Fake, path: &str) -> Vec<String> {
    fake.requests_to("POST", path)
        .iter()
        .map(|r| r.json()["event"].as_str().unwrap_or_default().to_string())
        .collect()
}

#[track_caller]
fn assert_step(step: &SignInStep, state: &str, message: Option<&str>) {
    assert_eq!(
        (step.state.as_str(), step.message.as_deref()),
        (state, message),
        "the sign-in step"
    );
}

/// The `os` the reference module sends.
fn expected_os() -> &'static str {
    if cfg!(target_os = "macos") {
        "macos"
    } else if cfg!(windows) {
        "windows"
    } else {
        "linux"
    }
}

/// The only `device_name` Parley sends, and only with `ai.share_device_name` on.
fn expected_device_label() -> &'static str {
    if cfg!(target_os = "android") {
        "Android phone"
    } else if cfg!(target_os = "macos") {
        "Mac"
    } else if cfg!(windows) {
        "Windows PC"
    } else {
        "Linux PC"
    }
}

/// A random UUID, version 4, RFC 4122 variant, in lower case.
fn is_uuid_v4(text: &str) -> bool {
    text.len() == 36
        && text.char_indices().all(|(i, c)| match i {
            8 | 13 | 18 | 23 => c == '-',
            14 => c == '4',
            19 => matches!(c, '8' | '9' | 'a' | 'b'),
            _ => c.is_ascii_digit() || ('a'..='f').contains(&c),
        })
}

/// The body scope 7 gives for one usage event, field by field: `v` 1, `app` "parley", the shared
/// `install_id`, the event, the version without a leading `v`, the operating system, and `arch`
/// only for x64 and arm64.
fn expected_event(install_id: &str, event: &str) -> Value {
    let mut body = json!({
        "v": 1,
        "app": "parley",
        "install_id": install_id,
        "event": event,
        "app_version": VERSION.trim_start_matches('v'),
        "os": expected_os(),
    });
    match std::env::consts::ARCH {
        "x86_64" => body["arch"] = json!("x64"),
        "aarch64" => body["arch"] = json!("arm64"),
        _ => {}
    }
    body
}

/// A listener on 127.0.0.1 that accepts each connection, reads the request and closes it without
/// answering: publik not answering. Each listener serves its own path prefix and records only the
/// request lines under it, so a stray connection meant for another test is never counted.
struct HangUp {
    base: String,
    prefix: String,
    seen: Arc<Mutex<Vec<String>>>,
}

impl HangUp {
    fn start() -> HangUp {
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let prefix = format!("/silent-{}", NEXT.fetch_add(1, Ordering::SeqCst));
        let listener = TcpListener::bind("127.0.0.1:0").expect("a free port on 127.0.0.1");
        let addr = listener.local_addr().expect("the listener's address");
        let seen = Arc::new(Mutex::new(Vec::new()));
        let recorded = Arc::clone(&seen);
        let own = prefix.clone();
        thread::spawn(move || {
            for stream in listener.incoming() {
                let Ok(mut stream) = stream else { continue };
                let _ = stream.set_read_timeout(Some(Duration::from_millis(500)));
                let mut head = Vec::new();
                let mut buf = [0u8; 4096];
                while !head.windows(4).any(|w| w == b"\r\n\r\n") && head.len() < 65_536 {
                    match stream.read(&mut buf) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => head.extend_from_slice(&buf[..n]),
                    }
                }
                let text = String::from_utf8_lossy(&head);
                let line = text.lines().next().unwrap_or_default().to_string();
                let mut parts = line.split(' ');
                let _method = parts.next();
                if parts.next().is_some_and(|path| path.starts_with(&own)) {
                    recorded
                        .lock()
                        .unwrap_or_else(|poisoned| poisoned.into_inner())
                        .push(line);
                }
                let _ = stream.shutdown(Shutdown::Both);
            }
        });
        HangUp {
            base: format!("http://{addr}{prefix}/api/v1"),
            prefix,
            seen,
        }
    }

    /// The base URL to give as `PUBLIK_API_BASE_URL`.
    fn api_base(&self) -> String {
        self.base.clone()
    }

    /// The request lines received, such as `GET /silent-3/api/v1/wallet HTTP/1.1`.
    fn requests(&self) -> Vec<String> {
        self.seen
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clone()
    }

    fn count_of(&self, method: &str, path: &str) -> usize {
        let start = format!("{method} {}{path} ", self.prefix);
        self.requests()
            .iter()
            .filter(|line| line.starts_with(&start))
            .count()
    }
}

/// The text with every comment blanked out; string and character literals are kept as written.
fn without_comments(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let len = chars.len();
    let ident = |c: char| c.is_alphanumeric() || c == '_';
    let mut out = String::with_capacity(source.len());
    let mut i = 0;
    while i < len {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        // A line comment, to the end of the line.
        if c == '/' && next == Some('/') {
            while i < len && chars[i] != '\n' {
                i += 1;
            }
            continue;
        }
        // A block comment; they nest.
        if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < len {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
            out.push(' ');
            continue;
        }
        // A raw string: r"…", r#"…"#, br"…".
        let before = if i > 0 { Some(chars[i - 1]) } else { None };
        let raw_start = c == 'r'
            && (before.is_none_or(|b| !ident(b))
                || (before == Some('b') && (i < 2 || !ident(chars[i - 2]))));
        if raw_start {
            let mut j = i + 1;
            let mut hashes = 0;
            while chars.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if chars.get(j) == Some(&'"') {
                j += 1;
                while j < len {
                    if chars[j] == '"' && (1..=hashes).all(|k| chars.get(j + k) == Some(&'#')) {
                        j += 1 + hashes;
                        break;
                    }
                    j += 1;
                }
                let end = j.min(len);
                out.extend(&chars[i..end]);
                i = end;
                continue;
            }
        }
        // A string, with its escapes.
        if c == '"' {
            out.push(c);
            i += 1;
            while i < len {
                let d = chars[i];
                out.push(d);
                i += 1;
                if d == '\\' {
                    if i < len {
                        out.push(chars[i]);
                        i += 1;
                    }
                } else if d == '"' {
                    break;
                }
            }
            continue;
        }
        // A character literal ('"', '\'', '\u{…}'); otherwise a lifetime.
        if c == '\'' {
            if next == Some('\\') {
                out.push(c);
                i += 1;
                out.push(chars[i]);
                i += 1;
                if i < len {
                    out.push(chars[i]);
                    i += 1;
                }
                while i < len && chars[i] != '\'' {
                    out.push(chars[i]);
                    i += 1;
                }
                if i < len {
                    out.push(chars[i]);
                    i += 1;
                }
                continue;
            }
            if chars.get(i + 2) == Some(&'\'') {
                out.extend(&chars[i..i + 3]);
                i += 3;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// Whether `text` holds `n` as a number of its own (not part of a longer number).
fn has_number(text: &str, n: u32) -> bool {
    let digits = n.to_string();
    text.match_indices(&digits).any(|(at, _)| {
        let before = text[..at].chars().next_back();
        let after = text[at + digits.len()..].chars().next();
        !before.is_some_and(|c| c.is_ascii_digit()) && !after.is_some_and(|c| c.is_ascii_digit())
    })
}

/// The adaptation numbers marked in a source file: every number of `ADAPTATION n` and of lists
/// such as `ADAPTATION 6, 10`.
fn adaptation_numbers(source: &str) -> Vec<u32> {
    let mut numbers = Vec::new();
    for (at, word) in source.match_indices("ADAPTATION") {
        let rest = &source[at + word.len()..];
        let list: String = rest
            .chars()
            .take_while(|c| c.is_ascii_digit() || *c == ',' || *c == ' ')
            .collect();
        numbers.extend(
            list.split(|c: char| !c.is_ascii_digit())
                .filter(|part| !part.is_empty())
                .filter_map(|part| part.parse::<u32>().ok()),
        );
    }
    numbers.sort_unstable();
    numbers.dedup();
    numbers
}

/// The text of a Markdown section, from the heading line that starts with `heading` to the next
/// heading of the same level or higher.
fn section(text: &str, heading: &str) -> String {
    let level = heading.chars().take_while(|&c| c == '#').count();
    let mut lines = text.lines();
    let mut out = Vec::new();
    for line in lines.by_ref() {
        if line.starts_with(heading) {
            break;
        }
    }
    for line in lines {
        let hashes = line.chars().take_while(|&c| c == '#').count();
        if hashes > 0 && hashes <= level && line.chars().nth(hashes) == Some(' ') {
            break;
        }
        out.push(line);
    }
    out.join("\n")
}

/// A P3 request whose verdict the local model fake gives.
fn judge_request() -> JudgeRequest {
    JudgeRequest {
        lang: Lang::Es,
        direction: Direction::ToTarget,
        cefr: Cefr::A1,
        source: "A coffee, please.".into(),
        accepted: vec!["Un café, por favor.".into()],
        answer: "Una café, por favor".into(),
        item_id: String::new(),
        own_prompt: false,
    }
}

/// A valid P3 answer for `judge_request` (J1 to J4 hold: a short English explanation, a corrected
/// answer of fewer than four words).
const VERDICT: &str = r#"{"verdict": "almost", "corrected": "Un café", "explanation": "Café is masculine, so it takes un.", "error_tags": ["gender"]}"#;

macro_rules! json_of {
    ($value:expr) => {
        serde_json::to_string(&$value).expect("serialises")
    };
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 3 (and 14): Sign in with publik with no credential.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 3: with no credential and an anonymous wallet, `sign_in_start` sends exactly one
/// `POST /api/v1/installs` (no `device_name` with `share_device_name` off) and one
/// `GET /api/v1/wallet` with the new key in `Authorization`, writes the credential file, and gives
/// `waiting` with the page to show inside the app (the wallet's claim link read as
/// `/embed/claim/`, ADR-0018). Acceptance test 14: the installs URL the fake sees is
/// built from the literal path `/api/v1/installs`.
#[test]
fn t03_sign_in_start_provisions_once_reads_the_wallet_once_and_gives_the_page_inside_the_app() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on("GET", WALLET, anonymous_wallet());
    let mut rig = Rig::new(&base, |_| {});
    assert!(!rig.env.credential_path.exists(), "no credential yet");
    let ai = AiSettings::default();
    assert!(!ai.share_device_name, "share_device_name is off by default");

    let (step, url) = rig.service.sign_in_start(&ai);
    assert_eq!(step.state, "waiting");
    assert_eq!(
        url.as_deref(),
        Some(WALLET_EMBED_URL),
        "the wallet's claim_url, read as the page inside the app"
    );

    let seen = fake.requests();
    assert_eq!(
        seen.len(),
        2,
        "one provisioning and one wallet read: {seen:?}"
    );
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path.as_str()),
        ("POST", INSTALLS),
        "the installs URL is the base and the literal path /api/v1/installs"
    );
    let body = seen[0].json();
    assert!(body.get("device_name").is_none(), "no device_name: {body}");
    assert_eq!(body["app_slug"], "parley");
    assert_eq!(body["app_token"], TOKEN);
    assert_eq!(body["disclosure_version"], 1);
    assert_eq!(
        seen[0].header("authorization"),
        None,
        "provisioning carries no key"
    );
    assert_eq!(
        (seen[1].method.as_str(), seen[1].path.as_str()),
        ("GET", WALLET)
    );
    assert_eq!(
        seen[1].header("authorization"),
        Some(format!("Bearer {KEY}").as_str()),
        "the new key, in the Authorization header only"
    );
    assert!(!seen[1].path.contains(KEY));

    let written = rig.credential();
    assert_eq!(written["key"], KEY, "the credential file is written");
    assert_eq!(written["install_id"], INSTALL_ID);
    assert!(!rig.service.signed_in(), "not signed in while waiting");
}

/// Acceptance test 3: with `share_device_name` on, provisioning sends the generic label only.
#[test]
fn t03_share_device_name_sends_the_generic_label_only() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on("GET", WALLET, anonymous_wallet());
    let mut rig = Rig::new(&base, |_| {});
    let ai = AiSettings {
        share_device_name: true,
        ..AiSettings::default()
    };
    let (step, _) = rig.service.sign_in_start(&ai);
    assert_eq!(step.state, "waiting");
    let installs = fake.requests_to("POST", INSTALLS);
    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].json()["device_name"], expected_device_label());
}

/// Acceptance test 3 (ADR-0018): the page inside the app is the wallet's `embed_url`, else the
/// credential's, else the claim link read as `/embed/claim/`; with none of them the step fails
/// (the browser is never the fall-back).
#[test]
fn t03_the_page_inside_the_app_comes_from_the_wallet_then_the_credential_then_the_claim_link() {
    // The wallet's embed_url wins over its claim_url.
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on(
        "GET",
        WALLET,
        Reply::json(
            200,
            &json!({"claim_state": "anonymous", "claim_url": WALLET_CLAIM_URL,
                "embed_url": "https://publikhq.com/embed/claim/from-wallet"}),
        ),
    );
    let mut rig = Rig::new(&base, |_| {});
    let (step, url) = rig.service.sign_in_start(&AiSettings::default());
    assert_eq!(step.state, "waiting");
    assert_eq!(
        url.as_deref(),
        Some("https://publikhq.com/embed/claim/from-wallet")
    );

    // No link in the wallet: the credential's claim link, read as the page inside the app.
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on("GET", WALLET, anonymous_wallet_without_link());
    let mut rig = Rig::new(&base, |_| {});
    let (step, url) = rig.service.sign_in_start(&AiSettings::default());
    assert_eq!(step.state, "waiting");
    assert_eq!(url.as_deref(), Some(CREDENTIAL_EMBED_URL));
    assert_eq!(rig.credential()["claim_url"], CREDENTIAL_CLAIM_URL);

    // No page anywhere: a failed step with no URL, and one wallet read, nothing opened.
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("POST", INSTALLS, installs_201(&base, None));
    fake.on("GET", WALLET, anonymous_wallet_without_link());
    let mut rig = Rig::new(&base, |_| {});
    let (step, url) = rig.service.sign_in_start(&AiSettings::default());
    assert_step(
        &step,
        "failed",
        Some("publik did not give a sign-in page. Try again later."),
    );
    assert_eq!(url, None);
}

/// Scope 3: a credential file without a key (Disconnect forgot it) is provisioned again, under the
/// install ID it keeps (module 06, adaptation 9), then the wallet is read with the new key.
#[test]
fn t03_a_credential_without_a_key_is_provisioned_again_under_its_install_id() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on("GET", WALLET, anonymous_wallet());
    let mut rig = Rig::new(&base, |_| {});
    let mut forgotten = credential(&base, "anonymous");
    forgotten.as_object_mut().expect("an object").remove("key");
    write_json(&rig.env.credential_path, &forgotten);

    let (step, url) = rig.service.sign_in_start(&AiSettings::default());
    assert_eq!(step.state, "waiting");
    assert_eq!(url.as_deref(), Some(WALLET_EMBED_URL));
    let installs = fake.requests_to("POST", INSTALLS);
    assert_eq!(installs.len(), 1);
    assert_eq!(installs[0].json()["install_id"], INSTALL_ID);
    assert_eq!(fake.count_of("GET", WALLET), 1);
    assert_eq!(rig.credential()["key"], KEY);
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 4: an install already signed in.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 4: with a credential whose wallet answers `claimed`, `sign_in_start` sends no
/// `POST /installs`, gives `signed_in` and no URL, marks the credential `claimed`, and
/// `signed_in()` is true afterwards.
#[test]
fn t04_a_claimed_wallet_signs_in_without_provisioning() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on("GET", WALLET, claimed_wallet());
    let mut rig = Rig::with_credential(&base, "anonymous", |_| {});
    assert!(!rig.service.signed_in(), "anonymous on disk: not signed in");

    let (step, url) = rig.service.sign_in_start(&AiSettings::default());
    assert_step(&step, "signed_in", None);
    assert_eq!(url, None, "nothing to open");
    assert_eq!(fake.count_of("POST", INSTALLS), 0, "no provisioning");
    let wallet = fake.requests_to("GET", WALLET);
    assert_eq!(wallet.len(), 1, "one wallet read");
    assert_eq!(
        wallet[0].header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
    assert_eq!(fake.count(), 1);
    assert_eq!(rig.credential()["claim_state"], "claimed");
    assert_eq!(rig.credential()["key"], KEY, "the key is kept");
    assert!(rig.service.signed_in());
}

/// Interfaces, `AiStatus.signed_in` and `AiService::signed_in`: the credential file's
/// `claim_state` is `claimed`, read locally, whatever `ai.provider` is; reading it sends nothing.
#[test]
fn t04_signed_in_is_read_locally_whatever_the_provider() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("GET", WALLET, claimed_wallet());
    let local = format!("{}/v1", Fake::start().url());
    for provider in [
        settings("unset"),
        settings("publik"),
        own_key_settings(),
        local_settings(&local),
    ] {
        let mut claimed = Rig::with_credential(&base, "claimed", |_| {});
        assert!(claimed.service.signed_in(), "{}", provider.provider);
        assert!(
            claimed.service.status(&provider, false).signed_in,
            "{}",
            provider.provider
        );
        let mut anonymous = Rig::with_credential(&base, "anonymous", |_| {});
        assert!(!anonymous.service.signed_in(), "{}", provider.provider);
        assert!(!anonymous.service.status(&provider, false).signed_in);
        let mut none = Rig::new(&base, |_| {});
        assert!(!none.service.signed_in());
        assert!(!none.service.status(&provider, false).signed_in);
    }
    assert_eq!(
        fake.count(),
        0,
        "signed_in is read from the file, not from publik"
    );
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 5: one check.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 5: `sign_in_check` while anonymous gives `waiting` with exactly one request,
/// `GET /api/v1/wallet`; once the wallet says `claimed` it gives `signed_in` and the credential's
/// `claim_state` is `claimed`.
#[test]
fn t05_a_check_is_one_wallet_read_waiting_then_signed_in() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on("GET", WALLET, anonymous_wallet());
    fake.on("GET", WALLET, claimed_wallet());
    let mut rig = Rig::with_credential(&base, "anonymous", |_| {});

    let step = rig.service.sign_in_check();
    assert_eq!(step.state, "waiting");
    let seen = fake.requests();
    assert_eq!(seen.len(), 1, "exactly one request: {seen:?}");
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path.as_str()),
        ("GET", WALLET)
    );
    assert_eq!(
        seen[0].header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
    assert_eq!(rig.credential()["claim_state"], "anonymous");
    assert!(!rig.service.signed_in());

    let step = rig.service.sign_in_check();
    assert_step(&step, "signed_in", None);
    assert_eq!(fake.count(), 2);
    assert_eq!(fake.count_of("POST", INSTALLS), 0);
    assert_eq!(rig.credential()["claim_state"], "claimed");
    assert_eq!(rig.credential()["key"], KEY);
    assert!(rig.service.signed_in());
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 6: failures on the screen.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 6 (invariant I4): with publik unreachable (a closed port), `sign_in_start` and
/// `sign_in_check` give `unreachable` with "publik is not reachable. Check your connection."; a
/// server that hangs up without answering gets one attempt from each, nothing retried.
#[test]
fn t06_unreachable_start_and_check_say_so_after_one_attempt_each() {
    // A closed port: provisioning, a wallet read at start, and a check.
    let closed = format!("{}/api/v1", closed_url());
    let mut fresh = Rig::new(&closed, |_| {});
    let (step, url) = fresh.service.sign_in_start(&AiSettings::default());
    assert_step(&step, "unreachable", Some(NOT_REACHABLE));
    assert_eq!(url, None);
    assert!(!fresh.env.credential_path.exists(), "nothing written");
    let mut known = Rig::with_credential(&closed, "anonymous", |_| {});
    let (step, url) = known.service.sign_in_start(&AiSettings::default());
    assert_step(&step, "unreachable", Some(NOT_REACHABLE));
    assert_eq!(url, None);
    assert_step(
        &known.service.sign_in_check(),
        "unreachable",
        Some(NOT_REACHABLE),
    );

    // One attempt each, counted at a server that never answers.
    let silent = HangUp::start();
    let base = silent.api_base();
    let mut fresh = Rig::new(&base, |_| {});
    let (step, _) = fresh.service.sign_in_start(&AiSettings::default());
    assert_step(&step, "unreachable", Some(NOT_REACHABLE));
    thread::sleep(Duration::from_millis(300));
    assert_eq!(
        silent.count_of("POST", "/api/v1/installs"),
        1,
        "{:?}",
        silent.requests()
    );
    assert_eq!(
        silent.requests().len(),
        1,
        "no wallet read after a failed provisioning"
    );

    let silent = HangUp::start();
    let base = silent.api_base();
    let mut known = Rig::with_credential(&base, "anonymous", |_| {});
    let (step, _) = known.service.sign_in_start(&AiSettings::default());
    assert_step(&step, "unreachable", Some(NOT_REACHABLE));
    thread::sleep(Duration::from_millis(300));
    assert_eq!(
        silent.count_of("GET", "/api/v1/wallet"),
        1,
        "{:?}",
        silent.requests()
    );
    assert_eq!(silent.requests().len(), 1);
    assert_step(
        &known.service.sign_in_check(),
        "unreachable",
        Some(NOT_REACHABLE),
    );
    thread::sleep(Duration::from_millis(300));
    assert_eq!(
        silent.count_of("GET", "/api/v1/wallet"),
        2,
        "one more attempt for the check"
    );
    assert_eq!(silent.requests().len(), 2);
    assert!(!known.service.signed_in());
}

/// Acceptance test 6: an error answer shows publik's `error.message`, or "publik answered 500. Try
/// again later." when it has none, from provisioning, from the wallet read at start and from a
/// check; each makes one request.
#[test]
fn t06_an_error_answer_shows_publik_s_message_or_its_code() {
    let with_message = || {
        Reply::json(
            500,
            &json!({"error": {"type": "server_error", "message": PUBLIK_ERROR}}),
        )
    };
    let without_message = || Reply::json(500, &json!({"error": {"type": "server_error"}}));
    let cases: [(Reply, String); 3] = [
        (with_message(), PUBLIK_ERROR.to_string()),
        (without_message(), answered(500)),
        (Reply::status(500), answered(500)),
    ];
    for (reply, message) in cases {
        // Provisioning answers with an error.
        let fake = Fake::start();
        let base = api_base(&fake);
        fake.on("POST", INSTALLS, reply.clone());
        fake.on("GET", WALLET, anonymous_wallet());
        let mut rig = Rig::new(&base, |_| {});
        let (step, url) = rig.service.sign_in_start(&AiSettings::default());
        assert_step(&step, "failed", Some(&message));
        assert_eq!(url, None);
        assert_eq!(fake.count_of("POST", INSTALLS), 1, "one attempt");
        assert_eq!(fake.count_of("GET", WALLET), 0);

        // The wallet read at start answers with an error.
        let fake = Fake::start();
        let base = api_base(&fake);
        fake.on("GET", WALLET, reply.clone());
        let mut rig = Rig::with_credential(&base, "anonymous", |_| {});
        let (step, url) = rig.service.sign_in_start(&AiSettings::default());
        assert_step(&step, "failed", Some(&message));
        assert_eq!(url, None);
        assert_eq!(fake.count(), 1, "one attempt");

        // A check answers with an error.
        let fake = Fake::start();
        let base = api_base(&fake);
        fake.on("GET", WALLET, reply);
        let mut rig = Rig::with_credential(&base, "anonymous", |_| {});
        assert_step(&rig.service.sign_in_check(), "failed", Some(&message));
        assert_eq!(fake.count(), 1, "one attempt");
        assert_eq!(rig.credential()["claim_state"], "anonymous");
    }
}

/// Acceptance test 6: a build without a `pat_` app token gives `failed` with "This build has no
/// publik API app token." and sends nothing.
#[test]
fn t06_a_build_without_an_app_token_sends_nothing() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on("GET", WALLET, anonymous_wallet());
    for token in ["none", "parley", "pat"] {
        let mut rig = Rig::new(&base, |env| env.app_token = Some(token.to_string()));
        let (step, url) = rig.service.sign_in_start(&AiSettings::default());
        assert_step(&step, "failed", Some(NO_TOKEN));
        assert_eq!(url, None);
        assert!(!rig.env.credential_path.exists());
    }
    assert_eq!(fake.count(), 0, "no request");
    assert_eq!(fake.connections(), 0);
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 7: signing in chooses no provider.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 7 (invariant I12): signing in, at start or through a check, leaves `ai.provider`
/// as it was (`unset`, `own_key`, `local`) and `needs_consent` unchanged; with `unset` the first AI
/// action still needs consent.
#[test]
fn t07_signing_in_chooses_no_provider_and_leaves_needs_consent_as_it_was() {
    let local = format!("{}/v1", Fake::start().url());
    for ai in [
        settings("unset"),
        own_key_settings(),
        local_settings(&local),
    ] {
        let fake = Fake::start();
        let base = api_base(&fake);
        fake.on(
            "POST",
            INSTALLS,
            installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
        );
        fake.on("GET", WALLET, anonymous_wallet());
        fake.on("GET", WALLET, claimed_wallet());
        let mut rig = Rig::new(&base, |_| {});
        let before_ai = ai.clone();
        let before = rig.service.status(&ai, false);

        let (step, _) = rig.service.sign_in_start(&ai);
        assert_eq!(step.state, "waiting", "{}", ai.provider);
        assert_step(&rig.service.sign_in_check(), "signed_in", None);

        assert_eq!(ai, before_ai, "the AI settings are unchanged");
        let after = rig.service.status(&ai, false);
        assert_eq!(
            after.provider, before.provider,
            "ai.provider stays {}",
            ai.provider
        );
        assert_eq!(after.provider, ai.provider);
        assert_eq!(
            after.needs_consent, before.needs_consent,
            "needs_consent unchanged with {}",
            ai.provider
        );
        assert!(after.signed_in);
        if ai.provider == "unset" {
            assert!(
                after.needs_consent,
                "consent still comes at the first AI action"
            );
            assert!(
                matches!(rig.service.client(&ai), Err(AiError::NeedsConsent)),
                "no client before consent"
            );
        }
        assert_eq!(fake.count_of("POST", INSTALLS), 1);
    }
}

/// Acceptance test 7 (scope 5): after signing in with `unset`, accepting the consent dialog uses
/// the credential signing in made: no second `POST /installs`, the same key, and publik API chosen.
#[test]
fn t07_after_signing_in_consent_accept_provisions_nothing_more() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on("GET", WALLET, anonymous_wallet());
    fake.on("GET", WALLET, claimed_wallet());
    let mut rig = Rig::new(&base, |_| {});
    let mut ai = settings("unset");
    let (step, _) = rig.service.sign_in_start(&ai);
    assert_eq!(step.state, "waiting");
    assert_step(&rig.service.sign_in_check(), "signed_in", None);
    assert_eq!(fake.count_of("POST", INSTALLS), 1);

    let status = rig
        .service
        .consent_accept(&mut ai)
        .expect("consent uses the existing credential");
    assert_eq!(
        fake.count_of("POST", INSTALLS),
        1,
        "nothing is provisioned again"
    );
    assert_eq!(ai.provider, "publik");
    assert_eq!(status.provider, "publik");
    assert!(!status.needs_consent);
    assert!(status.signed_in);
    assert_eq!(rig.credential()["key"], KEY, "the same key");
    let client = rig
        .service
        .client(&ai)
        .expect("a publik client after consent");
    assert_eq!(client.kind(), ProviderKind::Publik);
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 8: usage counting.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 8: with a claimed credential, `count_use` true and a 1-second interval, the fake
/// receives `app_opened` and then `active_session` at `POST /api/v1/telemetry`, each body exactly
/// the scope 7 fields with one UUID v4 `install_id`, and the install key in `Authorization`.
#[test]
fn t08_a_signed_in_install_counts_app_opened_then_active_session_with_the_scope_7_body() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("POST", TELEMETRY, accepted());
    let rig = Rig::with_credential(&base, "claimed", |env| {
        env.telemetry_interval_seconds = Some("1".into());
    });
    rig.service.start_usage_counting(Arc::new(|| true));
    wait_until("two usage events", Duration::from_secs(15), || {
        fake.count_of("POST", TELEMETRY) >= 2
    });

    let sent = fake.requests_to("POST", TELEMETRY);
    let first = sent[0].json();
    let second = sent[1].json();
    let id = first["install_id"].as_str().unwrap_or_default().to_string();
    assert!(is_uuid_v4(&id), "a UUID v4 install_id: {id}");
    assert_eq!(
        first,
        expected_event(&id, "app_opened"),
        "exactly the scope 7 fields"
    );
    assert_eq!(
        second,
        expected_event(&id, "active_session"),
        "the same install_id"
    );
    for request in &sent {
        assert_eq!(
            request.header("authorization"),
            Some(format!("Bearer {KEY}").as_str())
        );
        let body = request.json();
        assert!(body.get("device_name").is_none());
        assert!(
            !request.text().contains(KEY),
            "the key rides only in the header"
        );
        assert!(!request.path.contains(KEY));
    }
    assert_eq!(
        fake.count(),
        fake.count_of("POST", TELEMETRY),
        "usage counting makes no other request"
    );
}

/// Acceptance test 8: with `telemetry_url` set, the event goes there instead.
#[test]
fn t08_telemetry_url_sends_there_instead() {
    let publik_fake = Fake::start();
    let base = api_base(&publik_fake);
    publik_fake.on("POST", TELEMETRY, accepted());
    let elsewhere = Fake::start();
    elsewhere.on("POST", "/collect/usage", accepted());
    let rig = Rig::with_credential(&base, "claimed", |env| {
        env.telemetry_url = Some(format!("{}/collect/usage", elsewhere.url()));
    });
    assert_eq!(
        publik::send_event_in(&rig.env, "app_opened", true),
        Some(202)
    );
    assert_eq!(publik_fake.count(), 0, "nothing to publik's URL");
    let sent = elsewhere.requests_to("POST", "/collect/usage");
    assert_eq!(sent.len(), 1);
    let body = sent[0].json();
    let id = body["install_id"].as_str().unwrap_or_default().to_string();
    assert_eq!(body, expected_event(&id, "app_opened"));
    assert_eq!(
        sent[0].header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
}

/// Acceptance test 8: a second `start_usage_counting` sends no second `app_opened`.
#[test]
fn t08_a_second_start_sends_no_second_app_opened() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("POST", TELEMETRY, accepted());
    let rig = Rig::with_credential(&base, "claimed", |env| {
        env.telemetry_interval_seconds = Some("1".into());
    });
    rig.service.start_usage_counting(Arc::new(|| true));
    rig.service.start_usage_counting(Arc::new(|| true));
    wait_until("three usage events", Duration::from_secs(15), || {
        fake.count_of("POST", TELEMETRY) >= 3
    });
    rig.service.start_usage_counting(Arc::new(|| true));
    thread::sleep(Duration::from_millis(500));
    let names = events(&fake, TELEMETRY);
    assert_eq!(
        names.iter().filter(|n| *n == "app_opened").count(),
        1,
        "one app_opened: {names:?}"
    );
    assert_eq!(names[0], "app_opened");
    assert!(
        names[1..].iter().all(|n| n == "active_session"),
        "{names:?}"
    );
}

/// Interfaces, `PUBLIK_TELEMETRY_INTERVAL_SECONDS`: a value outside 1 to 86,400 is 1,800 seconds,
/// so after `app_opened` nothing more comes within a few seconds.
#[test]
fn t08_an_interval_outside_1_to_86400_seconds_is_30_minutes() {
    for value in ["0", "86401", "soon"] {
        let fake = Fake::start();
        let base = api_base(&fake);
        fake.on("POST", TELEMETRY, accepted());
        let rig = Rig::with_credential(&base, "claimed", |env| {
            env.telemetry_interval_seconds = Some(value.into());
        });
        rig.service.start_usage_counting(Arc::new(|| true));
        wait_until("app_opened", Duration::from_secs(10), || {
            fake.count_of("POST", TELEMETRY) >= 1
        });
        thread::sleep(Duration::from_millis(2_500));
        assert_eq!(
            events(&fake, TELEMETRY),
            ["app_opened"],
            "interval {value:?}"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 9: the shared install ID.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 9: an existing `telemetry.json` with a valid UUID v4 is used as it is and never
/// rewritten.
#[test]
fn t09_an_existing_valid_shared_id_is_used_and_never_rewritten() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("POST", TELEMETRY, accepted());
    let rig = Rig::with_credential(&base, "claimed", |_| {});
    let shared = "0f8fad5b-d9cb-469f-a165-70867728950e";
    assert!(is_uuid_v4(shared));
    let file = rig.telemetry_file();
    let text = format!("{{\"install_id\":\"{shared}\",\"created_at\":\"2026-11-01T00:00:00Z\"}}\n");
    fs::write(&file, &text).expect("telemetry.json is written");

    assert_eq!(
        publik::send_event_in(&rig.env, "app_opened", true),
        Some(202)
    );
    assert_eq!(
        publik::send_event_in(&rig.env, "active_session", true),
        Some(202)
    );
    let sent = fake.requests_to("POST", TELEMETRY);
    assert_eq!(sent.len(), 2);
    for request in &sent {
        assert_eq!(
            request.json()["install_id"],
            shared,
            "the shared ID as it is"
        );
    }
    assert_eq!(read_text(&file), text, "never rewritten");
}

/// Acceptance test 9: an invalid ID in `telemetry.json` is not used, and another app's file is
/// never written over.
#[test]
fn t09_an_invalid_shared_id_is_not_used_and_not_overwritten() {
    for text in [
        "{\"install_id\":\"abc\"}",
        // A version 1 UUID.
        "{\"install_id\":\"c232ab00-9414-11ec-b3c8-9f6bdeced846\"}",
        "{\"install_id\":12}",
        "not JSON",
    ] {
        let fake = Fake::start();
        let base = api_base(&fake);
        fake.on("POST", TELEMETRY, accepted());
        let rig = Rig::with_credential(&base, "claimed", |_| {});
        let file = rig.telemetry_file();
        fs::write(&file, text).expect("telemetry.json is written");
        assert_eq!(
            publik::send_event_in(&rig.env, "app_opened", true),
            Some(202)
        );
        let sent = fake.requests_to("POST", TELEMETRY);
        assert_eq!(sent.len(), 1);
        let id = sent[0].json()["install_id"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        assert!(is_uuid_v4(&id), "a fresh UUID v4 instead of {text}: {id}");
        assert!(!text.contains(&id));
        assert_eq!(
            read_text(&file),
            text,
            "never written over another app's file"
        );
    }
}

/// Acceptance test 9: with no `telemetry.json`, one is created holding the ID sent, and the next
/// event sends the same ID.
#[test]
fn t09_with_no_shared_file_one_is_created_holding_the_id_sent() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("POST", TELEMETRY, accepted());
    let rig = Rig::with_credential(&base, "claimed", |_| {});
    let file = rig.telemetry_file();
    assert!(!file.exists());
    assert_eq!(
        publik::send_event_in(&rig.env, "app_opened", true),
        Some(202)
    );
    let sent = fake.requests_to("POST", TELEMETRY);
    let id = sent[0].json()["install_id"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(is_uuid_v4(&id), "{id}");
    let saved = read_json(&file);
    assert_eq!(
        saved["install_id"],
        id.as_str(),
        "the file holds the ID sent"
    );
    let before = read_text(&file);
    assert_eq!(
        publik::send_event_in(&rig.env, "active_session", true),
        Some(202)
    );
    assert_eq!(
        fake.requests_to("POST", TELEMETRY)[1].json()["install_id"],
        id.as_str()
    );
    assert_eq!(read_text(&file), before);
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 10: counting off.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 10: no telemetry request and no `telemetry.json` when the credential is
/// anonymous or missing, `count_use` is false, `DO_NOT_TRACK` is `1` or `true`, `PUBLIK_TELEMETRY`
/// is `0`, `false` or `off`, or `consent.json` has `"usage": false`.
#[test]
fn t10_counting_is_off_without_sign_in_switch_or_with_an_opt_out() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("POST", TELEMETRY, accepted());

    let mut cases: Vec<(String, Rig, bool)> = Vec::new();
    cases.push((
        "anonymous".into(),
        Rig::with_credential(&base, "anonymous", |_| {}),
        true,
    ));
    cases.push(("no credential".into(), Rig::new(&base, |_| {}), true));
    cases.push((
        "count_use false".into(),
        Rig::with_credential(&base, "claimed", |_| {}),
        false,
    ));
    for value in ["1", "true"] {
        cases.push((
            format!("DO_NOT_TRACK={value}"),
            Rig::with_credential(&base, "claimed", |env| {
                env.do_not_track = Some(value.into())
            }),
            true,
        ));
    }
    for value in ["0", "false", "off"] {
        cases.push((
            format!("PUBLIK_TELEMETRY={value}"),
            Rig::with_credential(&base, "claimed", |env| env.telemetry = Some(value.into())),
            true,
        ));
    }
    let consent = Rig::with_credential(&base, "claimed", |_| {});
    write_json(
        &consent.env.publik_dir.join("consent.json"),
        &json!({"usage": false}),
    );
    cases.push(("consent.json usage false".into(), consent, true));

    for (name, rig, count_use) in &cases {
        assert!(publik::usage_off_in(&rig.env, *count_use), "off: {name}");
        assert_eq!(
            publik::send_event_in(&rig.env, "app_opened", *count_use),
            None,
            "{name}"
        );
        assert!(!rig.telemetry_file().exists(), "no telemetry.json: {name}");
    }
    // Started as the app starts it, `app_opened` comes first: nothing is sent either.
    for (_, rig, count_use) in &cases {
        let on = *count_use;
        rig.service.start_usage_counting(Arc::new(move || on));
    }
    thread::sleep(Duration::from_millis(1_500));
    assert_eq!(fake.count(), 0, "no telemetry request");
    for (name, rig, _) in &cases {
        assert!(!rig.telemetry_file().exists(), "no telemetry.json: {name}");
    }
}

/// Acceptance test 10: counting does run with `DO_NOT_TRACK` empty, `0` or `false`, and with
/// `consent.json` saying `"usage": true`.
#[test]
fn t10_do_not_track_empty_0_or_false_still_counts() {
    for value in ["", "0", "false"] {
        let fake = Fake::start();
        let base = api_base(&fake);
        fake.on("POST", TELEMETRY, accepted());
        let rig = Rig::with_credential(&base, "claimed", |env| {
            env.do_not_track = Some(value.into())
        });
        assert!(
            !publik::usage_off_in(&rig.env, true),
            "DO_NOT_TRACK={value:?}"
        );
        assert_eq!(
            publik::send_event_in(&rig.env, "app_opened", true),
            Some(202)
        );
        assert_eq!(
            fake.count_of("POST", TELEMETRY),
            1,
            "DO_NOT_TRACK={value:?}"
        );
        assert!(rig.telemetry_file().exists());
    }
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("POST", TELEMETRY, accepted());
    let rig = Rig::with_credential(&base, "claimed", |_| {});
    write_json(
        &rig.env.publik_dir.join("consent.json"),
        &json!({"usage": true}),
    );
    assert!(!publik::usage_off_in(&rig.env, true));
    assert_eq!(
        publik::send_event_in(&rig.env, "app_opened", true),
        Some(202)
    );
}

/// Acceptance test 10: `count_use` turning false between two events stops the second: the switch
/// is read before each event.
#[test]
fn t10_the_switch_turning_off_between_two_events_stops_the_second() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("POST", TELEMETRY, accepted());
    let rig = Rig::with_credential(&base, "claimed", |env| {
        env.telemetry_interval_seconds = Some("1".into());
    });
    // On for the first read, off from the second.
    let reads = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&reads);
    rig.service.start_usage_counting(Arc::new(move || {
        counted.fetch_add(1, Ordering::SeqCst) == 0
    }));
    wait_until(
        "the switch read before three events",
        Duration::from_secs(15),
        || reads.load(Ordering::SeqCst) >= 3,
    );
    thread::sleep(Duration::from_millis(300));
    assert_eq!(
        events(&fake, TELEMETRY),
        ["app_opened"],
        "the switch stops the next event"
    );

    // A switch the learner turns off while Parley runs.
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("POST", TELEMETRY, accepted());
    let rig = Rig::with_credential(&base, "claimed", |env| {
        env.telemetry_interval_seconds = Some("1".into());
    });
    let on = Arc::new(AtomicBool::new(true));
    let switch = Arc::clone(&on);
    rig.service
        .start_usage_counting(Arc::new(move || switch.load(Ordering::SeqCst)));
    wait_until("app_opened", Duration::from_secs(10), || {
        fake.count_of("POST", TELEMETRY) >= 1
    });
    on.store(false, Ordering::SeqCst);
    let at_off = fake.count_of("POST", TELEMETRY);
    thread::sleep(Duration::from_millis(2_000));
    // An event whose switch was read just before it went off may still arrive; no other.
    let settled = fake.count_of("POST", TELEMETRY);
    assert!(
        settled <= at_off + 1,
        "at most an event already on its way: {:?}",
        events(&fake, TELEMETRY)
    );
    thread::sleep(Duration::from_millis(2_000));
    assert_eq!(
        fake.count_of("POST", TELEMETRY),
        settled,
        "nothing more while it is off"
    );
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 11: a failing telemetry server.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 11 (invariant I4): a telemetry server that answers 500 gets one request per
/// event; nothing is retried.
#[test]
fn t11_a_failing_telemetry_server_gets_one_request_per_event() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        TELEMETRY,
        Reply::json(500, &json!({"error": {"message": "down"}})),
    );
    let rig = Rig::with_credential(&base, "claimed", |_| {});
    assert_eq!(
        publik::send_event_in(&rig.env, "app_opened", true),
        Some(500)
    );
    assert_eq!(fake.count_of("POST", TELEMETRY), 1);
    assert_eq!(
        publik::send_event_in(&rig.env, "active_session", true),
        Some(500)
    );
    thread::sleep(Duration::from_millis(300));
    assert_eq!(fake.count_of("POST", TELEMETRY), 2, "one request per event");

    // On the counting thread: as many requests as events, each read of the switch one event.
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("POST", TELEMETRY, Reply::status(500));
    let rig = Rig::with_credential(&base, "claimed", |env| {
        env.telemetry_interval_seconds = Some("1".into());
    });
    let reads = Arc::new(AtomicUsize::new(0));
    let counted = Arc::clone(&reads);
    rig.service.start_usage_counting(Arc::new(move || {
        counted.fetch_add(1, Ordering::SeqCst);
        true
    }));
    wait_until("three events", Duration::from_secs(15), || {
        fake.count_of("POST", TELEMETRY) >= 3
    });
    let sent = fake.count_of("POST", TELEMETRY);
    let read = reads.load(Ordering::SeqCst);
    assert!(
        sent <= read,
        "never more requests ({sent}) than events ({read})"
    );
    assert_eq!(fake.count(), sent, "no other request");
}

/// Acceptance test 11: an unreachable telemetry server (a closed port) and one that never answers
/// get one request each, and `send_event_in` returns, without panicking, within its 5-second limit.
#[test]
fn t11_an_unreachable_or_silent_telemetry_server_is_given_up_within_its_limit() {
    let fake = Fake::start();
    let base = api_base(&fake);
    let rig = Rig::with_credential(&base, "claimed", |env| {
        env.telemetry_url = Some(format!("{}/api/v1/telemetry", closed_url()));
    });
    let start = Instant::now();
    assert_eq!(publik::send_event_in(&rig.env, "app_opened", true), None);
    assert!(
        start.elapsed() < Duration::from_secs(7),
        "{:?}",
        start.elapsed()
    );
    assert_eq!(fake.count(), 0);

    let silent = Fake::start();
    silent.on("POST", "/slow", accepted().after(Duration::from_secs(9)));
    let rig = Rig::with_credential(&base, "claimed", |env| {
        env.telemetry_url = Some(format!("{}/slow", silent.url()));
    });
    let start = Instant::now();
    assert_eq!(
        publik::send_event_in(&rig.env, "app_opened", true),
        None,
        "nothing answered within the limit"
    );
    let took = start.elapsed();
    assert!(
        took < Duration::from_millis(7_500),
        "given up within its limit: {took:?}"
    );
    thread::sleep(Duration::from_millis(500));
    assert_eq!(
        silent.count_of("POST", "/slow"),
        1,
        "one request, not retried"
    );
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 12: invariant I9.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 12 (invariant I9): with `ai.provider` local and a claimed credential, a judge
/// call goes only to the localhost fake and the publik fake receives only usage counting.
#[test]
fn t12_local_with_a_claimed_credential_publik_gets_only_telemetry() {
    let publik_fake = Fake::start();
    let base = api_base(&publik_fake);
    publik_fake.on("POST", TELEMETRY, accepted());
    publik_fake.on("GET", WALLET, claimed_wallet());
    publik_fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    let local = Fake::start();
    local.on("POST", LOCAL_CHAT, Reply::chat(VERDICT));
    let ai = local_settings(&format!("{}/v1", local.url()));

    let mut rig = Rig::with_credential(&base, "claimed", |env| {
        env.telemetry_interval_seconds = Some("1".into());
    });
    // A launch of a signed-in install, then Settings > AI, then a judge call.
    rig.service.on_start(&ai);
    rig.service.start_usage_counting(Arc::new(|| true));
    rig.service.status(&ai, true);
    let client = rig.service.client(&ai).expect("the local client");
    assert_eq!(client.kind(), ProviderKind::Local);
    let cache = Cache::in_memory(Box::new(FixedClock));
    request_judgement(client.as_ref(), &cache, &judge_request()).expect("the local model judges");

    wait_until("two usage events", Duration::from_secs(15), || {
        publik_fake.count_of("POST", TELEMETRY) >= 2
    });
    for request in publik_fake.requests() {
        assert_eq!(
            (request.method.as_str(), request.route()),
            ("POST", TELEMETRY),
            "publik receives only usage counting"
        );
    }
    let chats = local.requests_to("POST", LOCAL_CHAT);
    assert_eq!(chats.len(), 1, "the judge call went to the local model");
    assert_eq!(chats[0].json()["model"], LOCAL_MODEL);
    for request in local.requests() {
        assert!(!request.everything().contains(KEY), "{}", request.path);
        assert_eq!(request.header("x-publik-idempotency-key"), None);
    }
}

/// Acceptance test 12 (invariant I9): with no credential and `ai.provider` local, a launch and a
/// judge call send nothing to the publik fake.
#[test]
fn t12_local_without_a_credential_publik_gets_nothing() {
    let publik_fake = Fake::start();
    let base = api_base(&publik_fake);
    publik_fake.on("POST", TELEMETRY, accepted());
    publik_fake.on("GET", WALLET, claimed_wallet());
    publik_fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    let local = Fake::start();
    local.on("POST", LOCAL_CHAT, Reply::chat(VERDICT));
    let ai = local_settings(&format!("{}/v1", local.url()));

    let mut rig = Rig::new(&base, |env| {
        env.telemetry_interval_seconds = Some("1".into());
    });
    rig.service.on_start(&ai);
    rig.service.start_usage_counting(Arc::new(|| true));
    let client = rig.service.client(&ai).expect("the local client");
    let cache = Cache::in_memory(Box::new(FixedClock));
    request_judgement(client.as_ref(), &cache, &judge_request()).expect("the local model judges");
    rig.service.status(&ai, true);
    thread::sleep(Duration::from_millis(2_500));

    assert_eq!(publik_fake.count(), 0, "nothing to publik");
    assert_eq!(publik_fake.connections(), 0);
    assert_eq!(local.count_of("POST", LOCAL_CHAT), 1);
    assert!(!rig.telemetry_file().exists());
    assert!(!rig.env.credential_path.exists(), "nothing provisioned");
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 13: the built-app self-test.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 13 (scope 10): the self-test provisions, then reads `GET /wallet`; a wallet
/// answer prints `publik self-test: ok parley <version> (install <8 characters>)`.
#[test]
fn t13_the_self_test_reads_the_wallet_after_provisioning() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on("GET", WALLET, anonymous_wallet());
    let dir = tempdir();
    let env = penv(dir.path(), &base);
    let line = format!("publik self-test: ok parley {VERSION} (install 5f0c8a52)");

    assert_eq!(
        parley_publik::startup_self_test_in(&env, None, VERSION),
        None
    );
    assert_eq!(fake.count(), 0, "without the variable it never runs");
    assert_eq!(publik::self_test_in(&env, VERSION), line);
    let seen = fake.requests();
    assert_eq!(seen.len(), 2, "{seen:?}");
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path.as_str()),
        ("POST", INSTALLS)
    );
    assert_eq!(
        (seen[1].method.as_str(), seen[1].path.as_str()),
        ("GET", WALLET)
    );
    assert_eq!(
        seen[1].header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );

    let again = tempdir();
    let env = penv(again.path(), &base);
    assert_eq!(
        parley_publik::startup_self_test_in(&env, Some(OsStr::new("1")), VERSION).as_deref(),
        Some(line.as_str())
    );
}

/// Acceptance test 13: `/wallet` answering 401 with `error.message` "bad key" prints
/// `publik self-test: failed: bad key`; without a message, `failed: GET /wallet answered 401`.
#[test]
fn t13_a_wallet_refusal_fails_the_self_test_with_its_message_or_code() {
    for (wallet, line) in [
        (
            Reply::json(
                401,
                &json!({"error": {"type": "invalid_api_key", "message": "bad key"}}),
            ),
            "publik self-test: failed: bad key",
        ),
        (
            Reply::json(401, &json!({"error": {"type": "invalid_api_key"}})),
            "publik self-test: failed: GET /wallet answered 401",
        ),
        (
            Reply::status(401),
            "publik self-test: failed: GET /wallet answered 401",
        ),
    ] {
        let fake = Fake::start();
        let base = api_base(&fake);
        fake.on(
            "POST",
            INSTALLS,
            installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
        );
        fake.on("GET", WALLET, wallet);
        let dir = tempdir();
        let env = penv(dir.path(), &base);
        assert_eq!(publik::self_test_in(&env, VERSION), line);
        assert_eq!(fake.count_of("POST", INSTALLS), 1);
        assert_eq!(fake.count_of("GET", WALLET), 1);
    }
}

/// Interfaces, `read_wallet_in`: the status, the wallet when publik gives one, and publik's
/// `error.message`; no answer is "publik is not reachable. Check your connection.".
#[test]
fn interfaces_read_wallet_in_gives_the_status_the_wallet_and_publik_s_message() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on("GET", WALLET, anonymous_wallet());
    fake.on(
        "GET",
        WALLET,
        Reply::json(401, &json!({"error": {"message": "bad key"}})),
    );
    let dir = tempdir();
    let env = penv(dir.path(), &base);

    let (code, wallet, _) = publik::read_wallet_in(&env, KEY).expect("publik answered");
    assert_eq!(code, 200);
    let wallet = wallet.expect("a wallet");
    assert_eq!(wallet["claim_state"], "anonymous");
    assert_eq!(wallet["claim_url"], WALLET_CLAIM_URL);
    let (code, wallet, message) = publik::read_wallet_in(&env, KEY).expect("publik answered");
    assert_eq!(
        (code, wallet, message.as_deref()),
        (401, None, Some("bad key"))
    );
    for request in fake.requests() {
        assert_eq!(
            (request.method.as_str(), request.path.as_str()),
            ("GET", WALLET)
        );
        assert_eq!(
            request.header("authorization"),
            Some(format!("Bearer {KEY}").as_str())
        );
    }

    let closed = penv(dir.path(), &format!("{}/api/v1", closed_url()));
    assert_eq!(
        publik::read_wallet_in(&closed, KEY),
        Err(NOT_REACHABLE.to_string())
    );
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 14: the strings publik's scan reads.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 14 (scope 9): outside comments, `crates/parley-publik/src/publik.rs` holds the
/// literal paths, the event names and `APP_SLUG` as publik's scan reads them, and the wallet read
/// and usage counting are in this file, in code.
#[test]
fn t14_the_module_file_holds_the_strings_publik_s_scan_reads() {
    let source = read_text(&repo_root().join("crates/parley-publik/src/publik.rs"));
    let code = without_comments(&source);
    for literal in [
        "\"/api/v1/installs\"",
        "\"/api/v1/telemetry\"",
        "\"app_opened\"",
        "pub const APP_SLUG: &str = \"parley\";",
        // Scope 9: the wallet URL and the second event, also in code.
        "\"/api/v1/wallet\"",
        "\"active_session\"",
        "fn read_wallet",
        "fn send_event",
    ] {
        assert!(
            code.contains(literal),
            "publik.rs holds {literal} outside comments"
        );
    }
    // The comment stripper keeps strings that hold `//` and drops comments.
    let sample = without_comments(
        "let u = \"https://x\"; // \"/api/v1/installs\"\nlet c = '\"'; /* \"app_opened\" */",
    );
    assert!(sample.contains("\"https://x\""));
    assert!(!sample.contains("/api/v1/installs"));
    assert!(!sample.contains("app_opened"));
    assert!(sample.contains("'\"'"));
}

/// Scope 9: each difference from the 2026-11-26 reference is marked `// ADAPTATION n` from 10 on,
/// and each of those numbers is listed in the spec's Design notes.
#[test]
fn t14_every_adaptation_from_10_is_listed_in_the_design_notes() {
    let source = read_text(&repo_root().join("crates/parley-publik/src/publik.rs"));
    let numbers: Vec<u32> = adaptation_numbers(&source)
        .into_iter()
        .filter(|n| *n >= 10)
        .collect();
    assert!(
        !numbers.is_empty(),
        "publik.rs marks its differences from the 2026-11-26 reference from ADAPTATION 10 on"
    );
    let spec = read_text(&repo_root().join("docs/modules/21-publik-sign-in.md"));
    let notes = section(&spec, "## Design notes").replace("from 10", "");
    for n in numbers {
        assert!(
            has_number(&notes, n),
            "adaptation {n} is listed in the Design notes"
        );
    }
}

// ---------------------------------------------------------------------------------------------
// ADR-0018: Get a plan inside the app (acceptance tests 21 to 23).
// ---------------------------------------------------------------------------------------------

/// A claimed install with no plan and no balance, whose wallet gives these extra fields.
fn plan_rig(extra: Value) -> (Fake, Rig) {
    let fake = Fake::start();
    let base = api_base(&fake);
    let mut wallet = json!({"claim_state": "claimed", "balance_micros": 0,
        "top_up_url": "https://publikhq.com/wallet/add-credit"});
    for (key, value) in extra.as_object().expect("an object") {
        wallet[key] = json!(
            value
                .as_str()
                .unwrap_or_default()
                .replace("{BASE}", &fake.url())
        );
    }
    fake.on("GET", WALLET, Reply::json(200, &wallet));
    let rig = Rig::with_credential(&base, "claimed", |_| {});
    (fake, rig)
}

/// Acceptance test 21: the 402's own page, when it is publik's and under `/embed/plan/` or
/// `/embed/claim/`, is the page shown inside the app, and no request is made to find it.
#[test]
fn t21_get_a_plan_shows_the_402_s_own_page_inside_the_app_with_no_request() {
    let (fake, mut rig) = plan_rig(json!({}));
    let plan = format!("{}/embed/plan/ticket-1", fake.url());
    let claim = format!("{}/embed/claim/ticket-2", fake.url());
    assert_eq!(
        rig.service.plan_page(Some(&plan)).expect("a page"),
        PlanPage::Inside(plan.clone())
    );
    assert_eq!(
        rig.service.plan_page(Some(&claim)).expect("a page"),
        PlanPage::Inside(claim.clone())
    );
    assert_eq!(fake.count(), 0, "the 402 already named the page");
    assert!(
        !rig.credential().to_string().contains("ticket-"),
        "the page's ticket is never stored: {}",
        rig.credential()
    );
}

/// Acceptance test 22: without a usable page in the 402 the page is the one of a wallet read at
/// the press (`plan_embed_url`, else `embed_url`); a page that is not publik's, or is under
/// another path, never opens; the browser gets `top_up_url` only when publik gives no inside page.
#[test]
fn t22_get_a_plan_reads_the_wallet_at_the_press_and_uses_the_browser_only_without_a_page() {
    let (fake, mut rig) = plan_rig(
        json!({"plan_embed_url": "{BASE}/embed/plan/t9", "embed_url": "{BASE}/embed/claim/t8"}),
    );
    let foreign = "https://elsewhere.example/embed/plan/x";
    let wrong_path = format!("{}/wallet", fake.url());
    for passed in [None, Some(foreign), Some(wrong_path.as_str())] {
        assert_eq!(
            rig.service.plan_page(passed).expect("a page"),
            PlanPage::Inside(format!("{}/embed/plan/t9", fake.url())),
            "passed {passed:?}"
        );
    }
    assert_eq!(fake.count_of("GET", WALLET), 3, "one fresh read per press");

    let (fake, mut rig) = plan_rig(json!({"embed_url": "{BASE}/embed/claim/t8"}));
    assert_eq!(
        rig.service.plan_page(None).expect("a page"),
        PlanPage::Inside(format!("{}/embed/claim/t8", fake.url()))
    );

    // A wallet page that is not publik's does not open; the browser gets the top-up link.
    let (_, mut rig) = plan_rig(json!({"embed_url": "https://elsewhere.example/embed/claim/x"}));
    assert_eq!(
        rig.service.plan_page(None).expect("a page"),
        PlanPage::Browser("https://publikhq.com/wallet/add-credit".to_string())
    );

    // No page and no link at all: an error, never a made-up URL.
    let fake = Fake::start();
    fake.on(
        "GET",
        WALLET,
        Reply::json(200, &json!({"claim_state": "claimed", "balance_micros": 0})),
    );
    let mut rig = Rig::with_credential(&api_base(&fake), "claimed", |_| {});
    assert!(rig.service.plan_page(None).is_err());
}

/// Acceptance test 23: after the plan page closed, one wallet read with the install key brings
/// the new balance into the status, which holds no key.
#[test]
fn t23_after_a_plan_one_wallet_read_updates_the_status() {
    let fake = Fake::start();
    fake.on(
        "GET",
        WALLET,
        Reply::json(
            200,
            &json!({"claim_state": "claimed", "balance_micros": 4_000_000}),
        ),
    );
    let mut rig = Rig::with_credential(&api_base(&fake), "claimed", |_| {});
    let status = rig.service.after_plan(&settings("publik"));
    assert_eq!(status.balance_micros, Some(4_000_000));
    assert!(status.signed_in);
    assert_eq!(fake.count_of("GET", WALLET), 1);
    let seen = fake.requests_to("GET", WALLET);
    assert_eq!(
        seen[0].header("authorization"),
        Some(format!("Bearer {KEY}").as_str())
    );
    assert!(!serde_json::to_string(&status).expect("JSON").contains(KEY));
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 15: invariant I1.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 15 (invariant I1): the sign-in steps, the URL opened, `ai_status`, the status
/// emitted as `ai://status` after signing in, `publik-status.json` and the files usage counting
/// writes hold no `pk_` key, also when publik's error message quotes it.
#[test]
fn t15_no_sign_in_result_status_or_event_holds_the_key() {
    let fake = Fake::start();
    let base = api_base(&fake);
    fake.on(
        "POST",
        INSTALLS,
        installs_201(&base, Some(CREDENTIAL_CLAIM_URL)),
    );
    fake.on("GET", WALLET, anonymous_wallet());
    fake.on("GET", WALLET, anonymous_wallet());
    fake.on(
        "GET",
        WALLET,
        Reply::json(401, &json!({"error": {"type": "key_revoked", "message": format!("The key {KEY} was revoked.")}})),
    );
    fake.on("GET", WALLET, claimed_wallet());
    fake.on("POST", TELEMETRY, accepted());

    let mut seen: Vec<String> = Vec::new();
    let mut rig = Rig::new(&base, |env| {
        env.telemetry_interval_seconds = Some("1".into())
    });
    let mut ai = settings("unset");
    seen.push(json_of!(rig.service.status(&ai, false)));
    let (step, url) = rig.service.sign_in_start(&ai);
    assert_eq!(step.state, "waiting");
    seen.push(json_of!(step));
    seen.push(format!("{step:?}"));
    seen.push(url.unwrap_or_default());
    let mut steps: Vec<SignInStep> = Vec::new();
    for _ in 0..3 {
        steps.push(rig.service.sign_in_check());
    }
    let states: Vec<&str> = steps.iter().map(|s| s.state.as_str()).collect();
    assert_eq!(states, ["waiting", "failed", "signed_in"]);
    for step in &steps {
        seen.push(json_of!(step));
        seen.push(format!("{step:?}"));
    }
    // The status the commands emit as ai://status after signing in, and ai_status.
    let emitted: AiStatus = rig.service.status(&ai, false);
    seen.push(json_of!(emitted));
    seen.push(format!("{emitted:?}"));
    seen.push(json_of!(rig.service.status(&ai, true)));
    seen.push(json_of!(rig.service.on_start(&ai)));
    match rig.service.consent_accept(&mut ai) {
        Ok(status) => seen.push(json_of!(status)),
        Err(error) => {
            seen.push(json_of!(error));
            seen.push(error.to_string());
        }
    }
    seen.push(json_of!(rig.service.status(&ai, true)));
    // Usage counting.
    rig.service.start_usage_counting(Arc::new(|| true));
    wait_until("a usage event", Duration::from_secs(15), || {
        fake.count_of("POST", TELEMETRY) >= 1
    });
    for request in fake.requests_to("POST", TELEMETRY) {
        seen.push(request.text());
    }
    seen.push(read_text(&rig.telemetry_file()));
    let status_file = rig.dir.path().join("data").join("publik-status.json");
    if status_file.exists() {
        seen.push(read_text(&status_file));
    }
    // An unreachable step.
    let mut unreachable =
        Rig::with_credential(&format!("{}/api/v1", closed_url()), "anonymous", |_| {});
    let step = unreachable.service.sign_in_check();
    seen.push(json_of!(step));
    let (step, url) = unreachable.service.sign_in_start(&AiSettings::default());
    seen.push(json_of!(step));
    seen.push(url.unwrap_or_default());
    seen.push(json_of!(
        unreachable.service.status(&AiSettings::default(), false)
    ));

    assert!(seen.len() > 20, "the scan saw {} texts", seen.len());
    for text in &seen {
        assert!(!text.contains(KEY), "the install key is in: {text}");
        assert!(!text.contains("pk_live_"), "a key is in: {text}");
    }
}

/// Acceptance test 15: signing in and usage counting write no log line: the module file and the
/// service print nothing and call no logger, so no line of theirs can carry the key.
#[test]
fn t15_sign_in_and_usage_counting_write_no_log_line() {
    let publik_rs = without_comments(&read_text(
        &repo_root().join("crates/parley-publik/src/publik.rs"),
    ));
    let service = read_text(&repo_root().join("crates/parley-publik/src/service.rs"));
    let service = without_comments(service.split("#[cfg(test)]").next().unwrap_or_default());
    let loggers = [
        "println!",
        "print!",
        "eprintln!",
        "eprint!",
        "dbg!",
        "log::",
        "tracing::",
        "info!",
        "warn!",
        "debug!",
        "trace!",
        "error!",
    ];
    for (name, code) in [("publik.rs", &publik_rs), ("service.rs", &service)] {
        for logger in loggers {
            let found = code.match_indices(logger).any(|(at, _)| {
                !code[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
            });
            assert!(!found, "{name} writes a line with {logger}");
        }
    }
}
