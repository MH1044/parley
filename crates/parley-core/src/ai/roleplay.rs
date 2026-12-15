//! Conversation role-play (docs/modules/11-conversation-roleplay.md; docs/PUBLIK-INTEGRATION.md
//! §6.9 and §6.10): P7, one streamed turn of a scenario, and P8, the summary that turns the
//! learner's mistakes into review items.
//!
//! A turn is made in three steps so no lock is held during the call: [`plan_turn`] reads the
//! store and builds the request, [`run_turn`] makes the one streamed request (never retried, I4;
//! a cache hit makes none, I5), and [`finish_turn`] checks the answer, writes the turn and counts
//! its charge. [`turn`] runs the three in one go. The reply is stored, counted and shown as final
//! only after it passes R1 to R5; what streams before that is provisional and is withdrawn when
//! the answer fails (I2).
//!
//! Turns are numbered in the order they were said: the partner's opening is turn 0, the learner's
//! first turn 1, the partner's answer 2, and so on. The conversation's cost is its session's
//! cost, which every charge (P5, P6, P7, P8) is added to, so the line the learner sees equals
//! what was spent.

use std::collections::{BTreeMap, HashSet};
use std::sync::OnceLock;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use unicode_segmentation::UnicodeSegmentation;

use super::cache::{Cache, CacheEntry, cache_key, cache_key_json, canonical_json, idempotency_key};
use super::call::{Called, RuleFailure, call_charged};
use super::client::{AiClient, AiError, ChatMessage, ChatRequest};
use super::langid::{TextLang, is_language_in};
use super::lesson::allowed_lemmas;
use super::money::format_dollars;
use super::prompts::{Prompt, json_literal};
use super::schema::parse_reply;
use crate::api::language_name;
use crate::content::{Cefr, Forms, Lang, Scenario, Syllabus, parse_scenario, tokenise};
use crate::env::LocalDate;
use crate::error::{AppError, ErrorCode};
use crate::exercise::Allowed;
use crate::grading::normalise;
use crate::store::{
    ConversationRow, NewItem, Store, StoreError, TurnPair, TurnRow, personal_conversation_skill,
};

const TURN_PROMPT: &str = include_str!("../../../../prompts/roleplay_turn.v1.md");
const TURN_SCHEMA: &str = include_str!("../../../../schemas/ai/roleplay_turn.v1.schema.json");
const SUMMARY_PROMPT: &str = include_str!("../../../../prompts/roleplay_summary.v1.md");
const SUMMARY_SCHEMA: &str = include_str!("../../../../schemas/ai/roleplay_summary.v1.schema.json");

/// The prompt id of a turn, as the cache stores it.
pub const ROLEPLAY_TURN_PROMPT_ID: &str = "roleplay_turn";
/// The prompt id of the summary.
pub const ROLEPLAY_SUMMARY_PROMPT_ID: &str = "roleplay_summary";

/// "This conversation has reached its turn limit. End it to see your summary."
pub const TURN_CAP_MESSAGE: &str =
    "This conversation has reached its turn limit. End it to see your summary.";
/// The Conversation tab's line when there is no connection and no local model.
pub const CONVERSATIONS_OFFLINE: &str = "Conversations need a connection or a local model.";
/// The line of the last turn the cap allows (§6.9).
pub const LAST_TURN_RULE: &str =
    "This is the last turn: close the conversation politely and set \"end\" to true.";
const CLOSING_RULE: &str = "When every goal is done or the learner says goodbye, close the conversation politely and set \"end\" to true.";

/// XP of a learner turn and of a goal reached (module 11, Scope).
pub const XP_PER_TURN: u32 = 2;
pub const XP_PER_GOAL: u32 = 5;

/// How many introduced lemmas a turn's prompt names (§6.9).
pub const KNOWN_LEMMAS_MAX: usize = 150;

/// The most review items and mistakes a summary has (M2).
const SUMMARY_MAX_ENTRIES: usize = 8;
/// The most words a summary has (M3).
const SUMMARY_MAX_WORDS: usize = 60;
/// The most words a summary item's target has (M4).
const ITEM_MAX_WORDS: usize = 12;
/// The most new words a reply lists.
const NEW_WORDS_MAX: usize = 12;

/// `prompts/roleplay_turn.v1.md` and its schema, compiled in.
pub fn roleplay_turn_prompt() -> &'static Prompt {
    static PROMPT: OnceLock<Prompt> = OnceLock::new();
    PROMPT.get_or_init(|| {
        Prompt::parse(TURN_PROMPT, TURN_SCHEMA).expect("prompts/roleplay_turn.v1.md is valid")
    })
}

/// `prompts/roleplay_summary.v1.md` and its schema, compiled in.
pub fn roleplay_summary_prompt() -> &'static Prompt {
    static PROMPT: OnceLock<Prompt> = OnceLock::new();
    PROMPT.get_or_init(|| {
        Prompt::parse(SUMMARY_PROMPT, SUMMARY_SCHEMA)
            .expect("prompts/roleplay_summary.v1.md is valid")
    })
}

const SCENARIO_FILES: [(&str, &str); 6] = [
    (
        "cafe",
        include_str!("../../../../content/scenarios/cafe.yaml"),
    ),
    (
        "directions",
        include_str!("../../../../content/scenarios/directions.yaml"),
    ),
    (
        "doctor",
        include_str!("../../../../content/scenarios/doctor.yaml"),
    ),
    (
        "hotel",
        include_str!("../../../../content/scenarios/hotel.yaml"),
    ),
    (
        "job_interview",
        include_str!("../../../../content/scenarios/job_interview.yaml"),
    ),
    (
        "shop",
        include_str!("../../../../content/scenarios/shop.yaml"),
    ),
];

/// The scenarios the app ships with, from `content/scenarios/`, in file-name order (the rules of
/// `parley content validate` keep them valid).
pub fn bundled_scenarios() -> &'static [Scenario] {
    static SCENARIOS: OnceLock<Vec<Scenario>> = OnceLock::new();
    SCENARIOS.get_or_init(|| {
        SCENARIO_FILES
            .iter()
            .map(|(name, text)| {
                parse_scenario(&format!("content/scenarios/{name}.yaml"), text)
                    .unwrap_or_else(|_| panic!("content/scenarios/{name}.yaml is valid"))
            })
            .collect()
    })
}

/// The cost line: "This conversation: {amount}".
pub fn cost_line(micros: i64) -> String {
    format!("This conversation: {}", format_dollars(micros))
}

/// "Turn {n} of {cap}".
pub fn turn_label(n: u32, cap: u32) -> String {
    format!("Turn {n} of {cap}")
}

/// Why a role-play call or write gave nothing.
#[derive(Debug, Clone, PartialEq)]
pub enum RoleplayError {
    /// The turn limit is reached: End it to see the summary (`turn_cap_reached`).
    Cap,
    /// The conversation is over, or there is no such conversation.
    Closed,
    /// Nothing was typed or said.
    Empty,
    /// The word is not one of the turn's new words.
    NotNew,
    Store(String),
    Ai(AiError),
}

impl From<StoreError> for RoleplayError {
    fn from(e: StoreError) -> Self {
        RoleplayError::Store(e.to_string())
    }
}

impl From<AiError> for RoleplayError {
    fn from(e: AiError) -> Self {
        RoleplayError::Ai(e)
    }
}

impl From<RoleplayError> for AppError {
    fn from(e: RoleplayError) -> Self {
        match e {
            RoleplayError::Cap => AppError::new(ErrorCode::TurnCapReached, TURN_CAP_MESSAGE),
            RoleplayError::Closed => AppError::new(
                ErrorCode::NotFound,
                "This conversation is no longer available.",
            ),
            RoleplayError::NotNew => AppError::new(
                ErrorCode::InvalidInput,
                "That word is already one you know.",
            ),
            RoleplayError::Empty => {
                AppError::new(ErrorCode::InvalidInput, "Type or say something first.")
            }
            RoleplayError::Store(details) => AppError::new(
                ErrorCode::Storage,
                format!("Parley could not read or write its data file. {details}"),
            ),
            RoleplayError::Ai(e) => e.into(),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// The reply extractor.
// ---------------------------------------------------------------------------------------------

enum Scan {
    /// Before the object's `{`.
    Start,
    /// Inside the object, before a key.
    Key,
    /// Reading a key's text; `escaped` after a backslash.
    KeyText {
        text: String,
        escaped: bool,
    },
    /// After a key: waiting for `:` and the value.
    Colon(String),
    Value(String),
    /// Reading `reply`'s string value.
    Reply,
    /// `reply` was read to its end, or is not the first key: nothing more streams.
    Done,
}

/// Where inside a JSON string escape the reader is.
enum Escape {
    None,
    Slash,
    Unicode(String),
}

/// Pulls the `reply` string out of a streamed JSON object as it arrives (§6.9): `reply` is the
/// first key, so its text is complete as soon as its closing quote has come. Escapes split across
/// chunks (`\"`, `\\`, `\uXXXX`, a surrogate pair) are carried over. When the first key is
/// another one, nothing streams.
pub struct ReplyExtractor {
    scan: Scan,
    escape: Escape,
    high: Option<u16>,
    text: String,
    sent: usize,
}

impl Default for ReplyExtractor {
    fn default() -> Self {
        ReplyExtractor::new()
    }
}

impl ReplyExtractor {
    pub fn new() -> ReplyExtractor {
        ReplyExtractor {
            scan: Scan::Start,
            escape: Escape::None,
            high: None,
            text: String::new(),
            sent: 0,
        }
    }

    /// Reads the next chunk; the reply read so far when it has grown, else None.
    pub fn push(&mut self, chunk: &str) -> Option<String> {
        for c in chunk.chars() {
            self.step(c);
        }
        if self.text.len() > self.sent {
            self.sent = self.text.len();
            Some(self.text.clone())
        } else {
            None
        }
    }

    /// The reply read so far.
    pub fn text(&self) -> &str {
        &self.text
    }

    fn step(&mut self, c: char) {
        match &mut self.scan {
            Scan::Start => {
                if c == '{' {
                    self.scan = Scan::Key;
                }
            }
            Scan::Key => {
                if c == '"' {
                    self.scan = Scan::KeyText {
                        text: String::new(),
                        escaped: false,
                    };
                } else if !(c.is_whitespace() || c == ',') {
                    self.scan = Scan::Done;
                }
            }
            Scan::KeyText { text, escaped } => {
                if *escaped {
                    text.push(c);
                    *escaped = false;
                } else if c == '\\' {
                    *escaped = true;
                } else if c == '"' {
                    let key = std::mem::take(text);
                    self.scan = Scan::Colon(key);
                } else {
                    text.push(c);
                }
            }
            Scan::Colon(key) => {
                if c == ':' {
                    let key = std::mem::take(key);
                    self.scan = Scan::Value(key);
                } else if !c.is_whitespace() {
                    self.scan = Scan::Done;
                }
            }
            Scan::Value(key) => {
                if c.is_whitespace() {
                    return;
                }
                self.scan = if key == "reply" && c == '"' {
                    Scan::Reply
                } else {
                    Scan::Done
                };
            }
            Scan::Reply => self.reply_char(c),
            Scan::Done => {}
        }
    }

    fn reply_char(&mut self, c: char) {
        match &mut self.escape {
            Escape::None => match c {
                '\\' => self.escape = Escape::Slash,
                '"' => self.scan = Scan::Done,
                _ => self.text.push(c),
            },
            Escape::Slash => {
                self.escape = Escape::None;
                match c {
                    'n' => self.text.push('\n'),
                    't' => self.text.push('\t'),
                    'r' => self.text.push('\r'),
                    'b' => self.text.push('\u{8}'),
                    'f' => self.text.push('\u{c}'),
                    'u' => self.escape = Escape::Unicode(String::new()),
                    other => self.text.push(other),
                }
            }
            Escape::Unicode(digits) => {
                digits.push(c);
                if digits.len() == 4 {
                    let unit = u16::from_str_radix(digits, 16).unwrap_or(0xfffd);
                    self.escape = Escape::None;
                    self.unit(unit);
                }
            }
        }
    }

    /// A UTF-16 unit of a `\uXXXX` escape: a high surrogate waits for its low half.
    fn unit(&mut self, unit: u16) {
        match (self.high.take(), unit) {
            (Some(high), low) if (0xdc00..0xe000).contains(&low) => {
                let pair = [high, low];
                self.text
                    .extend(char::decode_utf16(pair).map(|r| r.unwrap_or('\u{fffd}')));
            }
            (_, high) if (0xd800..0xdc00).contains(&high) => self.high = Some(high),
            (_, other) => self
                .text
                .push(char::from_u32(u32::from(other)).unwrap_or('\u{fffd}')),
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Values.
// ---------------------------------------------------------------------------------------------

/// The correction of a learner's turn.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Correction {
    pub original: String,
    pub corrected: String,
    pub explanation_en: String,
    pub tags: Vec<String>,
}

fn correction_value(correction: &Correction) -> Value {
    serde_json::to_value(correction).expect("a correction serialises")
}

fn correction_from(value: &Value) -> Option<Correction> {
    serde_json::from_value(value.clone()).ok()
}

/// P7's answer as the model gave it (schema R1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnAnswer {
    pub reply: String,
    pub reply_en: String,
    pub correction: Option<Correction>,
    pub goals_done: Vec<String>,
    pub end: bool,
}

/// A goal and whether it is done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GoalStatus {
    pub id: String,
    pub text_en: String,
    pub done: bool,
}

/// A turn as the screen shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnView {
    pub n: u32,
    /// `learner` or `partner`.
    pub role: String,
    pub text: String,
    pub text_en: Option<String>,
    pub correction: Option<Correction>,
    /// `typed` or `spoken`, on a learner's turn.
    pub input_mode: Option<String>,
    /// The words of a partner's turn outside the learner's words and the syllabus.
    pub new_words: Vec<String>,
}

/// A conversation as the screen shows it: what `conversation_start` and resuming give.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationState {
    pub id: String,
    pub scenario_id: String,
    pub lang: Lang,
    pub title_en: String,
    pub setting_en: String,
    pub partner_role_en: String,
    pub learner_role_en: String,
    /// The learner's turns so far.
    pub turn: u32,
    pub cap: u32,
    /// "Turn {n} of {cap}": the turn the learner is on.
    pub turn_label: String,
    pub goals: Vec<GoalStatus>,
    pub turns: Vec<TurnView>,
    /// The turn limit is reached or the conversation has ended: the input is off.
    pub closed: bool,
    pub ended: bool,
    pub cost_micros: i64,
    /// "This conversation: {amount}".
    pub cost_line: String,
}

/// What a turn gives (Interfaces).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TurnResult {
    pub reply: String,
    pub reply_en: String,
    pub correction: Option<Correction>,
    pub goals_done: Vec<String>,
    pub end: bool,
    pub new_words: Vec<String>,
    pub turn: u32,
    pub cap: u32,
    pub cost_micros: i64,
}

/// A mistake of the summary.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Mistake {
    pub original: String,
    pub corrected: String,
    pub explanation_en: String,
}

/// A summary's proposed item as the model gave it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemAnswer {
    pub target: String,
    pub en: String,
    pub lemmas: Vec<String>,
    pub kind: String,
}

/// P8's answer as the model gave it (schema M1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryAnswer {
    pub summary_en: String,
    pub mistakes: Vec<Mistake>,
    pub new_items: Vec<ItemAnswer>,
}

/// An item a summary saved as new cards.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SummaryItem {
    pub id: String,
    pub target: String,
    pub en: String,
    pub kind: String,
}

/// The end of a conversation: the AI summary, or, when it could not be had, the in-turn
/// corrections as mistakes and items, with the reason and **Summarise again**.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ConversationSummary {
    pub conversation_id: String,
    /// None for the offline summary.
    pub summary_en: Option<String>,
    pub mistakes: Vec<Mistake>,
    pub items: Vec<SummaryItem>,
    pub goals: Vec<GoalStatus>,
    pub turns: u32,
    pub xp: u32,
    pub cost_micros: i64,
    pub cost_line: String,
    /// The summary is the offline one: the AI call gave nothing usable.
    pub fallback: bool,
    /// Why the call gave nothing, with its action when it has one (a 402's link).
    pub error: Option<AppError>,
}

/// What the screen needs of a scenario beyond the file.
#[derive(Clone)]
pub struct RoleplayCtx<'a> {
    pub scenario: &'a Scenario,
    pub lang: Lang,
    pub syllabus: &'a Syllabus,
    pub forms: &'a Forms,
    pub numbers: &'a [String],
    /// Up to [`KNOWN_LEMMAS_MAX`] introduced lemmas beyond the function words, most frequent first.
    pub known_lemmas: Vec<String>,
    /// The lemmas of the learner's own items, which are not new words either.
    pub personal_lemmas: Vec<String>,
}

/// The introduced lemmas a prompt names: the allowed lemmas of the skills the learner has begun,
/// the function words left out, most frequent first, at most [`KNOWN_LEMMAS_MAX`].
pub fn known_lemmas(syllabus: &Syllabus, introduced_skills: &[String]) -> Vec<String> {
    allowed_lemmas(syllabus, introduced_skills, "")
        .into_iter()
        .skip(syllabus.function_words.len())
        .take(KNOWN_LEMMAS_MAX)
        .collect()
}

/// The known lemmas as a prompt names them: comma separated, or "none yet" before any lesson.
fn known_text(ctx: &RoleplayCtx<'_>) -> String {
    if ctx.known_lemmas.is_empty() {
        "none yet".to_string()
    } else {
        ctx.known_lemmas.join(", ")
    }
}

fn scenario_goals<'a>(ctx: &'a RoleplayCtx<'a>, done: &'a [String]) -> Vec<GoalStatus> {
    ctx.scenario
        .goals
        .iter()
        .map(|goal| GoalStatus {
            id: goal.id.clone(),
            text_en: goal.text_en.clone(),
            done: done.contains(&goal.id),
        })
        .collect()
}

fn cap_of(ctx: &RoleplayCtx<'_>) -> u32 {
    u32::try_from(ctx.scenario.turn_cap).unwrap_or(12)
}

fn section<'a>(ctx: &'a RoleplayCtx<'a>) -> &'a crate::content::ScenarioLanguage {
    ctx.scenario
        .languages
        .get(&ctx.lang)
        .expect("a scenario of the language is chosen")
}

/// The words of `text` outside the learner's words and the syllabus: not a function word, name or
/// number, not a form of any lemma of the syllabus, of the known lemmas or of the learner's own
/// items; each once, in order, at most [`NEW_WORDS_MAX`].
pub fn new_words(ctx: &RoleplayCtx<'_>, text: &str) -> Vec<String> {
    let mut list: Vec<String> = ctx
        .syllabus
        .skills()
        .flat_map(|(_, skill)| skill.lemmas.iter().map(|l| l.lemma.clone()))
        .collect();
    list.extend(ctx.known_lemmas.iter().cloned());
    list.extend(ctx.personal_lemmas.iter().cloned());
    let allowed = Allowed::from_list(ctx.syllabus, ctx.numbers, &list);
    let stems = super::validate::stems_of(ctx.lang, &allowed);
    let mut seen: HashSet<String> = HashSet::new();
    let mut words = Vec::new();
    for token in tokenise(ctx.lang, text, ctx.forms) {
        if allowed.is_excluded(&token)
            || allowed.allows(&token)
            || stems.contains(&super::langid::stem(ctx.lang, &token.norm))
        {
            continue;
        }
        if seen.insert(token.norm.clone()) {
            words.push(token.surface.clone());
        }
        if words.len() == NEW_WORDS_MAX {
            break;
        }
    }
    words
}

fn view_of(ctx: &RoleplayCtx<'_>, turn: &TurnRow) -> TurnView {
    TurnView {
        n: turn.n,
        role: turn.role.clone(),
        text: turn.text.clone(),
        text_en: turn.text_en.clone(),
        correction: turn.correction.as_ref().and_then(correction_from),
        input_mode: turn.input_mode.clone(),
        new_words: if turn.role == "partner" {
            new_words(ctx, &turn.text)
        } else {
            Vec::new()
        },
    }
}

/// The conversation as the screen shows it; None when there is no such conversation.
pub fn state(
    store: &Store,
    ctx: &RoleplayCtx<'_>,
    id: &str,
) -> Result<Option<ConversationState>, StoreError> {
    let Some(row) = store.conversation(id)? else {
        return Ok(None);
    };
    let turns = store.conversation_turns(id)?;
    let cap = cap_of(ctx);
    let section = section(ctx);
    Ok(Some(ConversationState {
        id: row.id.clone(),
        scenario_id: row.scenario_id.clone(),
        lang: row.lang,
        title_en: ctx.scenario.title_en.clone(),
        setting_en: section.setting_en.clone(),
        partner_role_en: ctx.scenario.partner_role_en.clone(),
        learner_role_en: ctx.scenario.learner_role_en.clone(),
        turn: row.turns,
        cap,
        turn_label: turn_label((row.turns + 1).min(cap), cap),
        goals: scenario_goals(ctx, &row.goals_done),
        turns: turns.iter().map(|t| view_of(ctx, t)).collect(),
        closed: row.ended_at.is_some() || row.turns >= cap,
        ended: row.ended_at.is_some(),
        cost_micros: row.cost_micros,
        cost_line: cost_line(row.cost_micros),
    }))
}

/// Starts a conversation: its session, row and the scenario's opening as turn 0, spoken by the
/// interface with `tts_play`; no AI call is made. `id` is the new conversation's id.
pub fn start(
    store: &mut Store,
    ctx: &RoleplayCtx<'_>,
    id: &str,
    now_ms: i64,
    local_date: LocalDate,
) -> Result<ConversationState, StoreError> {
    let section = section(ctx);
    store.start_conversation(
        id,
        ctx.lang,
        &ctx.scenario.id,
        &section.opening,
        &section.opening_en,
        now_ms,
        local_date,
    )?;
    Ok(state(store, ctx, id)?.expect("the conversation was just written"))
}

// ---------------------------------------------------------------------------------------------
// A turn.
// ---------------------------------------------------------------------------------------------

fn past_tense_name(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "pretérito perfecto",
        Lang::Fr => "passé composé",
        Lang::De => "Perfekt",
    }
}

fn level_rules(lang: Lang, cefr: Cefr) -> String {
    match cefr {
        Cefr::A1 => "Use the present tense only. Write at most 2 sentences and 20 words. Ask one question at a time.".to_string(),
        Cefr::A2 => format!(
            "Use the present, the {} and the near future. Write at most 3 sentences and 35 words.",
            past_tense_name(lang)
        ),
    }
}

/// The most words of a reply at a level: twice the level's limit (R3).
fn reply_word_limit(cefr: Cefr) -> usize {
    match cefr {
        Cefr::A1 => 40,
        Cefr::A2 => 70,
    }
}

fn word_count(text: &str) -> usize {
    text.unicode_words().count()
}

/// The assistant message of an earlier reply: its JSON without `reply_en`.
fn assistant_json(reply: &str, correction: Option<&Correction>, goals: &[String]) -> String {
    let correction = match correction {
        None => "null".to_string(),
        Some(c) => format!(
            "{{\"original\":{},\"corrected\":{},\"explanation_en\":{},\"tags\":[{}]}}",
            json_literal(&c.original),
            json_literal(&c.corrected),
            json_literal(&c.explanation_en),
            c.tags
                .iter()
                .map(|tag| json_literal(tag))
                .collect::<Vec<_>>()
                .join(",")
        ),
    };
    format!(
        "{{\"reply\":{},\"correction\":{correction},\"goals_done\":[{}],\"end\":false}}",
        json_literal(reply),
        goals
            .iter()
            .map(|g| json_literal(g))
            .collect::<Vec<_>>()
            .join(",")
    )
}

/// A turn ready to send: the whole message list and what finishing it needs.
#[derive(Debug, Clone)]
pub struct TurnPlan {
    pub id: String,
    pub lang: Lang,
    pub cefr: Cefr,
    pub text: String,
    pub spoken: bool,
    /// The number of this learner turn: 1 for the first.
    pub turn: u32,
    pub cap: u32,
    pub messages: Vec<ChatMessage>,
    pub goal_ids: Vec<String>,
    pub done_before: Vec<String>,
    pub now_ms: i64,
}

impl TurnPlan {
    /// The request's cache input: the whole message list (§6.9).
    pub fn key_input(&self) -> Value {
        json!({ "messages": self.messages })
    }
}

/// The first step of a turn: refuses an unknown or ended conversation, an empty turn and a turn
/// past the cap (`turn_cap_reached`); builds the message list of §6.9 from the stored turns.
pub fn plan_turn(
    store: &Store,
    ctx: &RoleplayCtx<'_>,
    id: &str,
    text: &str,
    spoken: bool,
    now_ms: i64,
) -> Result<TurnPlan, RoleplayError> {
    let text = text.trim();
    let row = store.conversation(id)?.ok_or(RoleplayError::Closed)?;
    if row.ended_at.is_some() {
        return Err(RoleplayError::Closed);
    }
    if text.is_empty() {
        return Err(RoleplayError::Empty);
    }
    let cap = cap_of(ctx);
    if row.turns >= cap {
        return Err(RoleplayError::Cap);
    }
    let turn = row.turns + 1;
    let section = section(ctx);
    let cefr = ctx.scenario.cefr;
    let goals_list = ctx
        .scenario
        .goals
        .iter()
        .map(|g| format!("{} ({})", g.id, g.text_en))
        .collect::<Vec<_>>()
        .join("; ");
    let vars: BTreeMap<String, String> = [
        ("partner_role", ctx.scenario.partner_role_en.clone()),
        ("target_language_name", language_name(ctx.lang).to_string()),
        ("setting", section.setting_en.clone()),
        ("learner_role", ctx.scenario.learner_role_en.clone()),
        ("cefr", cefr.as_str().to_string()),
        ("variety", ctx.syllabus.variety.clone()),
        ("level_rules", level_rules(ctx.lang, cefr)),
        ("known_lemmas", known_text(ctx)),
        ("goals_list", goals_list),
        (
            "closing_rule",
            if turn == cap {
                LAST_TURN_RULE.to_string()
            } else {
                CLOSING_RULE.to_string()
            },
        ),
        ("learner_turn_json", text.to_string()),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    let rendered = roleplay_turn_prompt()
        .render(&vars)
        .map_err(|_| RoleplayError::Ai(AiError::Invalid))?;
    let mut messages = vec![rendered[0].clone()];
    let turns = store.conversation_turns(id)?;
    let mut last_correction: Option<Correction> = None;
    for stored in &turns {
        if stored.role == "learner" {
            last_correction = stored.correction.as_ref().and_then(correction_from);
            messages.push(ChatMessage {
                role: "user".into(),
                content: Value::String(json_literal(&stored.text)),
            });
        } else {
            let correction = if stored.n == 0 {
                None
            } else {
                last_correction.take()
            };
            let goals = stored.goals_done.clone().unwrap_or_default();
            messages.push(ChatMessage {
                role: "assistant".into(),
                content: Value::String(assistant_json(&stored.text, correction.as_ref(), &goals)),
            });
        }
    }
    messages.push(rendered[1].clone());
    Ok(TurnPlan {
        id: id.to_string(),
        lang: ctx.lang,
        cefr,
        text: text.to_string(),
        spoken,
        turn,
        cap,
        messages,
        goal_ids: ctx.scenario.goals.iter().map(|g| g.id.clone()).collect(),
        done_before: row.goals_done,
        now_ms,
    })
}

fn failure(rule: &str, detail: impl Into<String>) -> RuleFailure {
    RuleFailure {
        rule: rule.to_string(),
        detail: detail.into(),
    }
}

/// R2 and R3: a reply of four words or more is in the course language, `reply_en` is English,
/// and the reply has at most twice the level's word limit.
pub fn check_turn(answer: &TurnAnswer, lang: Lang, cefr: Cefr) -> Result<(), RuleFailure> {
    if !is_language_in(&answer.reply, TextLang::from(lang), lang) {
        return Err(failure("R2", "the reply is not in the course language"));
    }
    if !is_language_in(&answer.reply_en, TextLang::En, lang) {
        return Err(failure("R2", "the translation is not English"));
    }
    let words = word_count(&answer.reply);
    if words > reply_word_limit(cefr) {
        return Err(failure("R3", format!("{words} words is too long")));
    }
    Ok(())
}

/// What the streamed call gave and what it was charged, whether or not the answer was usable.
#[derive(Debug, Clone)]
pub struct TurnOutcome {
    pub result: Result<TurnAnswer, AiError>,
    pub cached: bool,
    pub charge_micros: Option<i64>,
}

/// The one streamed request of a turn (never retried, I4). `on_delta` gets the reply as far as it
/// has been read, provisional until the answer passes. A hit in the cache makes no request (I5)
/// and streams nothing. An answer that fails R1 to R3 stores nothing and counts one attempt, so a
/// Try again is a new request (§6.1).
pub fn run_turn(
    client: &dyn AiClient,
    cache: &Cache,
    plan: &TurnPlan,
    on_delta: &mut dyn FnMut(&str),
) -> TurnOutcome {
    let prompt = roleplay_turn_prompt();
    let kind = client.kind();
    let model = client.chat_model(&prompt.tier);
    let key_json = cache_key_json(&prompt.id, prompt.version, kind, &model, &plan.key_input());
    let key = cache_key(&key_json);
    if let Some(stored) = cache.get(&key)
        && let Ok(answer) = serde_json::from_str::<TurnAnswer>(&stored)
        && check_turn(&answer, plan.lang, plan.cefr).is_ok()
    {
        return TurnOutcome {
            result: Ok(answer),
            cached: true,
            charge_micros: None,
        };
    }
    let attempt = cache.attempts(&key).saturating_add(1);
    let mut extractor = ReplyExtractor::new();
    let reply = client.chat_stream(
        ChatRequest {
            model: model.clone(),
            messages: plan.messages.clone(),
            max_tokens: prompt.max_tokens,
            temperature: prompt.temperature,
            timeout_s: prompt.timeout_s,
            idempotency_key: Some(idempotency_key(&key_json, attempt)),
        },
        &mut |chunk| {
            if let Some(text) = extractor.push(chunk) {
                on_delta(&text);
            }
        },
    );
    let reply = match reply {
        Ok(reply) => reply,
        Err(AiError::Invalid) => {
            let _ = cache.add_attempt(&key);
            return TurnOutcome {
                result: Err(AiError::Invalid),
                cached: false,
                charge_micros: None,
            };
        }
        Err(other) => {
            return TurnOutcome {
                result: Err(other),
                cached: false,
                charge_micros: None,
            };
        }
    };
    let checked = parse_reply(&reply.content)
        .filter(|value| prompt.schema_valid(value))
        .and_then(|value| {
            let answer = serde_json::from_value::<TurnAnswer>(value.clone()).ok()?;
            check_turn(&answer, plan.lang, plan.cefr).ok()?;
            Some((value, answer))
        });
    let Some((value, answer)) = checked else {
        let _ = cache.add_attempt(&key);
        return TurnOutcome {
            result: Err(AiError::Invalid),
            cached: false,
            charge_micros: reply.charge_micros,
        };
    };
    let _ = cache.put(&CacheEntry {
        key: &key,
        provider: kind,
        model: &model,
        prompt_id: &prompt.id,
        prompt_version: prompt.version,
        response: &canonical_json(&value),
        charge_micros: reply.charge_micros,
    });
    TurnOutcome {
        result: Ok(answer),
        cached: false,
        charge_micros: reply.charge_micros,
    }
}

/// R5: the correction stands when its `original` occurs in the learner's turn after normalising.
fn correction_stands(lang: Lang, correction: &Correction, text: &str) -> bool {
    let original = normalise(lang, &correction.original);
    !original.is_empty() && normalise(lang, text).contains(&original)
}

/// R4: ids that are not goals of the scenario are ignored, the rest are merged with the goals
/// already done, in the scenario's order; a goal never becomes undone.
fn merge_goals(goal_ids: &[String], before: &[String], model: &[String]) -> Vec<String> {
    goal_ids
        .iter()
        .filter(|id| before.contains(id) || model.contains(id))
        .cloned()
        .collect()
}

/// The last step of a turn: the charge is added to the conversation, whatever the answer was; an
/// answer that failed is its error and nothing is stored (the learner's turn stays in the input);
/// one that passed gets R4 and R5, is written with the learner's turn and counted.
pub fn finish_turn(
    store: &mut Store,
    ctx: &RoleplayCtx<'_>,
    plan: &TurnPlan,
    outcome: TurnOutcome,
) -> Result<TurnResult, RoleplayError> {
    if let Some(charge) = outcome.charge_micros {
        store.add_session_cost(&plan.id, charge)?;
    }
    let answer = outcome.result?;
    let goals = merge_goals(&plan.goal_ids, &plan.done_before, &answer.goals_done);
    let correction = answer
        .correction
        .filter(|c| correction_stands(plan.lang, c, &plan.text));
    store.add_turn_pair(
        &plan.id,
        &TurnPair {
            learner_text: plan.text.clone(),
            spoken: plan.spoken,
            correction: correction.as_ref().map(correction_value),
            reply: answer.reply.clone(),
            reply_en: answer.reply_en.clone(),
            goals_done: goals.clone(),
            end: answer.end,
            now_ms: plan.now_ms,
        },
    )?;
    let row = store.conversation(&plan.id)?.ok_or(RoleplayError::Closed)?;
    Ok(TurnResult {
        new_words: new_words(ctx, &answer.reply),
        reply: answer.reply,
        reply_en: answer.reply_en,
        correction,
        goals_done: goals,
        end: answer.end || plan.turn >= plan.cap,
        turn: plan.turn,
        cap: plan.cap,
        cost_micros: row.cost_micros,
    })
}

/// A whole turn: [`plan_turn`], [`run_turn`], [`finish_turn`].
#[allow(clippy::too_many_arguments)]
pub fn turn(
    client: &dyn AiClient,
    cache: &Cache,
    store: &mut Store,
    ctx: &RoleplayCtx<'_>,
    id: &str,
    text: &str,
    spoken: bool,
    now_ms: i64,
    on_delta: &mut dyn FnMut(&str),
) -> Result<TurnResult, RoleplayError> {
    let plan = plan_turn(store, ctx, id, text, spoken, now_ms)?;
    let outcome = run_turn(client, cache, &plan, on_delta);
    finish_turn(store, ctx, &plan, outcome)
}

// ---------------------------------------------------------------------------------------------
// Items of the learner's own.
// ---------------------------------------------------------------------------------------------

fn item_id(lang: Lang, target: &str) -> String {
    let hash = super::cache::sha256_hex(normalise(lang, target).as_bytes());
    format!("{}#p:{}", personal_conversation_skill(lang), &hash[..12])
}

pub(crate) fn lemma_keys(ctx_lang: Lang, forms: &Forms, text: &str) -> Vec<String> {
    let mut lemmas: Vec<String> = Vec::new();
    for token in tokenise(ctx_lang, text, forms) {
        let keys = if token.lemma_keys.is_empty() {
            vec![token.norm.clone()]
        } else {
            token.lemma_keys.clone()
        };
        for key in keys {
            if !lemmas.contains(&key) {
                lemmas.push(key);
            }
        }
    }
    lemmas
}

/// **Add to reviews** on a word of a partner's turn: the turn's sentence and its English become a
/// phrase item of the personal skill with its two new cards (the model gives no gloss of the
/// word alone). The word must be one of the turn's new words. Returns the item's id and whether
/// it was new; the same sentence is never added twice.
pub fn add_word(
    store: &mut Store,
    ctx: &RoleplayCtx<'_>,
    id: &str,
    turn_n: u32,
    word: &str,
    now_ms: i64,
) -> Result<(String, bool), RoleplayError> {
    let turns = store.conversation_turns(id)?;
    let turn = turns
        .iter()
        .find(|t| t.n == turn_n && t.role == "partner")
        .ok_or(RoleplayError::Closed)?;
    let sentence_id = item_id(ctx.lang, &turn.text);
    if store
        .conversation_item_ids(ctx.lang)?
        .contains(&sentence_id)
    {
        return Ok((sentence_id, false));
    }
    let wanted = normalise(ctx.lang, word);
    if wanted.is_empty()
        || !new_words(ctx, &turn.text)
            .iter()
            .any(|w| normalise(ctx.lang, w) == wanted)
    {
        return Err(RoleplayError::NotNew);
    }
    let en = turn.text_en.clone().unwrap_or_default();
    let item = NewItem {
        id: item_id(ctx.lang, &turn.text),
        kind: "phrase".into(),
        target: turn.text.clone(),
        en: vec![en],
        lemmas: lemma_keys(ctx.lang, ctx.forms, &turn.text),
        cefr: ctx.scenario.cefr.as_str().to_string(),
        source_ref: id.to_string(),
    };
    let existing = store.conversation_item_ids(ctx.lang)?;
    if existing.contains(&item.id) {
        return Ok((item.id, false));
    }
    let ids = store.add_conversation_items(ctx.lang, &[item], now_ms)?;
    Ok((ids[0].clone(), true))
}

// ---------------------------------------------------------------------------------------------
// The summary.
// ---------------------------------------------------------------------------------------------

/// A summary ready to ask for.
#[derive(Debug, Clone)]
pub struct SummaryPlan {
    pub id: String,
    pub lang: Lang,
    pub cefr: Cefr,
    pub vars: BTreeMap<String, String>,
    pub key_input: Value,
    /// The learner's lines, for M5.
    pub learner_lines: Vec<String>,
    /// The normal forms of the targets of items the learner already has, for M4.
    pub existing: HashSet<String>,
    pub now_ms: i64,
}

fn transcript(turns: &[TurnRow]) -> String {
    turns
        .iter()
        .map(|t| {
            format!(
                "{}: {}",
                if t.role == "learner" {
                    "Learner"
                } else {
                    "Partner"
                },
                json_literal(&t.text)
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// The first step of the summary of a conversation with at least one learner turn.
pub fn plan_summary(
    store: &Store,
    ctx: &RoleplayCtx<'_>,
    id: &str,
    now_ms: i64,
) -> Result<SummaryPlan, RoleplayError> {
    let row = store.conversation(id)?.ok_or(RoleplayError::Closed)?;
    let turns = store.conversation_turns(id)?;
    let transcript = transcript(&turns);
    let goals = scenario_goals(ctx, &row.goals_done)
        .iter()
        .map(|g| format!("{} ({})", g.id, if g.done { "done" } else { "not done" }))
        .collect::<Vec<_>>()
        .join("; ");
    let vars: BTreeMap<String, String> = [
        ("target_language_name", language_name(ctx.lang).to_string()),
        ("cefr", ctx.scenario.cefr.as_str().to_string()),
        ("scenario_title", ctx.scenario.title_en.clone()),
        ("goals_with_status", goals),
        ("transcript", transcript.clone()),
        ("known_lemmas", known_text(ctx)),
    ]
    .into_iter()
    .map(|(k, v)| (k.to_string(), v))
    .collect();
    Ok(SummaryPlan {
        id: id.to_string(),
        lang: ctx.lang,
        cefr: ctx.scenario.cefr,
        vars,
        key_input: json!({
            "lang": ctx.lang.as_str(),
            "scenario_id": row.scenario_id,
            "transcript": transcript,
        }),
        learner_lines: turns
            .iter()
            .filter(|t| t.role == "learner")
            .map(|t| t.text.clone())
            .collect(),
        existing: store
            .item_targets(ctx.lang)?
            .iter()
            .map(|t| normalise(ctx.lang, t))
            .collect(),
        now_ms,
    })
}

/// M2 and M3: at most 8 mistakes and 8 items; a summary of at most 60 words, in English.
pub fn check_summary(answer: &SummaryAnswer, lang: Lang) -> Result<(), RuleFailure> {
    if answer.mistakes.len() > SUMMARY_MAX_ENTRIES || answer.new_items.len() > SUMMARY_MAX_ENTRIES {
        return Err(failure("M2", "too many entries"));
    }
    if word_count(&answer.summary_en) > SUMMARY_MAX_WORDS
        || !is_language_in(&answer.summary_en, TextLang::En, lang)
    {
        return Err(failure("M3", "the summary is too long or not English"));
    }
    Ok(())
}

/// The one request of the summary (P8): the charge beside the result, usable or not.
pub fn run_summary(
    client: &dyn AiClient,
    cache: &Cache,
    plan: &SummaryPlan,
) -> (Result<Called<SummaryAnswer>, AiError>, Option<i64>) {
    call_charged(
        client,
        cache,
        roleplay_summary_prompt(),
        &plan.vars,
        &plan.key_input,
        &|answer: &SummaryAnswer| check_summary(answer, plan.lang),
    )
}

/// M4 on one item: at most 12 words, in the course language from four words, an English gloss, a
/// lemma, and not equal to an item the learner has or one kept before it.
fn item_passes(plan: &SummaryPlan, item: &ItemAnswer, kept: &HashSet<String>) -> bool {
    let norm = normalise(plan.lang, &item.target);
    let words = word_count(&item.target);
    !norm.is_empty()
        && words <= ITEM_MAX_WORDS
        && is_language_in(&item.target, TextLang::from(plan.lang), plan.lang)
        && is_language_in(&item.en, TextLang::En, plan.lang)
        && item.lemmas.iter().any(|l| !l.trim().is_empty())
        && !plan.existing.contains(&norm)
        && !kept.contains(&norm)
}

fn new_item(
    plan: &SummaryPlan,
    target: &str,
    en: &str,
    lemmas: Vec<String>,
    kind: &str,
) -> NewItem {
    NewItem {
        id: item_id(plan.lang, target),
        kind: if kind == "vocab" { "vocab" } else { "phrase" }.to_string(),
        target: target.to_string(),
        en: vec![en.to_string()],
        lemmas,
        cefr: plan.cefr.as_str().to_string(),
        source_ref: plan.id.clone(),
    }
}

/// The corrections stored on the learner's turns, as mistakes.
fn corrections(turns: &[TurnRow]) -> Vec<Mistake> {
    turns
        .iter()
        .filter_map(|t| t.correction.as_ref().and_then(correction_from))
        .map(|c| Mistake {
            original: c.original,
            corrected: c.corrected,
            explanation_en: c.explanation_en,
        })
        .collect()
}

/// XP of a conversation: 2 per learner turn and 5 per goal (Scope).
pub fn conversation_xp(turns: u32, goals: u32) -> u32 {
    turns * XP_PER_TURN + goals * XP_PER_GOAL
}

fn summary_of(
    store: &Store,
    ctx: &RoleplayCtx<'_>,
    row: &ConversationRow,
    summary_en: Option<String>,
    mistakes: Vec<Mistake>,
    items: Vec<SummaryItem>,
    error: Option<AppError>,
) -> Result<ConversationSummary, RoleplayError> {
    let fresh = store.conversation(&row.id)?.unwrap_or_else(|| row.clone());
    Ok(ConversationSummary {
        conversation_id: row.id.clone(),
        fallback: summary_en.is_none(),
        summary_en,
        mistakes,
        items,
        goals: scenario_goals(ctx, &fresh.goals_done),
        turns: fresh.turns,
        xp: conversation_xp(
            fresh.turns,
            u32::try_from(fresh.goals_done.len()).unwrap_or(0),
        ),
        cost_micros: fresh.cost_micros,
        cost_line: cost_line(fresh.cost_micros),
        error,
    })
}

/// The summary a conversation stored, when its AI summary was saved.
pub fn stored_summary(
    store: &Store,
    ctx: &RoleplayCtx<'_>,
    id: &str,
) -> Result<Option<ConversationSummary>, RoleplayError> {
    let Some(row) = store.conversation(id)? else {
        return Ok(None);
    };
    let Some(saved) = row.summary.clone() else {
        return Ok(None);
    };
    let summary_en = saved["summary_en"].as_str().map(str::to_string);
    let mistakes: Vec<Mistake> =
        serde_json::from_value(saved["mistakes"].clone()).unwrap_or_default();
    let items: Vec<SummaryItem> =
        serde_json::from_value(saved["items"].clone()).unwrap_or_default();
    summary_of(store, ctx, &row, summary_en, mistakes, items, None).map(Some)
}

/// The last step of the summary. The charge is added to the conversation, usable or not. A usable
/// answer has M4 and M5 applied (only the failing entry is dropped), its items saved as new cards
/// of the personal skill and the summary stored. An answer that gave nothing is replaced by the
/// offline summary: each in-turn correction becomes a mistake and an item (lemmas from the forms
/// table), with the reason, and the screen offers **Summarise again**.
pub fn finish_summary(
    store: &mut Store,
    ctx: &RoleplayCtx<'_>,
    plan: &SummaryPlan,
    result: Result<Called<SummaryAnswer>, AiError>,
    charge: Option<i64>,
) -> Result<ConversationSummary, RoleplayError> {
    if let Some(charge) = charge {
        store.add_session_cost(&plan.id, charge)?;
    }
    let row = store.conversation(&plan.id)?.ok_or(RoleplayError::Closed)?;
    match result {
        Ok(called) => {
            let answer = called.value;
            let lines: Vec<String> = plan
                .learner_lines
                .iter()
                .map(|l| normalise(plan.lang, l))
                .collect();
            let mistakes: Vec<Mistake> = answer
                .mistakes
                .into_iter()
                .filter(|m| {
                    let original = normalise(plan.lang, &m.original);
                    !original.is_empty() && lines.iter().any(|line| line.contains(&original))
                })
                .collect();
            let mut kept: HashSet<String> = HashSet::new();
            let mut items: Vec<NewItem> = Vec::new();
            for item in &answer.new_items {
                if item_passes(plan, item, &kept) {
                    kept.insert(normalise(plan.lang, &item.target));
                    items.push(new_item(
                        plan,
                        &item.target,
                        &item.en,
                        item.lemmas.clone(),
                        &item.kind,
                    ));
                }
            }
            store.add_conversation_items(plan.lang, &items, plan.now_ms)?;
            let shown: Vec<SummaryItem> = items
                .iter()
                .map(|i| SummaryItem {
                    id: i.id.clone(),
                    target: i.target.clone(),
                    en: i.en.first().cloned().unwrap_or_default(),
                    kind: i.kind.clone(),
                })
                .collect();
            store.set_conversation_summary(
                &plan.id,
                &json!({
                    "summary_en": answer.summary_en,
                    "mistakes": mistakes,
                    "items": shown,
                }),
            )?;
            summary_of(
                store,
                ctx,
                &row,
                Some(answer.summary_en),
                mistakes,
                shown,
                None,
            )
        }
        Err(error) => {
            let turns = store.conversation_turns(&plan.id)?;
            let mistakes = corrections(&turns);
            let mut kept: HashSet<String> = HashSet::new();
            let mut items: Vec<NewItem> = Vec::new();
            for mistake in &mistakes {
                let norm = normalise(plan.lang, &mistake.corrected);
                if norm.is_empty() || plan.existing.contains(&norm) || !kept.insert(norm) {
                    continue;
                }
                let kind = if word_count(&mistake.corrected) == 1 {
                    "vocab"
                } else {
                    "phrase"
                };
                items.push(new_item(
                    plan,
                    &mistake.corrected,
                    &mistake.explanation_en,
                    lemma_keys(plan.lang, ctx.forms, &mistake.corrected),
                    kind,
                ));
            }
            store.add_conversation_items(plan.lang, &items, plan.now_ms)?;
            let shown = items
                .iter()
                .map(|i| SummaryItem {
                    id: i.id.clone(),
                    target: i.target.clone(),
                    en: i.en.first().cloned().unwrap_or_default(),
                    kind: i.kind.clone(),
                })
                .collect();
            summary_of(store, ctx, &row, None, mistakes, shown, Some(error.into()))
        }
    }
}

/// The summary of a finished conversation in one go: nothing to ask for when the learner said
/// nothing; the offline summary otherwise when the call gives nothing usable.
pub fn end(
    client: &dyn AiClient,
    cache: &Cache,
    store: &mut Store,
    ctx: &RoleplayCtx<'_>,
    id: &str,
    now_ms: i64,
) -> Result<ConversationSummary, RoleplayError> {
    let plan = plan_summary(store, ctx, id, now_ms)?;
    let (result, charge) = run_summary(client, cache, &plan);
    finish_summary(store, ctx, &plan, result, charge)
}

/// The summary of a conversation in which the learner said nothing: no call is made.
pub fn empty_summary(
    store: &Store,
    ctx: &RoleplayCtx<'_>,
    id: &str,
) -> Result<ConversationSummary, RoleplayError> {
    let row = store.conversation(id)?.ok_or(RoleplayError::Closed)?;
    summary_of(
        store,
        ctx,
        &row,
        Some(String::new()),
        Vec::new(),
        Vec::new(),
        None,
    )
}

/// The line of a summary with no mistakes: "No mistakes to review. Well done."
pub const NO_MISTAKES: &str = "No mistakes to review. Well done.";

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(extractor: &mut ReplyExtractor, chunks: &[&str]) -> Vec<String> {
        chunks.iter().filter_map(|c| extractor.push(c)).collect()
    }

    #[test]
    fn the_reply_streams_across_chunks_and_escapes() {
        let mut e = ReplyExtractor::new();
        let deltas = feed(
            &mut e,
            &[
                "{\"rep",
                "ly\": \"Muy bi",
                "en, un caf",
                "\\u00e9 \\\"con\\",
                "\\\\ leche\\\".\", \"reply_en\": \"x\"}",
            ],
        );
        assert_eq!(deltas.last().unwrap(), "Muy bien, un café \"con\\ leche\".");
        assert_eq!(deltas[0], "Muy bi");
        assert_eq!(e.text(), deltas.last().unwrap().as_str());
    }

    #[test]
    fn a_surrogate_pair_split_across_chunks_is_one_character() {
        let mut e = ReplyExtractor::new();
        let deltas = feed(&mut e, &["{\"reply\":\"a\\ud83d", "\\ude00b\"}"]);
        assert_eq!(deltas.last().unwrap(), "a\u{1f600}b");
    }

    #[test]
    fn nothing_streams_when_reply_is_not_the_first_key() {
        let mut e = ReplyExtractor::new();
        let deltas = feed(&mut e, &["{\"reply_en\": \"Hello\", \"reply\": \"Hola\"}"]);
        assert!(deltas.is_empty());
        assert_eq!(e.text(), "");
    }

    #[test]
    fn the_cost_line_and_turn_label_are_the_documented_strings() {
        assert_eq!(cost_line(5_800), "This conversation: $0.0058");
        assert_eq!(turn_label(3, 12), "Turn 3 of 12");
    }

    #[test]
    fn the_prompts_and_scenarios_load() {
        assert_eq!(roleplay_turn_prompt().id, ROLEPLAY_TURN_PROMPT_ID);
        assert_eq!(roleplay_summary_prompt().id, ROLEPLAY_SUMMARY_PROMPT_ID);
        assert_eq!(bundled_scenarios().len(), 6);
    }
}
