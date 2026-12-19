//! Acceptance tests of module 23, two-voice dialogues, in the core
//! (docs/modules/23-two-voice-dialogues.md).
//!
//! The rules DL02 to DL09 run over tests/fixtures/dialogues/valid-es.yaml, two dialogues written
//! for the Spanish course of tests/fixtures/seed-course/, and over the one-fault files beside it;
//! the shipped files of all three languages are checked against their own syllabi; the app runs
//! over the seed course with a temporary data directory, a fixed clock, seeded randomness, fake
//! voices and a network that fails every call and counts how often it was asked (invariants I3 and
//! I12). Expected values come from the spec (Scope and Interfaces).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use parley_core::api::LessonStarted;
use parley_core::app::{Config, CourseFiles, Env, Parley};
use parley_core::audio::{
    Audio, AudioError, OsVoice, OsVoices, Player, RateRange, WavDecoder, dialogue_voice,
};
use parley_core::content::{
    DialogueContext, DialogueLine, Dialogues, Forms, Lang, Spoken, Syllabus, course_report,
    load_numbers, parse_dialogues, parse_stories, parse_syllabus, validate_dialogues,
};
use parley_core::env::{
    Clock, FailingNet, Fs, FsError, HttpRequest, HttpResponse, Net, NetError, SplitMix64,
};
use parley_core::error::AppError;
use parley_core::exercise::{Body, Exercise, Origin};
use parley_core::grading::{Answer, Verdict};
use parley_core::srs::SkillState;
use serde_json::json;

/// 2026-12-19T12:00:00Z.
const NOW: i64 = 1_797_681_600_000;
const DIALOGUES: &str = "tests/fixtures/dialogues/valid-es.yaml";
/// The last skills of the seed course's two units.
const UNIT_1_LAST: &str = "es.a1.u01.s04";
const UNIT_2_LAST: &str = "es.a1.u02.s04";

// ---------------------------------------------------------------------------------------------
// Helpers.
// ---------------------------------------------------------------------------------------------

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
    fs::read_to_string(repo_root().join(relative))
        .unwrap_or_else(|e| panic!("{relative} could not be read: {e}"))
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

#[derive(Clone)]
struct TestClock(Arc<AtomicI64>);

impl Clock for TestClock {
    fn now_ms(&self) -> i64 {
        self.0.load(Ordering::SeqCst)
    }

    fn utc_offset_minutes(&self) -> i32 {
        0
    }
}

/// The data directory through `std::fs`; relative paths are under it.
struct DirFs(PathBuf);

impl DirFs {
    fn full(&self, path: &Path) -> PathBuf {
        if path.is_absolute() {
            path.to_path_buf()
        } else {
            self.0.join(path)
        }
    }
}

fn fs_error(path: &Path, e: std::io::Error) -> FsError {
    if e.kind() == std::io::ErrorKind::NotFound {
        FsError::NotFound(path.to_path_buf())
    } else {
        FsError::Io(e.to_string())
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

/// The Spanish course of tests/fixtures/seed-course/ with these dialogues.
fn seed_course(dialogues: Option<String>) -> BTreeMap<Lang, CourseFiles> {
    let dir = repo_root().join("tests/fixtures/seed-course/es");
    let read_file = |name: &str| {
        fs::read_to_string(dir.join(name)).unwrap_or_else(|e| panic!("{name} unreadable: {e}"))
    };
    BTreeMap::from([(
        Lang::Es,
        CourseFiles {
            syllabus_yaml: read_file("syllabus.yaml"),
            forms_tsv: read_file("forms.tsv"),
            numbers_yaml: Some(read_file("numbers.yaml")),
            stories_yaml: Some(read("tests/fixtures/stories/valid-es.yaml")),
            dialogues_yaml: dialogues,
        },
    )])
}

fn started_with(dir: &Path, seed: u64, net: &CountingNet, dialogues: Option<String>) -> Parley {
    let mut app = Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: seed_course(dialogues),
            packs_lock: "schema = \"parley.packs/1\"\n".to_string(),
        },
        Env {
            clock: Box::new(TestClock(Arc::new(AtomicI64::new(NOW)))),
            rng: Box::new(SplitMix64::new(seed)),
            fs: Box::new(DirFs(dir.to_path_buf())),
            net: Box::new(net.clone()),
        },
    );
    ok(app.course_start("es"));
    app
}

fn started(dir: &Path, net: &CountingNet) -> Parley {
    started_with(dir, 23, net, Some(read(DIALOGUES)))
}

/// OS voices with a fixed list that record what they are asked to say: (text, voice, rate).
struct Voices {
    list: Vec<OsVoice>,
    spoken: Arc<Mutex<Vec<(String, String, f32)>>>,
}

impl OsVoices for Voices {
    fn list(&self) -> Vec<OsVoice> {
        self.list.clone()
    }

    fn rates(&self) -> RateRange {
        RateRange {
            min: 0.5,
            normal: 1.0,
            max: 2.0,
        }
    }

    fn speak(&self, text: &str, voice: &str, rate: f32) -> Result<(), AudioError> {
        self.spoken
            .lock()
            .unwrap()
            .push((text.to_string(), voice.to_string(), rate));
        Ok(())
    }

    fn stop(&self) {}
}

struct Silent;

impl Player for Silent {
    fn play(&self, _audio: &[u8], _stretch: f32) -> Result<(), AudioError> {
        Ok(())
    }

    fn stop(&self) {}
}

fn voice(id: &str, tag: &str) -> OsVoice {
    OsVoice {
        id: id.to_string(),
        name: id.to_string(),
        lang_tag: tag.to_string(),
    }
}

/// Gives the app these OS voices; what they are asked to say is recorded.
fn with_voices(app: &mut Parley, voices: Vec<OsVoice>) -> Arc<Mutex<Vec<(String, String, f32)>>> {
    let spoken = Arc::new(Mutex::new(Vec::new()));
    app.set_audio(Audio {
        os: Arc::new(Voices {
            list: voices,
            spoken: spoken.clone(),
        }),
        player: Arc::new(Silent),
        decoder: Arc::new(WavDecoder),
        natural: parley_core::ai::bundled_voices(),
    });
    spoken
}

fn seed() -> (Syllabus, Forms, Vec<String>) {
    let syllabus = parse_syllabus(
        "syllabus.yaml",
        &read("tests/fixtures/seed-course/es/syllabus.yaml"),
    )
    .expect("the seed syllabus parses");
    let forms = Forms::load_tsv(read("tests/fixtures/seed-course/es/forms.tsv").as_bytes())
        .expect("the seed forms table loads");
    let numbers = load_numbers(&read("tests/fixtures/seed-course/es/numbers.yaml"))
        .expect("the seed number words load");
    (syllabus, forms, numbers)
}

/// The errors of DL02 to DL09 for parsed dialogues, over the seed course.
fn errors_of(dialogues: &Dialogues) -> Vec<String> {
    let (syllabus, forms, numbers) = seed();
    let ctx = DialogueContext {
        file: "dialogues.yaml",
        forms: &forms,
        numbers: &numbers,
        stories: None,
    };
    validate_dialogues(dialogues, &syllabus, &ctx).errors
}

fn fixture(name: &str) -> Dialogues {
    parse_dialogues(
        "dialogues.yaml",
        &read(&format!("tests/fixtures/dialogues/{name}.yaml")),
    )
    .unwrap_or_else(|e| panic!("{name} does not parse: {e:?}"))
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 1: validation.
// ---------------------------------------------------------------------------------------------

#[test]
fn t01_the_valid_fixture_passes() {
    assert_eq!(errors_of(&fixture("valid-es")), Vec::<String>::new());
}

/// DL01: a field the schema does not know stops the other rules, and text that is not YAML.
#[test]
fn t01_dl01_yaml_and_schema() {
    let messages: Vec<String> = parse_dialogues(
        "dialogues.yaml",
        &read("tests/fixtures/dialogues/bad-DL01.yaml"),
    )
    .unwrap_err()
    .into_iter()
    .map(|e| e.0)
    .collect();
    assert!(
        messages.contains(&"dialogues.yaml: /dialogues/0: unknown field mood".to_string()),
        "{messages:?}"
    );
    let broken = parse_dialogues("dialogues.yaml", "dialogues: [").unwrap_err();
    assert!(broken[0].0.starts_with("dialogues.yaml: "), "{broken:?}");
}

#[test]
fn t01_dl02_the_language_must_be_the_syllabus() {
    assert_eq!(
        errors_of(&fixture("bad-DL02")),
        ["dialogues.yaml: lang is \"fr\" but the syllabus is \"es\""]
    );
}

#[test]
fn t01_dl03_the_unit_must_be_there_once() {
    assert_eq!(
        errors_of(&fixture("bad-DL03")),
        [
            "dialogues.yaml: unit es.a1.u09 is not in the syllabus",
            "dialogues.yaml: unit es.a1.u02 has no dialogue",
        ]
    );
    let mut twice = fixture("valid-es");
    twice.dialogues[1].unit = "es.a1.u01".into();
    let errors = errors_of(&twice);
    assert_eq!(errors[0], "dialogues.yaml: unit es.a1.u01 is listed twice");
    assert_eq!(errors[1], "dialogues.yaml: unit es.a1.u02 has no dialogue");
}

#[test]
fn t01_dl04_every_a1_unit_has_a_dialogue() {
    assert_eq!(
        errors_of(&fixture("bad-DL04")),
        ["dialogues.yaml: unit es.a1.u02 has no dialogue"]
    );
}

#[test]
fn t01_dl05_the_partner_is_a_name_of_the_syllabus() {
    assert_eq!(
        errors_of(&fixture("bad-DL05")),
        ["dialogues.yaml: Hugo is not in the syllabus's names"]
    );
}

#[test]
fn t01_dl06_the_shape() {
    assert_eq!(
        errors_of(&fixture("bad-DL06")),
        ["es.a1.u01: line 2 needs 2 wrong lines"]
    );
    let mut dialogues = fixture("valid-es");
    dialogues.dialogues[0].lines.pop();
    assert_eq!(
        errors_of(&dialogues),
        ["es.a1.u01: 3 lines; a dialogue has 4"]
    );
    let mut dialogues = fixture("valid-es");
    dialogues.dialogues[0].lines[0].wrong = vec![Spoken {
        target: "Hola, buenos días.".into(),
        en: "Hello, good morning.".into(),
    }];
    assert_eq!(
        errors_of(&dialogues),
        ["es.a1.u01: line 1 is the partner's and has wrong lines"]
    );
    let mut dialogues = fixture("valid-es");
    dialogues.dialogues[0].lines[2].target = "Hola.".into();
    assert_eq!(
        errors_of(&dialogues),
        ["es.a1.u01: line 3 has 1 words; a line has 2 to 14"]
    );
}

#[test]
fn t01_dl07_every_word_is_taught() {
    assert_eq!(
        errors_of(&fixture("bad-DL07")),
        ["es.a1.u01: \"perro\" is not taught by this unit"]
    );
}

#[test]
fn t01_dl08_the_options_are_three_different_lines() {
    assert_eq!(
        errors_of(&fixture("bad-DL08")),
        ["es.a1.u01: line 4 has repeated options"]
    );
    let mut dialogues = fixture("valid-es");
    let earlier = dialogues.dialogues[0].lines[1].target.clone();
    dialogues.dialogues[0].lines[3].wrong[0].target = earlier;
    assert_eq!(
        errors_of(&dialogues),
        [
            "es.a1.u01: line 2 repeats another line",
            "es.a1.u01: line 4 repeats another line"
        ],
        "each of the two lines that are alike is named"
    );
}

#[test]
fn t01_dl09_the_language_of_each_text() {
    assert_eq!(
        errors_of(&fixture("bad-DL09")),
        ["es.a1.u01: the English is not in English"]
    );
    let mut dialogues = fixture("valid-es");
    dialogues.dialogues[0].setting_en = "word ".repeat(31);
    let errors = errors_of(&dialogues);
    assert!(
        errors.contains(&"es.a1.u01: setting_en has 31 words; the limit is 30".to_string()),
        "{errors:?}"
    );
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 2: the shipped files.
// ---------------------------------------------------------------------------------------------

#[test]
fn t02_the_shipped_dialogues_are_valid_and_complete() {
    for lang in ["es", "fr", "de"] {
        let dir = format!("content/{lang}");
        let syllabus = parse_syllabus("syllabus.yaml", &read(&format!("{dir}/syllabus.yaml")))
            .unwrap_or_else(|e| panic!("{lang} syllabus: {e:?}"));
        let forms = Forms::load_tsv(read(&format!("{dir}/forms.tsv")).as_bytes()).unwrap();
        let numbers = load_numbers(&read(&format!("{dir}/numbers.yaml"))).unwrap();
        let dialogues = parse_dialogues("dialogues.yaml", &read(&format!("{dir}/dialogues.yaml")))
            .unwrap_or_else(|e| panic!("{lang} dialogues: {e:?}"));
        let ctx = DialogueContext {
            file: "dialogues.yaml",
            forms: &forms,
            numbers: &numbers,
            stories: None,
        };
        let report = validate_dialogues(&dialogues, &syllabus, &ctx);
        assert_eq!(report.errors, Vec::<String>::new(), "{lang}");

        let a1: Vec<&str> = syllabus
            .units
            .iter()
            .filter(|unit| unit.cefr == parley_core::content::Cefr::A1)
            .map(|unit| unit.id.as_str())
            .collect();
        assert_eq!(a1.len(), 8, "{lang}");
        for unit in a1 {
            let dialogue = dialogues
                .dialogues
                .iter()
                .find(|d| d.unit == unit)
                .unwrap_or_else(|| panic!("{unit} has no dialogue"));
            assert_eq!(dialogue.lines.len(), 4, "{unit}");
            assert_eq!(dialogue.lines[1].wrong.len(), 2, "{unit}");
            assert_eq!(dialogue.lines[3].wrong.len(), 2, "{unit}");
            assert!(dialogue.lines[0].wrong.is_empty() && dialogue.lines[2].wrong.is_empty());
            assert_eq!(
                dialogue.status,
                parley_core::content::ReviewStatus::Unreviewed,
                "{unit}: no native speaker has reviewed it yet"
            );
        }
        assert_eq!(dialogues.dialogues.len(), 8, "{lang}: one for each A1 unit");
    }
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 3: lesson_start.
// ---------------------------------------------------------------------------------------------

/// The right line of each of a dialogue's choices, from the fixture.
fn right_lines(unit: usize) -> Vec<String> {
    let dialogues = fixture("valid-es");
    [1, 3]
        .iter()
        .map(|i| dialogues.dialogues[unit].lines[*i].target.clone())
        .collect()
}

fn options_of(started: &LessonStarted) -> Vec<Vec<String>> {
    started
        .dialogue
        .as_ref()
        .expect("a dialogue")
        .lines
        .iter()
        .filter_map(|line| match line {
            DialogueLine::You { options } => {
                Some(options.iter().map(|o| o.target.clone()).collect())
            }
            DialogueLine::Partner { .. } => None,
        })
        .collect()
}

#[test]
fn t03_lesson_start_gives_the_dialogue_without_marking_the_right_line() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    let started = ok(app.lesson_start(UNIT_1_LAST, "dialogue"));
    assert_eq!(started.kind, "dialogue");
    assert_eq!(started.origin, Origin::Template);
    assert!(started.exercises.is_empty() && started.story.is_none());
    let view = started.dialogue.as_ref().unwrap();
    assert_eq!(view.title, "Mucho gusto");
    assert_eq!(view.partner, "Ana");
    assert!(view.beta, "an unreviewed dialogue is shown as Beta");
    assert_eq!(view.lines.len(), 4);
    assert!(
        matches!(&view.lines[0], DialogueLine::Partner { target, .. }
        if target == "¡Hola! Me llamo Ana. ¿Y usted?")
    );

    let options = options_of(&started);
    assert_eq!(options.len(), 2);
    for (choice, right) in options.iter().zip(right_lines(0)) {
        assert_eq!(choice.len(), 3, "the right line and two wrong lines");
        assert!(choice.contains(&right));
    }
    // Nothing in what the screen receives says which option is right.
    let text = serde_json::to_string(&started).unwrap();
    assert!(!text.contains("answer"), "{text}");
    assert_eq!(net.calls(), 0, "no client is asked for and nothing is sent");
}

#[test]
fn t03_the_same_seed_gives_the_same_order_and_the_right_line_moves() {
    let net = CountingNet::default();
    let order = |seed: u64| {
        let dir = tempfile::tempdir().unwrap();
        let mut app = started_with(dir.path(), seed, &net, Some(read(DIALOGUES)));
        options_of(&ok(app.lesson_start(UNIT_1_LAST, "dialogue")))
    };
    assert_eq!(order(5), order(5));
    let positions: std::collections::BTreeSet<usize> = (0..12)
        .map(|seed| {
            let choice = &order(seed)[0];
            choice
                .iter()
                .position(|o| *o == right_lines(0)[0])
                .expect("the right line is among the options")
        })
        .collect();
    assert!(
        positions.len() > 1,
        "the right line is not always at the same place: {positions:?}"
    );
}

#[test]
fn t03_only_a_units_last_skill_with_a_dialogue_opens_one() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    let none = "This unit has no dialogue.";
    refused(
        app.lesson_start("es.a1.u01.s01", "dialogue"),
        "not_found",
        none,
    );

    // A course whose file has only the first unit's dialogue (the rule DL04 would refuse it as
    // shipped content; the app still plays what it has).
    let only_first = {
        let mut text = read(DIALOGUES);
        let at = text.find("  - unit: es.a1.u02").unwrap();
        text.truncate(at);
        text
    };
    let dir = tempfile::tempdir().unwrap();
    let mut app = started_with(dir.path(), 23, &net, Some(only_first));
    ok(app.lesson_start(UNIT_1_LAST, "dialogue"));
    refused(app.lesson_start(UNIT_2_LAST, "dialogue"), "not_found", none);

    let dir = tempfile::tempdir().unwrap();
    let mut app = started_with(dir.path(), 23, &net, None);
    refused(app.lesson_start(UNIT_1_LAST, "dialogue"), "not_found", none);
    assert_eq!(net.calls(), 0);
}

// ---------------------------------------------------------------------------------------------
// Acceptance tests 4 and 5: grading, cards, XP.
// ---------------------------------------------------------------------------------------------

/// The index of the right option of choice `q` (0 or 1) of the dialogue of `unit`.
fn right_index(started: &LessonStarted, unit: usize, q: usize) -> u32 {
    options_of(started)[q]
        .iter()
        .position(|o| *o == right_lines(unit)[q])
        .unwrap() as u32
}

fn wrong_index(started: &LessonStarted, unit: usize, q: usize) -> u32 {
    (right_index(started, unit, q) + 1) % 3
}

#[test]
fn t04_grading_a_choice() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    let run = ok(app.lesson_start(UNIT_1_LAST, "dialogue"));
    let id = run.session_id.clone();

    let right = ok(app.exercise_submit(
        &id,
        "q1",
        &Answer::Choice(right_index(&run, 0, 0)),
        None,
        false,
    ));
    assert_eq!(right.verdict, Verdict::Correct);
    assert!(right.rating.is_none(), "a choice is never a card's rating");

    let wrong = ok(app.exercise_submit(
        &id,
        "q2",
        &Answer::Choice(wrong_index(&run, 0, 1)),
        None,
        false,
    ));
    assert_eq!(wrong.verdict, Verdict::Wrong);
    assert_eq!(wrong.corrected.as_deref(), Some(right_lines(0)[1].as_str()));

    refused(
        app.exercise_submit(&id, "q1", &Answer::Choice(0), None, false),
        "invalid_input",
        "This exercise was already checked.",
    );
    let run2 = ok(app.lesson_start(UNIT_1_LAST, "dialogue"));
    refused(
        app.exercise_submit(
            &run2.session_id,
            "q1",
            &Answer::Text("hola".into()),
            None,
            false,
        ),
        "invalid_input",
        "Choose an answer first.",
    );
    refused(
        app.exercise_submit(&run2.session_id, "q3", &Answer::Choice(0), None, false),
        "not_found",
        "This exercise is no longer available.",
    );
}

#[test]
fn t04_a_dialogue_reviews_no_card_and_introduces_no_item() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    let before = ok(app.path_get("es"));
    let run = ok(app.lesson_start(UNIT_1_LAST, "dialogue"));
    for q in 0..2 {
        ok(app.exercise_submit(
            &run.session_id,
            &format!("q{}", q + 1),
            &Answer::Choice(right_index(&run, 0, q)),
            None,
            false,
        ));
    }
    ok(app.lesson_finish(&run.session_id));
    let after = ok(app.path_get("es"));
    assert_eq!(after.due, before.due, "no card became due");
    let states = |view: &parley_core::api::PathView| -> Vec<SkillState> {
        view.units
            .iter()
            .flat_map(|u| u.skills.iter().map(|s| s.state))
            .collect()
    };
    assert_eq!(states(&after), states(&before), "no skill moved");
    assert!(
        ok(app.review_start("es", 10)).exercises.is_empty(),
        "nothing to review: no card was introduced"
    );
}

#[test]
fn t05_xp_is_five_plus_two_per_right_reply_and_the_day_counts() {
    for (rights, xp) in [(2, 9), (1, 7), (0, 5)] {
        let dir = tempfile::tempdir().unwrap();
        let net = CountingNet::default();
        let mut app = started(dir.path(), &net);
        let run = ok(app.lesson_start(UNIT_1_LAST, "dialogue"));
        for q in 0..2 {
            let choice = if q < rights {
                right_index(&run, 0, q)
            } else {
                wrong_index(&run, 0, q)
            };
            ok(app.exercise_submit(
                &run.session_id,
                &format!("q{}", q + 1),
                &Answer::Choice(choice),
                None,
                false,
            ));
        }
        let summary = ok(app.lesson_finish(&run.session_id));
        assert_eq!(summary.xp, xp, "{rights} right");
        assert_eq!(
            (summary.correct, summary.checked, summary.total),
            (rights as u32, 2, 2)
        );
        assert_eq!(summary.streak, 1, "the day is credited");
        assert_eq!(
            ok(app.path_get("es")).today_xp,
            xp,
            "the daily goal counts it"
        );
    }
}

fn right_answer(exercise: &Exercise) -> Answer {
    match &exercise.body {
        Body::PickMeaning { answer_index, .. } => Answer::Choice(*answer_index),
        Body::MatchPairs { pairs, .. } => {
            Answer::Pairs((0..pairs.len() as u32).map(|i| [i, i]).collect())
        }
        Body::FillGap { answer, .. } => Answer::Text(answer.clone()),
        Body::TranslateToTarget { target, .. } => Answer::Text(target.clone()),
        Body::TranslateToEn { accepted, .. } => Answer::Text(accepted[0].clone()),
        Body::ListenType { text, .. } => Answer::Text(text.clone()),
        Body::Speak { text, .. } => Answer::Text(text.clone()),
    }
}

#[test]
fn t05_a_dialogue_does_not_count_as_the_units_story() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    let skills: Vec<String> = ok(app.path_get("es")).units[0]
        .skills
        .iter()
        .map(|s| s.id.clone())
        .collect();
    for skill in &skills {
        for _ in 0..10 {
            let lesson = ok(app.lesson_start(skill, "learn"));
            for exercise in &lesson.exercises {
                ok(app.exercise_submit(
                    &lesson.session_id,
                    &exercise.id,
                    &right_answer(exercise),
                    Some(4_000),
                    false,
                ));
            }
            let summary = ok(app.lesson_finish(&lesson.session_id));
            if matches!(
                summary.skill.as_ref().unwrap().state_after,
                SkillState::Practised | SkillState::Mastered
            ) {
                break;
            }
        }
    }
    assert!(ok(app.path_get("es")).story_next.is_some());
    let run = ok(app.lesson_start(UNIT_1_LAST, "dialogue"));
    ok(app.lesson_finish(&run.session_id));
    assert!(
        ok(app.path_get("es")).story_next.is_some(),
        "the unit's written story is still to be read"
    );
    let story = ok(app.lesson_start(UNIT_1_LAST, "written_story"));
    assert_eq!(story.kind, "story");
    assert!(ok(app.path_get("es")).story_next.is_none());
    assert_eq!(net.calls(), 0);
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 6: the path.
// ---------------------------------------------------------------------------------------------

#[test]
fn t06_the_path_carries_the_dialogue_with_the_written_storys_availability() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    let path = ok(app.path_get("es"));
    let node = path.units[0].dialogue.as_ref().expect("unit 1 has one");
    assert_eq!(node.skill_id, UNIT_1_LAST);
    assert!(!node.available, "its last skill is not practised yet");
    assert_eq!(
        path.units[0].written_story.as_ref().map(|s| s.available),
        Some(node.available)
    );

    // A unit without a dialogue has no node, and the JSON leaves the field out.
    let only_first = {
        let mut text = read(DIALOGUES);
        let at = text.find("  - unit: es.a1.u02").unwrap();
        text.truncate(at);
        text
    };
    let dir = tempfile::tempdir().unwrap();
    let mut app = started_with(dir.path(), 23, &net, Some(only_first));
    let path = ok(app.path_get("es"));
    assert!(path.units[0].dialogue.is_some() && path.units[1].dialogue.is_none());
    let json = serde_json::to_value(&path.units[1]).unwrap();
    assert!(json.get("dialogue").is_none(), "{json}");
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 7: voices.
// ---------------------------------------------------------------------------------------------

#[test]
fn t07_two_voices_one_voice_and_none() {
    // The pure choice.
    let range = RateRange {
        min: 0.5,
        normal: 1.0,
        max: 2.0,
    };
    let two = vec![
        voice("a", "es-ES"),
        voice("b", "es-MX"),
        voice("f", "fr-FR"),
    ];
    assert_eq!(
        dialogue_voice(&two, Lang::Es, None, range, 0),
        Some(("a".into(), 1.0))
    );
    assert_eq!(
        dialogue_voice(&two, Lang::Es, None, range, 1),
        Some(("b".into(), 1.0))
    );
    assert_eq!(
        dialogue_voice(&two, Lang::Es, Some("b"), range, 0),
        Some(("b".into(), 1.0)),
        "the learner's voice for the language is the partner's"
    );
    assert_eq!(
        dialogue_voice(&two, Lang::Es, Some("b"), range, 1),
        Some(("a".into(), 1.0))
    );
    let one = vec![voice("a", "es-ES"), voice("f", "fr-FR")];
    assert_eq!(
        dialogue_voice(&one, Lang::Es, None, range, 1),
        Some(("a".into(), 0.8)),
        "one voice reads both, the learner's slower"
    );
    let narrow = RateRange {
        min: 0.9,
        normal: 1.0,
        max: 1.1,
    };
    assert_eq!(
        dialogue_voice(&one, Lang::Es, None, narrow, 1),
        Some(("a".into(), 0.9)),
        "within the backend's range"
    );
    assert_eq!(dialogue_voice(&one, Lang::De, None, range, 0), None);

    // Through the app.
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    let spoken = with_voices(&mut app, two.clone());
    ok(app.dialogue_say("Hola.", "es", 0));
    ok(app.dialogue_say("Adiós.", "es", 1));
    assert_eq!(
        *spoken.lock().unwrap(),
        [
            ("Hola.".to_string(), "a".to_string(), 1.0),
            ("Adiós.".to_string(), "b".to_string(), 1.0)
        ]
    );
    assert!(ok(app.lesson_start(UNIT_1_LAST, "dialogue")).voice);

    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path(), &net);
    let spoken = with_voices(&mut app, one);
    ok(app.dialogue_say("Adiós.", "es", 1));
    assert_eq!(spoken.lock().unwrap()[0].2, 0.8);

    // No voice: the error of tts_play, and a dialogue that is read as text.
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path(), &net);
    with_voices(&mut app, vec![voice("f", "fr-FR")]);
    let error = app.dialogue_say("Hola.", "es", 0).unwrap_err();
    assert_eq!(error.code.as_str(), "no_voice");
    assert!(!ok(app.lesson_start(UNIT_1_LAST, "dialogue")).voice);
    refused(
        app.dialogue_say("   ", "es", 0),
        "invalid_input",
        "There is no text to read aloud.",
    );
    assert_eq!(net.calls(), 0, "a dialogue never reaches the network");
}

#[test]
fn t07_a_natural_voice_is_never_asked_for() {
    // Natural voices chosen, none installed: a dialogue has no voice (it never uses a natural one).
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    with_voices(&mut app, Vec::new());
    ok(app.settings_set(&json!({"audio": {"voice_source": "natural"}})));
    assert!(!ok(app.lesson_start(UNIT_1_LAST, "dialogue")).voice);
    assert_eq!(
        app.dialogue_say("Hola.", "es", 0)
            .unwrap_err()
            .code
            .as_str(),
        "no_voice"
    );
    assert_eq!(net.calls(), 0);
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 8: the report.
// ---------------------------------------------------------------------------------------------

#[test]
fn t08_the_report_counts_dialogues_and_lists_the_unreviewed_ones() {
    let (syllabus, forms, _) = seed();
    let stories = parse_stories(
        "stories.yaml",
        &read("tests/fixtures/stories/valid-es.yaml"),
    )
    .unwrap();
    let dialogues = fixture("valid-es");
    let plain = course_report(&syllabus, &forms, None, None, None, Some(&stories));
    let json = serde_json::to_value(&plain).unwrap();
    assert!(json.get("dialogues").is_none() && json.get("unreviewed_dialogues").is_none());

    let report = plain.with_dialogues(Some(&dialogues), &syllabus);
    assert_eq!(report.dialogues, Some(2));
    assert_eq!(report.unreviewed_dialogues, ["es.a1.u01"]);
    let json = serde_json::to_value(&report).unwrap();
    assert_eq!(json["dialogues"], 2);
    assert_eq!(json["unreviewed_dialogues"], json!(["es.a1.u01"]));
}
