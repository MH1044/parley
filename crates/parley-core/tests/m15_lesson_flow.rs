//! Acceptance tests of module 15, lesson flow, in the core (docs/modules/15-lesson-flow.md).
//!
//! The app runs over the Spanish course of tests/fixtures/seed-course/, a temporary data directory,
//! a fixed clock, seeded randomness and a network that fails every call (invariant I3). Expected
//! values come from the spec (Interfaces, Design notes and Acceptance tests) and modules 02 and 03.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use parley_core::app::{Config, CourseFiles, Env, Parley};
use parley_core::content::Lang;
use parley_core::env::{Clock, FailingNet, Fs, FsError, SplitMix64};
use parley_core::error::AppError;
use parley_core::exercise::{Body, Exercise, LessonSummary};
use parley_core::game::{goal_crossed, lessons_about, minutes_for};
use parley_core::grading::Answer;

/// 2026-12-03T12:00:00Z.
const NOW: i64 = 1_796_299_200_000;
const GREETINGS: &str = "es.a1.u01.s01";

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
        },
    )])
}

/// The app over `dir` with the seed course started, every network call failing.
fn started(dir: &Path) -> Parley {
    let mut app = Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: seed_course(),
            packs_lock: "schema = \"parley.packs/1\"\n".to_string(),
        },
        Env {
            clock: Box::new(FixedClock),
            rng: Box::new(SplitMix64::new(15)),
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

/// Plays one lesson of `skill` to its end, every answer right.
fn finish_lesson(app: &mut Parley, skill: &str) -> LessonSummary {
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
    ok(app.lesson_finish(&lesson.session_id))
}

// ---------------------------------------------------------------------------------------------
// Acceptance tests.
// ---------------------------------------------------------------------------------------------

/// Acceptance test 1: about how many lessons, and minutes.
#[test]
fn t01_lessons_about_and_minutes() {
    assert_eq!(lessons_about(17, 0, 5, 0), 4);
    assert_eq!(lessons_about(17, 5, 5, 1), 4);
    assert_eq!(lessons_about(17, 17, 5, 4), 5);
    assert_eq!(minutes_for(12), 2);
    assert_eq!(minutes_for(6), 1);
    assert_eq!(minutes_for(20), 4);
}

/// Acceptance test 2: the path's next lesson is the first skill's lesson 1, then lesson 2.
#[test]
fn t02_the_path_names_the_next_lesson() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let path = ok(app.path_get("es"));
    let next = path.next.expect("a new course has a next lesson");
    assert_eq!(next.skill_id, GREETINGS);
    assert_eq!(next.skill_title, "Greetings");
    assert_eq!(
        (next.unit_n, next.lesson_n, next.first_lesson),
        (1, 1, true)
    );
    assert_eq!(next.minutes, 2, "12 exercises take about 2 minutes");
    let detail = ok(app.skill_get(GREETINGS));
    assert_eq!((detail.lesson_n, detail.minutes), (1, 2));
    assert_eq!(detail.lessons_about, next.lessons_about);

    finish_lesson(&mut app, GREETINGS);
    let next = ok(app.path_get("es"))
        .next
        .expect("Greetings still comes next");
    assert_eq!(next.skill_id, GREETINGS);
    assert_eq!((next.lesson_n, next.first_lesson), (2, false));
    assert_eq!(ok(app.skill_get(GREETINGS)).lesson_n, 2);
}

/// A lesson quit before its end is not finished: the skill's page still comes first next time
/// (Design notes, "First lesson").
#[test]
fn t02b_a_quit_first_lesson_still_opens_on_the_page() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let lesson = ok(app.lesson_start(GREETINGS, "learn"));
    let first = &lesson.exercises[0];
    ok(app.exercise_submit(
        &lesson.session_id,
        &first.id,
        &right_answer(first),
        Some(4_000),
        false,
    ));
    let next = ok(app.path_get("es")).next.unwrap();
    assert_eq!((next.lesson_n, next.first_lesson), (1, true));
}

/// Acceptance test 8: the goal is crossed by exactly one session of the day.
#[test]
fn t08_goal_crossing() {
    assert!(
        goal_crossed(27, 12, 20),
        "a day at 15 XP and a session of 12"
    );
    assert!(!goal_crossed(39, 12, 20), "the next session of the day");
    assert!(goal_crossed(25, 25, 20), "a first session of 25");
    assert!(!goal_crossed(19, 19, 20), "a session that ends at 19");

    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let first = finish_lesson(&mut app, GREETINGS);
    assert!(
        first.xp >= 20,
        "a lesson of right answers earns at least 20 XP"
    );
    assert!(
        first.goal_reached_now,
        "the first lesson of the day crosses a 20 XP goal"
    );
    assert_eq!((first.daily_xp, first.goal_xp), (first.xp, 20));
    let second = finish_lesson(&mut app, GREETINGS);
    assert!(!second.goal_reached_now, "only once a day");
    assert_eq!(second.daily_xp, first.xp + second.xp);
}
