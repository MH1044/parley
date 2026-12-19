//! The placement test: `placement_start`, `placement_answer` and `placement_choose` (module 02's
//! staircase over the course's skills; docs/modules/04-app-shell-and-offline-course.md and
//! docs/modules/18-placement-rework.md, Design notes).
//!
//! The test asks exactly 15 questions, unless a beginner's ends early. Each question is about the
//! staircase's skill and is drawn from all its items, in one of four types graded offline: by its
//! number n, a typed `translate_to_en` of a word (n mod 4 = 1), a `fill_gap` on one of the skill's
//! sentences with the gap on one of its words (2), a typed `translate_to_target` of a word (3), or
//! a `match_pairs` of four of its words (0); a type the skill cannot make falls back to
//! `translate_to_en`, then `fill_gap`, then `translate_to_target`. No item is asked twice in a test
//! (the four words of a `match_pairs`, and both the sentence and the word of a `fill_gap`, count as
//! asked); a skill with nothing left to ask gets its most recent answer again, without a question.
//! Items and types are drawn with the injected generator. Answers are graded offline at the
//! settings' accent leniency: correct, almost and typo count as right, an empty answer as wrong.
//! Nothing is recorded until the learner chooses where to start.

use std::collections::HashMap;

use super::course::summary;
use super::{ActivePlacement, Course, Parley, not_started, open_store, session_id};
use crate::api::{CourseSummary, PlacementOutcome, PlacementQuestion, PlacementStep};
use crate::content::items::{example_item_id, lemma_item_id};
use crate::content::{Item, ItemKind, Lang, TaughtForms, tokenise};
use crate::env::{Rng, below};
use crate::error::{AppError, ErrorCode};
use crate::exercise::{Body, Exercise, ExerciseType, Origin, english_order};
use crate::grading::{Answer, Verdict, grade, grade_ctx, normalise};
use crate::srs::{PLACEMENT_QUESTIONS, Placement, PlacementResult, SkillRef};

/// "This placement test is no longer available." (`not_found`)
fn no_test() -> AppError {
    AppError::new(
        ErrorCode::NotFound,
        "This placement test is no longer available.",
    )
}

/// What a placement test in progress has asked about one skill.
#[derive(Debug, Default)]
pub(crate) struct Asked {
    /// The ids of the skill's items asked so far, in any type.
    items: Vec<String>,
    /// The learner's most recent answer to a question about the skill.
    last: Option<bool>,
}

impl Asked {
    fn has(&self, id: &str) -> bool {
        self.items.iter().any(|asked| asked == id)
    }
}

/// The type question `n` prefers.
fn preferred(n: usize) -> ExerciseType {
    match n % 4 {
        1 => ExerciseType::TranslateToEn,
        2 => ExerciseType::FillGap,
        3 => ExerciseType::TranslateToTarget,
        _ => ExerciseType::MatchPairs,
    }
}

/// The types tried after the preferred one, in order.
const FALLBACKS: [ExerciseType; 3] = [
    ExerciseType::TranslateToEn,
    ExerciseType::FillGap,
    ExerciseType::TranslateToTarget,
];

/// How many words a placement `match_pairs` shows.
const PAIRS: usize = 4;

/// One built question: its exercise, the items it asks, and the sentence's English for a
/// `fill_gap`.
struct Built {
    exercise: Exercise,
    items: Vec<String>,
    sentence_en: Option<String>,
}

/// The skill's vocabulary items not asked yet, in syllabus order.
fn open_words<'a>(course: &'a Course, skill: &str, asked: &Asked) -> Vec<&'a Item> {
    course
        .items
        .iter()
        .filter(|item| item.skill == skill && item.kind == ItemKind::Vocab && !asked.has(&item.id))
        .collect()
}

fn exercise(n: usize, item_id: &str, kind: ExerciseType, body: Body) -> Exercise {
    Exercise {
        id: format!("p{n}"),
        item_id: item_id.to_string(),
        facet: kind.facet(),
        origin: Origin::Template,
        body,
    }
}

/// A question of type `kind` about `skill`, or none when the skill cannot make one.
fn build(
    course: &Course,
    skill: &str,
    kind: ExerciseType,
    asked: &Asked,
    n: usize,
    rng: &mut dyn Rng,
) -> Option<Built> {
    match kind {
        ExerciseType::TranslateToEn => {
            let open: Vec<&Item> = open_words(course, skill, asked)
                .into_iter()
                .filter(|item| !item.accepted.to_en.is_empty())
                .collect();
            if open.is_empty() {
                return None;
            }
            let item = open[below(rng, open.len())];
            let body = Body::TranslateToEn {
                prompt_target: item.target.clone(),
                accepted: item.accepted.to_en.clone(),
            };
            Some(Built {
                exercise: exercise(n, &item.id, kind, body),
                items: vec![item.id.clone()],
                sentence_en: None,
            })
        }
        ExerciseType::TranslateToTarget => {
            let open: Vec<&Item> = open_words(course, skill, asked)
                .into_iter()
                .filter(|item| !item.en.is_empty())
                .collect();
            if open.is_empty() {
                return None;
            }
            let item = open[below(rng, open.len())];
            let body = Body::TranslateToTarget {
                prompt_en: item.en[0].clone(),
                target: item.target.clone(),
                accepted: item.accepted.to_target.clone(),
                tiles: None,
            };
            Some(Built {
                exercise: exercise(n, &item.id, kind, body),
                items: vec![item.id.clone()],
                sentence_en: None,
            })
        }
        ExerciseType::FillGap => fill_gap(course, skill, asked, n, rng),
        ExerciseType::MatchPairs => {
            let mut chosen: Vec<&Item> = Vec::new();
            let mut open = open_words(course, skill, asked);
            while chosen.len() < PAIRS && !open.is_empty() {
                let item = open.swap_remove(below(rng, open.len()));
                let Some(gloss) = item.en.first() else {
                    continue;
                };
                let lang = item.lang;
                let clash = chosen.iter().any(|other| {
                    normalise(lang, &other.target) == normalise(lang, &item.target)
                        || other
                            .en
                            .first()
                            .is_some_and(|g| normalise(lang, g) == normalise(lang, gloss))
                });
                if !clash {
                    chosen.push(item);
                }
            }
            if chosen.len() < PAIRS {
                return None;
            }
            let body = Body::MatchPairs {
                pairs: chosen
                    .iter()
                    .map(|item| [item.target.clone(), item.en[0].clone()])
                    .collect(),
                english_order: Some(english_order(PAIRS, rng)),
                timed_seconds: None,
            };
            Some(Built {
                exercise: exercise(n, &chosen[0].id, kind, body),
                items: chosen.iter().map(|item| item.id.clone()).collect(),
                sentence_en: None,
            })
        }
        _ => None,
    }
}

/// A `fill_gap` on one of the skill's sentences not asked yet, with the gap on the first form of
/// one of the skill's single-word lemmas whose word is not asked yet either; the question is
/// graded against that word's item and shows the sentence's English.
fn fill_gap(
    course: &Course,
    skill_id: &str,
    asked: &Asked,
    n: usize,
    rng: &mut dyn Rng,
) -> Option<Built> {
    let skill = course
        .syllabus
        .skills()
        .map(|(_, skill)| skill)
        .find(|skill| skill.id == skill_id)?;
    let lang = course.syllabus.lang;
    let mut options: Vec<Built> = Vec::new();
    for example in &skill.examples {
        let sentence_id = example_item_id(skill_id, example.id);
        if asked.has(&sentence_id) {
            continue;
        }
        let tokens = tokenise(lang, &example.target, &course.forms);
        let mut at = 0;
        let mut found = None;
        for token in &tokens {
            let Some(offset) = example.target[at..].find(&token.surface) else {
                break;
            };
            let start = at + offset;
            at = start + token.surface.len();
            let lemma = skill.lemmas.iter().find(|lemma| {
                !lemma.lemma.chars().any(char::is_whitespace)
                    && TaughtForms::of(lemma).matches(token)
                    && !asked.has(&lemma_item_id(skill_id, &lemma.lemma))
            });
            if let Some(lemma) = lemma {
                found = Some((start, token.surface.clone(), lemma));
                break;
            }
        }
        let (Some((start, surface, lemma)), Some(english)) = (found, example.en.first()) else {
            continue;
        };
        let word_id = lemma_item_id(skill_id, &lemma.lemma);
        if !course.items.iter().any(|item| item.id == word_id) {
            continue;
        }
        let sentence = format!(
            "{}___{}",
            &example.target[..start],
            &example.target[start + surface.len()..]
        );
        let body = Body::FillGap {
            sentence,
            answer: surface,
            full_sentence: example.target.clone(),
            hint_en: lemma.en.first().cloned().unwrap_or_default(),
            sentence_en: Some(english.clone()),
        };
        options.push(Built {
            exercise: exercise(n, &word_id, ExerciseType::FillGap, body),
            items: vec![sentence_id, word_id],
            sentence_en: Some(english.clone()),
        });
    }
    if options.is_empty() {
        return None;
    }
    Some(options.swap_remove(below(rng, options.len())))
}

/// The question of a visit to `skill`, numbered `n`: its preferred type, then the fallbacks.
fn question_for(
    course: &Course,
    skill: &SkillRef,
    asked: &Asked,
    n: usize,
    rng: &mut dyn Rng,
) -> Option<Built> {
    std::iter::once(preferred(n))
        .chain(FALLBACKS)
        .find_map(|kind| build(course, &skill.id, kind, asked, n, rng))
}

/// The next question of a test in progress, numbered `n`, recorded in `asked`. A skill with
/// nothing left to ask gets its most recent answer again without a question (a skill without
/// items, never answered, is answered wrong), and the staircase moves on. None once the test is
/// finished.
fn next_question(
    course: &Course,
    placement: &mut Placement,
    asked: &mut HashMap<String, Asked>,
    rng: &mut dyn Rng,
    id: &str,
    n: usize,
) -> Option<PlacementQuestion> {
    while let Some(skill) = placement.next_question() {
        let seen = asked.entry(skill.id.clone()).or_default();
        match question_for(course, &skill, seen, n, rng) {
            Some(built) => {
                seen.items.extend(built.items);
                return Some(PlacementQuestion {
                    session_id: id.to_string(),
                    n,
                    total: PLACEMENT_QUESTIONS,
                    skill_id: skill.id,
                    exercise: built.exercise,
                    sentence_en: built.sentence_en,
                });
            }
            None => placement.answer(seen.last.unwrap_or(false)),
        }
    }
    None
}

/// The unit index of each skill of `skills`, from the course's syllabus.
fn units_of(course: &Course, skills: &[SkillRef]) -> Vec<usize> {
    skills
        .iter()
        .map(|skill| {
            course
                .syllabus
                .units
                .iter()
                .position(|unit| unit.skills.iter().any(|s| s.id == skill.id))
                .unwrap_or(0)
        })
        .collect()
}

impl Parley {
    /// Starts a placement test of a started course and asks its first question.
    pub fn placement_start(&mut self, lang: &str) -> Result<PlacementQuestion, AppError> {
        let lang: Lang = self.lang(lang)?;
        let store = open_store(&mut self.store)?;
        if store.course(lang)?.is_none() {
            return Err(not_started());
        }
        let course = &self.content[&lang];
        let skills = store.skills(lang)?;
        let units = units_of(course, &skills);
        let mut placement = Placement::with_units(skills, units);
        let mut asked = HashMap::new();
        let rng = &mut *self.env.rng;
        let id = session_id("p", rng);
        let question = next_question(course, &mut placement, &mut asked, rng, &id, 1)
            .ok_or_else(not_started)?;
        self.placements.insert(
            id,
            ActivePlacement {
                lang,
                placement,
                question: question.clone(),
                asked,
                result: None,
                right_shown: 0,
            },
        );
        Ok(question)
    }

    /// Answers the current question: the next one, or, when the test ends, the outcome. Nothing
    /// is recorded until `placement_choose`.
    pub fn placement_answer(
        &mut self,
        session_id: &str,
        answer: &Answer,
    ) -> Result<PlacementStep, AppError> {
        let store = open_store(&mut self.store)?;
        // Module 04's message for an answer to a test that is gone.
        let active = self
            .placements
            .get_mut(session_id)
            .ok_or_else(super::not_available)?;
        if active.result.is_some() {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "The placement test is finished.",
            ));
        }
        let lang = active.lang;
        let course = self.content.get(&lang).ok_or_else(no_test)?;
        let exercise = &active.question.exercise;
        let given = match answer {
            Answer::Text(text) => !normalise(lang, text).is_empty(),
            Answer::Pairs(pairs) => !pairs.is_empty(),
            Answer::Choice(_) => false,
        };
        let right = given && {
            let ctx = grade_ctx(
                store,
                &course.forms,
                self.settings.accent(),
                exercise,
                answer,
            )?;
            matches!(
                grade(&ctx, exercise, answer).verdict,
                Verdict::Correct | Verdict::Almost | Verdict::Typo
            )
        };
        if right {
            active.right_shown += 1;
        }
        active
            .asked
            .entry(active.question.skill_id.clone())
            .or_default()
            .last = Some(right);
        active.placement.answer(right);
        let n = active.question.n + 1;
        if let Some(next) = next_question(
            course,
            &mut active.placement,
            &mut active.asked,
            &mut *self.env.rng,
            session_id,
            n,
        ) {
            active.question = next.clone();
            return Ok(PlacementStep {
                next: Some(next),
                result: None,
            });
        }
        let result = active
            .placement
            .result()
            .expect("a placement test without a next question is finished");
        let skills = store.skills(lang)?;
        let start = skills
            .get(result.start.min(skills.len().saturating_sub(1)))
            .map(|skill| skill.id.clone())
            .unwrap_or_default();
        let (start_unit, start_unit_title) = course
            .syllabus
            .units
            .iter()
            .enumerate()
            .find(|(_, unit)| unit.skills.iter().any(|skill| skill.id == start))
            .map_or((1, String::new()), |(index, unit)| {
                (index + 1, unit.title.clone())
            });
        let outcome = PlacementOutcome {
            estimate: result.estimate,
            label: result.label.clone(),
            tested_out: result.tested_out.len(),
            right: active.right_shown,
            asked: active.question.n,
            start_skill_id: start,
            start_unit,
            start_unit_title,
        };
        active.result = Some(result);
        Ok(PlacementStep {
            next: None,
            result: Some(outcome),
        })
    }

    /// Applies a finished placement test as the learner chose (module 18): **Start at Unit {n}**
    /// tests out the skills before the start unit, each card reviewed once Good (module 02);
    /// **Start at Unit 1** tests out none and still records the estimate and label.
    pub fn placement_choose(
        &mut self,
        session_id: &str,
        from_unit_one: bool,
    ) -> Result<CourseSummary, AppError> {
        let active = self.placements.get(session_id).ok_or_else(no_test)?;
        let Some(result) = &active.result else {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                "Finish the placement test first.",
            ));
        };
        let lang = active.lang;
        let mut applied: PlacementResult = result.clone();
        if from_unit_one {
            applied.tested_out.clear();
        }
        let now = self.env.clock.now_ms();
        let srs = self.settings.srs();
        let store = open_store(&mut self.store)?;
        store.apply_placement(lang, &applied, now, session_id, &srs)?;
        let row = store.course(lang)?;
        self.placements.remove(session_id);
        let active_course = self.settings.active_course.clone();
        Ok(summary(
            lang,
            &self.content[&lang],
            row,
            active_course.as_deref(),
        ))
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::path::Path;
    use std::sync::Arc;
    use std::sync::atomic::AtomicI64;

    use super::super::test_support::{MONDAY_NOON, NO_PACKS, TestClock, TestFs, config, parley};
    use super::super::{Env, Parley};
    use crate::api::{PlacementOutcome, PlacementQuestion};
    use crate::content::Lang;
    use crate::env::{FailingNet, SplitMix64};
    use crate::exercise::{Body, ExerciseType};
    use crate::grading::Answer;

    /// The vocabulary of the test courses below: Spanish number words and their English.
    const WORDS: [(&str, &str); 15] = [
        ("uno", "one"),
        ("dos", "two"),
        ("tres", "three"),
        ("cuatro", "four"),
        ("cinco", "five"),
        ("seis", "six"),
        ("siete", "seven"),
        ("ocho", "eight"),
        ("nueve", "nine"),
        ("diez", "ten"),
        ("once", "eleven"),
        ("doce", "twelve"),
        ("trece", "thirteen"),
        ("catorce", "fourteen"),
        ("quince", "fifteen"),
    ];

    /// The id of skill `index` (from 0) of a test course.
    fn skill(index: usize) -> String {
        format!("es.a1.u01.s{:02}", index + 1)
    }

    /// A Spanish syllabus of one unit whose skill `i` has `sizes[i]` vocabulary items (number
    /// words, none shared, taken in order) and no examples, so no `fill_gap` can be made.
    fn syllabus(sizes: &[usize]) -> String {
        let mut text = String::from(
            "schema: parley.syllabus/1\nlang: es\nname: Counting\nvariety: Spain Spanish\n\
             version: 1\nfunction_words: []\nnames: []\nunits:\n  - id: es.a1.u01\n    \
             title: Numbers\n    cefr: A1\n    skills:\n",
        );
        let mut words = WORDS.iter();
        for (index, size) in sizes.iter().enumerate() {
            text.push_str(&format!(
                "      - id: {}\n        kind: vocab\n        title: Numbers {}\n        \
                 cefr: A1\n        can_do: I can count.\n        requires: []\n        lemmas:\n",
                skill(index),
                index + 1
            ));
            for (lemma, en) in words.by_ref().take(*size) {
                text.push_str(&format!(
                    "          - {{lemma: {lemma}, pos: num, en: [{en}], rank: null}}\n"
                ));
            }
            text.push_str("        examples: []\n");
        }
        text
    }

    /// A `Parley` whose Spanish course is a test course of `sizes`, started, with the generator
    /// seeded `seed`.
    fn started(dir: &Path, sizes: &[usize], seed: u64) -> Parley {
        let mut config = config(dir, NO_PACKS);
        if let Some(files) = config.courses.get_mut(&Lang::Es) {
            files.syllabus_yaml = syllabus(sizes);
        }
        let mut app = Parley::new(
            config,
            Env {
                clock: Box::new(TestClock(Arc::new(AtomicI64::new(MONDAY_NOON)), 0)),
                rng: Box::new(SplitMix64::new(seed)),
                fs: Box::new(TestFs(dir.to_path_buf())),
                net: Box::new(FailingNet),
            },
        );
        app.course_start("es").unwrap();
        app
    }

    /// The right answer to a question: the first accepted text, or every pair matched.
    fn right_answer(question: &PlacementQuestion) -> Answer {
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

    /// A whole test: a question for which `knows` is true gets its right answer, any other "I
    /// don't know" (an empty text). Every question asked, in order, and the outcome.
    fn take(
        app: &mut Parley,
        mut knows: impl FnMut(&PlacementQuestion) -> bool,
    ) -> (Vec<PlacementQuestion>, PlacementOutcome) {
        let mut question = app.placement_start("es").unwrap();
        let mut asked = Vec::new();
        loop {
            let answer = if knows(&question) {
                right_answer(&question)
            } else {
                Answer::Text(String::new())
            };
            let step = app.placement_answer(&question.session_id, &answer).unwrap();
            asked.push(question);
            match (step.next, step.result) {
                (Some(next), None) => question = next,
                (None, Some(outcome)) => return (asked, outcome),
                other => panic!("a step carries exactly one of next and result: {other:?}"),
            }
        }
    }

    /// The skill index of a question about a test course.
    fn index(question: &PlacementQuestion) -> usize {
        (0..WORDS.len())
            .find(|&i| skill(i) == question.skill_id)
            .unwrap_or_else(|| panic!("{} is a test skill", question.skill_id))
    }

    /// The item ids a question asks: its own, and for match the pairs the four words'.
    fn items_of(question: &PlacementQuestion) -> Vec<String> {
        match &question.exercise.body {
            Body::MatchPairs { pairs, .. } => pairs
                .iter()
                .map(|pair| format!("{}#l:{}", question.skill_id, pair[0]))
                .collect(),
            _ => vec![question.exercise.item_id.clone()],
        }
    }

    #[test]
    fn a_beginner_s_test_ends_at_the_first_skill_and_records_nothing_until_chosen() {
        let dir = tempfile::tempdir().unwrap();
        let mut app = parley(dir.path());
        assert_eq!(
            app.placement_start("es").unwrap_err().message,
            "This course has not been started."
        );
        app.course_start("es").unwrap();
        let first = app.placement_start("es").unwrap();
        assert!(first.session_id.starts_with("p-"));
        assert_eq!((first.n, first.total), (1, 15));
        assert_eq!(first.exercise.id, "p1");
        assert_eq!(first.exercise.kind(), ExerciseType::TranslateToEn);
        refused(
            app.placement_choose(&first.session_id, false),
            "Finish the placement test first.",
        );
        let mut step = app
            .placement_answer(&first.session_id, &Answer::Text(String::new()))
            .unwrap();
        let mut asked = 1;
        while let Some(next) = step.next {
            asked += 1;
            step = app
                .placement_answer(&next.session_id, &Answer::Text(String::new()))
                .unwrap();
        }
        assert_eq!(
            asked, 4,
            "one skill: four empty answers at the first skill end it"
        );
        let outcome = step.result.unwrap();
        assert_eq!(outcome.label, "Pre-A1");
        assert_eq!((outcome.right, outcome.asked), (0, 4));
        assert_eq!((outcome.start_unit, outcome.tested_out), (1, 0));
        assert!(
            !app.course_list().unwrap()[0].placement_done,
            "nothing is recorded before the choice"
        );
        app.placement_choose(&first.session_id, false).unwrap();
        assert!(app.course_list().unwrap()[0].placement_done);
        assert_eq!(
            app.placement_choose(&first.session_id, false)
                .unwrap_err()
                .message,
            "This placement test is no longer available."
        );
    }

    fn refused<T: std::fmt::Debug>(result: Result<T, crate::error::AppError>, message: &str) {
        assert_eq!(result.unwrap_err().message, message);
    }

    #[test]
    fn no_item_is_asked_twice_and_the_types_rotate() {
        let dir = tempfile::tempdir().unwrap();
        // Two skills of 8 and 7 words, the first known: the staircase moves between them, so
        // question 4 finds four words of its skill not asked yet.
        let mut app = started(dir.path(), &[8, 7], 5);
        let (asked, outcome) = take(&mut app, |q| index(q) < 1);
        let mut seen = BTreeSet::new();
        for question in &asked {
            for item in items_of(question) {
                assert!(seen.insert(item.clone()), "{item} asked twice");
            }
            assert_ne!(question.exercise.kind(), ExerciseType::PickMeaning);
            assert_eq!(question.total, 15);
        }
        let kinds: BTreeSet<ExerciseType> = asked.iter().map(|q| q.exercise.kind()).collect();
        assert!(kinds.contains(&ExerciseType::MatchPairs), "{kinds:?}");
        assert!(kinds.contains(&ExerciseType::TranslateToEn), "{kinds:?}");
        assert!(
            kinds.contains(&ExerciseType::TranslateToTarget),
            "{kinds:?}"
        );
        assert_eq!(outcome.asked, asked.len());
    }

    #[test]
    fn the_same_seed_asks_the_same_questions() {
        let questions = |seed: u64| {
            let dir = tempfile::tempdir().unwrap();
            let mut app = started(dir.path(), &[4, 4, 4, 3], seed);
            let (asked, _) = take(&mut app, |q| index(q) < 2);
            asked
                .into_iter()
                .map(|q| {
                    let kind = q.exercise.kind();
                    (q.skill_id, q.exercise.item_id, kind)
                })
                .collect::<Vec<_>>()
        };
        let first = questions(11);
        assert_eq!(questions(11), first);
        assert!((12..=16).any(|seed| questions(seed) != first));
    }
}
