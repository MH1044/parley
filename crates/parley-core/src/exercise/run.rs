//! The lesson runner: start a lesson or a review, submit answers, "I was right", finish
//! (docs/modules/03-exercise-engine-and-grading.md, Design notes).
//!
//! Every graded answer reviews its card through module 02's store, so the review log stays
//! append-only and the cards equal its replay (invariant I6). Finishing credits XP and the day
//! and recomputes the streak; freezes are written only there, as the streak earns or uses them
//! (invariant I7). Nothing counts or limits lessons (invariant I8).

use std::fmt;

use serde::{Deserialize, Serialize};

use super::types::{Body, Exercise, Lesson};
use crate::content::{Forms, Lang};
use crate::env::{Clock, LocalDate, local_date};
use crate::error::AppError;
use crate::game::{
    SessionKind, SessionResult, WEEKLY_RECORD, XP_NO_WRONG, goal_crossed, minutes_for, xp_for,
};
use crate::grading::{
    AccentLeniency, Answer, Feedback, FeedbackKind, Grade, Verdict, accept_learner_answer, grade,
    grade_ctx, normalise, plain_variant, sentence_start,
};
use crate::speech::{SpeakScore, speak_grade, speak_rating};
use crate::srs::{self, Facet, Outcome, SkillState, SrsParams, rating_for};
use crate::store::{ReviewContext, SessionEnd, SessionStart, Store, StoreError};

/// The learner's settings a run uses.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RunSettings {
    pub accent: AccentLeniency,
    pub daily_goal_xp: u32,
    pub srs: SrsParams,
}

impl Default for RunSettings {
    /// Lenient accents, a daily goal of 20 XP, desired retention 0.90.
    fn default() -> Self {
        RunSettings {
            accent: AccentLeniency::Lenient,
            daily_goal_xp: 20,
            srs: SrsParams::default(),
        }
    }
}

/// The message of a speaking exercise checked by ear: **I said it right**.
pub const SAID_IT_RIGHT: &str = "You checked it by ear.";

/// One answer to one exercise of the run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Submission {
    pub exercise_id: String,
    pub answer: Answer,
    pub response_ms: Option<i64>,
    pub used_hint: bool,
}

/// Why the runner refused a submission. The first three display the sheet's messages.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunError {
    /// "Type an answer first."
    EmptyAnswer,
    /// "This exercise was already checked."
    AlreadyChecked,
    /// "This exercise is no longer available."
    NotAvailable,
    Store(StoreError),
}

impl fmt::Display for RunError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RunError::EmptyAnswer => f.write_str("Type an answer first."),
            RunError::AlreadyChecked => f.write_str("This exercise was already checked."),
            RunError::NotAvailable => f.write_str("This exercise is no longer available."),
            RunError::Store(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for RunError {}

impl From<StoreError> for RunError {
    fn from(e: StoreError) -> Self {
        RunError::Store(e)
    }
}

/// What finishing a lesson or review shows: "{correct} of {checked} correct", and "{unchecked}
/// not checked" when an answer was left unchecked, which is never counted as wrong.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LessonSummary {
    pub xp: u32,
    /// Answers graded right: correct, almost or typo. PRODUCT F5 counts an accent slip as correct,
    /// so the lesson end does too (the session row keeps counting the correct answers alone).
    pub correct: u32,
    /// Answers with a verdict: correct, typo, almost or wrong. An unchecked answer and an
    /// exercise never answered (one skipped) are not among them.
    pub checked: u32,
    /// Answers left unchecked: neither "I was right" nor the AI judge decided them.
    pub unchecked: u32,
    /// Exercises in the run.
    pub total: u32,
    pub streak: u32,
    pub freezes: u32,
    pub record_week: bool,
    /// "New weekly record!" when this session set one.
    pub message: Option<String>,
    /// The day's XP after this session.
    pub daily_xp: u32,
    pub goal_xp: u32,
    /// This session took the day across the daily goal (module 15): "Goal reached".
    pub goal_reached_now: bool,
    /// The lesson's skill before and after it (module 15); none for a review, a practice or a
    /// story. Set by the app, which knows the syllabus.
    pub skill: Option<SkillOutcome>,
    /// The lesson took the unit's last skill to practised, so the unit is done and its story
    /// opens: "Unit 4 complete: Around town".
    pub unit_complete: Option<UnitComplete>,
    /// **Words you learned** (module 15): the vocabulary items this session introduced, in the
    /// order introduced.
    pub learned: Vec<WordLine>,
    /// **Words to watch**: the items answered wrong in this session, each once, in order.
    pub to_watch: Vec<WordLine>,
    /// **Practise these now (about {m} min)**: the minutes of a practice of `to_watch`, two
    /// exercises an item; none when nothing is to watch.
    pub practice_minutes: Option<u32>,
    /// This session earned a streak freeze: "Freeze earned – a missed day won't break your
    /// streak." (module 15; the test report's wording).
    pub freeze_earned: bool,
    /// The XP a finished lesson with no wrong answer earns on top (already in `xp`): "+5 perfect
    /// bonus" at the lesson end (Top 25 #18 of the test report); 0 otherwise.
    pub perfect_bonus: u32,
    /// The quick round of this lesson, when it was played (module 22); left out of the JSON
    /// otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quick_round: Option<QuickRoundResult>,
}

/// How a quick round went: the pairs made out of the pairs it showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct QuickRoundResult {
    pub matched: u32,
    pub pairs: u32,
}

/// The pairs of `given` that are right (`[i, i]`, each once, `i` below `pairs`).
fn right_pairs(pairs: usize, given: &[[u32; 2]]) -> u32 {
    let mut seen = vec![false; pairs];
    for [word, meaning] in given {
        if word == meaning && (*word as usize) < pairs {
            seen[*word as usize] = true;
        }
    }
    seen.into_iter().filter(|made| *made).count() as u32
}

/// One line of a lesson end's word lists: "la veste: jacket". The runner gives the item id; the
/// app adds the target and its first English meaning from the course.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WordLine {
    pub item_id: String,
    pub target: String,
    pub meaning: String,
}

impl WordLine {
    fn of(item_id: &str) -> WordLine {
        WordLine {
            item_id: item_id.to_string(),
            target: String::new(),
            meaning: String::new(),
        }
    }
}

/// What quitting a lesson or review part way earned (added after testing, 2026-12-03): 1 XP for
/// each answer that was correct, almost or a typo, and no XP for finishing; "Lesson paused: +3
/// XP for 3 correct answers."
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LessonPaused {
    pub xp: u32,
    /// Answers graded right: correct, almost or typo.
    pub correct: u32,
    /// The day's XP after it.
    pub daily_xp: u32,
}

/// A lesson's skill at its end (module 15): its state before the lesson started and after it
/// finished, and the can-do line told to the learner ("You can now …") for "Skill mastered".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillOutcome {
    pub id: String,
    pub title: String,
    pub can_now: String,
    pub state_before: SkillState,
    pub state_after: SkillState,
    /// The lesson took the skill to Mastered.
    pub mastered_now: bool,
    /// The skill's next lesson, answered right, would master it: "1 more lesson to master
    /// {skill}." (`game::one_more_to_master`).
    pub one_more_to_master: bool,
}

/// A unit the lesson finished: its number, title, and the skill whose story the unit ends with.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UnitComplete {
    pub n: usize,
    pub title: String,
    pub story_skill_id: String,
    /// The unit has a written story to read now: **Read the story** (module 19).
    pub written_story: bool,
}

/// One answered exercise.
#[derive(Debug, Clone)]
struct Answered {
    answer: Answer,
    response_ms: Option<i64>,
    used_hint: bool,
    grade: Grade,
    /// The AI judge's error tags, once it gave a verdict (Explain sends them).
    judge_tags: Vec<String>,
}

/// One exercise of a run, and what was answered once it was.
pub(crate) struct ExerciseState<'a> {
    pub exercise: &'a Exercise,
    /// The answer, its grade and the AI judge's error tags.
    pub answered: Option<(&'a Answer, &'a Grade, &'a [String])>,
}

/// The submitted answer of `slot`, when it is still unchecked.
fn unchecked(slot: &mut Option<Answered>) -> Result<&mut Answered, RunError> {
    let Some(answered) = slot.as_mut() else {
        return Err(RunError::EmptyAnswer);
    };
    if answered.grade.verdict != Verdict::Unchecked {
        return Err(RunError::AlreadyChecked);
    }
    Ok(answered)
}

/// A lesson or review in progress.
#[derive(Debug, Clone)]
pub struct LessonRun {
    session_id: String,
    lang: Lang,
    kind: SessionKind,
    /// The local date of the start, the day the session counts on.
    local_date: LocalDate,
    exercises: Vec<Exercise>,
    answered: Vec<Option<Answered>>,
    /// The items this run introduced (they had no cards), in order.
    introduced: Vec<String>,
    /// The last plain praise variant of the session, so two in a row never repeat (module 20).
    last_plain: Option<u8>,
}

impl LessonRun {
    fn new(
        session_id: &str,
        lang: Lang,
        kind: SessionKind,
        local_date: LocalDate,
        exercises: Vec<Exercise>,
    ) -> LessonRun {
        let answered = vec![None; exercises.len()];
        LessonRun {
            session_id: session_id.to_string(),
            lang,
            kind,
            local_date,
            exercises,
            answered,
            introduced: Vec::new(),
            last_plain: None,
        }
    }

    /// Starts a lesson: stores it (`lessons` id `{skill_id}/{seq}`; a lesson already stored for
    /// that skill and seq is kept) and a `lesson` session dated where the learner is.
    pub fn start_lesson(
        store: &mut Store,
        lesson: &Lesson,
        session_id: &str,
        clock: &dyn Clock,
    ) -> Result<LessonRun, StoreError> {
        let date = local_date(clock);
        store.start_session(
            &SessionStart {
                id: session_id,
                lang: lesson.lang,
                kind: SessionKind::Lesson,
                skill_id: Some(&lesson.skill_id),
                started_at: clock.now_ms(),
                local_date: date,
            },
            Some(lesson),
        )?;
        Ok(LessonRun::new(
            session_id,
            lesson.lang,
            SessionKind::Lesson,
            date,
            lesson.exercises.clone(),
        ))
    }

    /// Starts a review session over `exercises`; only the session is stored.
    pub fn start_review(
        store: &mut Store,
        lang: Lang,
        exercises: Vec<Exercise>,
        session_id: &str,
        clock: &dyn Clock,
    ) -> Result<LessonRun, StoreError> {
        let date = local_date(clock);
        store.start_session(
            &SessionStart {
                id: session_id,
                lang,
                kind: SessionKind::Review,
                skill_id: None,
                started_at: clock.now_ms(),
                local_date: date,
            },
            None,
        )?;
        Ok(LessonRun::new(
            session_id,
            lang,
            SessionKind::Review,
            date,
            exercises,
        ))
    }

    pub fn exercises(&self) -> &[Exercise] {
        &self.exercises
    }

    fn index_of(&self, exercise_id: &str) -> Result<usize, RunError> {
        self.exercises
            .iter()
            .position(|ex| ex.id == exercise_id)
            .ok_or(RunError::NotAvailable)
    }

    fn review_context(
        &self,
        ex: &Exercise,
        verdict: srs::Verdict,
        response_ms: Option<i64>,
    ) -> ReviewContext {
        ReviewContext {
            exercise_type: ex.kind().as_str().to_string(),
            verdict,
            response_ms,
            session_id: self.session_id.clone(),
        }
    }

    /// Grades one answer and reviews its card. An unknown exercise is no longer available; a
    /// second answer is refused as already checked; an empty answer (no text after
    /// normalising, or no pairs) is refused and nothing is recorded. Otherwise the item is
    /// introduced if it has no cards and, unless the answer is unchecked, its card (item, facet)
    /// is reviewed with the rating of the verdict, the hint and the response time, which the
    /// returned grade carries.
    pub fn submit(
        &mut self,
        store: &mut Store,
        forms: &Forms,
        settings: &RunSettings,
        sub: &Submission,
        clock: &dyn Clock,
    ) -> Result<Grade, RunError> {
        let index = self.index_of(&sub.exercise_id)?;
        if self.answered[index].is_some() {
            return Err(RunError::AlreadyChecked);
        }
        if self.exercises[index].is_quick_round() {
            return self.quick_round_answer(index, sub);
        }
        let empty = match &sub.answer {
            Answer::Text(text) => normalise(self.lang, text).is_empty(),
            Answer::Pairs(pairs) => pairs.is_empty(),
            Answer::Choice(_) => false,
        };
        if empty {
            return Err(RunError::EmptyAnswer);
        }
        self.record(store, forms, settings, index, sub, clock)
    }

    /// **I don't know** (added after testing, 2026-12-03): the exercise is answered with nothing,
    /// which the grader marks wrong with the expected answer to show, and its card is reviewed
    /// Again, so it comes back soon. Refused like a submission: an unknown exercise is no longer
    /// available and a second answer was already checked; a speaking exercise has **Can't speak
    /// now** instead and is no longer available here.
    pub fn dont_know(
        &mut self,
        store: &mut Store,
        forms: &Forms,
        settings: &RunSettings,
        exercise_id: &str,
        response_ms: Option<i64>,
        clock: &dyn Clock,
    ) -> Result<Grade, RunError> {
        let index = self.index_of(exercise_id)?;
        if self.answered[index].is_some() {
            return Err(RunError::AlreadyChecked);
        }
        if matches!(self.exercises[index].body, Body::Speak { .. })
            || self.exercises[index].is_quick_round()
        {
            return Err(RunError::NotAvailable);
        }
        let sub = Submission {
            exercise_id: exercise_id.to_string(),
            answer: Answer::Text(String::new()),
            response_ms,
            used_hint: false,
        };
        self.record(store, forms, settings, index, &sub, clock)
    }

    /// Adds the lesson's quick round (module 22) after its last exercise. It reviews no card and is
    /// left out of every count a run keeps.
    pub fn add_quick_round(&mut self, round: Exercise) {
        self.exercises.push(round);
        self.answered.push(None);
    }

    /// The answers that count: a quick round is never one of them.
    fn counted(&self) -> impl Iterator<Item = &Answered> {
        self.exercises
            .iter()
            .zip(&self.answered)
            .filter(|(ex, _)| !ex.is_quick_round())
            .filter_map(|(_, answered)| answered.as_ref())
    }

    /// A quick round's answer: the right pairs made, counted. All of them is `correct`, fewer
    /// `almost` with "{n} of {pairs} pairs"; no card is introduced or reviewed and no XP is
    /// earned, so a round that ran out of time costs the lesson nothing.
    fn quick_round_answer(&mut self, index: usize, sub: &Submission) -> Result<Grade, RunError> {
        let Body::MatchPairs { pairs, .. } = &self.exercises[index].body else {
            return Err(RunError::NotAvailable);
        };
        let Answer::Pairs(given) = &sub.answer else {
            return Err(RunError::NotAvailable);
        };
        if given.is_empty() {
            return Err(RunError::EmptyAnswer);
        }
        let matched = right_pairs(pairs.len(), given) as usize;
        let all = matched == pairs.len();
        let graded = Grade {
            verdict: if all {
                Verdict::Correct
            } else {
                Verdict::Almost
            },
            tags: Vec::new(),
            message: Some(format!("{matched} of {} pairs", pairs.len())),
            corrected: None,
            words: Vec::new(),
            rating: None,
            explanation: None,
            expected: None,
            judge_error: None,
            feedback: None,
        };
        self.answered[index] = Some(Answered {
            answer: sub.answer.clone(),
            response_ms: sub.response_ms,
            used_hint: false,
            grade: graded.clone(),
            judge_tags: Vec::new(),
        });
        Ok(graded)
    }

    /// Grades `sub` against exercise `index` and reviews its card with the verdict's rating.
    fn record(
        &mut self,
        store: &mut Store,
        forms: &Forms,
        settings: &RunSettings,
        index: usize,
        sub: &Submission,
        clock: &dyn Clock,
    ) -> Result<Grade, RunError> {
        let ex = &self.exercises[index];
        let now = clock.now_ms();
        let ctx = grade_ctx(store, forms, settings.accent, ex, &sub.answer)?;
        let mut graded = grade(&ctx, ex, &sub.answer);
        let noun = ctx.noun.is_some();
        // The card as it was before this answer, for "that one was tricky".
        let before = store.card(&ex.item_id, ex.facet)?;
        if store.introduce(&ex.item_id, now)? {
            self.introduced.push(ex.item_id.clone());
        }
        if let Some(verdict) = graded.verdict.srs() {
            let rating = rating_for(&Outcome {
                verdict,
                used_hint: sub.used_hint,
                exercise_type: ex.kind().as_str().to_string(),
                response_ms: sub.response_ms,
                learner_override: false,
            });
            let context = self.review_context(ex, verdict, sub.response_ms);
            store.review(&ex.item_id, ex.facet, rating, now, &context, &settings.srs)?;
            graded.rating = Some(rating);
        }
        graded.feedback = self.feedback(
            store,
            index,
            &graded,
            Some((&sub.answer, noun)),
            before.as_ref(),
            now,
        );
        self.answered[index] = Some(Answered {
            answer: sub.answer.clone(),
            response_ms: sub.response_ms,
            used_hint: sub.used_hint,
            grade: graded.clone(),
            judge_tags: Vec::new(),
        });
        Ok(graded)
    }

    /// The line of a result (module 20), first rule that applies. Right: the item was answered
    /// wrong earlier in this session (`came_back`); the card had 2 or more lapses or a recall below
    /// one half (`tricky`); a productive answer with the noun's article, exact (`article`); an
    /// exact answer with a marked letter (`accents`); otherwise a plain line. Wrong: what the
    /// answer is, by exercise type, and "again soon" when the card was reviewed Again. Almost,
    /// typo and unchecked answers keep module 03's message alone. `typed` is the typed answer and
    /// whether it is a noun, `None` for a speaking take or a judge's verdict, which are never
    /// praised for an article or accents.
    fn feedback(
        &mut self,
        store: &Store,
        index: usize,
        graded: &Grade,
        typed: Option<(&Answer, bool)>,
        before: Option<&srs::Card>,
        now: i64,
    ) -> Option<Feedback> {
        let ex = &self.exercises[index];
        let feedback = |kind, target: Option<String>, meaning: Option<String>| Feedback {
            kind,
            variant: 0,
            target,
            meaning,
            again_soon: graded.rating == Some(srs::Rating::Again),
        };
        match graded.verdict {
            Verdict::Correct => {
                let came_back = self.exercises.iter().zip(&self.answered).any(|(other, a)| {
                    other.item_id == ex.item_id
                        && a.as_ref()
                            .is_some_and(|a| a.grade.verdict == Verdict::Wrong)
                });
                let tricky = before.is_some_and(|card| {
                    card.lapses >= 2 || (card.reps > 0 && srs::retrievability(card, now) < 0.5)
                });
                let exact = graded.message.is_none();
                let marked = matches!(typed, Some((Answer::Text(text), _))
                    if text.chars().any(|c| c.is_alphabetic() && !c.is_ascii()));
                let kind = if came_back {
                    FeedbackKind::CameBack
                } else if tricky {
                    FeedbackKind::Tricky
                } else if typed.is_some_and(|(_, noun)| noun)
                    && exact
                    && ex.facet == Facet::Productive
                {
                    FeedbackKind::Article
                } else if exact && marked {
                    FeedbackKind::Accents
                } else {
                    FeedbackKind::Plain
                };
                let mut line = feedback(kind, None, None);
                if kind == FeedbackKind::Plain {
                    line.variant = plain_variant(&self.session_id, &ex.id, self.last_plain);
                    self.last_plain = Some(line.variant);
                }
                Some(line)
            }
            Verdict::Wrong => {
                let vocab = ex.item_id.contains("#l:");
                let line = match &ex.body {
                    Body::PickMeaning {
                        prompt_target,
                        options,
                        answer_index,
                        ..
                    } => feedback(
                        FeedbackKind::Meaning,
                        Some(sentence_start(prompt_target)),
                        options.get(*answer_index as usize).cloned(),
                    ),
                    Body::TranslateToEn {
                        prompt_target,
                        accepted,
                    } if vocab => feedback(
                        FeedbackKind::Meaning,
                        Some(sentence_start(prompt_target)),
                        accepted.first().cloned(),
                    ),
                    Body::ListenType { text, .. } if vocab => feedback(
                        FeedbackKind::Meaning,
                        Some(sentence_start(text)),
                        store
                            .item(&ex.item_id)
                            .ok()
                            .and_then(|item| item.en.first().cloned()),
                    ),
                    Body::TranslateToTarget {
                        prompt_en, target, ..
                    } if vocab => feedback(
                        FeedbackKind::Word,
                        Some(target.clone()),
                        Some(sentence_start(prompt_en)),
                    ),
                    Body::FillGap { answer, .. } => {
                        feedback(FeedbackKind::Gap, Some(answer.clone()), None)
                    }
                    Body::MatchPairs { .. } => feedback(FeedbackKind::Pairs, None, None),
                    _ => feedback(FeedbackKind::Answer, graded.corrected.clone(), None),
                };
                Some(line)
            }
            _ => None,
        }
    }

    /// A scored take of a `speak` exercise (module 10). The first one reviews the card (item,
    /// productive) with `speak_rating`, verdict `speak_verdict`, exercise type `speak`, no hint
    /// and no response time, and becomes the exercise's answer (`Answer::Text(heard)`) with
    /// `speak_grade`: returned with `true`. A later take, or a take of an exercise already
    /// answered, reviews nothing and returns the grade the exercise already has, with `false`:
    /// **Try again** is practice. An unknown exercise, or one that is not `speak`, is no longer
    /// available.
    pub fn spoken(
        &mut self,
        store: &mut Store,
        settings: &RunSettings,
        exercise_id: &str,
        heard: &str,
        scored: &SpeakScore,
        clock: &dyn Clock,
    ) -> Result<(Grade, bool), RunError> {
        let index = self.index_of(exercise_id)?;
        if let Some(answered) = &self.answered[index] {
            return Ok((answered.grade.clone(), false));
        }
        let ex = &self.exercises[index];
        let Body::Speak { text, .. } = &ex.body else {
            return Err(RunError::NotAvailable);
        };
        let mut graded = speak_grade(text, scored);
        let rating = speak_rating(scored.score, scored.pass);
        let now = clock.now_ms();
        let before = store.card(&ex.item_id, Facet::Productive)?;
        if store.introduce(&ex.item_id, now)? {
            self.introduced.push(ex.item_id.clone());
        }
        if let Some(verdict) = graded.verdict.srs() {
            let context = self.review_context(ex, verdict, None);
            store.review(
                &ex.item_id,
                Facet::Productive,
                rating,
                now,
                &context,
                &settings.srs,
            )?;
        }
        graded.rating = Some(rating);
        graded.feedback = self.feedback(store, index, &graded, None, before.as_ref(), now);
        self.answered[index] = Some(Answered {
            answer: Answer::Text(heard.to_string()),
            response_ms: None,
            used_hint: false,
            grade: graded.clone(),
            judge_tags: Vec::new(),
        });
        Ok((graded, true))
    }

    /// **I said it right** on a speaking exercise checked by ear, with no transcription (added
    /// after testing, 2026-12-03): the learner played their take beside the voice and says it was
    /// right. The exercise is answered (with no text), counts as right, and its card (item,
    /// productive) is reviewed Good as a learner override. An unknown exercise, or one that is not
    /// `speak`, is no longer available; one already answered was already checked.
    pub fn speak_self_check(
        &mut self,
        store: &mut Store,
        settings: &RunSettings,
        exercise_id: &str,
        clock: &dyn Clock,
    ) -> Result<Grade, RunError> {
        let index = self.index_of(exercise_id)?;
        if self.answered[index].is_some() {
            return Err(RunError::AlreadyChecked);
        }
        let ex = &self.exercises[index];
        if !matches!(ex.body, Body::Speak { .. }) {
            return Err(RunError::NotAvailable);
        }
        let now = clock.now_ms();
        if store.introduce(&ex.item_id, now)? {
            self.introduced.push(ex.item_id.clone());
        }
        let rating = rating_for(&Outcome {
            verdict: srs::Verdict::Correct,
            used_hint: false,
            exercise_type: ex.kind().as_str().to_string(),
            response_ms: None,
            learner_override: true,
        });
        let context = self.review_context(ex, srs::Verdict::Correct, None);
        store.review(
            &ex.item_id,
            Facet::Productive,
            rating,
            now,
            &context,
            &settings.srs,
        )?;
        let graded = Grade {
            verdict: Verdict::Correct,
            tags: Vec::new(),
            message: Some(SAID_IT_RIGHT.to_string()),
            corrected: None,
            words: Vec::new(),
            rating: Some(rating),
            explanation: None,
            expected: None,
            judge_error: None,
            feedback: None,
        };
        self.answered[index] = Some(Answered {
            answer: Answer::Text(String::new()),
            response_ms: None,
            used_hint: false,
            grade: graded.clone(),
            judge_tags: Vec::new(),
        });
        Ok(graded)
    }

    /// The exercise `exercise_id` and, once answered, its answer, grade and the judge's tags. An
    /// unknown exercise is no longer available.
    pub(crate) fn state(&self, exercise_id: &str) -> Result<ExerciseState<'_>, RunError> {
        let index = self.index_of(exercise_id)?;
        Ok(ExerciseState {
            exercise: &self.exercises[index],
            answered: self.answered[index]
                .as_ref()
                .map(|a| (&a.answer, &a.grade, a.judge_tags.as_slice())),
        })
    }

    /// The AI judge's verdict on a submitted, unchecked answer: the card is reviewed with the
    /// verdict, the submission's hint and response time, and `grade` (module 08's verdict grade)
    /// becomes the answer's grade with the rating as reviewed; `tags` are the judge's error tags.
    /// Refused like "I was right": an unknown exercise, one not yet submitted, or one decided.
    pub(crate) fn judged(
        &mut self,
        store: &mut Store,
        settings: &RunSettings,
        exercise_id: &str,
        mut grade: Grade,
        tags: Vec<String>,
        clock: &dyn Clock,
    ) -> Result<Grade, RunError> {
        let index = self.index_of(exercise_id)?;
        let ex = &self.exercises[index];
        let now = clock.now_ms();
        let answered = unchecked(&mut self.answered[index])?;
        let Some(verdict) = grade.verdict.srs() else {
            return Ok(answered.grade.clone());
        };
        let used_hint = answered.used_hint;
        let response_ms = answered.response_ms;
        let before = store.card(&ex.item_id, ex.facet)?;
        let rating = rating_for(&Outcome {
            verdict,
            used_hint,
            exercise_type: ex.kind().as_str().to_string(),
            response_ms,
            learner_override: false,
        });
        let context = ReviewContext {
            exercise_type: ex.kind().as_str().to_string(),
            verdict,
            response_ms,
            session_id: self.session_id.clone(),
        };
        store.review(&ex.item_id, ex.facet, rating, now, &context, &settings.srs)?;
        grade.rating = Some(rating);
        grade.feedback = self.feedback(store, index, &grade, None, before.as_ref(), now);
        if let Some(answered) = self.answered[index].as_mut() {
            answered.grade = grade.clone();
            answered.judge_tags = tags;
        }
        Ok(grade)
    }

    /// Why the AI judge gave no verdict on a submitted, unchecked answer: kept on its grade, which
    /// stays unchecked (so "I was right" still works), and returned. A decided answer keeps its
    /// grade, which is returned as it is.
    pub(crate) fn judge_failed(
        &mut self,
        exercise_id: &str,
        error: AppError,
    ) -> Result<Grade, RunError> {
        let index = self.index_of(exercise_id)?;
        let slot = &mut self.answered[index];
        match unchecked(slot) {
            Ok(answered) => {
                answered.grade.judge_error = Some(error);
                Ok(answered.grade.clone())
            }
            Err(RunError::AlreadyChecked) => slot
                .as_ref()
                .map(|a| a.grade.clone())
                .ok_or(RunError::EmptyAnswer),
            Err(e) => Err(e),
        }
    }

    /// "I was right" on a submitted, unchecked answer: the answer is accepted from now on
    /// (`accept_learner_answer`) and the card is reviewed Good as a learner override. An unknown
    /// exercise is no longer available; one not yet submitted needs an answer first; any other
    /// verdict, or a second override, was already checked.
    pub fn i_was_right(
        &mut self,
        store: &mut Store,
        settings: &RunSettings,
        exercise_id: &str,
        clock: &dyn Clock,
    ) -> Result<Grade, RunError> {
        self.overridden(store, settings, exercise_id, clock, true)
    }

    /// "I was right", **Just this time** (added after testing, 2026-12-03): the answer counts as
    /// right and the card is reviewed Good as a learner override, as with "I was right", but the
    /// answer is not accepted from now on, so the same answer is left unchecked next time.
    /// Refused as "I was right" is.
    pub fn right_this_once(
        &mut self,
        store: &mut Store,
        settings: &RunSettings,
        exercise_id: &str,
        clock: &dyn Clock,
    ) -> Result<Grade, RunError> {
        self.overridden(store, settings, exercise_id, clock, false)
    }

    /// A learner override of an unchecked answer, remembered (accepted from now on) or not.
    fn overridden(
        &mut self,
        store: &mut Store,
        settings: &RunSettings,
        exercise_id: &str,
        clock: &dyn Clock,
        remember: bool,
    ) -> Result<Grade, RunError> {
        let index = self.index_of(exercise_id)?;
        let Some(answered) = &self.answered[index] else {
            return Err(RunError::EmptyAnswer);
        };
        if answered.grade.verdict != Verdict::Unchecked {
            return Err(RunError::AlreadyChecked);
        }
        let ex = &self.exercises[index];
        let now = clock.now_ms();
        let accepted = if remember {
            accept_learner_answer(store, ex, &answered.answer, now)?
        } else {
            Grade {
                verdict: Verdict::Correct,
                tags: Vec::new(),
                message: None,
                corrected: None,
                words: Vec::new(),
                rating: Some(srs::Rating::Good),
                explanation: None,
                expected: None,
                judge_error: None,
                feedback: None,
            }
        };
        let rating = rating_for(&Outcome {
            verdict: srs::Verdict::Correct,
            used_hint: false,
            exercise_type: ex.kind().as_str().to_string(),
            response_ms: answered.response_ms,
            learner_override: true,
        });
        let context = self.review_context(ex, srs::Verdict::Correct, answered.response_ms);
        store.review(&ex.item_id, ex.facet, rating, now, &context, &settings.srs)?;
        let mut graded = accepted;
        graded.rating = Some(rating);
        if let Some(answered) = self.answered[index].as_mut() {
            answered.grade = graded.clone();
        }
        Ok(graded)
    }

    /// Quits the run part way: the answers already checked keep their reviews and earn their XP
    /// (`xp_for` of an unfinished session: 1 for each correct, almost or typo answer), which the
    /// day is credited with; the session is not finished, so it counts for neither the streak nor
    /// the skill's lesson count.
    pub fn quit(self, store: &mut Store, settings: &RunSettings) -> Result<LessonPaused, RunError> {
        let verdicts: Vec<Verdict> = self
            .counted()
            .map(|answered| answered.grade.verdict)
            .collect();
        let correct = verdicts.iter().filter(|v| **v == Verdict::Correct).count() as u32;
        let right = verdicts
            .iter()
            .filter(|v| matches!(v, Verdict::Correct | Verdict::Almost | Verdict::Typo))
            .count() as u32;
        let exercises = verdicts.len() as u32;
        let xp = xp_for(&SessionResult {
            kind: self.kind,
            verdicts,
            finished: false,
        });
        let daily_xp = store.credit_quit(
            &self.session_id,
            xp,
            exercises,
            correct,
            self.local_date,
            settings.daily_goal_xp,
        )?;
        Ok(LessonPaused {
            xp,
            correct: right,
            daily_xp,
        })
    }

    /// Finishes the run: XP from `xp_for` over the final verdicts; the session row completed; the
    /// session's day credited with the XP, one more session and the daily goal; the weekly
    /// record decided before the credit; the streak recomputed with its frozen days and new
    /// freeze events written. The summary counts an answer still unchecked apart from the
    /// checked ones, so it is never shown as wrong; the session row's `correct` and `exercises`
    /// keep counting the correct answers and every answer submitted.
    pub fn finish(
        self,
        store: &mut Store,
        settings: &RunSettings,
        clock: &dyn Clock,
    ) -> Result<LessonSummary, RunError> {
        let verdicts: Vec<Verdict> = self
            .counted()
            .map(|answered| answered.grade.verdict)
            .collect();
        let correct = verdicts.iter().filter(|v| **v == Verdict::Correct).count() as u32;
        let right = verdicts
            .iter()
            .filter(|v| matches!(v, Verdict::Correct | Verdict::Almost | Verdict::Typo))
            .count() as u32;
        let unchecked = verdicts
            .iter()
            .filter(|v| **v == Verdict::Unchecked)
            .count() as u32;
        let exercises = verdicts.len() as u32;
        let perfect_bonus =
            if self.kind == SessionKind::Lesson && !verdicts.contains(&Verdict::Wrong) {
                XP_NO_WRONG
            } else {
                0
            };
        let xp = xp_for(&SessionResult {
            kind: self.kind,
            verdicts,
            finished: true,
        });
        let quick_round = self
            .exercises
            .iter()
            .zip(&self.answered)
            .find_map(|(ex, answered)| {
                let (Body::MatchPairs { pairs, .. }, Some(answered)) = (&ex.body, answered) else {
                    return None;
                };
                let Answer::Pairs(given) = &answered.answer else {
                    return None;
                };
                ex.is_quick_round().then(|| QuickRoundResult {
                    matched: right_pairs(pairs.len(), given),
                    pairs: pairs.len() as u32,
                })
            });
        let learned: Vec<WordLine> = self.introduced.iter().map(|id| WordLine::of(id)).collect();
        let mut to_watch: Vec<WordLine> = Vec::new();
        for (ex, answered) in self.exercises.iter().zip(&self.answered) {
            if let Some(answered) = answered
                && answered.grade.verdict == Verdict::Wrong
                && !to_watch.iter().any(|line| line.item_id == ex.item_id)
            {
                to_watch.push(WordLine::of(&ex.item_id));
            }
        }
        let practice_minutes =
            (!to_watch.is_empty()).then(|| minutes_for(2 * to_watch.len() as u32));
        let done = store.finish_session(&SessionEnd {
            id: &self.session_id,
            ended_at: clock.now_ms(),
            xp,
            exercises,
            correct,
            day: self.local_date,
            today: local_date(clock),
            goal_xp: settings.daily_goal_xp,
        })?;
        Ok(LessonSummary {
            xp,
            correct: right,
            checked: exercises - unchecked,
            unchecked,
            total: self
                .exercises
                .iter()
                .filter(|ex| !ex.is_quick_round())
                .count() as u32,
            streak: done.streak.length,
            freezes: done.streak.freezes,
            record_week: done.record_week,
            message: done.record_week.then(|| WEEKLY_RECORD.to_string()),
            daily_xp: done.daily_xp,
            goal_xp: settings.daily_goal_xp,
            goal_reached_now: goal_crossed(done.daily_xp, xp, settings.daily_goal_xp),
            skill: None,
            unit_complete: None,
            learned,
            to_watch,
            practice_minutes,
            freeze_earned: done.freeze_earned,
            perfect_bonus,
            quick_round,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::content::test_support::{EXAMPLE_SYLLABUS, example_forms};
    use crate::content::{Syllabus, parse_syllabus};
    use crate::exercise::types::{Body, Origin};
    use crate::grading::Direction;
    use crate::srs::{DAY_MS, Facet, Rating, replay};
    use crate::store::AnswerSource;

    const SKILL: &str = "es.a1.u01.s01";

    struct At(i64);

    impl Clock for At {
        fn now_ms(&self) -> i64 {
            self.0
        }
        fn utc_offset_minutes(&self) -> i32 {
            0
        }
    }

    /// Midday UTC on day `n` after 2026-01-04 (day 1 is a Monday).
    fn day(n: i64) -> At {
        let start = LocalDate::parse("2026-01-04").unwrap().days();
        At((start + n) * DAY_MS + DAY_MS / 2)
    }

    fn syllabus() -> Syllabus {
        parse_syllabus("valid-es.yaml", EXAMPLE_SYLLABUS).unwrap()
    }

    fn started() -> Store {
        let mut store = Store::open_in_memory().unwrap();
        store
            .start_course(&syllabus(), &example_forms(), 0)
            .unwrap();
        store
    }

    fn exercise(id: &str, item: &str, body: Body) -> Exercise {
        Exercise {
            id: id.into(),
            item_id: format!("{SKILL}#{item}"),
            facet: body.kind().facet(),
            origin: Origin::Template,
            body,
        }
    }

    /// Three exercises: a pick, a translation of the item's own prompt, and one of another
    /// prompt.
    fn lesson(seq: u32) -> Lesson {
        Lesson {
            schema: Lesson::SCHEMA.into(),
            lang: Lang::Es,
            skill_id: SKILL.into(),
            seq,
            origin: Origin::Template,
            exercises: vec![
                exercise(
                    "e1",
                    "l:día",
                    Body::PickMeaning {
                        prompt_target: "el día".into(),
                        options: vec!["night".into(), "day".into(), "hello".into(), "good".into()],
                        answer_index: 1,
                    },
                ),
                exercise(
                    "e2",
                    "e:2",
                    Body::TranslateToTarget {
                        prompt_en: "Good morning.".into(),
                        target: "Buenos días.".into(),
                        accepted: vec!["Buenos días.".into()],
                        tiles: None,
                    },
                ),
                exercise(
                    "e3",
                    "e:2",
                    Body::TranslateToTarget {
                        prompt_en: "Morning!".into(),
                        target: "Buenos días.".into(),
                        accepted: vec!["Buenos días.".into()],
                        tiles: None,
                    },
                ),
            ],
            ai: None,
        }
    }

    fn submit(id: &str, answer: Answer) -> Submission {
        Submission {
            exercise_id: id.into(),
            answer,
            response_ms: Some(4_000),
            used_hint: false,
        }
    }

    fn text(s: &str) -> Answer {
        Answer::Text(s.into())
    }

    #[test]
    fn the_runner_refuses_with_the_three_messages() {
        let mut store = started();
        let forms = example_forms();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut run = LessonRun::start_lesson(&mut store, &lesson(1), "s1", &clock).unwrap();
        assert_eq!(run.exercises().len(), 3);
        let err = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e9", Answer::Choice(1)),
                &clock,
            )
            .unwrap_err();
        assert_eq!(err.to_string(), "This exercise is no longer available.");
        let err = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e2", text(" ¡! ")),
                &clock,
            )
            .unwrap_err();
        assert_eq!(err.to_string(), "Type an answer first.");
        let err = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e1", Answer::Pairs(vec![])),
                &clock,
            )
            .unwrap_err();
        assert_eq!(err, RunError::EmptyAnswer);
        assert!(store.review_log().unwrap().is_empty(), "nothing recorded");
        let grade = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e1", Answer::Choice(1)),
                &clock,
            )
            .unwrap();
        assert_eq!(grade.verdict, Verdict::Correct);
        let err = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e1", Answer::Choice(1)),
                &clock,
            )
            .unwrap_err();
        assert_eq!(err.to_string(), "This exercise was already checked.");
        let err = run
            .i_was_right(&mut store, &settings, "e1", &clock)
            .unwrap_err();
        assert_eq!(err, RunError::AlreadyChecked);
        let err = run
            .i_was_right(&mut store, &settings, "e2", &clock)
            .unwrap_err();
        assert_eq!(err, RunError::EmptyAnswer);
        let err = run
            .i_was_right(&mut store, &settings, "e7", &clock)
            .unwrap_err();
        assert_eq!(err, RunError::NotAvailable);
        assert_eq!(
            RunError::Store(StoreError::UnknownItem("x".into())).to_string(),
            "unknown item x"
        );
    }

    /// I don't know (added after testing): wrong, with the expected answer to show, and the card
    /// reviewed Again; a second answer, an unknown exercise and a speaking exercise are refused.
    #[test]
    fn i_dont_know_is_wrong_with_the_answer_and_reviews_again() {
        let mut store = started();
        let forms = example_forms();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut run = LessonRun::start_lesson(&mut store, &lesson(1), "s1", &clock).unwrap();
        let grade = run
            .dont_know(&mut store, &forms, &settings, "e2", Some(9_000), &clock)
            .unwrap();
        assert_eq!(
            (grade.verdict, grade.rating),
            (Verdict::Wrong, Some(Rating::Again))
        );
        assert_eq!(grade.corrected.as_deref(), Some("Buenos días."));
        let log = store.review_log().unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].rating, Rating::Again);
        assert_eq!(log[0].response_ms, Some(9_000));
        let grade = run
            .dont_know(&mut store, &forms, &settings, "e1", None, &clock)
            .unwrap();
        assert_eq!(grade.verdict, Verdict::Wrong);
        assert_eq!(grade.corrected.as_deref(), Some("day"), "the right option");
        assert_eq!(
            run.dont_know(&mut store, &forms, &settings, "e2", None, &clock)
                .unwrap_err(),
            RunError::AlreadyChecked
        );
        assert_eq!(
            run.dont_know(&mut store, &forms, &settings, "e9", None, &clock)
                .unwrap_err(),
            RunError::NotAvailable
        );
        assert_eq!(
            store.review_log().unwrap().len(),
            2,
            "refusals record nothing"
        );
        let mut speaking = lesson(2);
        speaking.exercises[2].body = Body::Speak {
            text: "Buenos días.".into(),
            prompt_en: "Good morning.".into(),
        };
        let mut run = LessonRun::start_lesson(&mut store, &speaking, "s2", &clock).unwrap();
        assert_eq!(
            run.dont_know(&mut store, &forms, &settings, "e3", None, &clock)
                .unwrap_err(),
            RunError::NotAvailable
        );
    }

    /// Just this time: right now, reviewed Good, but the same answer is unchecked in the next
    /// lesson, since it was not accepted from now on.
    /// I said it right (a speaking exercise checked by ear): right, reviewed Good, once; a second
    /// press, and any other exercise, are refused.
    #[test]
    fn a_speaking_exercise_can_be_checked_by_ear() {
        let mut store = started();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut speaking = lesson(1);
        speaking.exercises[2].body = Body::Speak {
            text: "Buenos días.".into(),
            prompt_en: "Good morning.".into(),
        };
        let mut run = LessonRun::start_lesson(&mut store, &speaking, "s1", &clock).unwrap();
        let grade = run
            .speak_self_check(&mut store, &settings, "e3", &clock)
            .unwrap();
        assert_eq!(
            (grade.verdict, grade.rating, grade.message.as_deref()),
            (Verdict::Correct, Some(Rating::Good), Some(SAID_IT_RIGHT))
        );
        let log = store.review_log().unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(log[0].facet, Facet::Productive);
        assert_eq!(
            run.speak_self_check(&mut store, &settings, "e3", &clock)
                .unwrap_err(),
            RunError::AlreadyChecked
        );
        assert_eq!(
            run.speak_self_check(&mut store, &settings, "e1", &clock)
                .unwrap_err(),
            RunError::NotAvailable
        );
        let summary = run.finish(&mut store, &settings, &clock).unwrap();
        assert_eq!((summary.correct, summary.checked), (1, 1));
    }

    #[test]
    fn right_this_once_is_not_remembered() {
        let mut store = started();
        let forms = example_forms();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut run = LessonRun::start_lesson(&mut store, &lesson(1), "s1", &clock).unwrap();
        let grade = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e2", text("Buen día")),
                &clock,
            )
            .unwrap();
        assert_eq!(grade.verdict, Verdict::Unchecked);
        let grade = run
            .right_this_once(&mut store, &settings, "e2", &clock)
            .unwrap();
        assert_eq!(
            (grade.verdict, grade.rating),
            (Verdict::Correct, Some(Rating::Good))
        );
        assert_eq!(store.review_log().unwrap().len(), 1);
        assert_eq!(
            run.right_this_once(&mut store, &settings, "e2", &clock)
                .unwrap_err(),
            RunError::AlreadyChecked
        );
        let mut run = LessonRun::start_lesson(&mut store, &lesson(2), "s2", &clock).unwrap();
        let again = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e2", text("Buen día")),
                &clock,
            )
            .unwrap();
        assert_eq!(
            again.verdict,
            Verdict::Unchecked,
            "not accepted from now on"
        );
    }

    #[test]
    fn i_was_right_makes_the_same_answer_correct_offline() {
        let mut store = started();
        let forms = example_forms();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut run = LessonRun::start_lesson(&mut store, &lesson(1), "s1", &clock).unwrap();
        let grade = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e2", text("Buen día")),
                &clock,
            )
            .unwrap();
        assert_eq!((grade.verdict, grade.rating), (Verdict::Unchecked, None));
        assert!(
            store.review_log().unwrap().is_empty(),
            "unchecked reviews nothing"
        );
        assert!(
            store
                .card(&format!("{SKILL}#e:2"), Facet::Productive)
                .unwrap()
                .is_some()
        );
        let grade = run
            .i_was_right(&mut store, &settings, "e2", &clock)
            .unwrap();
        assert_eq!(
            (grade.verdict, grade.rating),
            (Verdict::Correct, Some(Rating::Good))
        );
        assert_eq!(
            run.i_was_right(&mut store, &settings, "e2", &clock)
                .unwrap_err(),
            RunError::AlreadyChecked
        );
        let learner = store
            .accepted_answers(&format!("{SKILL}#e:2"), Direction::ToTarget)
            .unwrap();
        assert_eq!(learner.last().unwrap().source, AnswerSource::Learner);
        assert_eq!(learner.last().unwrap().display, "Buen día");
        let grade = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e3", text("Buen día")),
                &clock,
            )
            .unwrap();
        assert_eq!(
            grade.verdict,
            Verdict::Unchecked,
            "another prompt, no stored answers"
        );
        run.i_was_right(&mut store, &settings, "e3", &clock)
            .unwrap();
        let log = store.review_log().unwrap();
        assert_eq!(log.len(), 2);
        assert!(
            log.iter()
                .all(|e| e.rating == Rating::Good && e.response_ms == Some(4_000))
        );

        let mut next = LessonRun::start_lesson(&mut store, &lesson(2), "s2", &clock).unwrap();
        for id in ["e2", "e3"] {
            let grade = next
                .submit(
                    &mut store,
                    &forms,
                    &settings,
                    &submit(id, text("buen día")),
                    &clock,
                )
                .unwrap();
            assert_eq!(grade.verdict, Verdict::Correct, "{id}");
        }
        let cards: Vec<_> = store
            .cards()
            .unwrap()
            .into_iter()
            .filter(|c| c.reps > 0)
            .collect();
        assert_eq!(replay(&store.review_log().unwrap(), &settings.srs), cards);
    }

    #[test]
    fn the_first_scored_take_rates_and_later_takes_return_its_grade() {
        let mut store = started();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut with_speak = lesson(1);
        with_speak.exercises.push(exercise(
            "e4",
            "e:2",
            Body::Speak {
                text: "Buenos días.".into(),
                prompt_en: "Good morning.".into(),
            },
        ));
        let mut run = LessonRun::start_lesson(&mut store, &with_speak, "s1", &clock).unwrap();
        let numbers = crate::content::Numbers::default();
        let half = crate::speech::score(Lang::Es, "Buenos días.", "buenos", &numbers, 0.8);
        let (grade, rated) = run
            .spoken(&mut store, &settings, "e4", "buenos", &half, &clock)
            .unwrap();
        assert!(rated);
        assert_eq!(
            (grade.verdict, grade.rating),
            (Verdict::Almost, Some(Rating::Hard))
        );
        assert_eq!(grade.words, ["días"]);
        let log = store.review_log().unwrap();
        assert_eq!(log.len(), 1);
        assert_eq!(
            (
                log[0].facet,
                log[0].rating,
                log[0].exercise_type.as_str(),
                log[0].response_ms
            ),
            (Facet::Productive, Rating::Hard, "speak", None)
        );
        let full = crate::speech::score(Lang::Es, "Buenos días.", "buenos días", &numbers, 0.8);
        let (again, rated) = run
            .spoken(&mut store, &settings, "e4", "buenos días", &full, &clock)
            .unwrap();
        assert!(!rated);
        assert_eq!(again, grade, "the first take's grade");
        assert_eq!(
            store.review_log().unwrap().len(),
            1,
            "practice reviews nothing"
        );
        for other in ["e1", "e9"] {
            assert_eq!(
                run.spoken(&mut store, &settings, other, "x", &full, &clock)
                    .unwrap_err(),
                RunError::NotAvailable
            );
        }
        let summary = run.finish(&mut store, &settings, &clock).unwrap();
        // The first take was almost, which the lesson end counts as right (PRODUCT F5).
        assert_eq!((summary.correct, summary.total), (1, 4));
    }

    /// Words to watch (module 15): each item answered wrong once, in order, however often it was
    /// wrong; an almost answer is not one of them; the practice of two items takes about a minute.
    #[test]
    fn words_to_watch_are_the_wrong_answers_each_once() {
        let mut store = started();
        let forms = example_forms();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut run = LessonRun::start_lesson(&mut store, &lesson(1), "s1", &clock).unwrap();
        // A wrong option, and I don't know twice on the same item (a free translation that
        // misses is unchecked, not wrong).
        let grade = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e1", Answer::Choice(0)),
                &clock,
            )
            .unwrap();
        assert_eq!(grade.verdict, Verdict::Wrong);
        for id in ["e2", "e3"] {
            let grade = run
                .dont_know(&mut store, &forms, &settings, id, None, &clock)
                .unwrap();
            assert_eq!(grade.verdict, Verdict::Wrong, "{id}");
        }
        let summary = run.finish(&mut store, &settings, &clock).unwrap();
        let ids = |lines: &[WordLine]| lines.iter().map(|l| l.item_id.clone()).collect::<Vec<_>>();
        assert_eq!(
            ids(&summary.to_watch),
            [format!("{SKILL}#l:día"), format!("{SKILL}#e:2")]
        );
        assert_eq!(summary.practice_minutes, Some(1));

        let mut run = LessonRun::start_lesson(&mut store, &lesson(2), "s2", &clock).unwrap();
        run.submit(
            &mut store,
            &forms,
            &settings,
            &submit("e2", text("Buenos dias")),
            &clock,
        )
        .unwrap();
        let summary = run.finish(&mut store, &settings, &clock).unwrap();
        assert!(summary.to_watch.is_empty(), "almost is not to watch");
        assert!(summary.learned.is_empty(), "nothing new the second time");
        assert_eq!(summary.practice_minutes, None);
    }

    /// The result's line (module 20): a wrong pick names the word and its meaning and brings the
    /// card back soon; a wrong sentence gives a correct answer; the same item right after a miss
    /// came back; a right answer with its accents says so; any other right answer is plain.
    #[test]
    fn a_result_gets_its_line() {
        let mut store = started();
        let forms = example_forms();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut run = LessonRun::start_lesson(&mut store, &lesson(1), "s1", &clock).unwrap();
        let wrong = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e1", Answer::Choice(0)),
                &clock,
            )
            .unwrap();
        assert_eq!(
            wrong.feedback,
            Some(Feedback {
                kind: FeedbackKind::Meaning,
                variant: 0,
                target: Some("El día".into()),
                meaning: Some("day".into()),
                again_soon: true,
            })
        );
        let missed = run
            .dont_know(&mut store, &forms, &settings, "e2", None, &clock)
            .unwrap();
        let line = missed.feedback.unwrap();
        assert_eq!(line.kind, FeedbackKind::Answer);
        assert_eq!(line.target.as_deref(), Some("Buenos días."));
        let back = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e3", text("Buenos días.")),
                &clock,
            )
            .unwrap();
        assert_eq!(back.feedback.unwrap().kind, FeedbackKind::CameBack);

        let mut run = LessonRun::start_lesson(&mut store, &lesson(2), "s2", &clock).unwrap();
        let right = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e1", Answer::Choice(1)),
                &clock,
            )
            .unwrap();
        let plain = right.feedback.unwrap();
        assert!(
            plain.kind == FeedbackKind::Plain || plain.kind == FeedbackKind::Tricky,
            "{plain:?}"
        );
        assert!(plain.variant < 5 && !plain.again_soon);
        let accents = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e2", text("Buenos días.")),
                &clock,
            )
            .unwrap();
        assert!(
            matches!(
                accents.feedback.unwrap().kind,
                FeedbackKind::Accents | FeedbackKind::Tricky
            ),
            "a right answer with its accents"
        );
        let almost = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e3", text("Buenos dias")),
                &clock,
            )
            .unwrap();
        assert_eq!(almost.verdict, Verdict::Almost);
        assert_eq!(
            almost.feedback, None,
            "almost keeps module 03's message alone"
        );
    }

    /// A word's `listen_type` missed names the word's meaning (module 20), which the store knows.
    #[test]
    fn a_missed_listen_type_of_a_word_says_its_meaning() {
        let mut store = started();
        let forms = example_forms();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut listening = lesson(1);
        listening.exercises[0].body = Body::ListenType {
            text: "el día".into(),
            accepted: vec!["el día".into()],
        };
        listening.exercises[0].facet = Facet::Productive;
        let mut run = LessonRun::start_lesson(&mut store, &listening, "s1", &clock).unwrap();
        let wrong = run
            .submit(
                &mut store,
                &forms,
                &settings,
                &submit("e1", text("la noche")),
                &clock,
            )
            .unwrap();
        let line = wrong.feedback.unwrap();
        assert_eq!(line.kind, FeedbackKind::Meaning);
        assert_eq!(line.target.as_deref(), Some("El día"));
        assert_eq!(line.meaning.as_deref(), Some("day"));
        assert!(line.again_soon);
    }

    /// A speaking take gets the lines of any other answer (module 20): a right take is praised,
    /// an almost take keeps its message alone, a wrong one gets the kinder line.
    #[test]
    fn a_speaking_take_gets_its_line() {
        let mut store = started();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut with_speak = lesson(1);
        with_speak.exercises.push(exercise(
            "e4",
            "e:2",
            Body::Speak {
                text: "Buenos días.".into(),
                prompt_en: "Good morning.".into(),
            },
        ));
        let mut run = LessonRun::start_lesson(&mut store, &with_speak, "s1", &clock).unwrap();
        let numbers = crate::content::Numbers::default();
        let full = crate::speech::score(Lang::Es, "Buenos días.", "buenos días", &numbers, 0.8);
        let (grade, _) = run
            .spoken(&mut store, &settings, "e4", "buenos días", &full, &clock)
            .unwrap();
        assert_eq!(grade.verdict, Verdict::Correct);
        let line = grade.feedback.unwrap();
        assert!(
            matches!(line.kind, FeedbackKind::Plain | FeedbackKind::Tricky),
            "a take is never graded for its accents: {line:?}"
        );
        assert!(line.variant < 5 && !line.again_soon);

        let mut run = LessonRun::start_lesson(&mut store, &with_speak, "s2", &clock).unwrap();
        let none = crate::speech::score(Lang::Es, "Buenos días.", "gracias", &numbers, 0.8);
        let (wrong, _) = run
            .spoken(&mut store, &settings, "e4", "gracias", &none, &clock)
            .unwrap();
        assert_eq!(wrong.verdict, Verdict::Wrong);
        let line = wrong.feedback.unwrap();
        assert_eq!(line.kind, FeedbackKind::Answer);
        assert_eq!(line.target.as_deref(), Some("Buenos días."));
    }

    /// An AI judge's verdict gets the lines of any other answer (module 20): right is praised,
    /// almost keeps the judge's message alone, wrong gets the kinder line.
    #[test]
    fn a_judged_answer_gets_its_line() {
        let mut store = started();
        let forms = example_forms();
        let settings = RunSettings::default();
        let clock = day(1);
        let verdict = |verdict, corrected: Option<&str>| Grade {
            verdict,
            tags: Vec::new(),
            message: None,
            corrected: corrected.map(String::from),
            words: Vec::new(),
            rating: None,
            explanation: None,
            expected: None,
            judge_error: None,
            feedback: None,
        };
        let mut run = LessonRun::start_lesson(&mut store, &lesson(1), "s1", &clock).unwrap();
        for id in ["e2", "e3"] {
            let first = run
                .submit(
                    &mut store,
                    &forms,
                    &settings,
                    &submit(id, text("Muy buenas mañanas")),
                    &clock,
                )
                .unwrap();
            assert_eq!(first.verdict, Verdict::Unchecked, "{id}");
        }
        let right = run
            .judged(
                &mut store,
                &settings,
                "e2",
                verdict(Verdict::Correct, None),
                Vec::new(),
                &clock,
            )
            .unwrap();
        let line = right.feedback.unwrap();
        assert!(matches!(
            line.kind,
            FeedbackKind::Plain | FeedbackKind::Tricky
        ));
        let stored = run.state("e2").unwrap().answered.unwrap().1.clone();
        assert_eq!(stored.feedback, Some(line), "the sheet and the run agree");
        let wrong = run
            .judged(
                &mut store,
                &settings,
                "e3",
                verdict(Verdict::Wrong, Some("Buenos días.")),
                Vec::new(),
                &clock,
            )
            .unwrap();
        let line = wrong.feedback.unwrap();
        assert_eq!(line.kind, FeedbackKind::Answer);
        assert_eq!(line.target.as_deref(), Some("Buenos días."));
        assert!(line.again_soon);
    }

    #[test]
    fn finishing_awards_xp_and_the_bonus() {
        let mut store = started();
        let forms = example_forms();
        let settings = RunSettings::default();
        let clock = day(1);
        let mut run = LessonRun::start_lesson(&mut store, &lesson(1), "s1", &clock).unwrap();
        let fast = Submission {
            response_ms: Some(1_000),
            ..submit("e1", Answer::Choice(1))
        };
        let grade = run
            .submit(&mut store, &forms, &settings, &fast, &clock)
            .unwrap();
        assert_eq!(
            grade.rating,
            Some(Rating::Easy),
            "the runner rates with the time"
        );
        run.submit(
            &mut store,
            &forms,
            &settings,
            &submit("e2", text("Buenos dias")),
            &clock,
        )
        .unwrap();
        let summary = run.finish(&mut store, &settings, &clock).unwrap();
        assert_eq!(
            summary,
            LessonSummary {
                xp: 2 + 10 + 5,
                // "Buenos dias" is almost, which counts as right (PRODUCT F5).
                correct: 2,
                checked: 2,
                unchecked: 0,
                total: 3,
                streak: 1,
                freezes: 0,
                record_week: false,
                message: None,
                daily_xp: 17,
                goal_xp: 20,
                goal_reached_now: false,
                skill: None,
                unit_complete: None,
                learned: vec![
                    WordLine::of(&format!("{SKILL}#l:día")),
                    WordLine::of(&format!("{SKILL}#e:2")),
                ],
                to_watch: Vec::new(),
                practice_minutes: None,
                freeze_earned: false,
                // "Buenos dias" was almost, not wrong, so the lesson had no wrong answer.
                perfect_bonus: 5,
                quick_round: None,
            }
        );
        let mut run = LessonRun::start_lesson(&mut store, &lesson(1), "s2", &clock).unwrap();
        run.submit(
            &mut store,
            &forms,
            &settings,
            &submit("e1", Answer::Choice(0)),
            &clock,
        )
        .unwrap();
        let summary = run.finish(&mut store, &settings, &clock).unwrap();
        assert_eq!((summary.xp, summary.daily_xp), (10, 27));
    }

    #[test]
    fn a_hundred_lessons_in_a_day_and_freezes_only_earned() {
        let mut store = started();
        let settings = RunSettings::default();
        let clock = day(1);
        for n in 0..100 {
            let run =
                LessonRun::start_lesson(&mut store, &lesson(1), &format!("a{n}"), &clock).unwrap();
            run.finish(&mut store, &settings, &clock).unwrap();
        }
        let daily = store.daily().unwrap();
        assert_eq!(daily.len(), 1);
        assert_eq!(daily[0].sessions, 100);
        assert!(store.freeze_events().unwrap().is_empty());
        for n in 2..=7 {
            let clock = day(n);
            let run =
                LessonRun::start_review(&mut store, Lang::Es, Vec::new(), &format!("r{n}"), &clock)
                    .unwrap();
            let summary = run.finish(&mut store, &settings, &clock).unwrap();
            assert_eq!((summary.streak, summary.xp), (n as u32, 5));
        }
        let events = store.freeze_events().unwrap();
        assert_eq!(events.len(), 1);
        assert_eq!(events[0].streak_len, 7);
    }

    #[test]
    fn a_weekly_record_is_announced() {
        let mut store = started();
        let settings = RunSettings::default();
        let forms = example_forms();
        // Week 1: one lesson of 15 XP. Week 2: a lesson of 15 (no record), then one of 16.
        for (n, id) in [(1, "w1"), (8, "w2a")] {
            let clock = day(n);
            let run = LessonRun::start_lesson(&mut store, &lesson(1), id, &clock).unwrap();
            assert_eq!(
                run.finish(&mut store, &settings, &clock).unwrap().message,
                None
            );
        }
        let clock = day(9);
        let mut run = LessonRun::start_lesson(&mut store, &lesson(1), "w2b", &clock).unwrap();
        run.submit(
            &mut store,
            &forms,
            &settings,
            &submit("e1", Answer::Choice(1)),
            &clock,
        )
        .unwrap();
        let summary = run.finish(&mut store, &settings, &clock).unwrap();
        assert!(summary.record_week);
        assert_eq!(summary.message.as_deref(), Some("New weekly record!"));
    }
}
