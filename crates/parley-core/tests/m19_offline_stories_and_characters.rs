//! Acceptance tests of module 19, offline stories and characters, in the core
//! (docs/modules/19-offline-stories-and-characters.md).
//!
//! The rules ST02 to ST11 run over tests/fixtures/stories/valid-es.yaml, two stories written for
//! the Spanish course of tests/fixtures/seed-course/, and over copies of it with one fault each;
//! the app runs over the same course with those stories, a temporary data directory, a fixed
//! clock, seeded randomness and a network that fails every call and counts how often it was asked
//! (invariants I3 and I12). Expected values come from the spec (Interfaces, rules ST01 to ST11).

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use parley_core::app::{Config, CourseFiles, Env, Parley};
use parley_core::content::{
    Forms, Lang, NewWord, Span, Stories, StoryContext, Syllabus, load_numbers, parse_stories,
    parse_syllabus, validate_stories,
};
use parley_core::env::{
    Clock, FailingNet, Fs, FsError, HttpRequest, HttpResponse, Net, NetError, SplitMix64,
};
use parley_core::error::AppError;
use parley_core::exercise::{Body, Exercise, LessonSummary};
use parley_core::grading::{Answer, Verdict};
use parley_core::srs::SkillState;

/// 2026-12-03T12:00:00Z.
const NOW: i64 = 1_796_299_200_000;
const STORIES: &str = "tests/fixtures/stories/valid-es.yaml";
/// The last skill of the seed course's first unit, whose story the unit ends with.
const UNIT_1_LAST: &str = "es.a1.u01.s04";
const UNIT_2_LAST: &str = "es.a1.u02.s04";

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

fn read(relative: &str) -> String {
    fs::read_to_string(repo_root().join(relative))
        .unwrap_or_else(|e| panic!("{relative} could not be read: {e}"))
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
            stories_yaml: Some(read("tests/fixtures/stories/valid-es.yaml")),
            dialogues_yaml: None,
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
            packs_lock: "schema = \"parley.packs/1\"\n".to_string(),
        },
        Env {
            clock: Box::new(clock.clone()),
            rng: Box::new(SplitMix64::new(19)),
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

/// The seed course's syllabus, forms and number words.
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

/// The errors of ST02 to ST11 for parsed stories, with "vale" on the exclude list.
fn errors_of(stories: &Stories) -> Vec<String> {
    let (syllabus, forms, numbers) = seed();
    let exclude = vec!["vale".to_string()];
    let ctx = StoryContext {
        file: "stories.yaml",
        forms: &forms,
        numbers: &numbers,
        exclude: &exclude,
    };
    validate_stories(stories, &syllabus, &ctx).errors
}

fn valid() -> Stories {
    parse_stories("stories.yaml", &read(STORIES)).expect("the valid fixture parses")
}

fn new_word(word: &str, en: &str) -> NewWord {
    NewWord {
        word: word.into(),
        en: vec![en.into()],
    }
}

/// Acceptance test 2: the valid fixture passes every rule.
#[test]
fn t02_the_valid_fixture_passes() {
    assert_eq!(errors_of(&valid()), Vec::<String>::new());
}

/// ST01: a field the schema does not know, a missing one, and text that is not YAML.
#[test]
fn st01_yaml_and_schema() {
    let text = read(STORIES).replace("\ncast:", "\ncast_list:");
    let messages: Vec<String> = parse_stories("stories.yaml", &text)
        .unwrap_err()
        .into_iter()
        .map(|e| e.0)
        .collect();
    assert!(
        messages.contains(&"stories.yaml: /: cast is required".to_string()),
        "{messages:?}"
    );
    assert!(
        messages.contains(&"stories.yaml: /: unknown field cast_list".to_string()),
        "{messages:?}"
    );
    let broken = parse_stories("stories.yaml", "stories: [").unwrap_err();
    assert!(broken[0].0.starts_with("stories.yaml: "), "{broken:?}");
}

/// ST02 to ST05.
#[test]
fn st02_to_st05_the_file_against_the_syllabus() {
    let mut stories = valid();
    stories.lang = Lang::Fr;
    assert_eq!(
        errors_of(&stories),
        ["stories.yaml: lang is \"fr\" but the syllabus is \"es\""]
    );

    let mut stories = valid();
    stories.stories[1].unit = "es.a1.u09".into();
    assert_eq!(
        errors_of(&stories),
        [
            "stories.yaml: unit es.a1.u09 is not in the syllabus",
            "stories.yaml: unit es.a1.u02 has no story",
        ]
    );

    let mut stories = valid();
    stories.stories[1].unit = "es.a1.u01".into();
    let errors = errors_of(&stories);
    assert_eq!(errors[0], "stories.yaml: unit es.a1.u01 is listed twice");
    assert_eq!(errors[1], "stories.yaml: unit es.a1.u02 has no story");

    let mut stories = valid();
    stories.cast[1].name = "Hugo".into();
    assert_eq!(
        errors_of(&stories),
        ["stories.yaml: Hugo is not in the syllabus's names"]
    );
}

/// ST06: paragraph count and word range by level (A1 units 1 and 2: 40 to 90 words).
#[test]
fn st06_shape() {
    let mut stories = valid();
    stories.stories[0].paragraphs.truncate(2);
    for question in &mut stories.stories[0].questions {
        question.paragraph = 0;
    }
    let errors = errors_of(&stories);
    assert!(
        errors.contains(&"es.a1.u01: 2 paragraphs; A1 stories have 3".to_string()),
        "{errors:?}"
    );
    assert!(
        errors
            .iter()
            .any(|e| e.starts_with("es.a1.u01: ")
                && e.ends_with(" words; this story needs 40 to 90")),
        "{errors:?}"
    );
}

/// ST07 and ST08: an untaught word fails, and passes as a new word; a new word's own checks.
#[test]
fn st07_st08_vocabulary() {
    let mut stories = valid();
    stories.stories[0].paragraphs[2].target =
        "Luis habla alemán y francés. Tiene veinte años y un perro. Adiós, Luis, y gracias.".into();
    stories.stories[0].paragraphs[2].en =
        "Luis speaks German and French. He is twenty years old and has a dog. Goodbye, Luis, and thank you.".into();
    assert_eq!(
        errors_of(&stories),
        ["es.a1.u01: \"perro\" is not taught by this unit and is not a new word"]
    );

    stories.stories[0].new_words = vec![new_word("perro", "dog")];
    assert_eq!(
        errors_of(&stories),
        Vec::<String>::new(),
        "listed as a new word"
    );

    stories.stories[0].new_words.push(new_word("hola", "hello"));
    stories.stories[0].new_words.push(new_word("vale", "okay"));
    let errors = errors_of(&stories);
    for expected in [
        "es.a1.u01: \"hola\" is already taught; it is not a new word",
        "es.a1.u01: new word \"vale\" is not in the story",
        "es.a1.u01: \"vale\" is on the exclude list",
    ] {
        assert!(errors.contains(&expected.to_string()), "{errors:?}");
    }

    for word in ["gato", "casa"] {
        stories.stories[0].new_words.push(new_word(word, "thing"));
    }
    let errors = errors_of(&stories);
    assert!(
        errors.contains(&"es.a1.u01: 5 new words; the limit is 4".to_string()),
        "{errors:?}"
    );
}

/// A word a later unit teaches is not yet taught by an earlier unit's story.
#[test]
fn st07_a_later_units_word_is_not_taught_yet() {
    let mut stories = valid();
    stories.stories[0].paragraphs[2].target =
        "Luis habla alemán y francés. Tiene veinte años y un café. Adiós, Luis, y gracias.".into();
    assert_eq!(
        errors_of(&stories),
        ["es.a1.u01: \"café\" is not taught by this unit and is not a new word"]
    );
}

/// ST09: a function word with no gloss.
#[test]
fn st09_a_function_word_needs_a_gloss() {
    let mut stories = valid();
    stories.glosses.remove("cómo");
    assert_eq!(
        errors_of(&stories),
        ["stories.yaml: \"cómo\" needs a gloss"]
    );
}

/// ST10: question count, repeated options, a paragraph that does not exist.
#[test]
fn st10_questions() {
    let mut stories = valid();
    stories.stories[1].questions.pop();
    stories.stories[0].questions[0].options = vec!["Seville".into(), "seville".into()];
    stories.stories[0].questions[0].answer_index = 0;
    stories.stories[0].questions[1].paragraph = 7;
    assert_eq!(
        errors_of(&stories),
        [
            "es.a1.u01: question 1 has repeated options",
            "es.a1.u01: question 2 points to paragraph 7, which does not exist",
            "es.a1.u02: 2 questions; A1 stories have 3",
        ]
    );
}

/// ST11: a paragraph's English in the course language, and a banner too long.
#[test]
fn st11_languages_and_the_banner() {
    let mut stories = valid();
    stories.stories[0].paragraphs[0].en = stories.stories[0].paragraphs[0].target.clone();
    stories.stories[1].banner_en = "Ana and her brother Pablo go to a small café on Saturday \
        morning, where they drink coffee and tea, talk about their family and their friends, \
        and stay for a long time."
        .into();
    assert_eq!(
        errors_of(&stories),
        [
            "es.a1.u01: en is not in English",
            "es.a1.u02: banner_en has 32 words; the limit is 30",
        ]
    );
}

/// Acceptance test 4: every word span of every story has its English; names and numbers are
/// their own kinds, and the spans spell the paragraph.
#[test]
fn t04_every_word_has_its_english() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    for skill in [UNIT_1_LAST, UNIT_2_LAST] {
        let started = ok(app.lesson_start(skill, "written_story"));
        let reading = started
            .reading
            .clone()
            .expect("a written story has its reading view");
        let (mut words, mut names) = (0, 0);
        for paragraph in &reading.paragraphs {
            for span in paragraph {
                match span {
                    Span::Word { surface, en, .. } => {
                        words += 1;
                        assert!(!en.is_empty(), "{surface} has no English");
                    }
                    Span::Name { .. } => names += 1,
                    Span::Number { surface, digits } => {
                        assert!(digits.is_some(), "{surface}: a number shows its digits")
                    }
                    Span::Text { .. } => {}
                }
            }
        }
        assert!(
            words > 20 && names > 0,
            "{skill}: {words} words, {names} names"
        );
        for (n, paragraph) in reading.paragraphs.iter().enumerate() {
            let text: String = paragraph
                .iter()
                .map(|span| match span {
                    Span::Text { text } => text.as_str(),
                    Span::Word { surface, .. }
                    | Span::Name { surface }
                    | Span::Number { surface, .. } => surface.as_str(),
                })
                .collect();
            assert_eq!(text, started.story.as_ref().unwrap().paragraphs[n]);
        }
        if skill == UNIT_1_LAST {
            let veinte = reading.paragraphs[2].iter().find_map(|span| match span {
                Span::Number { surface, digits } if surface == "veinte" => digits.clone(),
                _ => None,
            });
            assert_eq!(veinte.as_deref(), Some("20"));
            let llamas = reading.paragraphs[1].iter().find_map(|span| match span {
                Span::Word { surface, lemma, en } if surface == "llamas" => {
                    Some((lemma.clone(), en.clone()))
                }
                _ => None,
            });
            assert_eq!(
                llamas,
                Some((Some("llamarse".to_string()), "to be called".to_string()))
            );
            assert!(reading.beta, "unit 1's story is unreviewed");
        } else {
            assert!(!reading.beta, "unit 2's story is reviewed");
        }
    }
    assert_eq!(net.calls(), 0);
}

/// Acceptance tests 5 and 6: a written story needs no AI; 2 of 3 right gives 14 XP, credits the
/// day, and runs as a story session on the unit's id.
#[test]
fn t05_t06_the_written_story_plays_offline() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    let started = ok(app.lesson_start(UNIT_1_LAST, "written_story"));
    assert_eq!(started.kind, "story");
    assert_eq!(started.skill_id.as_deref(), Some("es.a1.u01"));
    let story = started.story.clone().unwrap();
    assert_eq!(
        (story.title.as_str(), story.title_en.as_str()),
        ("Hola, Luis", "Hello, Luis")
    );
    // Two right answers (Seville, Madrid) and one wrong (Ten for Twenty).
    for (q, choice) in [0, 1, 0].into_iter().enumerate() {
        let grade = ok(app.exercise_submit(
            &started.session_id,
            &format!("q{}", q + 1),
            &Answer::Choice(choice),
            None,
            false,
        ));
        let right = choice == story.questions[q].answer_index;
        let expected = if right {
            Verdict::Correct
        } else {
            Verdict::Wrong
        };
        assert_eq!(grade.verdict, expected);
    }
    let summary = ok(app.lesson_finish(&started.session_id));
    assert_eq!(summary.xp, 14, "10 plus 2 for each of the 2 right answers");
    assert_eq!(summary.streak, 1, "the day counts");
    assert_eq!(net.calls(), 0, "nothing was sent (I3)");

    refused(
        app.lesson_start("es.a1.u01.s01", "written_story"),
        "not_found",
        "This unit has no written story.",
    );
}

/// Acceptance test 8: each unit has its banner and written story, open once its last skill is
/// practised.
#[test]
fn t08_the_path_shows_banners_and_written_stories() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    let path = ok(app.path_get("es"));
    let unit = &path.units[0];
    assert_eq!(
        unit.banner.as_deref(),
        Some("Ana lives in Seville. Today she meets someone new.")
    );
    let written = unit
        .written_story
        .as_ref()
        .expect("unit 1 has a written story");
    assert_eq!(written.skill_id, UNIT_1_LAST);
    assert!(!written.available, "its last skill is not practised yet");
    assert!(path.units[1].written_story.is_some());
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

/// Plays lessons of every skill of unit 1 until each is practised; the summaries in order.
fn finish_unit_1(app: &mut Parley) -> Vec<LessonSummary> {
    let path = ok(app.path_get("es"));
    let skills: Vec<String> = path.units[0].skills.iter().map(|s| s.id.clone()).collect();
    let mut summaries = Vec::new();
    for skill in skills {
        for _ in 0..10 {
            let summary = finish_lesson(app, &skill);
            let state = summary.skill.as_ref().unwrap().state_after;
            summaries.push(summary);
            if matches!(state, SkillState::Practised | SkillState::Mastered) {
                break;
            }
        }
    }
    summaries
}

/// Continue does not skip a finished unit's story: the path names it as `story_next` until it is
/// opened, and the unit-complete moment says there is a story to read.
#[test]
fn t08b_continue_offers_a_finished_units_story_once() {
    let dir = tempfile::tempdir().unwrap();
    let net = CountingNet::default();
    let mut app = started(dir.path(), &net);
    assert_eq!(
        ok(app.path_get("es")).story_next,
        None,
        "nothing finished yet"
    );
    let summaries = finish_unit_1(&mut app);
    let complete: Vec<_> = summaries
        .iter()
        .filter_map(|s| s.unit_complete.as_ref())
        .collect();
    assert_eq!(complete.len(), 1);
    assert!(
        complete[0].written_story,
        "unit 1 has a written story to read"
    );

    let path = ok(app.path_get("es"));
    let next = path
        .story_next
        .expect("the finished unit's story comes next");
    assert_eq!(
        (
            next.skill_id.as_str(),
            next.unit_n,
            next.unit_title.as_str()
        ),
        (UNIT_1_LAST, 1, "Hello")
    );
    assert!(path.next.is_some(), "the next lesson is still named");

    let story = ok(app.lesson_start(&next.skill_id, "written_story"));
    assert_eq!(story.kind, "story");
    assert_eq!(
        ok(app.path_get("es")).story_next,
        None,
        "an opened story is not offered again"
    );
    assert_eq!(net.calls(), 0);
}

#[allow(dead_code)]
fn unused(_: &BTreeMap<u8, u8>) {}
