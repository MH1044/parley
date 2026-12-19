//! Acceptance tests of module 22, the quick round, in the core (docs/modules/22-quick-round.md).
//!
//! The app runs over the Spanish course of tests/fixtures/seed-course/, a temporary data directory,
//! a fixed clock, seeded randomness and a network that fails every call (invariant I3). Expected
//! values come from the spec (Scope, Interfaces and Acceptance tests) and modules 02 and 03.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use parley_core::app::{Config, CourseFiles, Env, Parley};
use parley_core::content::{Forms, ItemKind, Lang, derive_items, parse_syllabus};
use parley_core::env::{Clock, FailingNet, Fs, FsError, SplitMix64};
use parley_core::error::AppError;
use parley_core::exercise::{
    Body, Exercise, Lesson, LessonRun, Origin, QUICK_ROUND_PAIRS, QUICK_ROUND_SECONDS, RunError,
    RunSettings, Submission, quick_round,
};
use parley_core::grading::{Answer, Verdict};
use parley_core::srs::Facet;
use parley_core::store::{ItemRow, Store};

/// 2026-12-03T12:00:00Z.
const NOW: i64 = 1_796_299_200_000;
const SKILLS: [&str; 4] = [
    "es.a1.u01.s01",
    "es.a1.u01.s02",
    "es.a1.u01.s03",
    "es.a1.u01.s04",
];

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

#[track_caller]
fn ok<T>(result: Result<T, AppError>) -> T {
    match result {
        Ok(value) => value,
        Err(e) => panic!("unexpected {}: {} ({:?})", e.code, e.message, e.action),
    }
}

struct FixedClock;

impl Clock for FixedClock {
    fn now_ms(&self) -> i64 {
        NOW
    }

    fn utc_offset_minutes(&self) -> i32 {
        0
    }
}

/// A clock the app test shares with nobody: day by day it never moves.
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

fn read_seed(name: &str) -> String {
    let path = repo_root().join("tests/fixtures/seed-course/es").join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

fn seed_course() -> BTreeMap<Lang, CourseFiles> {
    BTreeMap::from([(
        Lang::Es,
        CourseFiles {
            syllabus_yaml: read_seed("syllabus.yaml"),
            forms_tsv: read_seed("forms.tsv"),
            numbers_yaml: Some(read_seed("numbers.yaml")),
            stories_yaml: None,
            dialogues_yaml: None,
        },
    )])
}

fn started(dir: &Path) -> Parley {
    let clock = TestClock(Arc::new(AtomicI64::new(NOW)));
    let mut app = Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: seed_course(),
            packs_lock: "schema = \"parley.packs/1\"\n".to_string(),
        },
        Env {
            clock: Box::new(clock),
            rng: Box::new(SplitMix64::new(22)),
            fs: Box::new(DirFs(dir.to_path_buf())),
            net: Box::new(FailingNet),
        },
    );
    ok(app.course_start("es"));
    app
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

/// The pairs `[0, 0]` to `[n - 1, n - 1]`.
fn first_pairs(n: u32) -> Answer {
    Answer::Pairs((0..n).map(|i| [i, i]).collect())
}

/// Plays one lesson of `skill` to its end, every exercise but a quick round answered right.
/// Returns the exercises it had.
fn play(app: &mut Parley, skill: &str) -> Vec<Exercise> {
    let lesson = ok(app.lesson_start(skill, "learn"));
    for exercise in lesson.exercises.iter().filter(|e| !e.is_quick_round()) {
        ok(app.exercise_submit(
            &lesson.session_id,
            &exercise.id,
            &right_answer(exercise),
            Some(4_000),
            false,
        ));
    }
    ok(app.lesson_finish(&lesson.session_id));
    lesson.exercises
}

fn word(id: &str, target: &str, en: &str) -> ItemRow {
    ItemRow {
        id: id.to_string(),
        lang: Lang::Es,
        skill_id: "es.a1.u01.s01".to_string(),
        kind: ItemKind::Vocab,
        target: target.to_string(),
        en: vec![en.to_string()],
        lemmas: Vec::new(),
        retired: false,
    }
}

/// Twenty distinct met words.
fn twenty_words() -> Vec<ItemRow> {
    let pairs = [
        ("hola", "hello"),
        ("adiós", "goodbye"),
        ("bueno", "good"),
        ("día", "day"),
        ("tarde", "afternoon"),
        ("noche", "night"),
        ("tal", "such"),
        ("gracias", "thanks"),
        ("bien", "well"),
        ("muy", "very"),
        ("agua", "water"),
        ("pan", "bread"),
        ("leche", "milk"),
        ("casa", "house"),
        ("perro", "dog"),
        ("gato", "cat"),
        ("libro", "book"),
        ("mesa", "table"),
        ("silla", "chair"),
        ("sol", "sun"),
    ];
    pairs
        .iter()
        .map(|(target, en)| word(&format!("es.a1.u01.s01#l:{target}"), target, en))
        .collect()
}

// ---------------------------------------------------------------------------------------------
// Acceptance tests.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 1: the fifth, tenth, ... lesson of the language has a quick round as its last
/// exercise, and no other lesson does; reviews and practice never do.
#[test]
fn t01_every_fifth_lesson_ends_with_a_quick_round() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    for n in 1..=10usize {
        let exercises = play(&mut app, SKILLS[(n - 1) % SKILLS.len()]);
        let round = exercises.iter().position(|e| e.is_quick_round());
        if n % 5 == 0 {
            assert_eq!(
                round,
                Some(exercises.len() - 1),
                "lesson {n}: last exercise"
            );
            let last = exercises.last().unwrap();
            assert_eq!(last.id, "q1");
            let Body::MatchPairs {
                pairs,
                english_order,
                timed_seconds,
            } = &last.body
            else {
                panic!("the round is a match_pairs");
            };
            assert_eq!(pairs.len(), QUICK_ROUND_PAIRS);
            assert_eq!(*timed_seconds, Some(QUICK_ROUND_SECONDS));
            assert_eq!(english_order.as_ref().map(Vec::len), Some(8));
        } else {
            assert_eq!(round, None, "lesson {n} has no round");
        }
    }
    // Reviews and practice never have one, whatever the count.
    let review = ok(app.review_start("es", 20));
    assert!(review.exercises.iter().all(|e| !e.is_quick_round()));
    let practice = ok(app.practice_start(&["es.a1.u01.s01#l:hola".to_string()]));
    assert!(practice.exercises.iter().all(|e| !e.is_quick_round()));
}

/// Acceptance test 1, the start of a course: the first lessons have too few met words and no
/// round, and quitting a lesson does not move the count.
#[test]
fn t01b_a_quit_lesson_does_not_count() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    for n in 1..=4usize {
        play(&mut app, SKILLS[(n - 1) % SKILLS.len()]);
    }
    // Started and quit: still the fifth lesson on the next start.
    let quit = ok(app.lesson_start(SKILLS[0], "learn"));
    assert!(quit.exercises.last().unwrap().is_quick_round());
    ok(app.lesson_quit(&quit.session_id));
    let again = ok(app.lesson_start(SKILLS[0], "learn"));
    assert!(again.exercises.last().unwrap().is_quick_round());
}

/// Acceptance test 2: eight pairs of vocabulary, no retired item, no repeated side, the same for
/// the same seed; fewer than eight usable words give none.
#[test]
fn t02_the_words_of_a_round() {
    let mut words = twenty_words();
    words[0].retired = true;
    words[1].kind = ItemKind::Phrase;
    // The same target and the same meaning as another word.
    words.push(word("es.a1.u01.s01#l:hola2", "hola", "hi"));
    words.push(word("es.a1.u01.s01#l:dia2", "jornada", "day"));
    let usable: BTreeSet<(&str, &str)> = words
        .iter()
        .skip(2)
        .map(|w| (w.target.as_str(), w.en[0].as_str()))
        .collect();

    let round = quick_round(&words, &mut SplitMix64::new(5)).expect("twenty words are enough");
    let Body::MatchPairs { pairs, .. } = &round.body else {
        panic!("a match_pairs");
    };
    assert_eq!(pairs.len(), 8);
    for [target, english] in pairs {
        assert!(
            usable.contains(&(target.as_str(), english.as_str())),
            "{target}"
        );
    }
    assert!(
        !pairs.iter().any(|[t, _]| t == "adiós"),
        "the phrase is left out"
    );
    assert!(
        !pairs.iter().any(|[t, _]| t == "hola"),
        "the retired word is left out"
    );
    for side in 0..2 {
        let distinct: BTreeSet<&String> = pairs.iter().map(|p| &p[side]).collect();
        assert_eq!(distinct.len(), 8, "side {side} has no repeat");
    }
    assert!(round.item_id.starts_with("es.a1.u01.s01#l:"));
    assert_eq!(round.facet, Facet::Receptive);
    assert_eq!(round.origin, Origin::Template);

    let again = quick_round(&words, &mut SplitMix64::new(5)).unwrap();
    assert_eq!(again, round, "the same seed gives the same round");

    // Seven words, or twenty with all but seven unusable: none.
    assert!(quick_round(&twenty_words()[..7], &mut SplitMix64::new(5)).is_none());
    let mut few = twenty_words();
    for w in few.iter_mut().skip(7) {
        w.retired = true;
    }
    assert!(quick_round(&few, &mut SplitMix64::new(5)).is_none());
    assert!(quick_round(&[], &mut SplitMix64::new(5)).is_none());
}

/// Acceptance test 3: a round carries `timed_seconds` and a stored lesson does not; one without the
/// field still reads.
#[test]
fn t03_the_field_is_left_out_when_there_is_no_round() {
    let round = quick_round(&twenty_words(), &mut SplitMix64::new(1)).unwrap();
    let value = serde_json::to_value(&round).unwrap();
    assert_eq!(value["timed_seconds"], 30);
    let back: Exercise = serde_json::from_value(value.clone()).unwrap();
    assert_eq!(back, round);

    let mut ordinary = value;
    ordinary.as_object_mut().unwrap().remove("timed_seconds");
    let read: Exercise = serde_json::from_value(ordinary).unwrap();
    assert!(!read.is_quick_round());
    assert!(
        serde_json::to_value(&read)
            .unwrap()
            .get("timed_seconds")
            .is_none(),
        "no round, no field"
    );

    // A lesson started on the fifth time never keeps the round: played again from the lessons it
    // had, nothing timed is in them (the app adds it to the run only).
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    for n in 1..=4usize {
        play(&mut app, SKILLS[(n - 1) % SKILLS.len()]);
    }
    let fifth = ok(app.lesson_start(SKILLS[0], "learn"));
    let ordinary = fifth
        .exercises
        .iter()
        .filter(|e| !e.is_quick_round())
        .count();
    assert_eq!(ordinary + 1, fifth.exercises.len());
}

/// A syllabus and its store for the runner tests.
fn store() -> (Store, Forms) {
    let syllabus = parse_syllabus("syllabus.yaml", &read_seed("syllabus.yaml")).unwrap();
    let forms = Forms::load_tsv(read_seed("forms.tsv").as_bytes()).unwrap();
    let mut store = Store::open_in_memory().unwrap();
    store.start_course(&syllabus, &forms, 0).unwrap();
    (store, forms)
}

/// A round over the vocabulary of the seed course, as the store holds it.
fn round_for(store: &Store) -> Exercise {
    let syllabus = parse_syllabus("syllabus.yaml", &read_seed("syllabus.yaml")).unwrap();
    let forms = Forms::load_tsv(read_seed("forms.tsv").as_bytes()).unwrap();
    let words: Vec<ItemRow> = derive_items(&syllabus, &forms)
        .iter()
        .filter(|item| item.kind == ItemKind::Vocab)
        .map(|item| store.item(&item.id).unwrap())
        .collect();
    quick_round(&words, &mut SplitMix64::new(9)).expect("the seed course has eight words")
}

fn submit(
    run: &mut LessonRun,
    store: &mut Store,
    forms: &Forms,
    answer: Answer,
) -> Result<parley_core::grading::Grade, RunError> {
    run.submit(
        store,
        forms,
        &RunSettings::default(),
        &Submission {
            exercise_id: "q1".to_string(),
            answer,
            response_ms: Some(20_000),
            used_hint: false,
        },
        &FixedClock,
    )
}

fn empty_lesson() -> Lesson {
    Lesson {
        schema: Lesson::SCHEMA.to_string(),
        lang: Lang::Es,
        skill_id: "es.a1.u01.s01".to_string(),
        seq: 1,
        origin: Origin::Template,
        exercises: Vec::new(),
        ai: None,
    }
}

/// Acceptance test 4: the round is graded by count and touches no card and no log.
#[test]
fn t04_grading_is_by_count_and_reviews_nothing() {
    let (mut store, forms) = store();
    let round = round_for(&store);
    let mut run = LessonRun::start_lesson(&mut store, &empty_lesson(), "s1", &FixedClock).unwrap();
    run.add_quick_round(round.clone());
    let log_before = store.review_log().unwrap().len();
    let cards_before = store.cards().unwrap().len();

    // The empty answer is refused.
    assert_eq!(
        submit(&mut run, &mut store, &forms, Answer::Pairs(Vec::new())).unwrap_err(),
        RunError::EmptyAnswer
    );
    // Five right pairs, and a wrong one that is not counted.
    let mut given: Vec<[u32; 2]> = (0..5).map(|i| [i, i]).collect();
    given.push([5, 7]);
    let partial = submit(&mut run, &mut store, &forms, Answer::Pairs(given)).unwrap();
    assert_eq!(partial.verdict, Verdict::Almost);
    assert_eq!(partial.message.as_deref(), Some("5 of 8 pairs"));
    assert_eq!(partial.rating, None);
    assert_eq!(store.review_log().unwrap().len(), log_before);
    assert_eq!(store.cards().unwrap().len(), cards_before);
    // Once.
    assert_eq!(
        submit(&mut run, &mut store, &forms, first_pairs(8)).unwrap_err(),
        RunError::AlreadyChecked
    );

    // All eight, in another run.
    let mut run = LessonRun::start_lesson(&mut store, &empty_lesson(), "s2", &FixedClock).unwrap();
    run.add_quick_round(round);
    // I don't know is not offered on it.
    assert_eq!(
        run.dont_know(
            &mut store,
            &forms,
            &RunSettings::default(),
            "q1",
            None,
            &FixedClock
        )
        .unwrap_err(),
        RunError::NotAvailable
    );
    let all = submit(&mut run, &mut store, &forms, first_pairs(8)).unwrap();
    assert_eq!(all.verdict, Verdict::Correct);
    assert_eq!(all.message.as_deref(), Some("8 of 8 pairs"));
    assert_eq!(store.review_log().unwrap().len(), log_before);
    assert_eq!(store.cards().unwrap().len(), cards_before);
}

/// Acceptance test 5: the round counts nowhere but its own line.
#[test]
fn t05_the_summary_is_what_it_was_with_a_line_for_the_round() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    for n in 1..=4usize {
        play(&mut app, SKILLS[(n - 1) % SKILLS.len()]);
    }
    let lesson = ok(app.lesson_start(SKILLS[0], "learn"));
    let ordinary: Vec<&Exercise> = lesson
        .exercises
        .iter()
        .filter(|e| !e.is_quick_round())
        .collect();
    for exercise in &ordinary {
        ok(app.exercise_submit(
            &lesson.session_id,
            &exercise.id,
            &right_answer(exercise),
            Some(4_000),
            false,
        ));
    }
    let grade = ok(app.exercise_submit(
        &lesson.session_id,
        "q1",
        &first_pairs(5),
        Some(30_000),
        false,
    ));
    assert_eq!(grade.message.as_deref(), Some("5 of 8 pairs"));
    let summary = ok(app.lesson_finish(&lesson.session_id));
    let n = ordinary.len() as u32;
    assert_eq!((summary.total, summary.checked, summary.correct), (n, n, n));
    assert_eq!(summary.unchecked, 0);
    assert_eq!(
        summary.perfect_bonus, 5,
        "a round that ran out of time keeps the lesson flawless"
    );
    assert_eq!(summary.xp, n + 10 + 5, "the round earns nothing");
    assert!(summary.to_watch.is_empty());
    let quick = summary.quick_round.expect("the round was played");
    assert_eq!((quick.matched, quick.pairs), (5, 8));
    assert_eq!(
        serde_json::to_value(&summary).unwrap()["quick_round"],
        serde_json::json!({"matched": 5, "pairs": 8})
    );

    // A lesson whose round was not submitted has no line, and no key.
    for n in 1..=4usize {
        play(&mut app, SKILLS[(n - 1) % SKILLS.len()]);
    }
    let fifth = ok(app.lesson_start(SKILLS[1], "learn"));
    assert!(fifth.exercises.last().unwrap().is_quick_round());
    for exercise in fifth.exercises.iter().filter(|e| !e.is_quick_round()) {
        ok(app.exercise_submit(
            &fifth.session_id,
            &exercise.id,
            &right_answer(exercise),
            Some(4_000),
            false,
        ));
    }
    let summary = ok(app.lesson_finish(&fifth.session_id));
    assert!(summary.quick_round.is_none());
    assert!(
        serde_json::to_value(&summary)
            .unwrap()
            .get("quick_round")
            .is_none()
    );
    assert_eq!(summary.total as usize, fifth.exercises.len() - 1);

    // Quitting from the round pays what the answers before it paid.
    for n in 1..=4usize {
        play(&mut app, SKILLS[(n - 1) % SKILLS.len()]);
    }
    let sixth = ok(app.lesson_start(SKILLS[2], "learn"));
    let before = sixth.exercises.len() - 1;
    for exercise in sixth.exercises.iter().filter(|e| !e.is_quick_round()) {
        ok(app.exercise_submit(
            &sixth.session_id,
            &exercise.id,
            &right_answer(exercise),
            Some(4_000),
            false,
        ));
    }
    ok(app.exercise_submit(&sixth.session_id, "q1", &first_pairs(3), None, false));
    let paused = ok(app.lesson_quit(&sixth.session_id));
    assert_eq!(
        (paused.xp as usize, paused.correct as usize),
        (before, before)
    );
}

/// Acceptance test 10 and 11: no lesson before the fifth has a round, with no network.
#[test]
fn t11_the_first_lessons_are_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    for skill in SKILLS {
        let lesson = ok(app.lesson_start(skill, "learn"));
        assert!(lesson.exercises.iter().all(|e| !e.is_quick_round()));
        for exercise in &lesson.exercises {
            assert!(exercise.id.starts_with('e'), "{}", exercise.id);
        }
        ok(app.lesson_quit(&lesson.session_id));
    }
}
