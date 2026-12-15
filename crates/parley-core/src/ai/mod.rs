//! AI in the core (docs/modules/06-publik-and-providers.md; docs/PUBLIK-INTEGRATION.md §6): the
//! [`AiClient`] trait every feature calls, the [`call`] pipeline, the response [`Cache`], prompt
//! files and their schemas, and amounts in dollars; the features themselves: fresh lessons and
//! stories (module 07), the answer judge and Explain my answer (module 08), natural voices
//! (module 09), speaking checks (module 10).
//!
//! The core makes no HTTP request of its own: the `parley-publik` crate implements [`AiClient`]
//! for publik API, the learner's own key and a local model server, and the desktop app passes the
//! client in. Every answer is parsed, checked against its JSON Schema and the feature's rules, and
//! stored only when it passes (invariant I2).

mod cache;
mod call;
mod client;
mod explain;
mod judge;
mod langid;
mod lesson;
mod media;
mod money;
mod photo;
mod prompts;
mod roleplay;
mod schema;
mod speech;
mod story;
#[cfg(test)]
pub(crate) mod test_client;
mod transcribe;
mod translate;
mod validate;

pub use cache::{
    AudioEntry, Cache, CacheEntry, cache_key, cache_key_json, canonical_json, idempotency_key,
};
pub use call::{Called, ConnectionCheck, RuleFailure, call, check_connection};
pub use client::{
    AiClient, AiError, AiStatus, AudioReply, ChatMessage, ChatReply, ChatRequest, CreditOffer,
    LocalModel, MAX_REQUEST_BYTES, NO_TOKEN_MESSAGE, ProviderKind, SpeechRequest,
    TranscribeRequest, TranscriptReply, image_part,
};
pub use explain::{
    EXPLAIN_NOT_AVAILABLE, EXPLAIN_OFFLINE, EXPLAIN_PROMPT_ID, ExplainRequest, ExplainResponse,
    Explanation, explain, explain_prompt_file,
};
pub use judge::{
    JUDGE_OFFLINE, JUDGE_PROMPT_ID, JudgeRequest, JudgeResponse, Judgement, apply_judgement, judge,
    judge_prompt_file, judgement_key, request_judgement, verdict_grade,
};
pub(crate) use langid::is_language_in;
pub use langid::{LANGID_THRESHOLD, TextLang, identify, is_language, stem};
pub use lesson::{
    FRESH_LESSON_UNAVAILABLE, LESSON_PROMPT_ID, LessonAiInfo, LessonChecks, LessonCtx, LessonDraft,
    LessonPrompt, LessonResponse, OFFLINE_LESSON, PromptEntry, allowed_lemmas, build_lesson,
    generate_lesson, lesson_checks, lesson_prompt_file, request_lesson,
};
pub use money::format_dollars;
pub use prompts::{Prompt, PromptError, RenderError, ping};
pub use roleplay::{
    CONVERSATIONS_OFFLINE, ConversationState, ConversationSummary, Correction, GoalStatus,
    ItemAnswer, KNOWN_LEMMAS_MAX, LAST_TURN_RULE, Mistake, NO_MISTAKES, ROLEPLAY_SUMMARY_PROMPT_ID,
    ROLEPLAY_TURN_PROMPT_ID, ReplyExtractor, RoleplayCtx, RoleplayError, SummaryAnswer,
    SummaryItem, SummaryPlan, TURN_CAP_MESSAGE, TurnAnswer, TurnOutcome, TurnPlan, TurnResult,
    TurnView, XP_PER_GOAL, XP_PER_TURN, add_word, bundled_scenarios, check_summary, check_turn,
    conversation_xp, cost_line, empty_summary, end as end_conversation, finish_summary,
    finish_turn, known_lemmas, new_words, plan_summary, plan_turn, roleplay_summary_prompt,
    roleplay_turn_prompt, run_summary, run_turn, start as start_conversation,
    state as conversation_state, stored_summary, turn as conversation_turn, turn_label,
};
pub use schema::parse_reply;
pub use speech::{
    MEASURED_SPEECH_MICROS, NATURAL_UNAVAILABLE, SPEECH_FEATURE, SPEECH_TIMEOUT_S, VoiceSource,
    VoicesConfig, audio_file, bundled_voices, choose_source, natural_voice, parse_voices_toml,
    speech_bounds_ms, speech_cost_line, speech_key, speech_key_json, speech_request, speech_valid,
};
pub use story::{
    STORY_PROMPT_ID, Story, StoryCtx, StoryPrompt, StoryQuestion, check_story, generate_story,
    story_prompt_file, story_xp,
};
pub use transcribe::{
    MEASURED_TRANSCRIBE_MICROS, OFFLINE_LOCAL_NOTICE, PUBLIK_TRANSCRIBE_MODEL, TRANSCRIBE_FEATURE,
    TRANSCRIBE_TIMEOUT_S, heard_text, local_model_id, parse_transcript, speaking_error,
    transcribe_cost_line, transcribe_key, transcribe_key_json, transcribe_model,
    transcribe_request,
};
pub use validate::{allowed_from_list, coverage_with_stems};

pub(crate) use cache::sha256_hex;
pub(crate) use explain::explain_charged;
pub(crate) use judge::request_judgement_charged;
pub(crate) use lesson::request_lesson_charged;
pub(crate) use roleplay::lemma_keys;
pub(crate) use speech::per_language;
pub(crate) use story::{has_story, story_schema_valid};
pub(crate) use validate::{AiCheck, check_ai_exercise, stems_of};

pub use media::{
    BATCH_CALLS, CONFIRM_FIRST, ChunkReply, ChunkSentences, MAX_MEDIA_MS, MEDIA_OFFLINE,
    MEDIA_TIMEOUT_S, MEDIA_TRANSCRIBE_FEATURE, TRANSCRIBE_MICROS_PER_MINUTE, TRANSLATE_MICROS,
    chunk_for_store, chunk_sentences, local_chunk_sentences, measured_call_line,
    media_chunk_request, media_key_json, media_minutes, media_response_format, split_sentences,
    transcribe_chunk, transcribe_confirmation, transcribe_estimate_micros, transcribe_media,
    translate_all_confirmation,
};
pub use photo::{
    LOCAL_NO_IMAGES, PHOTO_OFFLINE, PHOTO_PROMPT_ID, PhotoCtx, PhotoFound, PhotoResponse,
    PhotoWord, RawObject, TICK_CONFIDENCE, check_objects, local_rejects_images, photo_key_input,
    photo_prompt_file, photo_words, photo_words_charged,
};
pub use translate::{
    TRANSLATE_OFFLINE, TRANSLATE_PROMPT_ID, Translated, translate_charged, translate_key_input,
    translate_prompt_file, translate_sentence,
};
