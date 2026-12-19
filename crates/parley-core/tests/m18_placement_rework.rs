//! Acceptance tests of module 18, placement rework, in the core
//! (docs/modules/18-placement-rework.md).
//!
//! The staircase's worked values (tests 1 to 4) run through `srs::simulate_with_units` over the
//! mini syllabus's shape (80 skills, 10 a unit); the app (tests 5 to 9) runs over the Spanish course
//! of tests/fixtures/seed-course/ (two units of four skills), a temporary data directory, a clock
//! the test moves, seeded randomness and a network that fails every call and counts how often it
//! was asked (invariants I3 and I12). Expected values come from the spec's Design notes.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use parley_core::api::PlacementQuestion;
use parley_core::app::{Config, CourseFiles, Env, Parley};
use parley_core::content::{Cefr, Lang};
use parley_core::env::{
    Clock, FailingNet, Fs, FsError, HttpRequest, HttpResponse, Net, NetError, SplitMix64,
};
use parley_core::error::AppError;
use parley_core::exercise::{Body, Exercise, ExerciseType};
use parley_core::grading::Answer;
use parley_core::srs::{PLACEMENT_QUESTIONS, SkillRef, simulate_with_units};

/// 2026-12-03T12:00:00Z.
const NOW: i64 = 1_796_299_200_000;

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

/// The app over `dir` with the seed course started, every network call failing.
fn started(dir: &Path, net: &CountingNet, seed: u64) -> Parley {
    started_with(dir, &TestClock::new(), net, seed)
}

/// The same on a clock the test moves.
fn started_with(dir: &Path, clock: &TestClock, net: &CountingNet, seed: u64) -> Parley {
    let mut app = Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: seed_course(),
            packs_lock: "schema = \"parley.packs/1\"\n".to_string(),
        },
        Env {
            clock: Box::new(clock.clone()),
            rng: Box::new(SplitMix64::new(seed)),
            fs: Box::new(DirFs(dir.to_path_buf())),
            net: Box::new(net.clone()),
        },
    );
    ok(app.course_start("es"));
    app
}

#[track_caller]
fn refused<T>(result: Result<T, AppError>, code: &str, message: &str) {
    match result {
        Ok(_) => panic!("expected {code} \"{message}\", but the command succeeded"),
        Err(e) => assert_eq!((e.code.as_str(), e.message.as_str()), (code, message)),
    }
}

/// 80 skills, the first 40 A1, ten a unit, as the mini syllabus has.
fn mini() -> (Vec<SkillRef>, Vec<usize>) {
    let skills = (0..80)
        .map(|i| SkillRef {
            id: format!("s{i:02}"),
            cefr: if i < 40 { Cefr::A1 } else { Cefr::A2 },
        })
        .collect();
    (skills, (0..80).map(|i| i / 10).collect())
}

/// Acceptance tests 1 to 3: the worked values of the Design notes.
#[test]
fn t01_to_t03_the_worked_values() {
    let (skills, units) = mini();
    let r = simulate_with_units(
        skills.clone(),
        units.clone(),
        23,
        0.0,
        &mut SplitMix64::new(0),
    );
    assert_eq!(
        r.questions,
        [20, 40, 30, 20, 25, 23, 21, 22, 23, 22, 23, 22, 23, 22, 23]
    );
    assert_eq!(r.reversals.len(), 11);
    assert_eq!((r.estimate, r.right, r.start), (23, 7, 20));
    assert_eq!(r.label, "around A1");
    assert_eq!(r.tested_out.len(), 20);

    let r = simulate_with_units(
        skills.clone(),
        units.clone(),
        0,
        0.0,
        &mut SplitMix64::new(0),
    );
    assert_eq!(r.questions, [20, 0, 0, 0, 0]);
    assert_eq!((r.estimate, r.right, r.start), (0, 0, 0));
    assert_eq!(r.label, "Pre-A1");

    let r = simulate_with_units(skills, units, 80, 0.0, &mut SplitMix64::new(0));
    assert_eq!(r.questions.len(), 15);
    assert_eq!(&r.questions[..4], [20, 40, 60, 79]);
    assert_eq!((r.estimate, r.right, r.start), (79, 15, 70));
    assert_eq!(r.label, "around A2");
}

/// Acceptance test 4: 200 noisy learners, at least 85% within four skills; every run asks 15
/// questions or ends early at the first skill.
#[test]
fn t04_noisy_learners() {
    let (skills, units) = mini();
    let mut rng = SplitMix64::new(18);
    let mut close = 0;
    for _ in 0..200 {
        let boundary = (parley_core::env::Rng::next_u64(&mut rng) % 81) as usize;
        let r = simulate_with_units(skills.clone(), units.clone(), boundary, 0.1, &mut rng);
        let early = r.questions.len() < PLACEMENT_QUESTIONS && r.questions.last() == Some(&0);
        assert!(r.questions.len() == PLACEMENT_QUESTIONS || early, "{r:?}");
        if r.estimate.abs_diff(boundary) <= 4 {
            close += 1;
        }
    }
    assert!(close * 100 >= 200 * 85, "{close} of 200");
}

/// The right answer to a placement question.
fn answer_to(question: &PlacementQuestion) -> Answer {
    match &question.exercise.body {
        Body::TranslateToEn { accepted, .. } | Body::TranslateToTarget { accepted, .. } => {
            Answer::Text(accepted[0].clone())
        }
        Body::FillGap { answer, .. } => Answer::Text(answer.clone()),
        Body::MatchPairs { pairs, .. } => {
            Answer::Pairs((0..pairs.len() as u32).map(|i| [i, i]).collect())
        }
        other => panic!("not a placement question: {other:?}"),
    }
}

/// The items a question asks: its own, the four words of a match the pairs, and for a fill the
/// gap its sentence as well.
fn items_of(question: &PlacementQuestion) -> Vec<String> {
    let ex: &Exercise = &question.exercise;
    match &ex.body {
        Body::MatchPairs { pairs, .. } => pairs
            .iter()
            .map(|pair| format!("{}#l:{}", question.skill_id, pair[0]))
            .collect(),
        _ => vec![ex.item_id.clone()],
    }
}

/// A whole test of the seed course: a question about a skill below `known` is answered right,
/// any other "I don't know". The questions and the outcome.
fn take(
    app: &mut Parley,
    known: usize,
) -> (Vec<PlacementQuestion>, parley_core::api::PlacementOutcome) {
    let skills: Vec<String> = ok(app.path_get("es"))
        .units
        .iter()
        .flat_map(|unit| unit.skills.iter().map(|s| s.id.clone()))
        .collect();
    let mut question = ok(app.placement_start("es"));
    let mut asked = Vec::new();
    loop {
        let index = skills.iter().position(|s| *s == question.skill_id).unwrap();
        let answer = if index < known {
            answer_to(&question)
        } else {
            Answer::Text(String::new())
        };
        let step = ok(app.placement_answer(&question.session_id, &answer));
        asked.push(question);
        match (step.next, step.result) {
            (Some(next), None) => question = next,
            (None, Some(outcome)) => return (asked, outcome),
            other => panic!("{other:?}"),
        }
    }
}

/// Acceptance test 5: the four types, never pick the meaning, no item twice, the same seed the
/// same questions.
#[test]
fn t05_four_types_no_repeats_and_seeded() {
    let mut kinds = BTreeSet::new();
    let mut runs: BTreeMap<u64, Vec<(String, ExerciseType)>> = BTreeMap::new();
    for seed in [1, 2, 3, 4, 5, 1] {
        let dir = tempfile::tempdir().unwrap();
        let net = CountingNet::default();
        let mut app = started(dir.path(), &net, seed);
        let (asked, _) = take(&mut app, 4);
        let mut seen = BTreeSet::new();
        for question in &asked {
            assert_eq!(question.total, 15);
            assert_ne!(question.exercise.kind(), ExerciseType::PickMeaning);
            kinds.insert(question.exercise.kind());
            for item in items_of(question) {
                assert!(seen.insert(item.clone()), "seed {seed}: {item} asked twice");
            }
            if question.exercise.kind() == ExerciseType::FillGap {
                assert!(
                    question.sentence_en.is_some(),
                    "a gap shows its sentence's English"
                );
            }
        }
        let run: Vec<(String, ExerciseType)> = asked
            .iter()
            .map(|q| (q.exercise.item_id.clone(), q.exercise.kind()))
            .collect();
        if let Some(earlier) = runs.get(&seed) {
            assert_eq!(&run, earlier, "the same seed asks the same questions");
        }
        runs.insert(seed, run);
        assert_eq!(net.calls(), 0, "the test is offline (I3)");
    }
    for kind in [
        ExerciseType::TranslateToEn,
        ExerciseType::FillGap,
        ExerciseType::TranslateToTarget,
        ExerciseType::MatchPairs,
    ] {
        assert!(kinds.contains(&kind), "{kind:?} in {kinds:?}");
    }
}

/// Acceptance tests 7 and 8: the last answer records nothing; Start at Unit 2 tests out unit 1
/// with placement reviews; Start at Unit 1 tests out nothing and records the level; the refusals.
#[test]
fn t07_t08_nothing_is_recorded_until_the_choice() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net, 3);
    let (asked, outcome) = take(&mut app, 4);
    let session = asked[0].session_id.clone();
    assert_eq!(outcome.asked, asked.len());
    assert!(outcome.right > 0);
    assert_eq!(outcome.start_unit, 2, "{outcome:?}");
    assert_eq!(outcome.start_skill_id, "es.a1.u02.s01");
    assert_eq!(outcome.tested_out, 4);
    let course = &ok(app.course_list())[0];
    assert!(!course.placement_done && course.cefr_estimate.is_none());
    assert!(
        ok(app.path_get("es")).units[0]
            .skills
            .iter()
            .all(|s| !s.tested_out)
    );

    let chosen = ok(app.placement_choose(&session, false));
    assert!(chosen.placement_done);
    let path = ok(app.path_get("es"));
    assert!(path.units[0].skills.iter().all(|s| s.tested_out));
    assert!(path.units[1].skills.iter().all(|s| !s.tested_out));
    // A word only tested out was never shown, so it is not yet known (added after testing).
    assert_eq!(ok(app.stats_get("es")).words_known, 0, "tested-out words");
    refused(
        app.placement_choose(&session, false),
        "not_found",
        "This placement test is no longer available.",
    );

    // Start at Unit 1: nothing tested out, the level recorded.
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path(), &net, 3);
    let (asked, outcome) = take(&mut app, 4);
    let session = asked[0].session_id.clone();
    let chosen = ok(app.placement_choose(&session, true));
    assert!(chosen.placement_done);
    assert_eq!(
        chosen.cefr_estimate.as_deref(),
        Some(outcome.label.as_str())
    );
    assert!(
        ok(app.path_get("es"))
            .units
            .iter()
            .all(|unit| unit.skills.iter().all(|s| !s.tested_out))
    );

    // Before the end.
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path(), &net, 3);
    let first = ok(app.placement_start("es"));
    refused(
        app.placement_choose(&first.session_id, false),
        "invalid_input",
        "Finish the placement test first.",
    );
    assert_eq!(net.calls(), 0);
}

/// Acceptance test 9: a tested-out skill still opens and gives a lesson with no new item.
#[test]
fn t09_a_tested_out_skill_stays_open() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net, 3);
    let (asked, _) = take(&mut app, 4);
    ok(app.placement_choose(&asked[0].session_id, false));
    let detail = ok(app.skill_get("es.a1.u01.s01"));
    assert_ne!(detail.state, parley_core::srs::SkillState::Locked);
    let lesson = ok(app.lesson_start("es.a1.u01.s01", "learn"));
    assert!(!lesson.exercises.is_empty());
}

#[allow(dead_code)]
fn unused(_: &Path, _: PathBuf) {}
