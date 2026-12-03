//! Acceptance tests of module 16, quiet without voice or AI, in the core
//! (docs/modules/16-quiet-without-voice-or-ai.md).
//!
//! The app runs over the Spanish course of tests/fixtures/seed-course/, a temporary data directory,
//! a fixed clock, seeded randomness and a network that fails every call and counts how often it
//! was asked (invariant I3). Expected values come from the spec and the seed course's syllabus.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use parley_core::app::{Config, CourseFiles, Env, Parley};
use parley_core::content::Lang;
use parley_core::env::{
    Clock, FailingNet, Fs, FsError, HttpRequest, HttpResponse, Net, NetError, SplitMix64,
};
use parley_core::error::AppError;
use parley_core::exercise::{Body, Exercise};
use parley_core::grading::{Answer, Verdict};

/// 2026-12-03T12:00:00Z.
const NOW: i64 = 1_796_299_200_000;
const GREETINGS: &str = "es.a1.u01.s01";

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
        },
    )])
}

/// The app over `dir` with the seed course started, every network call failing.
fn started(dir: &Path, net: &CountingNet) -> Parley {
    started_with(dir, &TestClock::new(), net)
}

/// The same on a clock the test moves.
fn started_with(dir: &Path, clock: &TestClock, net: &CountingNet) -> Parley {
    let mut app = Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: seed_course(),
            packs_lock: "schema = \"parley.packs/1\"
"
            .to_string(),
        },
        Env {
            clock: Box::new(clock.clone()),
            rng: Box::new(SplitMix64::new(16)),
            fs: Box::new(DirFs(dir.to_path_buf())),
            net: Box::new(net.clone()),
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

#[track_caller]
fn refused<T>(result: Result<T, AppError>, code: &str, message: &str) {
    match result {
        Ok(_) => panic!("expected {code} \"{message}\", but the command succeeded"),
        Err(e) => assert_eq!((e.code.as_str(), e.message.as_str()), (code, message)),
    }
}

/// Acceptance test 10: Explain from the notes, with no client and no request.
#[test]
fn t10_explain_notes_gives_the_answer_the_meaning_and_the_note() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    let lesson = ok(app.lesson_start(GREETINGS, "learn"));
    let pick = lesson
        .exercises
        .iter()
        .find(|ex| matches!(ex.body, Body::PickMeaning { .. }))
        .expect("a first lesson opens with pick-the-meaning exercises");
    let Body::PickMeaning {
        options,
        answer_index,
        ..
    } = &pick.body
    else {
        unreachable!()
    };
    let wrong = (answer_index + 1) % options.len() as u32;
    let grade = ok(app.exercise_submit(
        &lesson.session_id,
        &pick.id,
        &Answer::Choice(wrong),
        Some(3_000),
        false,
    ));
    assert_eq!(grade.verdict, Verdict::Wrong);
    let notes = ok(app.explain_notes(&lesson.session_id, &pick.id));
    assert_eq!(notes.answer, options[*answer_index as usize]);
    let word = notes
        .word
        .expect("a vocabulary item gives its word and meaning");
    assert_eq!(word.en, notes.answer, "the meaning is the right option");
    assert_eq!(notes.skill_title, "Greetings");
    let syllabus =
        fs::read_to_string(repo_root().join("tests/fixtures/seed-course/es/syllabus.yaml"))
            .unwrap();
    if let Some(note) = &notes.grammar_note {
        assert!(
            syllabus.contains(note.split_whitespace().next().unwrap()),
            "the skill's own note"
        );
    }

    // A correct answer has nothing to explain.
    let other = lesson
        .exercises
        .iter()
        .find(|ex| ex.id != pick.id && matches!(ex.body, Body::PickMeaning { .. }))
        .expect("a second pick-the-meaning exercise");
    ok(app.exercise_submit(
        &lesson.session_id,
        &other.id,
        &right_answer(other),
        Some(3_000),
        false,
    ));
    refused(
        app.explain_notes(&lesson.session_id, &other.id),
        "invalid_input",
        "Explanations are available after an answer that was almost right or wrong.",
    );
    refused(
        app.explain_notes(&lesson.session_id, "no-such-exercise"),
        "not_found",
        "This exercise is no longer available.",
    );
    refused(
        app.explain_notes("no-such-session", &pick.id),
        "not_found",
        "This exercise is no longer available.",
    );
    assert_eq!(net.calls(), 0, "nothing was sent (I3)");
}
