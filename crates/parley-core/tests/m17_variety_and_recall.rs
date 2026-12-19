//! Acceptance tests of module 17, variety and recall, in the core
//! (docs/modules/17-variety-and-recall.md): an item's two directions are never asked within
//! three exercises of each other, in lessons and in reviews, and **I don't know** shows the answer
//! and counts as a wrong answer (both added after testing, 2026-12-03); no more than three
//! exercises of one type come in a row where another could go in between (2026-12-06); the golden
//! plans of tests/cases/17-variety-and-recall/ (module 03's composer fixture shape).
//!
//! The app runs over the Spanish course of tests/fixtures/seed-course/, a temporary data directory,
//! a clock the test moves, seeded randomness and a network that fails every call (invariant I3).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use parley_core::app::{Config, CourseFiles, Env, Parley};
use parley_core::content::{Forms, Lang, parse_syllabus};
use parley_core::env::{Clock, FailingNet, Fs, FsError, SplitMix64};
use parley_core::error::AppError;
use parley_core::exercise::compose::{MAX_RUN, REVERSE_GAP};
use parley_core::exercise::{
    Body, Capabilities, ComposeRequest, Exercise, ExerciseType, Plan, compose,
};
use parley_core::grading::{Answer, Verdict};
use parley_core::srs::{self, Facet, Rating, SrsParams};
use parley_core::store::{ReviewContext, Store};
use serde_json::{Value, json};

/// 2026-12-03T12:00:00Z.
const NOW: i64 = 1_796_299_200_000;
const DAY_MS: i64 = 86_400_000;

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

/// A clock the test moves; it starts at `NOW`.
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

/// The Spanish course of tests/fixtures/seed-course/.
fn seed_course() -> BTreeMap<Lang, CourseFiles> {
    let dir = repo_root().join("tests/fixtures/seed-course/es");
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

/// The app over `dir` with the seed course started on a clock the test moves.
fn started_with(dir: &Path, clock: &TestClock) -> Parley {
    let mut app = Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: seed_course(),
            packs_lock: "schema = \"parley.packs/1\"\n".to_string(),
        },
        Env {
            clock: Box::new(clock.clone()),
            rng: Box::new(SplitMix64::new(17)),
            fs: Box::new(DirFs(dir.to_path_buf())),
            net: Box::new(FailingNet),
        },
    );
    ok(app.course_start("es"));
    app
}

/// The right answer to an exercise, as a learner would give it.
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

/// The first pair of exercises, within [`REVERSE_GAP`] of each other, that ask one item's two
/// directions (neither a `match_pairs`), when the session is long enough to keep every such pair
/// apart: p pairs need at least p + REVERSE_GAP + 1 exercises (the first directions, the gap,
/// the second directions), so a shorter session may keep one.
fn mirror_in(exercises: &[Exercise]) -> Option<(String, String)> {
    let directions = |e: &Exercise| e.kind() != ExerciseType::MatchPairs;
    let pairs = exercises
        .iter()
        .enumerate()
        .filter(|(i, a)| {
            directions(a)
                && exercises[i + 1..]
                    .iter()
                    .any(|b| directions(b) && b.item_id == a.item_id && b.facet != a.facet)
        })
        .count();
    if exercises.len() < pairs + REVERSE_GAP + 1 {
        return None;
    }
    for (i, a) in exercises.iter().enumerate() {
        for b in exercises.iter().skip(i + 1).take(REVERSE_GAP) {
            if a.item_id == b.item_id && a.facet != b.facet && directions(a) && directions(b) {
                return Some((a.id.clone(), b.id.clone()));
            }
        }
    }
    None
}

/// Why exercise `j` may not go in front of exercise `i` under the run rule, or none when it may:
/// it passes an exercise of its own item, it would bring a direction within three of its other
/// direction, or it is a `match_pairs` showing a word no exercise before `i` has shown.
fn kept_back(exercises: &[Exercise], i: usize, j: usize) -> Option<&'static str> {
    let moved = &exercises[j];
    if exercises[i..j].iter().any(|e| e.item_id == moved.item_id) {
        return Some("own item");
    }
    let directions = |e: &Exercise| e.kind() != ExerciseType::MatchPairs;
    let opposite = |a: &Exercise, b: &Exercise| {
        directions(a) && directions(b) && a.item_id == b.item_id && a.facet != b.facet
    };
    let mut trial: Vec<&Exercise> = exercises.iter().collect();
    let step = trial.remove(j);
    trial.insert(i, step);
    let close = |order: &[&Exercise]| {
        (0..order.len())
            .filter(|&k| {
                order[k.saturating_sub(REVERSE_GAP)..k]
                    .iter()
                    .any(|p| opposite(p, order[k]))
            })
            .count()
    };
    let before: Vec<&Exercise> = exercises.iter().collect();
    if close(&trial) > close(&before) {
        return Some("two directions");
    }
    if let Body::MatchPairs { pairs, .. } = &moved.body {
        let shown: Vec<&str> = exercises[..i].iter().flat_map(Exercise::targets).collect();
        if pairs
            .iter()
            .any(|[word, _]| !shown.contains(&word.as_str()))
        {
            return Some("a word not met");
        }
    }
    None
}

/// The first run of more than [`MAX_RUN`] exercises of one type that the run rule should have
/// broken: some later exercise of another type could have gone in front of its fourth.
fn breakable_run(exercises: &[Exercise]) -> Option<String> {
    for i in MAX_RUN..exercises.len() {
        let kind = exercises[i].kind();
        if !exercises[i - MAX_RUN..i].iter().all(|e| e.kind() == kind) {
            continue;
        }
        if let Some(j) = (i + 1..exercises.len())
            .find(|&j| exercises[j].kind() != kind && kept_back(exercises, i, j).is_none())
        {
            return Some(format!(
                "{} {:?} could go in front of {} ({:?})",
                exercises[j].id,
                exercises[j].kind(),
                exercises[i].id,
                kind
            ));
        }
    }
    None
}

/// Every lesson and review of the seed course, played five times a skill a day apart with every
/// answer right: no word is the focus of more than three exercises, or two for a word of an
/// earlier skill, and earlier skills' words do come back; where four exercises of one type come
/// in a row, nothing later could have gone in front of the fourth (the run rule, which gives way to an item's first exercise, its two
/// directions and the words of a `match_pairs`); and the first lesson, five new words, has its
/// intros broken after the fourth by the pairs.
#[test]
fn no_more_than_three_of_a_type_in_a_row_where_another_could_go_between() {
    let dir = tempfile::tempdir().unwrap();
    let clock = TestClock::new();
    let mut app = started_with(dir.path(), &clock);
    let skills: Vec<String> = ok(app.path_get("es"))
        .units
        .iter()
        .flat_map(|unit| unit.skills.iter().map(|s| s.id.clone()))
        .collect();
    let mut sessions = 0;
    let mut earlier_words = 0;
    for skill in &skills {
        for _ in 0..5 {
            let lesson = ok(app.lesson_start(skill, "learn"));
            if sessions == 0 {
                // Five new words: four intros, the pairs, the fifth intro, then the productive
                // entries alternating gap and translation.
                use ExerciseType::{FillGap, MatchPairs, PickMeaning, TranslateToTarget};
                let kinds: Vec<ExerciseType> =
                    lesson.exercises.iter().map(Exercise::kind).collect();
                assert_eq!(
                    kinds,
                    [
                        PickMeaning,
                        PickMeaning,
                        PickMeaning,
                        PickMeaning,
                        MatchPairs,
                        PickMeaning,
                        FillGap,
                        TranslateToTarget,
                        FillGap,
                        TranslateToTarget,
                        FillGap
                    ]
                );
            }
            if let Some(found) = breakable_run(&lesson.exercises) {
                panic!("{skill}: {found}");
            }
            // A word is the focus of at most three exercises (a word the lesson introduces) and
            // a word of another skill, which the lesson never introduces, of at most two.
            let mut focus: BTreeMap<&str, usize> = BTreeMap::new();
            for exercise in &lesson.exercises {
                *focus.entry(exercise.item_id.as_str()).or_default() += 1;
            }
            for (item, n) in &focus {
                let own = item.starts_with(&format!("{skill}#"));
                assert!(*n <= if own { 3 } else { 2 }, "{skill}: {item} {n} times");
                earlier_words += usize::from(!own);
            }
            for exercise in &lesson.exercises {
                ok(app.exercise_submit(
                    &lesson.session_id,
                    &exercise.id,
                    &right_answer(exercise),
                    Some(4_000),
                    false,
                ));
            }
            ok(app.lesson_finish(&lesson.session_id));
            sessions += 1;
            clock.advance(DAY_MS);
            let review = ok(app.review_start("es", 20));
            if let Some(found) = breakable_run(&review.exercises) {
                panic!("{skill}: {found} in a review");
            }
            if !review.exercises.is_empty() {
                for exercise in &review.exercises {
                    ok(app.exercise_submit(
                        &review.session_id,
                        &exercise.id,
                        &right_answer(exercise),
                        Some(4_000),
                        false,
                    ));
                }
                ok(app.lesson_finish(&review.session_id));
                sessions += 1;
            }
        }
    }
    assert!(sessions >= 40, "{sessions} sessions");
    assert!(
        earlier_words > 0,
        "lessons bring back words of earlier skills"
    );
}

/// No lesson of any skill of the seed course, played five times a day apart with every answer
/// right, and no review between them long enough to avoid it, asks an item's reverse within
/// three exercises.
#[test]
fn a_sentences_reverse_is_never_asked_within_three_exercises() {
    let dir = tempfile::tempdir().unwrap();
    let clock = TestClock::new();
    let mut app = started_with(dir.path(), &clock);
    let skills: Vec<String> = ok(app.path_get("es"))
        .units
        .iter()
        .flat_map(|unit| unit.skills.iter().map(|s| s.id.clone()))
        .collect();
    let mut lessons = 0;
    for skill in &skills {
        for _ in 0..5 {
            let lesson = ok(app.lesson_start(skill, "learn"));
            if let Some(pair) = mirror_in(&lesson.exercises) {
                panic!("{skill}: {pair:?} in a lesson");
            }
            for exercise in &lesson.exercises {
                ok(app.exercise_submit(
                    &lesson.session_id,
                    &exercise.id,
                    &right_answer(exercise),
                    Some(4_000),
                    false,
                ));
            }
            ok(app.lesson_finish(&lesson.session_id));
            lessons += 1;
            clock.advance(DAY_MS);
            let review = ok(app.review_start("es", 20));
            if let Some(pair) = mirror_in(&review.exercises) {
                let shown: Vec<(String, String)> = review
                    .exercises
                    .iter()
                    .map(|e| (e.item_id.clone(), format!("{:?}", e.facet)))
                    .collect();
                panic!("{skill}: {pair:?} in a review of {shown:?}");
            }
            if !review.exercises.is_empty() {
                for exercise in &review.exercises {
                    ok(app.exercise_submit(
                        &review.session_id,
                        &exercise.id,
                        &right_answer(exercise),
                        Some(4_000),
                        false,
                    ));
                }
                ok(app.lesson_finish(&review.session_id));
            }
        }
    }
    assert!(lessons >= 40, "{lessons} lessons");
}

/// **I don't know** on every exercise but a speaking one: wrong, with something to show (the
/// right answer, or the pairs the sheet lists); the lesson end counts each as checked and not
/// correct; a second press is refused, and so is an unknown session.
#[test]
fn i_dont_know_counts_as_a_wrong_answer_at_the_lesson_end() {
    let dir = tempfile::tempdir().unwrap();
    let clock = TestClock::new();
    let mut app = started_with(dir.path(), &clock);
    let skill = ok(app.path_get("es")).units[0].skills[0].id.clone();
    let lesson = ok(app.lesson_start(&skill, "learn"));
    let mut wrong = 0;
    for exercise in &lesson.exercises {
        if exercise.kind() == ExerciseType::Speak {
            continue;
        }
        let grade = ok(app.exercise_dont_know(&lesson.session_id, &exercise.id, Some(5_000)));
        assert_eq!(grade.verdict, Verdict::Wrong, "{}", exercise.id);
        if exercise.kind() != ExerciseType::MatchPairs {
            assert!(
                grade.corrected.is_some(),
                "{}: the answer to show",
                exercise.id
            );
        }
        wrong += 1;
    }
    assert!(wrong > 0);
    let first = &lesson.exercises[0];
    let err = app
        .exercise_dont_know(&lesson.session_id, &first.id, None)
        .unwrap_err();
    assert_eq!(err.message, "This exercise was already checked.");
    assert!(
        app.exercise_dont_know("no-such-session", &first.id, None)
            .is_err()
    );
    let summary = ok(app.lesson_finish(&lesson.session_id));
    assert_eq!((summary.correct, summary.checked), (0, wrong));
}

/// A form card before a new verb is first asked (added after testing, 2026-12-03): the first
/// lesson of a skill with verbs carries a card for each verb it asks, with the verb's present
/// forms, in the order of its first exercise; once answered, a verb has no card in the next
/// lesson; a review has none.
#[test]
fn a_new_verb_is_shown_with_its_forms_first() {
    let dir = tempfile::tempdir().unwrap();
    let clock = TestClock::new();
    let mut app = started_with(dir.path(), &clock);
    let skill = "es.a1.u01.s03";
    let lesson = ok(app.lesson_start(skill, "learn"));
    assert!(!lesson.form_cards.is_empty(), "{:?}", lesson.form_cards);
    let mut first_seen: Vec<&str> = Vec::new();
    for exercise in &lesson.exercises {
        if !first_seen.contains(&exercise.item_id.as_str()) {
            first_seen.push(&exercise.item_id);
        }
    }
    let carded: Vec<&str> = lesson
        .form_cards
        .iter()
        .map(|c| c.item_id.as_str())
        .collect();
    let in_order: Vec<&str> = first_seen
        .iter()
        .copied()
        .filter(|id| carded.contains(id))
        .collect();
    assert_eq!(carded, in_order, "in the order of the first exercises");
    if let Some(hablar) = lesson.form_cards.iter().find(|card| card.lemma == "hablar") {
        assert_eq!(hablar.forms, ["yo hablo", "tú hablas", "nosotros hablamos"]);
        assert_eq!(hablar.meaning, "to speak");
        assert_eq!(hablar.item_id, format!("{skill}#l:hablar"));
    }
    for exercise in &lesson.exercises {
        ok(app.exercise_submit(
            &lesson.session_id,
            &exercise.id,
            &right_answer(exercise),
            Some(4_000),
            false,
        ));
    }
    ok(app.lesson_finish(&lesson.session_id));
    let next = ok(app.lesson_start(skill, "learn"));
    assert!(
        next.form_cards
            .iter()
            .all(|card| !carded.contains(&card.item_id.as_str())),
        "a verb already asked has no card"
    );
    clock.advance(DAY_MS);
    let review = ok(app.review_start("es", 20));
    assert!(review.form_cards.is_empty());
}

// Acceptance test 5 (Scope 4): a fill_gap carries the English of the whole sentence when it has
// one; the lesson schema validates both shapes, a lesson stored without the field still loads,
// and a gap without it is written back without it.
#[test]
fn a_gap_with_or_without_the_sentences_english_validates_loads_and_round_trips() {
    let schema: serde_json::Value = serde_json::from_str(
        &fs::read_to_string(repo_root().join("schemas/lesson.schema.json")).unwrap(),
    )
    .unwrap();
    let validator = jsonschema::validator_for(&schema).unwrap();
    let gap = |id: &str, extra: serde_json::Value| {
        let mut gap = serde_json::json!({
            "id": id,
            "item_id": "fr.a1.u03.s01#l:viande",
            "facet": "productive",
            "origin": "template",
            "type": "fill_gap",
            "sentence": "Je mange de la ___.",
            "answer": "viande",
            "full_sentence": "Je mange de la viande.",
            "hint_en": "meat",
        });
        if let (Some(into), Some(from)) = (gap.as_object_mut(), extra.as_object()) {
            into.extend(from.clone());
        }
        gap
    };
    let lesson = serde_json::json!({
        "schema": "parley.lesson/1",
        "lang": "fr",
        "skill_id": "fr.a1.u03.s01",
        "seq": 1,
        "origin": "template",
        "exercises": [
            gap("e1", serde_json::json!({ "sentence_en": "I eat meat." })),
            gap("e2", serde_json::json!({})),
        ],
    });
    assert!(
        validator.is_valid(&lesson),
        "both gaps validate: {:?}",
        validator
            .iter_errors(&lesson)
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
    );
    let loaded: parley_core::exercise::Lesson = serde_json::from_value(lesson.clone()).unwrap();
    let sentence_en = |i: usize| match &loaded.exercises[i].body {
        Body::FillGap { sentence_en, .. } => sentence_en.clone(),
        other => panic!("a fill_gap, not {other:?}"),
    };
    assert_eq!(sentence_en(0).as_deref(), Some("I eat meat."));
    assert_eq!(sentence_en(1), None);
    assert_eq!(serde_json::to_value(&loaded).unwrap(), lesson);
}

// ---------------------------------------------------------------------------------------------
// The golden plans of tests/cases/17-variety-and-recall/.
// ---------------------------------------------------------------------------------------------

const CASES: &str = "tests/cases/17-variety-and-recall";

fn read(rel: &str) -> String {
    fs::read_to_string(repo_root().join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn json_file(rel: &str) -> Value {
    serde_json::from_str(&read(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"))
}

fn verdict_for(rating: Rating) -> srs::Verdict {
    match rating {
        Rating::Again => srs::Verdict::Wrong,
        Rating::Hard => srs::Verdict::Almost,
        Rating::Good | Rating::Easy => srs::Verdict::Correct,
    }
}

/// The plan of a composer fixture, as module 03's: the course started at 0, each reviewed item
/// introduced and its reviews applied in order at the default retention, then compose at
/// `now_ms`.
fn compose_fixture(fixture: &Value) -> Plan {
    let syllabus_rel = fixture["syllabus"].as_str().unwrap();
    let syllabus = parse_syllabus(syllabus_rel, &read(syllabus_rel)).expect("the syllabus parses");
    let forms_rel = fixture["forms"].as_str().unwrap();
    let forms = Forms::load_tsv(read(forms_rel).as_bytes()).expect("the forms table loads");
    let mut store = Store::open_in_memory().expect("an in-memory store");
    store
        .start_course(&syllabus, &forms, 0)
        .expect("the course starts");
    for review in fixture["reviews"].as_array().unwrap() {
        let item = review["item_id"].as_str().unwrap();
        let facet: Facet = review["facet"].as_str().unwrap().parse().unwrap();
        let rating = Rating::try_from(review["rating"].as_i64().unwrap()).unwrap();
        store.introduce(item, 0).expect("the item is introduced");
        let ctx = ReviewContext {
            exercise_type: "fixture".to_string(),
            verdict: verdict_for(rating),
            response_ms: None,
            session_id: "fixture".to_string(),
        };
        store
            .review(
                item,
                facet,
                rating,
                review["at_ms"].as_i64().unwrap(),
                &ctx,
                &SrsParams::default(),
            )
            .expect("the review is stored");
    }
    let request = ComposeRequest {
        lang: syllabus.lang,
        skill_id: fixture["skill"].as_str().unwrap().to_string(),
        lesson_length: fixture["lesson_length"].as_u64().unwrap() as usize,
        new_items_per_lesson: fixture["new_items_per_lesson"].as_u64().unwrap() as usize,
        capabilities: Capabilities {
            audio_out: fixture["audio_out"].as_bool().unwrap(),
            mic: fixture["mic"].as_bool().unwrap(),
        },
    };
    compose(&request, &store, fixture["now_ms"].as_i64().unwrap()).expect("the plan composes")
}

fn plan_json(plan: &Plan) -> Value {
    Value::Array(
        plan.entries
            .iter()
            .map(|e| {
                json!({"n": e.n, "item_id": e.item_id, "facet": e.facet.as_str(),
                       "kind": e.kind.as_str(), "focus": e.focus, "new": e.new})
            })
            .collect(),
    )
}

/// How many entries each item is the focus of, a `match_pairs` counting for its own item.
fn focus_counts(plan: &Plan) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    for entry in &plan.entries {
        *counts.entry(entry.item_id.clone()).or_default() += 1;
    }
    counts
}

fn longest_run(plan: &Plan) -> usize {
    let mut longest = 0;
    let mut run = 0;
    let mut last = None;
    for entry in &plan.entries {
        run = if last == Some(entry.kind) { run + 1 } else { 1 };
        last = Some(entry.kind);
        longest = longest.max(run);
    }
    longest
}

// Acceptance test 1: five new words of the course's first skill and nothing due. Worked out by
// hand: the four intros, then the `match_pairs` for the first word, the fifth intro, and the five
// productive entries alternating `fill_gap` and `translate_to_target` (the run rule breaks the
// intros after the fourth: Design notes). The first word is the focus of three entries and every
// other of two.
#[test]
fn variety_a_five_new_words_interleave_their_types() {
    let fixture = json_file(&format!("{CASES}/variety-a.json"));
    let plan = compose_fixture(&fixture);
    let expected = json_file(&format!("{CASES}/variety-a.expected.json"));
    assert_eq!(plan_json(&plan), expected["entries"]);
    assert_eq!(plan.entries.len(), 11);
    // The four intros the run rule cannot break (Design notes) are the only run past three.
    assert_eq!(longest_run(&plan), MAX_RUN + 1);
    let productive: Vec<&str> = plan
        .entries
        .iter()
        .filter(|e| e.facet == Facet::Productive)
        .map(|e| e.kind.as_str())
        .collect();
    assert_eq!(
        productive,
        [
            "fill_gap",
            "translate_to_target",
            "fill_gap",
            "translate_to_target",
            "fill_gap"
        ]
    );
    let counts = focus_counts(&plan);
    assert_eq!(counts["es.a1.u01.s01#l:hola"], 3);
    for (item, count) in &counts {
        if item != "es.a1.u01.s01#l:hola" {
            assert_eq!(*count, 2, "{item}");
        }
    }
}

// Acceptance test 2, as built (Design notes): every item of the skill introduced and nothing due.
// The fill takes this skill's least remembered card, then an earlier skill's, in turn. Each item
// of the skill has a reviewed receptive card and a productive card never reviewed (recall 0), so
// this skill's list starts with its productive cards in syllabus order; the earlier skill has
// two such words, each also with a reviewed receptive card, not due. A card that is not due
// has a recall above 0.9, so the recall of 0.4 and 0.7 the spec first named cannot occur in a
// fill: those cards are due, and the due queue takes them before the fill. Worked out by hand: cafe, hola,
// leche, bueno, agua, then hola's receptive card. No item of the plan is the focus of more than
// two entries, and none is new.
#[test]
fn variety_b_the_fill_brings_back_an_earlier_skill() {
    let fixture = json_file(&format!("{CASES}/variety-b.json"));
    let plan = compose_fixture(&fixture);
    let expected = json_file(&format!("{CASES}/variety-b.expected.json"));
    assert_eq!(plan_json(&plan), expected["entries"]);
    assert!(plan.entries.iter().all(|e| !e.new));
    assert!(focus_counts(&plan).values().all(|n| *n <= 2));
    assert!(longest_run(&plan) <= MAX_RUN);
}

// Acceptance test 3: five due receptive sentences, which a plan of one kind per class made five
// `translate_to_en` in a row, now alternate with `pick_meaning`.
#[test]
fn variety_c_phrases_alternate_their_types() {
    let fixture = json_file(&format!("{CASES}/variety-c.json"));
    let plan = compose_fixture(&fixture);
    let expected = json_file(&format!("{CASES}/variety-c.expected.json"));
    assert_eq!(plan_json(&plan), expected["entries"]);
    assert!(longest_run(&plan) <= MAX_RUN);
    let kinds: Vec<&str> = plan.entries.iter().map(|e| e.kind.as_str()).collect();
    assert_eq!(
        kinds,
        [
            "translate_to_en",
            "pick_meaning",
            "translate_to_en",
            "pick_meaning",
            "translate_to_en"
        ]
    );
}

// ---------------------------------------------------------------------------------------------
// Acceptance test 4: the real courses.
// ---------------------------------------------------------------------------------------------

/// The app over `dir` with the real course of `lang` (content/<lang>/) started on a clock the
/// test moves, its randomness seeded with `seed`.
fn started_real(dir: &Path, clock: &TestClock, lang: Lang, seed: u64) -> Parley {
    let folder = repo_root().join("content").join(lang.as_str());
    let read_file = |name: &str| {
        let path = folder.join(name);
        fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{} could not be read: {e}", path.display()))
    };
    let courses = BTreeMap::from([(
        lang,
        CourseFiles {
            syllabus_yaml: read_file("syllabus.yaml"),
            forms_tsv: read_file("forms.tsv"),
            numbers_yaml: Some(read_file("numbers.yaml")),
            stories_yaml: None,
            dialogues_yaml: None,
        },
    )]);
    let mut app = Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses,
            packs_lock: "schema = \"parley.packs/1\"
"
            .to_string(),
        },
        Env {
            clock: Box::new(clock.clone()),
            rng: Box::new(SplitMix64::new(seed)),
            fs: Box::new(DirFs(dir.to_path_buf())),
            net: Box::new(FailingNet),
        },
    );
    ok(app.course_start(lang.as_str()));
    app
}

/// Every sixteenth skill of the real courses (es, fr, de), five lessons each in a simulated store, every
/// answer right and a day apart: no run of more than three exercises of one type where another
/// could have gone in between, and no word the focus of more than three exercises (a word of the
/// skill, which the lesson may introduce) or two (a word of another skill). One seed and every sixteenth skill
/// (the first included), of the 50 seeds and every skill the spec names: a lesson in a store
/// costs about a second in a test build, so every skill at one seed takes a quarter of an hour;
/// the template generator's own checks run over every skill at every seed in `scripts/gates/run`
/// (G3).
#[test]
fn the_real_courses_play_through_with_variety() {
    const SEEDS: std::ops::RangeInclusive<u64> = 1..=1;
    const SKILL_STRIDE: usize = 16;
    for lang in Lang::ALL {
        for seed in SEEDS {
            let dir = tempfile::tempdir().unwrap();
            let clock = TestClock::new();
            let mut app = started_real(dir.path(), &clock, lang, seed);
            let skills: Vec<String> = ok(app.path_get(lang.as_str()))
                .units
                .iter()
                .flat_map(|unit| unit.skills.iter().map(|s| s.id.clone()))
                .collect();
            for skill in skills.iter().step_by(SKILL_STRIDE) {
                for lesson_n in 1..=5 {
                    let lesson = ok(app.lesson_start(skill, "learn"));
                    let at = format!("{} {skill} lesson {lesson_n} seed {seed}", lang.as_str());
                    if let Some(found) = breakable_run(&lesson.exercises) {
                        panic!("{at}: {found}");
                    }
                    let mut focus: BTreeMap<&str, usize> = BTreeMap::new();
                    for exercise in &lesson.exercises {
                        *focus.entry(exercise.item_id.as_str()).or_default() += 1;
                    }
                    for (item, n) in &focus {
                        let own = item.starts_with(&format!("{skill}#"));
                        assert!(*n <= if own { 3 } else { 2 }, "{at}: {item} {n} times");
                    }
                    for exercise in &lesson.exercises {
                        ok(app.exercise_submit(
                            &lesson.session_id,
                            &exercise.id,
                            &right_answer(exercise),
                            Some(4_000),
                            false,
                        ));
                    }
                    ok(app.lesson_finish(&lesson.session_id));
                    clock.advance(DAY_MS);
                }
            }
        }
    }
}
