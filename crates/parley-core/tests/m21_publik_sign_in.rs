//! Acceptance tests of module 21, Sign in with publik, in the core
//! (docs/modules/21-publik-sign-in.md): the `publik` settings (test 1), the first-launch flag
//! through `app_start` and `publik_sign_in_offered` with every network call failing (test 2,
//! invariant I3), the one list of commands (test 20), the copy rule over the new strings, and the
//! documents of scope 11 whose words the spec and ADR-0016 give.
//!
//! The app runs over the Spanish course of tests/fixtures/seed-course/, a temporary data directory,
//! a clock the test sets, seeded randomness and a network that fails every call and counts how
//! often it was asked. Expected values come from the spec (Interfaces and Messages),
//! docs/adr/0016-publik-sign-in-at-first-launch.md, schemas/settings.schema.json and the settings
//! rules of module 04 ("Unknown setting {key}.", "Invalid value for {key}."). No test reaches the
//! network.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use parley_core::api::COMMANDS;
use parley_core::app::{Config, CourseFiles, Env, Parley};
use parley_core::content::Lang;
use parley_core::env::{
    Clock, FailingNet, Fs, FsError, HttpRequest, HttpResponse, Net, NetError, SplitMix64,
};
use parley_core::error::AppError;
use parley_core::exercise::{Body, Exercise};
use parley_core::grading::Answer;
use parley_core::settings::SETTINGS_SCHEMA;
use serde_json::{Value, json};

const DAY_MS: i64 = 86_400_000;
/// 2026-11-28T12:00:00Z.
const NOW: i64 = 1_795_867_200_000;

/// The three commands module 21 appends to the list, in the spec's order: the sign-in, its check,
/// and Get a plan inside the app (ADR-0018 replaced the skip).
const SIGN_IN_COMMANDS: [&str; 3] = [
    "publik_sign_in_start",
    "publik_sign_in_check",
    "publik_get_plan",
];

/// The line the spec's Messages add to the CONTRIBUTING.md publik block, before `Docs`.
const CONTRIBUTING_LINE: &str = "- Sign in with publik: the first screen at every launch until signed in, inside the app and with no way past it (ADR-0018); usage counting (`/api/v1/telemetry`) only while signed in, switchable";

/// Invariant I9 as ADR-0016 words it, and I3 and I12 as ADR-0018 words them.
const I3: &str = "**I3** Offline core: placement, template lessons, cached lessons, reviews, exact and typo grading, streaks and stats work with a network fake that fails every call, once this install has signed in with publik. The sign-in gate is the only screen that needs publik.";
const I9: &str = "**I9** AI requests go only to the chosen provider, and the local provider never contacts publikhq.com. Apart from AI requests, publikhq.com is contacted only after the learner presses **Sign in with publik**, and for usage counting while the install is signed in and counting is on.";
const I12: &str = "**I12** The AI consent screen appears at the first AI action, never at launch or in onboarding. The sign-in gate is not a consent screen: it chooses no provider and sends nothing until it is pressed.";

// ---------------------------------------------------------------------------------------------
// Helpers.
// ---------------------------------------------------------------------------------------------

/// The repository root: the first ancestor of this crate that holds the workspace Cargo.toml.
fn repo_root() -> PathBuf {
    let mut dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    loop {
        if let Ok(text) = fs::read_to_string(dir.join("Cargo.toml"))
            && text.contains("[workspace]")
        {
            return dir;
        }
        assert!(dir.pop(), "no workspace Cargo.toml above the crate");
    }
}

fn read(relative: &str) -> String {
    let path = repo_root().join(relative);
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{} could not be read: {e}", path.display()))
}

fn read_json(path: &Path) -> Value {
    let text = fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("{} could not be read: {e}", path.display()));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{} is not JSON: {e}", path.display()))
}

fn tempdir() -> tempfile::TempDir {
    tempfile::tempdir().expect("a temporary directory")
}

#[track_caller]
fn ok<T>(result: Result<T, AppError>) -> T {
    match result {
        Ok(value) => value,
        Err(e) => panic!("unexpected {}: {} ({:?})", e.code, e.message, e.action),
    }
}

#[track_caller]
fn refused<T>(result: Result<T, AppError>, code: &str, message: &str) {
    match result {
        Ok(_) => panic!("expected {code} \"{message}\", but the command succeeded"),
        Err(e) => assert_eq!((e.code.as_str(), e.message.as_str()), (code, message)),
    }
}

/// A clock the test moves.
#[derive(Clone)]
struct TestClock(Arc<AtomicI64>);

impl TestClock {
    fn new() -> TestClock {
        TestClock(Arc::new(AtomicI64::new(NOW)))
    }

    fn advance(&self, ms: i64) {
        self.0.fetch_add(ms, Ordering::SeqCst);
    }
}

impl Clock for TestClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }

    fn utc_offset_minutes(&self) -> i32 {
        0
    }
}

/// A network that fails every call, as `FailingNet` does, and counts the calls it was asked for.
#[derive(Clone, Default)]
struct CountingNet {
    calls: Arc<AtomicUsize>,
}

impl CountingNet {
    fn calls(&self) -> usize {
        self.calls.load(Ordering::SeqCst)
    }
}

impl Net for CountingNet {
    fn send(&self, req: HttpRequest) -> Result<HttpResponse, NetError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        FailingNet.send(req)
    }
}

/// The data directory through `std::fs`; relative paths are under it.
struct DirFs(PathBuf);

fn fs_error(path: &Path, e: std::io::Error) -> FsError {
    if e.kind() == std::io::ErrorKind::NotFound {
        FsError::NotFound(path.to_path_buf())
    } else {
        FsError::Io(e.to_string())
    }
}

impl DirFs {
    fn full(&self, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.0.join(path)
        }
    }
}

impl Fs for DirFs {
    fn read(&self, path: &Path) -> Result<Vec<u8>, FsError> {
        fs::read(self.full(path)).map_err(|e| fs_error(path, e))
    }

    fn write(&self, path: &Path, bytes: &[u8]) -> Result<(), FsError> {
        let full = self.full(path);
        if let Some(parent) = full.parent() {
            fs::create_dir_all(parent).map_err(|e| fs_error(path, e))?;
        }
        fs::write(full, bytes).map_err(|e| fs_error(path, e))
    }

    fn rename(&self, from: &Path, to: &Path) -> Result<(), FsError> {
        fs::rename(self.full(from), self.full(to)).map_err(|e| fs_error(from, e))
    }

    fn remove(&self, path: &Path) -> Result<(), FsError> {
        fs::remove_file(self.full(path)).map_err(|e| fs_error(path, e))
    }
}

/// The Spanish course of tests/fixtures/seed-course/.
fn seed_course() -> BTreeMap<Lang, CourseFiles> {
    let dir = repo_root()
        .join("tests")
        .join("fixtures")
        .join("seed-course")
        .join("es");
    let read_file = |name: &str| {
        let path = dir.join(name);
        fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} could not be read: {e}", path.display()))
    };
    BTreeMap::from([(
        Lang::Es,
        CourseFiles {
            syllabus_yaml: read_file("syllabus.yaml"),
            forms_tsv: read_file("forms.tsv"),
            numbers_yaml: Some(read_file("numbers.yaml")),
            stories_yaml: None,
            dialogues_yaml: None,
        },
    )])
}

/// The app over `dir`, as a launch opens it, with this network.
fn open(dir: &Path, clock: &TestClock, net: Box<dyn Net + Send + Sync>) -> Parley {
    Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: seed_course(),
            packs_lock: "schema = \"parley.packs/1\"\n".to_string(),
        },
        Env {
            clock: Box::new(clock.clone()),
            rng: Box::new(SplitMix64::new(21)),
            fs: Box::new(DirFs(dir.to_path_buf())),
            net,
        },
    )
}

/// The app with a counting network that fails every call.
fn open_counting(dir: &Path, clock: &TestClock, net: &CountingNet) -> Parley {
    open(dir, clock, Box::new(net.clone()))
}

fn settings_file(dir: &Path) -> PathBuf {
    dir.join("settings.json")
}

/// schemas/settings.schema.json, compiled here from the file.
fn settings_schema() -> jsonschema::Validator {
    let schema: Value =
        serde_json::from_str(&read("schemas/settings.schema.json")).expect("the schema is JSON");
    jsonschema::validator_for(&schema).expect("the settings schema compiles")
}

#[track_caller]
fn assert_valid(validator: &jsonschema::Validator, value: &Value) {
    let errors: Vec<String> = validator
        .iter_errors(value)
        .map(|e| e.to_string())
        .collect();
    assert!(
        errors.is_empty(),
        "{value} matches schemas/settings.schema.json: {errors:?}"
    );
}

/// A right answer to every exercise of a run.
fn answer_all(app: &mut Parley, session: &str, exercises: &[Exercise]) {
    for ex in exercises {
        let answer = match &ex.body {
            Body::PickMeaning { answer_index, .. } => Answer::Choice(*answer_index),
            Body::MatchPairs { pairs, .. } => {
                Answer::Pairs((0..pairs.len() as u32).map(|i| [i, i]).collect())
            }
            Body::FillGap { answer, .. } => Answer::Text(answer.clone()),
            Body::TranslateToTarget { target, .. } => Answer::Text(target.clone()),
            Body::TranslateToEn { accepted, .. } => Answer::Text(accepted[0].clone()),
            Body::ListenType { text, .. } => Answer::Text(text.clone()),
            Body::Speak { text, .. } => Answer::Text(text.clone()),
        };
        ok(app.exercise_submit(session, &ex.id, &answer, Some(4_000), false));
    }
}

/// The quoted names of `export const COMMANDS = [...]` in a TypeScript file.
fn ts_commands(text: &str) -> Vec<String> {
    let start = text
        .find("export const COMMANDS = [")
        .expect("commands.ts exports COMMANDS as an array");
    let rest = &text[start + "export const COMMANDS = [".len()..];
    let body = &rest[..rest.find(']').expect("the array closes")];
    let mut names = Vec::new();
    for line in body.lines() {
        // A comment line inside the array names no command.
        let code = line.split("//").next().unwrap_or("");
        let mut chars = code.chars();
        while let Some(c) = chars.next() {
            if c == '\'' || c == '"' {
                let name: String = chars.by_ref().take_while(|&d| d != c).collect();
                names.push(name);
            }
        }
    }
    names
}

/// The last path segment of every entry of `tauri::generate_handler![...]` in a Rust file.
fn registered_commands(text: &str) -> Vec<String> {
    let start = text
        .find("generate_handler![")
        .expect("lib.rs registers its commands with tauri::generate_handler!");
    let rest = &text[start + "generate_handler![".len()..];
    let body = &rest[..rest.find(']').expect("the handler list closes")];
    body.split(',')
        .map(|entry| entry.trim())
        .filter(|entry| !entry.is_empty())
        .map(|entry| {
            entry
                .rsplit("::")
                .next()
                .unwrap_or(entry)
                .trim()
                .to_string()
        })
        .collect()
}

/// The text with every run of white space made one space and Markdown code ticks removed.
fn squash(text: &str) -> String {
    text.replace('`', "")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// The text of a Markdown section: from the heading line that starts with `heading` to the next
/// heading of the same level.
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

// ---------------------------------------------------------------------------------------------
// Acceptance test 1: the publik settings.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 1: a fresh profile has `publik.sign_in_offered` false and `publik.count_use`
/// true, and serialises them under `publik`.
#[test]
fn t01_a_fresh_profile_has_sign_in_offered_false_and_count_use_true() {
    let dir = tempdir();
    let clock = TestClock::new();
    let net = CountingNet::default();
    let app = open_counting(dir.path(), &clock, &net);
    let settings = app.settings_get();
    assert!(!settings.publik.sign_in_offered);
    assert!(settings.publik.count_use);
    let value = serde_json::to_value(&settings).expect("settings serialise");
    assert_eq!(
        value["publik"],
        json!({"sign_in_offered": false, "count_use": true})
    );
    assert_eq!(
        value["schema"], SETTINGS_SCHEMA,
        "the schema stays parley.settings/1"
    );
    assert_valid(&settings_schema(), &value);
}

/// Acceptance test 1: a settings.json written before module 21, without `publik`, loads with the
/// defaults and no settings notice; the rest of the file is kept.
#[test]
fn t01_a_settings_file_without_publik_loads_with_the_defaults_and_no_notice() {
    let dir = tempdir();
    let old = json!({
        "schema": "parley.settings/1",
        "daily_goal_xp": 30,
        "ai": {"provider": "local", "share_device_name": false},
        "update_check": false,
    });
    assert_valid(&settings_schema(), &old);
    fs::write(settings_file(dir.path()), old.to_string()).expect("settings.json is written");
    let clock = TestClock::new();
    let net = CountingNet::default();
    let mut app = open_counting(dir.path(), &clock, &net);
    let launch = ok(app.app_start());
    assert_eq!(launch.notice, None, "no settings notice");
    let settings = app.settings_get();
    assert_eq!(settings.daily_goal_xp, 30, "the file was read");
    assert_eq!(settings.ai.provider, "local");
    assert!(!settings.update_check);
    assert!(!settings.publik.sign_in_offered);
    assert!(settings.publik.count_use);
    assert!(launch.sign_in, "the first-launch screen is still to come");
}

/// Acceptance test 1: both settings round-trip through `settings_set`, are saved to settings.json,
/// read back by the next launch, and the file validates against schemas/settings.schema.json.
#[test]
fn t01_both_publik_settings_round_trip_through_settings_set_and_validate() {
    let dir = tempdir();
    let clock = TestClock::new();
    let net = CountingNet::default();
    let validator = settings_schema();
    let mut app = open_counting(dir.path(), &clock, &net);

    let set = ok(app.settings_set(&json!({"publik": {"sign_in_offered": true}})));
    assert!(set.publik.sign_in_offered);
    assert!(set.publik.count_use, "a patch changes only what it names");
    let set = ok(app.settings_set(&json!({"publik": {"count_use": false}})));
    assert!(set.publik.sign_in_offered);
    assert!(!set.publik.count_use);
    assert_eq!(app.settings_get(), set);

    let file = read_json(&settings_file(dir.path()));
    assert_eq!(
        file["publik"],
        json!({"sign_in_offered": true, "count_use": false})
    );
    assert_eq!(file["schema"], SETTINGS_SCHEMA);
    assert_valid(&validator, &file);

    drop(app);
    let mut again = open_counting(dir.path(), &clock, &net);
    let launch = ok(again.app_start());
    assert_eq!(launch.notice, None);
    let read_back = again.settings_get();
    assert!(read_back.publik.sign_in_offered);
    assert!(!read_back.publik.count_use);

    let back = ok(again.settings_set(&json!({"publik": {"count_use": true}})));
    assert!(back.publik.count_use);
    let file = read_json(&settings_file(dir.path()));
    assert_eq!(
        file["publik"],
        json!({"sign_in_offered": true, "count_use": true})
    );
    assert_valid(&validator, &file);
    assert_eq!(net.calls(), 0, "settings make no network call");
}

/// Acceptance test 1 (the schema): the `publik` section holds two booleans and nothing else, and a
/// file without it is still valid.
#[test]
fn t01_the_schema_has_a_publik_section_of_two_booleans() {
    let validator = settings_schema();
    for valid in [
        json!({"schema": SETTINGS_SCHEMA}),
        json!({"schema": SETTINGS_SCHEMA, "publik": {}}),
        json!({"schema": SETTINGS_SCHEMA, "publik": {"sign_in_offered": true, "count_use": false}}),
        json!({"schema": SETTINGS_SCHEMA, "publik": {"count_use": true}}),
    ] {
        assert_valid(&validator, &valid);
    }
    for invalid in [
        json!({"schema": SETTINGS_SCHEMA, "publik": {"sign_in_offered": "yes"}}),
        json!({"schema": SETTINGS_SCHEMA, "publik": {"count_use": 1}}),
        json!({"schema": SETTINGS_SCHEMA, "publik": {"count_use": null}}),
        json!({"schema": SETTINGS_SCHEMA, "publik": {"telemetry": true}}),
        json!({"schema": SETTINGS_SCHEMA, "publik": true}),
    ] {
        assert!(
            !validator.is_valid(&invalid),
            "{invalid} must fail schemas/settings.schema.json"
        );
    }
}

/// Scope, the `publik` settings: a patch with a wrong value or an unknown key is refused with the
/// settings rules' messages, and nothing changes.
#[test]
fn t01_a_wrong_publik_patch_is_refused_and_changes_nothing() {
    let dir = tempdir();
    let clock = TestClock::new();
    let net = CountingNet::default();
    let mut app = open_counting(dir.path(), &clock, &net);
    ok(app.settings_set(&json!({"publik": {"sign_in_offered": true}})));
    let before = app.settings_get();
    let file_before = fs::read(settings_file(dir.path())).expect("settings.json exists");

    refused(
        app.settings_set(&json!({"publik": {"count_use": "no"}})),
        "invalid_input",
        "Invalid value for publik.count_use.",
    );
    refused(
        app.settings_set(&json!({"publik": {"sign_in_offered": null}})),
        "invalid_input",
        "Invalid value for publik.sign_in_offered.",
    );
    refused(
        app.settings_set(&json!({"publik": {"elsewhere": true}})),
        "invalid_input",
        "Unknown setting publik.elsewhere.",
    );
    refused(
        app.settings_set(&json!({"publik": true})),
        "invalid_input",
        "Invalid value for publik.",
    );

    assert_eq!(app.settings_get(), before);
    assert_eq!(
        fs::read(settings_file(dir.path())).expect("settings.json exists"),
        file_before,
        "a refused patch writes nothing"
    );
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 2: the first-launch flag, offline.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 2 (ADR-0018): `app_start` offers the gate at every launch, on a fresh profile
/// and once a course is started, whatever `publik_sign_in_offered` has recorded: the core has no
/// way past it, and only the desktop app clears it, for an install whose credential on this
/// computer says it is signed in (the desktop test). Delete everything resets the record. Nothing
/// here asks the network for anything.
#[test]
fn t02_the_gate_is_offered_at_every_launch_whatever_was_recorded() {
    let dir = tempdir();
    let clock = TestClock::new();
    let net = CountingNet::default();
    let mut app = open_counting(dir.path(), &clock, &net);

    let launch = ok(app.app_start());
    assert!(
        launch.sign_in,
        "a fresh profile opens on Sign in with publik"
    );
    assert!(!launch.onboarded);
    assert!(
        ok(app.app_start()).sign_in,
        "launching again without signing in offers it again"
    );

    // An install from before this module, with a course started, is offered it too.
    ok(app.course_start("es"));
    let launch = ok(app.app_start());
    assert!(launch.onboarded);
    assert!(launch.sign_in, "sign_in does not depend on onboarding");

    // The record of a sign-in (or of the old Use Parley without signing in) lets nothing past.
    ok(app.publik_sign_in_offered());
    let settings = app.settings_get();
    assert!(settings.publik.sign_in_offered);
    assert!(
        settings.publik.count_use,
        "the record leaves count_use as it was"
    );
    let file = read_json(&settings_file(dir.path()));
    assert_eq!(file["publik"]["sign_in_offered"], json!(true), "saved");
    assert!(
        ok(app.app_start()).sign_in,
        "a recorded answer is not a way past the gate"
    );

    drop(app);
    let mut again = open_counting(dir.path(), &clock, &net);
    assert!(
        ok(again.app_start()).sign_in,
        "the next launch offers it too"
    );

    ok(again.data_delete_all("delete"));
    let launch = ok(again.app_start());
    assert!(launch.sign_in);
    assert!(!launch.onboarded);
    assert!(!again.settings_get().publik.sign_in_offered);

    assert_eq!(net.calls(), 0, "offering the gate makes no network call");
}

/// Acceptance test 2 (invariant I3): once the install has signed in, onboarding, the placement
/// test, a template lesson and a review all work with every network call failing.
#[test]
fn t02_after_signing_in_the_offline_core_works() {
    let dir = tempdir();
    let clock = TestClock::new();
    let mut app = open(dir.path(), &clock, Box::new(FailingNet));

    // The desktop app clears the gate for a signed-in install; the core offers it, and onboarding
    // comes next.
    assert!(ok(app.app_start()).sign_in);
    ok(app.publik_sign_in_offered());
    let launch = ok(app.app_start());
    assert!(!launch.onboarded, "onboarding comes next");

    // Onboarding: the course and the daily goal.
    ok(app.course_start("es"));
    ok(app.settings_set(&json!({"daily_goal_xp": 10})));

    // The placement test, answered "I don't know" every time.
    let first = ok(app.placement_start("es"));
    let session = first.session_id.clone();
    let mut asked = 1;
    let result = loop {
        let step = ok(app.placement_answer(&session, &Answer::Text(String::new())));
        match (step.next, step.result) {
            (Some(next), None) => {
                assert_eq!(next.session_id, session);
                asked += 1;
                assert!(asked <= 40, "the placement test ends");
            }
            (None, Some(result)) => break result,
            _ => panic!("a placement step carries exactly one of next and result"),
        }
    };
    let launch = ok(app.app_start());
    assert!(launch.onboarded);

    // A template lesson.
    let lesson = ok(app.lesson_start(&result.start_skill_id, "learn"));
    assert!(!lesson.exercises.is_empty(), "the lesson has exercises");
    answer_all(&mut app, &lesson.session_id, &lesson.exercises);
    let summary = ok(app.lesson_finish(&lesson.session_id));
    assert_eq!(summary.total as usize, lesson.exercises.len());

    // A review three days on, when the lesson's cards are due.
    clock.advance(3 * DAY_MS);
    let review = ok(app.review_start("es", 20));
    assert!(!review.exercises.is_empty(), "cards are due for review");
    answer_all(&mut app, &review.session_id, &review.exercises);
    ok(app.lesson_finish(&review.session_id));

    ok(app.path_get("es"));
    ok(app.stats_get("es"));
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 20: one list of commands, and the copy rule.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 20: `COMMANDS` holds the three sign-in commands as names 54 to 56, appended
/// after module 10's in the spec's order (later modules append after them),
/// `app/src/api/commands.ts` lists the same names in order, and the desktop registers every one.
#[test]
fn t20_commands_has_56_names_in_the_core_the_ui_and_the_desktop() {
    assert!(COMMANDS.len() >= 56, "{COMMANDS:?}");
    assert_eq!(
        &COMMANDS[53..56],
        SIGN_IN_COMMANDS.as_slice(),
        "appended after module 10's, in the spec's order"
    );
    let ts = read("app/src/api/commands.ts");
    assert_eq!(
        ts_commands(&ts),
        COMMANDS,
        "commands.ts lists the same names in order"
    );
    let registered = registered_commands(&read("app/src-tauri/src/lib.rs"));
    for name in COMMANDS {
        assert!(
            registered.iter().any(|r| r == name),
            "{name} is registered in app/src-tauri/src/lib.rs: {registered:?}"
        );
    }
}

/// Acceptance test 20: the copy rule (talk in dollars) holds over the strings and the documents
/// this module changes.
#[test]
fn t20_the_copy_rule_holds_over_the_new_strings_and_documents() {
    // Built from parts, so this file does not quote the phrases it looks for.
    let banned: Vec<String> = [
        concat!("publik", " credits"),
        concat!("in", " credits"),
        concat!("Gemini", " credit"),
        concat!("ChatGPT", " credit"),
        concat!("OpenAI", " API"),
    ]
    .iter()
    .map(|phrase| phrase.to_lowercase())
    .collect();
    let files = [
        "app/src/strings/en.json",
        "README.md",
        "SECURITY.md",
        "CONTRIBUTING.md",
        "docs/ARCHITECTURE.md",
        "docs/PUBLIK-INTEGRATION.md",
        "docs/PRODUCT.md",
        "docs/HANDBOOK.md",
        "docs/modules/06-publik-and-providers.md",
        "docs/modules/21-publik-sign-in.md",
        "docs/adr/0016-publik-sign-in-at-first-launch.md",
        "docs/adr/0018-publik-gate-current-rules.md",
    ];
    let mut found = Vec::new();
    for file in files {
        let text = read(file).to_lowercase();
        for phrase in &banned {
            if text.contains(phrase.as_str()) {
                found.push(format!("{file}: \"{phrase}\""));
            }
        }
    }
    assert!(
        found.is_empty(),
        "talk in dollars (docs/PUBLIK-CONTRACT.md §9): {found:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// Scope 11: the documents whose words the spec and ADR-0016 give.
// ---------------------------------------------------------------------------------------------

/// Scope 11 and Messages: the CONTRIBUTING.md publik block gains the sign-in line, before `Docs`.
#[test]
fn scope11_contributing_has_the_sign_in_line_before_docs() {
    let text = read("CONTRIBUTING.md");
    let block = section(&text, "## publik API");
    let lines: Vec<&str> = block.lines().map(str::trim_end).collect();
    let line = lines
        .iter()
        .position(|l| *l == CONTRIBUTING_LINE)
        .unwrap_or_else(|| panic!("the publik block has the line: {CONTRIBUTING_LINE}"));
    let docs = lines
        .iter()
        .position(|l| l.starts_with("- Docs:"))
        .expect("the publik block keeps its Docs line");
    assert!(line < docs, "the sign-in line comes before Docs");
}

/// Scope 11: docs/ARCHITECTURE.md §7 words I9 as ADR-0016 does, and I3 and I12 as ADR-0018 does.
#[test]
fn scope11_architecture_words_i3_i9_and_i12_as_the_adrs_do() {
    let adr_0016 = squash(&read("docs/adr/0016-publik-sign-in-at-first-launch.md"));
    let adr_0018 = squash(&read("docs/adr/0018-publik-gate-current-rules.md"));
    let invariants = squash(&section(&read("docs/ARCHITECTURE.md"), "## 7."));
    for (adr, name, wording) in [
        (&adr_0018, "ADR-0018", I3),
        (&adr_0016, "ADR-0016", I9),
        (&adr_0018, "ADR-0018", I12),
    ] {
        let wording = squash(wording);
        assert!(adr.contains(&wording), "{name} words it: {wording}");
        assert!(
            invariants.contains(&wording),
            "docs/ARCHITECTURE.md §7 words it as {name}: {wording}"
        );
    }
}
