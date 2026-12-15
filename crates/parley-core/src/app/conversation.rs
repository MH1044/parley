//! Conversation role-play in the app service (docs/modules/11-conversation-roleplay.md):
//! `scenario_list`, `conversation_start`, `conversation_get`, `conversation_transcribe`,
//! `conversation_turn`, `conversation_end` and `conversation_add_word`.
//!
//! A turn and a summary are made as module 08's judge is: begun with the service locked (the
//! store is read, the request built), the one call made with nothing locked (a turn streams its
//! reply through the callback it is given), completed with the service locked again (the answer
//! is checked, the turn written, the charge counted). Starting a conversation makes no AI call;
//! the interface speaks the opening and each validated reply with `tts_play`, passing the
//! conversation's id so a natural voice's charge is counted in the conversation's cost.

use std::path::PathBuf;
use std::sync::Arc;

use super::lesson::{AiAccess, open_cache};
use super::speak::{Begun, TranscribeJob, TranscribeOutcome, too_quiet};
use super::{AI_CACHE_FILE, Course, Parley, not_started, open_store, session_id};
use crate::ai::{
    AiClient, AiError, CONVERSATIONS_OFFLINE, Cache, ConversationState, ConversationSummary,
    RoleplayCtx, RoleplayError, SummaryAnswer, SummaryPlan, TurnOutcome, TurnPlan, TurnResult,
    add_word, bundled_scenarios, conversation_state, conversation_xp, empty_summary,
    finish_summary, finish_turn, heard_text, known_lemmas, plan_summary, plan_turn, run_summary,
    run_turn, start_conversation, stored_summary,
};
use crate::api::{AddedWord, ScenarioInfo, ScenarioList, Transcribed, Transcriber, Unfinished};
use crate::content::{Lang, Scenario};
use crate::env::{local_date, local_date_at};
use crate::error::{AppError, ErrorCode};
use crate::store::SessionEnd;

/// "This conversation is no longer available."
fn gone() -> AppError {
    RoleplayError::Closed.into()
}

fn needs_consent() -> AppError {
    AiError::NeedsConsent.into()
}

/// The error of an AI client that could not be made for a conversation: an offline or missing
/// local model is the tab's own line; the rest keep their messages.
fn client_error(error: AiError) -> AppError {
    match error {
        AiError::NeedsConsent => needs_consent(),
        AiError::Offline | AiError::LocalDown { .. } => {
            AppError::new(ErrorCode::Offline, CONVERSATIONS_OFFLINE)
        }
        other => other.into(),
    }
}

/// The provider's client, or why conversations cannot start: no provider or no consent is
/// `needs_consent` (the interface opens the short AI panel first, I12), and a provider that
/// cannot be reached is "Conversations need a connection or a local model.".
fn ready(ai: Option<AiAccess>) -> Result<Arc<dyn AiClient>, AppError> {
    match ai {
        None => Err(needs_consent()),
        Some(Err(error)) => Err(client_error(error)),
        Some(Ok(client)) => {
            if client.status().needs_consent {
                Err(needs_consent())
            } else {
                Ok(client)
            }
        }
    }
}

/// What a scenario's screen is built from: the course, the scenario and the learner's words.
struct Parts {
    course: Arc<Course>,
    scenario: &'static Scenario,
    lang: Lang,
    known: Vec<String>,
    personal: Vec<String>,
}

impl Parts {
    fn ctx(&self) -> RoleplayCtx<'_> {
        RoleplayCtx {
            scenario: self.scenario,
            lang: self.lang,
            syllabus: &self.course.syllabus,
            forms: &self.course.forms,
            numbers: &self.course.numbers,
            known_lemmas: self.known.clone(),
            personal_lemmas: self.personal.clone(),
        }
    }
}

/// A P7 call to make with no lock held.
pub struct TurnJob {
    plan: TurnPlan,
    client: Arc<dyn AiClient>,
    cache_path: PathBuf,
    now_ms: i64,
}

impl TurnJob {
    pub fn conversation_id(&self) -> &str {
        &self.plan.id
    }

    /// Opens cache/ai.sqlite3 and makes the one streamed request; `on_delta` gets the reply as far
    /// as it has been read.
    pub fn run(&self, on_delta: &mut dyn FnMut(&str)) -> TurnOutcome {
        let cache: Cache = open_cache(&self.cache_path, self.now_ms);
        run_turn(&*self.client, &cache, &self.plan, on_delta)
    }
}

/// A P8 call to make with no lock held.
pub struct SummaryJob {
    plan: SummaryPlan,
    client: Arc<dyn AiClient>,
    cache_path: PathBuf,
    now_ms: i64,
}

/// What a summary call gave and what it was charged.
pub struct SummaryOutcome {
    result: Result<crate::ai::Called<SummaryAnswer>, AiError>,
    charge: Option<i64>,
}

impl SummaryJob {
    pub fn conversation_id(&self) -> &str {
        &self.plan.id
    }

    pub fn run(&self) -> SummaryOutcome {
        let cache = open_cache(&self.cache_path, self.now_ms);
        let (result, charge) = run_summary(&*self.client, &cache, &self.plan);
        SummaryOutcome { result, charge }
    }
}

/// What `conversation_end`'s first step gives: the summary at once, or the call to make.
pub enum ConversationEnd {
    Done(Box<ConversationSummary>),
    Pending(Box<SummaryJob>),
}

/// What `conversation_transcribe`'s first step gives: the text at once (the take was already
/// transcribed, no request, I5), or the transcription to make.
pub enum ConversationTranscribe {
    Done(Transcribed),
    Pending(TranscribeJob),
}

impl Parley {
    /// The course, the scenario and the learner's words for a conversation of `lang`.
    fn roleplay_parts(&mut self, lang: Lang, scenario_id: &str) -> Result<Parts, AppError> {
        let course = self.content.get(&lang).cloned().ok_or_else(not_started)?;
        let scenario = bundled_scenarios()
            .iter()
            .find(|s| s.id == scenario_id && s.languages.contains_key(&lang))
            .ok_or_else(gone)?;
        let store = open_store(&mut self.store)?;
        let introduced = store.introduced_skills(lang)?;
        let known = known_lemmas(&course.syllabus, &introduced);
        let personal = store
            .personal_items(lang)?
            .into_iter()
            .flat_map(|item| item.lemmas)
            .collect();
        Ok(Parts {
            course,
            scenario,
            lang,
            known,
            personal,
        })
    }

    /// The parts of an existing conversation.
    fn conversation_parts(&mut self, id: &str) -> Result<Parts, AppError> {
        let store = open_store(&mut self.store)?;
        let row = store.conversation(id)?.ok_or_else(gone)?;
        self.roleplay_parts(row.lang, &row.scenario_id)
    }

    /// The scenarios of a course language, each with its unfinished conversation, and whether a
    /// conversation can be started: not with AI not set up (`needs_setup`, the interface opens
    /// the short AI panel first) and not with no connection and no local model.
    pub fn scenario_list(
        &mut self,
        lang: &str,
        ai: Option<AiAccess>,
    ) -> Result<ScenarioList, AppError> {
        let lang: Lang = lang.parse().map_err(|_| {
            AppError::new(
                ErrorCode::InvalidInput,
                format!("Unknown value {lang} for lang."),
            )
        })?;
        if !self.content.contains_key(&lang) {
            return Err(not_started());
        }
        let store = open_store(&mut self.store)?;
        let mut scenarios = Vec::new();
        for scenario in bundled_scenarios() {
            let Some(section) = scenario.languages.get(&lang) else {
                continue;
            };
            let cap = u32::try_from(scenario.turn_cap).unwrap_or(12);
            let unfinished = store
                .unfinished_conversation(lang, &scenario.id)?
                .map(|row| {
                    let turn = (row.turns + 1).min(cap);
                    Unfinished {
                        conversation_id: row.id,
                        turn,
                        cap,
                        label: format!("Continue: {}, turn {turn}", scenario.title_en),
                    }
                });
            scenarios.push(ScenarioInfo {
                id: scenario.id.clone(),
                title_en: scenario.title_en.clone(),
                cefr: scenario.cefr,
                partner_role_en: scenario.partner_role_en.clone(),
                learner_role_en: scenario.learner_role_en.clone(),
                setting_en: section.setting_en.clone(),
                goals: scenario.goals.clone(),
                turn_cap: cap,
                unfinished,
            });
        }
        let (ready, needs_setup, message) = match ready(ai) {
            Ok(_) => (true, false, None),
            Err(e) if e.code == ErrorCode::NeedsConsent => (false, true, None),
            Err(e) => (false, false, Some(e.message)),
        };
        Ok(ScenarioList {
            scenarios,
            ready,
            needs_setup,
            message,
        })
    }

    /// Starts a conversation: its opening is stored as turn 0 and no AI call is made. Refused as
    /// the list is when conversations cannot start (`needs_consent`, or offline).
    pub fn conversation_start(
        &mut self,
        lang: &str,
        scenario_id: &str,
        ai: Option<AiAccess>,
    ) -> Result<ConversationState, AppError> {
        ready(ai)?;
        let lang: Lang = lang.parse().map_err(|_| {
            AppError::new(
                ErrorCode::InvalidInput,
                format!("Unknown value {lang} for lang."),
            )
        })?;
        let parts = self.roleplay_parts(lang, scenario_id)?;
        let id = session_id("c", &mut *self.env.rng);
        let now = self.env.clock.now_ms();
        let date = local_date(&*self.env.clock);
        let store = open_store(&mut self.store)?;
        Ok(start_conversation(store, &parts.ctx(), &id, now, date)?)
    }

    /// A conversation as it stands: resuming shows its turns, and the next request carries all of
    /// them.
    pub fn conversation_get(&mut self, id: &str) -> Result<ConversationState, AppError> {
        let parts = self.conversation_parts(id)?;
        let store = open_store(&mut self.store)?;
        conversation_state(store, &parts.ctx(), id)?.ok_or_else(gone)
    }

    /// The first step of a turn: the learner's text is checked and the request built from the
    /// stored turns. Refuses a turn past the cap (`turn_cap_reached`), an ended conversation and
    /// an empty turn; no provider or no consent is `needs_consent`.
    pub fn conversation_turn_begin(
        &mut self,
        id: &str,
        text: &str,
        spoken: bool,
        ai: Option<AiAccess>,
    ) -> Result<TurnJob, AppError> {
        let client = ready(ai)?;
        let parts = self.conversation_parts(id)?;
        let now_ms = self.env.clock.now_ms();
        let store = open_store(&mut self.store)?;
        let plan = plan_turn(store, &parts.ctx(), id, text, spoken, now_ms)?;
        Ok(TurnJob {
            plan,
            client,
            cache_path: self.config.data_dir.join(AI_CACHE_FILE),
            now_ms,
        })
    }

    /// The last step of a turn: the charge counted, the answer checked and written; or the error
    /// of the call, with nothing stored.
    pub fn conversation_turn_complete(
        &mut self,
        job: TurnJob,
        outcome: TurnOutcome,
    ) -> Result<TurnResult, AppError> {
        let parts = self.conversation_parts(&job.plan.id)?;
        let store = open_store(&mut self.store)?;
        Ok(finish_turn(store, &parts.ctx(), &job.plan, outcome)?)
    }

    /// A turn in one go (the CLI and tests).
    pub fn conversation_turn_with(
        &mut self,
        id: &str,
        text: &str,
        spoken: bool,
        ai: Option<AiAccess>,
        on_delta: &mut dyn FnMut(&str),
    ) -> Result<TurnResult, AppError> {
        let job = self.conversation_turn_begin(id, text, spoken, ai)?;
        let outcome = job.run(on_delta);
        self.conversation_turn_complete(job, outcome)
    }

    /// The first step of `conversation_transcribe`: the take of `mic_start` and `mic_stop` is
    /// transcribed by the provider or the local model the learner chose, exactly as a speaking
    /// check is (one P6 request, never retried, I4); a transcript already held for the take is
    /// returned with no request (I5).
    pub fn conversation_transcribe_begin(
        &mut self,
        id: &str,
        recording_id: &str,
        local: bool,
        ai: Option<AiAccess>,
    ) -> Result<ConversationTranscribe, AppError> {
        let store = open_store(&mut self.store)?;
        let row = store.conversation(id)?.ok_or_else(gone)?;
        if row.ended_at.is_some() {
            return Err(gone());
        }
        match self.begin_transcription(id, "", row.lang, recording_id, local, ai)? {
            Begun::Held { text, transcriber } => Ok(ConversationTranscribe::Done(transcribed(
                &text,
                transcriber,
                true,
                None,
            )?)),
            Begun::Job(job) => Ok(ConversationTranscribe::Pending(job)),
        }
    }

    /// The last step: the charge counted in the conversation's cost, the text held for the take.
    pub fn conversation_transcribe_complete(
        &mut self,
        job: TranscribeJob,
        outcome: TranscribeOutcome,
    ) -> Result<Transcribed, AppError> {
        let (text, transcriber, notice) = self.transcript_of(&job, outcome)?;
        transcribed(&text, transcriber, false, notice)
    }

    /// `conversation_transcribe` in one go (the CLI and tests).
    pub fn conversation_transcribe_with(
        &mut self,
        id: &str,
        recording_id: &str,
        local: bool,
        ai: Option<AiAccess>,
    ) -> Result<Transcribed, AppError> {
        match self.conversation_transcribe_begin(id, recording_id, local, ai)? {
            ConversationTranscribe::Done(done) => Ok(done),
            ConversationTranscribe::Pending(job) => {
                let outcome = job.run();
                self.conversation_transcribe_complete(job, outcome)
            }
        }
    }

    /// The first step of `conversation_end`. Ending credits the session once, 2 XP a learner turn
    /// and 5 a goal, and the day counts for the streak (a conversation with no learner turn earns
    /// nothing). A summary already saved is returned as it is; with nothing said there is nothing
    /// to ask for; when AI cannot be asked the offline summary is given with the reason; else the
    /// P8 call to make. Called again after a failed summary it is **Summarise again**: one more
    /// request, no more XP.
    pub fn conversation_end_begin(
        &mut self,
        id: &str,
        ai: Option<AiAccess>,
    ) -> Result<ConversationEnd, AppError> {
        let parts = self.conversation_parts(id)?;
        let now_ms = self.env.clock.now_ms();
        let today = local_date(&*self.env.clock);
        let offset = self.env.clock.utc_offset_minutes();
        let goal_xp = self.settings.daily_goal_xp;
        let store = open_store(&mut self.store)?;
        let row = store.conversation(id)?.ok_or_else(gone)?;
        if row.ended_at.is_none() {
            if row.turns > 0 {
                let goals = u32::try_from(row.goals_done.len()).unwrap_or(0);
                store.finish_session(&SessionEnd {
                    id,
                    ended_at: now_ms,
                    xp: conversation_xp(row.turns, goals),
                    exercises: row.turns,
                    correct: goals,
                    day: local_date_at(row.started_at, offset),
                    today,
                    goal_xp,
                })?;
            }
            store.mark_conversation_ended(id, now_ms)?;
        }
        let ctx = parts.ctx();
        if let Some(saved) = stored_summary(store, &ctx, id)? {
            return Ok(ConversationEnd::Done(Box::new(saved)));
        }
        if row.turns == 0 {
            return Ok(ConversationEnd::Done(Box::new(empty_summary(
                store, &ctx, id,
            )?)));
        }
        let plan = plan_summary(store, &ctx, id, now_ms)?;
        match ready(ai) {
            Ok(client) => Ok(ConversationEnd::Pending(Box::new(SummaryJob {
                plan,
                client,
                cache_path: self.config.data_dir.join(AI_CACHE_FILE),
                now_ms,
            }))),
            Err(error) => {
                let reason = match error.code {
                    ErrorCode::NeedsConsent => AiError::NeedsConsent,
                    _ => AiError::Offline,
                };
                let summary = finish_summary(store, &ctx, &plan, Err(reason), None)?;
                Ok(ConversationEnd::Done(Box::new(summary)))
            }
        }
    }

    /// The last step: the charge counted, the summary checked and its items saved as new cards;
    /// an answer that gave nothing is the offline summary with its reason.
    pub fn conversation_end_complete(
        &mut self,
        job: SummaryJob,
        outcome: SummaryOutcome,
    ) -> Result<ConversationSummary, AppError> {
        let parts = self.conversation_parts(&job.plan.id)?;
        let store = open_store(&mut self.store)?;
        Ok(finish_summary(
            store,
            &parts.ctx(),
            &job.plan,
            outcome.result,
            outcome.charge,
        )?)
    }

    /// `conversation_end` in one go (the CLI and tests).
    pub fn conversation_end_with(
        &mut self,
        id: &str,
        ai: Option<AiAccess>,
    ) -> Result<ConversationSummary, AppError> {
        match self.conversation_end_begin(id, ai)? {
            ConversationEnd::Done(summary) => Ok(*summary),
            ConversationEnd::Pending(job) => {
                let outcome = job.run();
                self.conversation_end_complete(*job, outcome)
            }
        }
    }

    /// **Add to reviews** on a new word of a partner's turn.
    pub fn conversation_add_word(
        &mut self,
        id: &str,
        turn: u32,
        word: &str,
    ) -> Result<AddedWord, AppError> {
        let parts = self.conversation_parts(id)?;
        let now_ms = self.env.clock.now_ms();
        let store = open_store(&mut self.store)?;
        let (item_id, added) = add_word(store, &parts.ctx(), id, turn, word, now_ms)?;
        Ok(AddedWord { item_id, added })
    }
}

fn transcribed(
    text: &str,
    transcriber: Transcriber,
    cached: bool,
    notice: Option<String>,
) -> Result<Transcribed, AppError> {
    let heard = heard_text(text);
    if heard.trim().is_empty() {
        return Err(too_quiet());
    }
    Ok(Transcribed {
        text: heard,
        transcriber,
        cached,
        notice,
    })
}
