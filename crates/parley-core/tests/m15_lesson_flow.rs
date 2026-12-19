//! Acceptance tests of module 15, lesson flow, in the core (docs/modules/15-lesson-flow.md).
//!
//! The app runs over the Spanish course of tests/fixtures/seed-course/, a temporary data directory,
//! a fixed clock, seeded randomness and a network that fails every call (invariant I3). Expected
//! values come from the spec (Interfaces, Design notes and Acceptance tests) and modules 02 and 03.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};

use parley_core::app::{Config, CourseFiles, Env, Parley};
use parley_core::content::Lang;
use parley_core::env::{Clock, FailingNet, Fs, FsError, SplitMix64};
use parley_core::error::AppError;
use parley_core::exercise::{Body, Exercise, LessonSummary};
use parley_core::game::{goal_crossed, lessons_about, minutes_for};
use parley_core::grading::Answer;
use parley_core::srs::SkillState;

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

/// The app over `dir` with the seed course started, every network call failing.
fn started(dir: &Path) -> Parley {
    started_with(dir, &TestClock::new())
}

/// The same on a clock the test moves.
fn started_with(dir: &Path, clock: &TestClock) -> Parley {
    let mut app = Parley::new(
        Config {
            data_dir: dir.to_path_buf(),
            courses: seed_course(),
            packs_lock: "schema = \"parley.packs/1\"\n".to_string(),
        },
        Env {
            clock: Box::new(clock.clone()),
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

/// Acceptance test 11: the lesson that takes its skill to Mastered says so once; the next lesson
/// of the mastered skill does not. With the clock fixed, a reviewed card's recall is certain, so
/// the skill is mastered by the lesson that reviews its last item.
#[test]
fn t11_skill_mastered_is_marked_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let mut mastered_at = None;
    for n in 1..=10 {
        let summary = finish_lesson(&mut app, GREETINGS);
        let skill = summary.skill.expect("a lesson reports its skill");
        assert_eq!(
            (skill.id.as_str(), skill.title.as_str()),
            (GREETINGS, "Greetings")
        );
        if skill.mastered_now {
            assert_eq!(skill.state_after, SkillState::Mastered);
            assert_ne!(skill.state_before, SkillState::Mastered);
            assert_eq!(
                skill.can_now,
                "You can now say hello and goodbye and ask how someone is."
            );
            mastered_at = Some(n);
            break;
        }
    }
    let n = mastered_at.expect("Greetings is mastered within ten lessons");
    assert!(n > 1, "the first lesson does not introduce every item");
    let again = finish_lesson(&mut app, GREETINGS).skill.unwrap();
    assert_eq!(again.state_before, SkillState::Mastered);
    assert!(
        !again.mastered_now,
        "a skill already mastered is not marked again"
    );
}

/// Acceptance test 13: "1 more lesson to master {skill}." is said by the lesson after which the
/// next lesson, answered right, masters the skill, and by no other: the first lesson of Greetings
/// leaves more words than the next lesson introduces, so it says nothing; the lesson that says it
/// is followed by the one that masters the skill (the clock is fixed, so the reviewed cards stay
/// fresh); and a mastered skill never says it.
#[test]
fn t13_one_more_lesson_to_master_is_said_only_when_it_is_known() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let first = finish_lesson(&mut app, GREETINGS).skill.unwrap();
    assert!(
        !first.one_more_to_master,
        "words are left for later lessons"
    );
    let mut said = false;
    for _ in 0..10 {
        let skill = finish_lesson(&mut app, GREETINGS).skill.unwrap();
        if skill.mastered_now {
            assert!(said, "the lesson before it said one more lesson");
            assert!(!skill.one_more_to_master);
            let again = finish_lesson(&mut app, GREETINGS).skill.unwrap();
            assert!(!again.one_more_to_master, "a mastered skill");
            return;
        }
        assert!(
            !said,
            "one more lesson, and this one did not master the skill"
        );
        said = skill.one_more_to_master;
    }
    panic!("Greetings is mastered within eleven lessons");
}

/// Unit complete: only the lesson that takes the unit's last skill to practised or mastered says
/// "Unit 1 complete: Hello", and names that skill as the story's.
#[test]
fn t11b_the_unit_is_complete_once() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let path = ok(app.path_get("es"));
    let unit = &path.units[0];
    let last = unit.skills.last().unwrap().id.clone();
    let mut completed = Vec::new();
    for skill in unit.skills.iter().map(|s| s.id.clone()).collect::<Vec<_>>() {
        for _ in 0..10 {
            let summary = finish_lesson(&mut app, &skill);
            if let Some(done) = summary.unit_complete {
                completed.push((skill.clone(), done));
            }
            let state = summary.skill.unwrap().state_after;
            if matches!(state, SkillState::Practised | SkillState::Mastered) {
                break;
            }
        }
    }
    assert_eq!(completed.len(), 1, "one lesson completes the unit");
    let (skill, done) = &completed[0];
    assert_eq!(skill, &last);
    assert_eq!((done.n, done.title.as_str()), (1, "Hello"));
    assert_eq!(done.story_skill_id, last);
    assert!(finish_lesson(&mut app, &last).unit_complete.is_none());
}

/// A review's summary reports no skill.
#[test]
fn t11c_a_review_reports_no_skill() {
    let dir = tempfile::tempdir().unwrap();
    let clock = TestClock::new();
    let mut app = started_with(dir.path(), &clock);
    let _ = finish_lesson(&mut app, GREETINGS);
    clock.advance(30 * 86_400_000);
    let review = ok(app.review_start("es", 20));
    assert!(!review.exercises.is_empty(), "a month later, cards are due");
    for exercise in &review.exercises {
        ok(app.exercise_submit(
            &review.session_id,
            &exercise.id,
            &right_answer(exercise),
            Some(4_000),
            false,
        ));
    }
    let summary = ok(app.lesson_finish(&review.session_id));
    assert!(summary.skill.is_none() && summary.unit_complete.is_none());
}

/// The lesson end counts an almost answer as right ("{correct} of {checked} correct"), as PRODUCT
/// F5 counts an accent slip as correct (added after testing, 2026-12-03).
#[test]
fn t04b_an_almost_answer_counts_as_correct() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let lesson = ok(app.lesson_start(GREETINGS, "learn"));
    let mut almost = 0;
    for exercise in &lesson.exercises {
        // A gap or a translation whose answer has an accent, answered without it, is almost
        // (module 17 alternates the two for a lesson's new words).
        let answer = match &exercise.body {
            Body::FillGap { answer, .. } | Body::TranslateToTarget { target: answer, .. }
                if answer.contains('ó') || answer.contains('á') =>
            {
                almost += 1;
                Answer::Text(answer.replace('ó', "o").replace('á', "a"))
            }
            _ => right_answer(exercise),
        };
        ok(app.exercise_submit(
            &lesson.session_id,
            &exercise.id,
            &answer,
            Some(4_000),
            false,
        ));
    }
    let summary = ok(app.lesson_finish(&lesson.session_id));
    assert!(
        almost > 0,
        "the first lesson of Greetings has an answer with an accent"
    );
    assert_eq!(
        summary.correct, summary.checked,
        "every answer was right or almost ({almost} almost)"
    );
}

/// Quit part way (added after testing, 2026-12-03): the three answers checked earn 3 XP, which the
/// day is credited with, but the lesson is not finished: the streak does not start and the
/// skill's first lesson still opens on its page.
#[test]
fn t17b_quitting_part_way_earns_the_checked_answers_xp() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let lesson = ok(app.lesson_start(GREETINGS, "learn"));
    for exercise in &lesson.exercises[..3] {
        ok(app.exercise_submit(
            &lesson.session_id,
            &exercise.id,
            &right_answer(exercise),
            Some(4_000),
            false,
        ));
    }
    let paused = ok(app.lesson_quit(&lesson.session_id));
    assert_eq!((paused.xp, paused.correct, paused.daily_xp), (3, 3, 3));
    let path = ok(app.path_get("es"));
    assert_eq!(
        (path.today_xp, path.streak),
        (3, 0),
        "XP for the day, no streak"
    );
    let next = path.next.unwrap();
    assert!(next.first_lesson, "the lesson was not finished");
    let err = app.lesson_quit(&lesson.session_id).unwrap_err();
    assert_eq!(err.message, "This exercise is no longer available.");
}

/// Acceptance test 6: a first lesson lists the vocabulary it introduced in `learned`, in order,
/// with each word's meaning; an item answered wrong twice is in `to_watch` once; an almost answer
/// is not in it.
#[test]
fn t06_words_learned_and_words_to_watch() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let skill = ok(app.path_get("es")).next_skill_id.unwrap();
    let lesson = ok(app.lesson_start(&skill, "learn"));
    let mut wrong_items: Vec<String> = Vec::new();
    for exercise in &lesson.exercises {
        // Every pick-the-meaning answered with a wrong option; everything else right.
        let answer = match &exercise.body {
            Body::PickMeaning { answer_index, .. } => {
                if !wrong_items.contains(&exercise.item_id) {
                    wrong_items.push(exercise.item_id.clone());
                }
                Answer::Choice((answer_index + 1) % 4)
            }
            _ => right_answer(exercise),
        };
        ok(app.exercise_submit(
            &lesson.session_id,
            &exercise.id,
            &answer,
            Some(4_000),
            false,
        ));
    }
    let summary = ok(app.lesson_finish(&lesson.session_id));
    assert!(!summary.learned.is_empty(), "a first lesson teaches words");
    assert!(
        summary
            .learned
            .iter()
            .all(|line| line.item_id.contains("#l:")
                && !line.target.is_empty()
                && !line.meaning.is_empty())
    );
    let watched: Vec<String> = summary.to_watch.iter().map(|l| l.item_id.clone()).collect();
    assert_eq!(watched, wrong_items, "each wrong item once, in order");
    assert!(summary.to_watch.iter().all(|line| !line.target.is_empty()));
    let expected_minutes =
        (!wrong_items.is_empty()).then(|| minutes_for(2 * wrong_items.len() as u32));
    assert_eq!(summary.practice_minutes, expected_minutes);
}

/// Acceptance test 7: practice_start over two missed items gives their four exercises in a
/// review session, which counts its correct answers and the review's 5 XP; an empty list and an
/// unknown id are refused.
#[test]
fn t07_practice_these_now() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let skill = ok(app.path_get("es")).next_skill_id.unwrap();
    let lesson = ok(app.lesson_start(&skill, "learn"));
    let mut items: Vec<String> = Vec::new();
    for exercise in &lesson.exercises {
        ok(app.exercise_submit(
            &lesson.session_id,
            &exercise.id,
            &right_answer(exercise),
            Some(4_000),
            false,
        ));
        if exercise.item_id.contains("#l:") && !items.contains(&exercise.item_id) && items.len() < 2
        {
            items.push(exercise.item_id.clone());
        }
    }
    ok(app.lesson_finish(&lesson.session_id));
    assert_eq!(items.len(), 2);
    let practice = ok(app.practice_start(&items));
    assert_eq!(practice.kind, "review");
    assert_eq!(practice.exercises.len(), 4);
    let mut asked: Vec<String> = practice
        .exercises
        .iter()
        .map(|e| e.item_id.clone())
        .collect();
    asked.sort();
    asked.dedup();
    let mut expected = items.clone();
    expected.sort();
    assert_eq!(
        asked, expected,
        "both directions of each item, nothing else"
    );
    for exercise in &practice.exercises {
        ok(app.exercise_submit(
            &practice.session_id,
            &exercise.id,
            &right_answer(exercise),
            Some(4_000),
            false,
        ));
    }
    let summary = ok(app.lesson_finish(&practice.session_id));
    assert_eq!(summary.xp, 5 + summary.correct);
    assert!(summary.skill.is_none() && summary.learned.is_empty());

    let err = app.practice_start(&[]).unwrap_err();
    assert_eq!(
        (err.code.as_str(), err.message.as_str()),
        ("invalid_input", "There is nothing to practise.")
    );
    let err = app
        .practice_start(&["es.a1.u01.s01#l:nada".to_string()])
        .unwrap_err();
    assert_eq!(
        (err.code.as_str(), err.message.as_str()),
        ("not_found", "This word is not in the course.")
    );
}

/// The streak on the path and at the lesson end (Top 25 #17 of the test report): the lesson that
/// takes the streak to 7 days earns a freeze and says so, once; the path's week runs Monday to
/// Sunday with today's lesson marked and the days after today to come.
#[test]
fn t17c_the_freeze_earned_and_the_week() {
    let dir = tempfile::tempdir().unwrap();
    let clock = TestClock::new();
    let mut app = started_with(dir.path(), &clock);
    let skill = ok(app.path_get("es")).next_skill_id.unwrap();
    for day in 1..=7 {
        let summary = finish_lesson(&mut app, &skill);
        assert_eq!(summary.freeze_earned, day == 7, "day {day}");
        if day < 7 {
            clock.advance(parley_core::srs::DAY_MS);
        }
    }
    let again = finish_lesson(&mut app, &skill);
    assert!(
        !again.freeze_earned,
        "the second lesson of the day earns nothing more"
    );
    let path = ok(app.path_get("es"));
    assert_eq!(path.week.len(), 7);
    // NOW is a Thursday; six days on is a Wednesday, the week's third day.
    let wednesday = &path.week[2];
    assert!(wednesday.active && !wednesday.future);
    assert!(path.week[3..].iter().all(|day| day.future && !day.active));
    assert!(
        path.week[..3].iter().all(|day| day.active),
        "Monday to today were all practised"
    );
    let monday = path.week[0].local_date;
    assert_eq!(monday.days() + 2, wednesday.local_date.days());
    assert_eq!(
        (monday.days() + 3).rem_euclid(7),
        0,
        "the week starts on a Monday"
    );
}

/// Acceptance test 4 (Scope 3): a lesson names its skill for the header.
#[test]
fn t04c_a_lesson_names_its_skill() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = started(dir.path());
    let skill = ok(app.path_get("es")).next_skill_id.unwrap();
    let title = ok(app.skill_get(&skill)).title;
    let lesson = ok(app.lesson_start(&skill, "learn"));
    assert_eq!(lesson.skill_title.as_deref(), Some(title.as_str()));
    assert!(!title.is_empty());
}
