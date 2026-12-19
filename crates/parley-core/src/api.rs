//! Command argument and result types (docs/ARCHITECTURE.md §5;
//! docs/modules/04-app-shell-and-offline-course.md, Interfaces).
//!
//! `app/src/api/commands.ts` mirrors these by hand. [`COMMANDS`] lists every command name in the
//! order the UI wrapper lists them; a test compares the two lists. Field names serialise as
//! written, and an empty option as `null`.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::ai::{Story, VoiceSource};
use crate::content::{Cefr, DialogueView, Lang, Reading};
use crate::env::{LocalDate, local_date_at};
use crate::error::AppError;
use crate::exercise::{Exercise, Origin};
use crate::grading::Grade;
use crate::speech::SpeakScore;
use crate::srs::{DAY_MS, SkillState};

/// Every Tauri command the core backs, in the order `app/src/api/commands.ts` lists them.
pub const COMMANDS: &[&str] = &[
    "app_start",
    "app_info",
    "file_pick",
    "data_delete_all",
    "cache_clear",
    "settings_get",
    "settings_set",
    "course_list",
    "course_start",
    "pack_status",
    "pack_download",
    "path_get",
    "skill_get",
    "placement_start",
    "placement_answer",
    "lesson_start",
    "review_start",
    "exercise_submit",
    "exercise_i_was_right",
    "lesson_finish",
    "stats_get",
    "backup_export",
    "backup_import",
    // Module 06: AI providers.
    "ai_status",
    "ai_consent_accept",
    "ai_consent_decline",
    "ai_set_own_key",
    "ai_clear_own_key",
    "ai_local_probe",
    "ai_set_local",
    "ai_check_connection",
    "ai_disconnect_publik",
    "ai_reconnect_publik",
    "ai_open_link",
    // Module 07: lesson generation and course packs.
    "lesson_use_course_pack",
    "course_pack_export",
    "course_pack_import",
    "ai_lesson_checks",
    // Module 08: judging and explanations.
    "exercise_check",
    "explain_answer",
    // Module 09: listening and voices.
    "voices_list",
    "tts_play",
    "tts_stop",
    "tts_prefetch",
    "audio_status",
    "session_skip",
    // Module 10: speaking and pronunciation.
    "mic_start",
    "mic_stop",
    "recording_play",
    "speak_check",
    "whisper_models",
    "whisper_download",
    "speaking_status",
    // Module 21: Sign in with publik.
    "publik_sign_in_start",
    "publik_sign_in_check",
    // Get a plan inside the app (ADR-0018).
    "publik_get_plan",
    // Module 16: quiet without voice or AI.
    "explain_notes",
    // Module 18: placement rework.
    "placement_choose",
    // Quit part way earns the XP of the checked answers (added after testing).
    "lesson_quit",
    // I don't know shows the answer and brings the card back soon (added after testing).
    "exercise_dont_know",
    // Module 15: Practise these now.
    "practice_start",
    // I was right, just this time (added after testing).
    "exercise_right_this_once",
    // A speaking exercise checked by ear, with no AI (added after testing).
    "speak_self_check",
    // Module 11: conversation role-play.
    "scenario_list",
    "conversation_start",
    "conversation_get",
    "conversation_transcribe",
    "conversation_turn",
    "conversation_end",
    "conversation_add_word",
    // Module 12: photo vocabulary and your media.
    "photo_vocab",
    "photo_save",
    "media_import",
    "media_transcribe",
    "media_list",
    "media_get",
    "media_translate",
    "media_translate_all",
    "media_save_sentence",
    "media_play",
    // Module 14: the update check.
    "update_check",
    // Module 23: two-voice dialogues.
    "dialogue_say",
];

/// The event every AI command that changes the status emits it on, with the [`crate::ai::AiStatus`].
pub const AI_STATUS_EVENT: &str = "ai://status";

/// The event `tts_play` emits when the clip or the OS voice it started ends (module 09).
pub const AUDIO_ENDED_EVENT: &str = "audio://ended";

/// The event `mic_start` emits with the level of every 50 ms of input, a [`MicLevel`] (module 10).
pub const MIC_LEVEL_EVENT: &str = "mic://level";

/// The event `mic_start` emits once, with `{}`, when the take reaches its limit (module 10).
pub const MIC_LIMIT_EVENT: &str = "mic://limit";

/// The event `whisper_download` reports its progress on, a [`ModelProgress`] (module 10).
pub const MODEL_PROGRESS_EVENT: &str = "model://progress";

/// The version shared by every crate and the app (the workspace version in Cargo.toml).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The notice of a review with nothing due and no reviewed card at all.
pub const NOTHING_TO_REVIEW_YET: &str =
    "Nothing to review yet. Finish a lesson to start your reviews.";

/// Result of `app_info`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    pub version: String,
    /// The app data directory, shown on the About page so a learner can find their data.
    pub data_dir: String,
    /// The units the review files mark `unreviewed`, for the About page (module 14). The core
    /// leaves it empty; the app fills it from the bundled review files.
    #[serde(default)]
    pub unreviewed: Vec<String>,
}

/// The running version and the data directory the app was given.
pub fn app_info(data_dir: &Path) -> AppInfo {
    AppInfo {
        version: VERSION.to_string(),
        data_dir: data_dir.display().to_string(),
        unreviewed: Vec::new(),
    }
}

/// The units that the given `review.yaml` texts mark `unreviewed`, file by file in the order
/// given. A file that does not parse names nothing.
pub fn unreviewed_units(review_files: &[&str]) -> Vec<String> {
    review_files
        .iter()
        .filter_map(|text| crate::content::review::parse_review("review.yaml", text).ok())
        .flat_map(|file| {
            file.units
                .into_iter()
                .filter(|unit| unit.status == crate::content::review::ReviewStatus::Unreviewed)
                .map(|unit| unit.unit)
        })
        .collect()
}

/// A size in decimal megabytes to one decimal place, rounded half up in integer arithmetic:
/// `(bytes + 50,000) / 100,000` tenths (8,200,000 bytes → "8.2 MB").
pub fn megabytes(bytes: u64) -> String {
    let tenths = bytes.saturating_add(50_000) / 100_000;
    format!("{}.{} MB", tenths / 10, tenths % 10)
}

/// The English name of a course language.
pub fn language_name(lang: Lang) -> &'static str {
    match lang {
        Lang::Es => "Spanish",
        Lang::Fr => "French",
        Lang::De => "German",
    }
}

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// The notice of a review with nothing due: "Nothing to review. Next review: {when}." where
/// {when} is the next card's due time at the clock's UTC offset: "today at HH:MM" on today's
/// local date, "tomorrow at HH:MM" on the next, otherwise "on {day} {Month}" (the day without a
/// leading zero, the English month name).
pub fn next_review_notice(due_ms: i64, now_ms: i64, utc_offset_minutes: i32) -> String {
    let due: LocalDate = local_date_at(due_ms, utc_offset_minutes);
    let today = local_date_at(now_ms, utc_offset_minutes);
    let local_ms = due_ms.saturating_add(i64::from(utc_offset_minutes) * 60_000);
    let minutes = local_ms.rem_euclid(DAY_MS) / 60_000;
    let clock = format!("{:02}:{:02}", minutes / 60, minutes % 60);
    let when = if due == today {
        format!("today at {clock}")
    } else if due.days() == today.days() + 1 {
        format!("tomorrow at {clock}")
    } else {
        format!(
            "on {} {}",
            due.day,
            MONTHS[(due.month as usize).clamp(1, 12) - 1]
        )
    };
    format!("Nothing to review. Next review: {when}.")
}

/// Result of `app_start`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Launch {
    /// A course is active and started: the app opens on its path.
    pub onboarded: bool,
    pub active_course: Option<String>,
    /// A notice to show as a banner, such as the settings notice.
    pub notice: Option<String>,
    /// The first screen is **Sign in with publik** (module 21; ADR-0018): true at every launch;
    /// the desktop app clears it when the install is signed in (the credential on this computer
    /// says so), so the gate shows until then and there is no way past it.
    pub sign_in: bool,
}

/// The message of a sign-in step publik did not answer (module 21; the reference's own words).
pub const SIGN_IN_UNREACHABLE: &str = "publik is not reachable. Check your connection.";

/// The message of a sign-in step in a build without a `pat_` app token (module 21).
pub const SIGN_IN_NO_TOKEN: &str = "This build has no publik API app token.";

/// The message of a sign-in step when publik gave no page to sign in on inside the app.
pub const SIGN_IN_NO_PAGE: &str = "publik did not give a sign-in page. Try again later.";

/// The message of a sign-in step publik answered with an error that has no `error.message`.
pub fn sign_in_answered(code: u16) -> String {
    format!("publik answered {code}. Try again later.")
}

/// Result of `publik_sign_in_start` and `publik_sign_in_check` (module 21): `state` is `waiting`
/// (the sign-in page was shown inside the app and closed before the learner was signed in), `signed_in`, `unreachable` (publik did not
/// answer; `message` says so) or `failed` (publik answered with an error, or the build has no app
/// token; `message` says which).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SignInStep {
    pub state: String,
    pub message: Option<String>,
}

impl SignInStep {
    pub fn waiting() -> SignInStep {
        SignInStep {
            state: "waiting".into(),
            message: None,
        }
    }

    pub fn signed_in() -> SignInStep {
        SignInStep {
            state: "signed_in".into(),
            message: None,
        }
    }

    pub fn unreachable() -> SignInStep {
        SignInStep {
            state: "unreachable".into(),
            message: Some(SIGN_IN_UNREACHABLE.into()),
        }
    }

    pub fn failed(message: Option<String>) -> SignInStep {
        SignInStep {
            state: "failed".into(),
            message,
        }
    }

    /// The learner is signed in.
    pub fn is_signed_in(&self) -> bool {
        self.state == "signed_in"
    }
}

/// Result of `cache_clear`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CacheCleared {
    pub files_removed: u32,
}

/// One course as `course_list` shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CourseSummary {
    pub lang: String,
    /// "Spanish", "French" or "German".
    pub name: String,
    pub started: bool,
    /// The settings' active course.
    pub active: bool,
    pub placement_done: bool,
    pub cefr_estimate: Option<String>,
    /// The number of skills in the bundled syllabus.
    pub skills: usize,
}

/// Whether a course pack is published, available to download or installed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PackState {
    NotPublished,
    Available,
    Installed,
}

/// Result of `pack_status` and `pack_download`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackStatus {
    pub lang: String,
    pub state: PackState,
    pub version: Option<String>,
    pub bytes: Option<u64>,
    /// `megabytes(bytes)`.
    pub size: Option<String>,
}

/// The payload of the `pack://progress` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackProgress {
    pub lang: String,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// Result of `path_get`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathView {
    pub lang: String,
    pub units: Vec<PathUnit>,
    /// The skill Continue opens: the first available or learning skill in syllabus order.
    pub next_skill_id: Option<String>,
    /// What Continue starts (module 15): the skill of `next_skill_id` and its next lesson.
    pub next: Option<NextUp>,
    /// A unit finished through its lessons whose written story has not been opened yet, before
    /// the next skill's unit: Continue opens the story first, so a finished unit's reward is not
    /// skipped (module 19). Units tested out by placement are not offered.
    pub story_next: Option<StoryNext>,
    /// Cards due now.
    pub due: usize,
    pub streak: u32,
    pub freezes: u32,
    pub today_xp: u32,
    pub goal_xp: u32,
    /// This week, Monday to Sunday, for the path's row of dots (Top 25 #17 of the test report):
    /// each day practised, kept by a freeze, or not; days after today are to come.
    #[serde(default)]
    pub week: Vec<WeekDay>,
    /// The course language has a voice (module 16): without one the path shows the voice note.
    #[serde(default)]
    pub voice: bool,
}

/// One day of the path's week row.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WeekDay {
    pub local_date: LocalDate,
    /// A session was finished that day.
    pub active: bool,
    /// The day was missed and a freeze kept the streak.
    pub frozen: bool,
    /// The day is after today.
    pub future: bool,
}

/// The skill Continue opens and its next lesson (module 15): "Next: {skill_title}, lesson
/// {lesson_n} of about {lessons_about}". A first lesson opens on the skill's page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextUp {
    pub skill_id: String,
    pub skill_title: String,
    /// The skill's unit, numbered from 1.
    pub unit_n: usize,
    /// The number of the skill's next lesson: 1 + its finished lessons.
    pub lesson_n: u32,
    /// About how many lessons the skill takes in all (`game::lessons_about`).
    pub lessons_about: u32,
    /// The next lesson is the skill's first: Continue opens the skill's page first.
    pub first_lesson: bool,
    /// About how many minutes a lesson takes at the lesson-length setting.
    pub minutes: u32,
}

/// A finished unit's written story that Continue opens before the next lesson.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoryNext {
    /// The unit's last skill, as `lesson_start(.., "written_story")` takes it.
    pub skill_id: String,
    pub unit_n: usize,
    pub unit_title: String,
}

/// A unit of the path, numbered from 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathUnit {
    pub id: String,
    pub n: usize,
    pub title: String,
    pub cefr: Cefr,
    pub skills: Vec<PathSkill>,
    /// The unit's AI story node while `ai.stories` is on (module 07); labelled **Fresh story
    /// (AI)** when the unit also has a written story.
    pub story: Option<PathStory>,
    /// One English sentence or two about the course's recurring cast and the unit (module 19).
    pub banner: Option<String>,
    /// The unit's written story (module 19): open once its last skill is practised, mastered or
    /// tested out; read with no AI.
    pub written_story: Option<PathStory>,
    /// The unit's two-voice dialogue (module 23), open under the written story's rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialogue: Option<PathStory>,
}

/// A unit's Story node: the skill whose story it is (the unit's last), and whether that skill is
/// practised, so the story can be read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PathStory {
    pub skill_id: String,
    pub available: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PathSkill {
    pub id: String,
    pub title: String,
    pub can_do: String,
    pub cefr: Cefr,
    pub state: SkillState,
    pub mastery: f64,
    pub tested_out: bool,
}

/// Result of `skill_get`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillDetail {
    pub id: String,
    pub title: String,
    pub can_do: String,
    pub cefr: Cefr,
    pub grammar_note: Option<String>,
    pub unit_title: String,
    pub state: SkillState,
    pub mastery: f64,
    /// The skill's vocabulary items, in syllabus order.
    pub words: Vec<Word>,
    /// For a locked skill, the title of the skill that opens it.
    pub opened_by: Option<String>,
    /// The number of the skill's next lesson: 1 + its finished lessons (module 15).
    pub lesson_n: u32,
    /// About how many lessons the skill takes in all.
    pub lessons_about: u32,
    /// About how many minutes a lesson takes: **Start lesson (about {minutes} min)**.
    pub minutes: u32,
}

/// A word a skill teaches: its target (with article for a noun) and its first English gloss.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Word {
    pub target: String,
    pub en: String,
}

/// A placement question: a `translate_to_en` or `translate_to_target` exercise of an item of the
/// skill being tested.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementQuestion {
    pub session_id: String,
    /// The question's number, from 1.
    pub n: usize,
    /// How many questions the test asks: "Question {n} of {total}" (module 18).
    pub total: usize,
    pub skill_id: String,
    pub exercise: Exercise,
    /// The English of a `fill_gap` question's whole sentence: "In English: …".
    pub sentence_en: Option<String>,
}

/// Result of `placement_answer`: the next question, or the outcome once the test ends.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementStep {
    pub next: Option<PlacementQuestion>,
    pub result: Option<PlacementOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlacementOutcome {
    /// The skill index the learner starts at.
    pub estimate: usize,
    /// "Pre-A1" or "around A1", "around A2".
    pub label: String,
    /// How many skills were tested out.
    pub tested_out: usize,
    /// How many questions were answered right, and how many were asked: "You got 7 of 15."
    pub right: usize,
    pub asked: usize,
    pub start_skill_id: String,
    /// The unit of the start skill, numbered from 1.
    pub start_unit: usize,
    pub start_unit_title: String,
}

/// Result of `lesson_start` and `review_start`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LessonStarted {
    /// Empty when a review starts no session (nothing due).
    pub session_id: String,
    /// "lesson", "review" or "story".
    pub kind: String,
    pub skill_id: Option<String>,
    pub origin: Origin,
    pub exercises: Vec<Exercise>,
    pub attributions: Vec<Attribution>,
    pub notice: Option<String>,
    /// Why a fresh lesson could not be written (a 402 with its link, a disconnected publik API,
    /// a busy provider); the lesson itself came from the course pack (module 07).
    pub ai_error: Option<AppError>,
    /// The story of a story session (module 07); its questions are answered as `q1`, `q2`, ….
    pub story: Option<Story>,
    /// A written story's reading view (module 19): every word with its English, each paragraph's
    /// English, and whether it is still Beta. None for an AI or imported story.
    pub reading: Option<Reading>,
    /// A two-voice dialogue (module 23): the lines, the learner's turns as three options each.
    /// Its choices are answered as `q1` and `q2`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dialogue: Option<DialogueView>,
    /// The verbs this lesson asks for the first time, each with its present forms, shown above
    /// the verb's first exercise (added after testing, 2026-12-03): "Pouvoir – to be able to:
    /// je peux, tu peux, nous pouvons." Left out of the JSON when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub form_cards: Vec<FormCard>,
    /// The course language has a voice (module 16): without one the session shows no Play or
    /// Slow and autoplay makes no attempt.
    #[serde(default)]
    pub voice: bool,
    /// The title of the skill a lesson practises, for the lesson's header (module 15); none for
    /// a review, a practice or a story session.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub skill_title: Option<String>,
}

/// A new verb's form card: the item it teaches, the infinitive, its first meaning, and its
/// present forms with their pronouns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FormCard {
    pub item_id: String,
    pub lemma: String,
    pub meaning: String,
    pub forms: Vec<String>,
}

/// The author of a pack sentence an exercise shows; empty for a sentence without one.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Attribution {
    pub exercise_id: String,
    pub author: String,
}

/// Result of `stats_get`. Streak, freezes, days and weekly XP cover every course; the rest is
/// the language's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Stats {
    pub lang: String,
    /// The language has no finished session.
    pub empty: bool,
    pub streak: u32,
    pub freezes: u32,
    /// The 30 local dates ending today, oldest first.
    pub days: Vec<StatsDay>,
    pub week_xp: u32,
    pub record_week_xp: u32,
    pub words_known: u32,
    pub vocab_items: u32,
    pub skills: Vec<SkillProgress>,
    pub cefr_estimate: Option<String>,
    pub recall_rate: Option<f64>,
    pub reviews_30: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatsDay {
    pub local_date: LocalDate,
    pub xp: u32,
    pub active: bool,
    pub frozen: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SkillProgress {
    pub id: String,
    pub title: String,
    pub state: SkillState,
    pub mastery: f64,
}

/// Result of `backup_export`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExportSummary {
    pub bytes: u64,
    pub courses: usize,
    pub cards: usize,
    pub reviews: usize,
}

/// Result of `backup_import`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImportReport {
    pub courses: usize,
    pub items: usize,
    pub cards: usize,
    pub reviews: usize,
    pub skipped_cards: usize,
}

/// One voice of `voices_list`: an installed OS voice (`source` "os") or the natural voice the
/// settings name (`source` "natural").
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub source: String,
    pub installed: bool,
}

/// Result of `tts_play`: what spoke, whether it came from the audio cache, the notice of a
/// fallback to the OS voice, and the AI error to show as a banner (a 402).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TtsPlayed {
    pub source: VoiceSource,
    pub cached: bool,
    pub notice: Option<String>,
    pub ai_error: Option<AppError>,
}

/// Result of `tts_prefetch`: whether a sentence was fetched and cached.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Prefetched {
    pub prefetched: bool,
}

/// Result of `audio_status`: the measured cost line, and until when listening exercises are off
/// (ms since the epoch), while they are.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AudioStatus {
    pub cost_line: String,
    pub listen_off_until: Option<i64>,
}

/// Result of `mic_stop`: the take's id (a version-4 UUID) and its length after trimming.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Recording {
    pub id: String,
    pub duration_ms: u64,
}

/// Which transcriber answered a speaking check.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transcriber {
    Provider,
    Local,
}

/// Result of `speak_check`: the words, extra words, score and pass of the take, what was heard,
/// the grade the result sheet shows (the first scored take's when this one rated nothing), and
/// how the take was checked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SpeakResult {
    #[serde(flatten)]
    pub scored: SpeakScore,
    /// The transcript as `heard_text` gives it.
    pub heard: String,
    pub grade: Grade,
    /// This take reviewed the card (the first scored take of the exercise).
    pub rated: bool,
    pub transcriber: Transcriber,
    /// The transcript was held from an earlier check of the same take: no request was made.
    pub cached: bool,
    pub notice: Option<String>,
}

/// One local Whisper model of `whisper_models`: its size (`megabytes(bytes)`), whether it is on
/// this computer, and whether `speaking.whisper_model` names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelInfo {
    pub name: String,
    pub bytes: u64,
    pub size: String,
    pub downloaded: bool,
    pub chosen: bool,
}

/// The payload of the `model://progress` event.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelProgress {
    pub name: String,
    pub bytes_done: u64,
    pub bytes_total: u64,
}

/// Result of `speaking_status`: the measured cost line, until when speaking exercises are off
/// (ms since the epoch) while they are, whether local Whisper is in this build, and whether a
/// microphone exists.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpeakingStatus {
    pub cost_line: String,
    pub speak_off_until: Option<i64>,
    pub local_available: bool,
    /// Why local speech recognition is not offered, when the platform never offers it (Android).
    pub local_notice: Option<String>,
    pub microphone: bool,
}

/// The payload of the `mic://level` event: the level of 50 ms of input, −60 to 0 dBFS.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MicLevel {
    pub dbfs: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_decimal_megabytes_to_one_place() {
        assert_eq!(megabytes(8_200_000), "8.2 MB");
        assert_eq!(megabytes(8_249_999), "8.2 MB");
        assert_eq!(megabytes(8_250_000), "8.3 MB");
        assert_eq!(megabytes(0), "0.0 MB");
        assert_eq!(megabytes(49_999), "0.0 MB");
        assert_eq!(megabytes(50_000), "0.1 MB");
        assert_eq!(megabytes(12_345_678_901), "12345.7 MB");
    }

    #[test]
    fn languages_have_english_names() {
        let names: Vec<&str> = Lang::ALL.iter().map(|l| language_name(*l)).collect();
        assert_eq!(names, ["Spanish", "French", "German"]);
    }

    #[test]
    fn the_next_review_reads_today_tomorrow_or_a_date() {
        // 2026-10-12 is day 20,738; 08:30 there in UTC.
        let day = 20_738 * DAY_MS;
        let now = day + (8 * 60 + 30) * 60_000;
        let at = |days: i64, h: i64, m: i64| day + days * DAY_MS + (h * 60 + m) * 60_000;
        assert_eq!(
            next_review_notice(at(0, 9, 0), now, 0),
            "Nothing to review. Next review: today at 09:00."
        );
        assert_eq!(
            next_review_notice(at(1, 9, 0), now, 0),
            "Nothing to review. Next review: tomorrow at 09:00."
        );
        assert_eq!(
            next_review_notice(at(2, 9, 0), now, 0),
            "Nothing to review. Next review: on 14 October."
        );
        assert_eq!(
            next_review_notice(at(20, 23, 59), now, 0),
            "Nothing to review. Next review: on 1 November."
        );
        // 23:30 UTC on the 12th is 01:30 on the 13th two hours east: tomorrow there.
        assert_eq!(
            next_review_notice(at(0, 23, 30), now, 120),
            "Nothing to review. Next review: tomorrow at 01:30."
        );
        // Ten hours west, now is 22:30 on the 11th and 07:00 UTC on the 13th is 21:00 on the 12th.
        assert_eq!(
            next_review_notice(at(1, 7, 0), now, -600),
            "Nothing to review. Next review: tomorrow at 21:00."
        );
    }

    #[test]
    fn result_types_serialise_with_their_field_names() {
        let status = PackStatus {
            lang: "es".into(),
            state: PackState::NotPublished,
            version: None,
            bytes: None,
            size: None,
        };
        assert_eq!(
            serde_json::to_string(&status).unwrap(),
            r#"{"lang":"es","state":"not_published","version":null,"bytes":null,"size":null}"#
        );
        assert_eq!(COMMANDS.len(), 82);
        assert_eq!(COMMANDS[0], "app_start");
        assert_eq!(COMMANDS[22], "backup_import");
        assert_eq!(COMMANDS[23], "ai_status");
        assert_eq!(COMMANDS[33], "ai_open_link");
        assert_eq!(COMMANDS[34], "lesson_use_course_pack");
        assert_eq!(COMMANDS[37], "ai_lesson_checks");
        assert_eq!(&COMMANDS[38..40], ["exercise_check", "explain_answer"]);
        assert_eq!(
            &COMMANDS[40..46],
            [
                "voices_list",
                "tts_play",
                "tts_stop",
                "tts_prefetch",
                "audio_status",
                "session_skip"
            ]
        );
        assert_eq!(
            &COMMANDS[46..53],
            [
                "mic_start",
                "mic_stop",
                "recording_play",
                "speak_check",
                "whisper_models",
                "whisper_download",
                "speaking_status"
            ]
        );
        assert_eq!(
            &COMMANDS[53..56],
            [
                "publik_sign_in_start",
                "publik_sign_in_check",
                "publik_get_plan"
            ]
        );
        assert_eq!(
            &COMMANDS[56..],
            [
                "explain_notes",
                "placement_choose",
                "lesson_quit",
                "exercise_dont_know",
                "practice_start",
                "exercise_right_this_once",
                "speak_self_check",
                "scenario_list",
                "conversation_start",
                "conversation_get",
                "conversation_transcribe",
                "conversation_turn",
                "conversation_end",
                "conversation_add_word",
                "photo_vocab",
                "photo_save",
                "media_import",
                "media_transcribe",
                "media_list",
                "media_get",
                "media_translate",
                "media_translate_all",
                "media_save_sentence",
                "media_play",
                "update_check",
                "dialogue_say"
            ]
        );
        assert_eq!(
            (MIC_LEVEL_EVENT, MIC_LIMIT_EVENT, MODEL_PROGRESS_EVENT),
            ("mic://level", "mic://limit", "model://progress")
        );
        let played = TtsPlayed {
            source: VoiceSource::Os,
            cached: false,
            notice: None,
            ai_error: None,
        };
        assert_eq!(
            serde_json::to_string(&played).unwrap(),
            r#"{"source":"os","cached":false,"notice":null,"ai_error":null}"#
        );
        assert_eq!(AUDIO_ENDED_EVENT, "audio://ended");
    }

    #[test]
    fn sign_in_steps_serialise_with_their_state_names_and_messages() {
        let json = |step: SignInStep| serde_json::to_string(&step).unwrap();
        assert_eq!(
            json(SignInStep::waiting()),
            r#"{"state":"waiting","message":null}"#
        );
        assert_eq!(
            json(SignInStep::signed_in()),
            r#"{"state":"signed_in","message":null}"#
        );
        assert_eq!(
            json(SignInStep::unreachable()),
            r#"{"state":"unreachable","message":"publik is not reachable. Check your connection."}"#
        );
        assert_eq!(
            json(SignInStep::failed(Some(sign_in_answered(500)))),
            r#"{"state":"failed","message":"publik answered 500. Try again later."}"#
        );
        assert_eq!(SIGN_IN_NO_TOKEN, "This build has no publik API app token.");
        assert!(SignInStep::signed_in().is_signed_in());
        assert!(!SignInStep::waiting().is_signed_in());
        let launch = Launch {
            onboarded: false,
            active_course: None,
            notice: None,
            sign_in: true,
        };
        assert_eq!(
            serde_json::to_string(&launch).unwrap(),
            r#"{"onboarded":false,"active_course":null,"notice":null,"sign_in":true}"#
        );
    }
}

// Module 11: conversation role-play.

/// The event a streamed turn emits with the reply as far as it has been read, a
/// [`ConversationDelta`]; provisional until the turn returns (module 11).
pub const CONVERSATION_DELTA_EVENT: &str = "conversation://delta";

/// The event a turn emits, with a [`ConversationWithdrawn`], when its streamed text must go: the
/// answer could not be used (module 11).
pub const CONVERSATION_WITHDRAWN_EVENT: &str = "conversation://withdrawn";

/// What `conversation://delta` carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationDelta {
    pub conversation_id: String,
    pub text: String,
}

/// What `conversation://withdrawn` carries.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConversationWithdrawn {
    pub conversation_id: String,
}

/// A conversation begun and not ended, offered as **Continue: {scenario}, turn {n}**.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unfinished {
    pub conversation_id: String,
    /// The turn the learner is on.
    pub turn: u32,
    pub cap: u32,
    /// "Continue: {scenario}, turn {n}".
    pub label: String,
}

/// A scenario of `scenario_list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioInfo {
    pub id: String,
    pub title_en: String,
    pub cefr: Cefr,
    pub partner_role_en: String,
    pub learner_role_en: String,
    pub setting_en: String,
    pub goals: Vec<crate::content::Goal>,
    pub turn_cap: u32,
    pub unfinished: Option<Unfinished>,
}

/// Result of `scenario_list`: the scenarios of the language, and whether a conversation can be
/// started now. When it cannot, `message` says why ("Conversations need a connection or a local
/// model.") or, with AI not set up, `needs_setup` is true and the interface opens the short AI
/// panel first.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScenarioList {
    pub scenarios: Vec<ScenarioInfo>,
    pub ready: bool,
    pub needs_setup: bool,
    pub message: Option<String>,
}

/// Result of `conversation_transcribe`: what the learner said, as text for the input.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transcribed {
    pub text: String,
    pub transcriber: Transcriber,
    pub cached: bool,
    pub notice: Option<String>,
}

/// Result of `conversation_add_word`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AddedWord {
    pub item_id: String,
    /// False when the sentence was already one of the learner's items.
    pub added: bool,
}

// Module 12: photo vocabulary and your media.

/// The event a media job emits after each chunk or translation, with a [`MediaProgress`].
pub const MEDIA_PROGRESS_EVENT: &str = "media://progress";

/// What `media://progress` carries, and what the end of a transcription returns.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaProgress {
    pub media_id: String,
    /// `transcribe` or `translate`.
    pub kind: String,
    pub done: u32,
    pub total: u32,
    /// After the first paid call: "about $0.0033 a call (measured)".
    pub cost_line: Option<String>,
}

/// Result of `photo_vocab`: the words found, ticked when the model was at least half sure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoResult {
    pub words: Vec<crate::ai::PhotoWord>,
    pub cached: bool,
    pub charge_micros: Option<i64>,
    /// The size of the picture sent, after turning it upright and shrinking it.
    pub width: u32,
    pub height: u32,
}

/// A word the learner chose to keep, as `photo_save` takes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PhotoWordIn {
    pub en: String,
    pub target: String,
    #[serde(default)]
    pub article: String,
    #[serde(default)]
    pub gender: String,
    #[serde(default)]
    pub plural: String,
}

/// Result of `photo_save`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PhotoSaved {
    /// Words added as new items, each with its two new cards.
    pub added: u32,
    /// Words that were already items of the learner's.
    pub already: u32,
}

/// Result of `media_import`: the file, the chunk plan and, for a metered provider with more than
/// ten calls, the confirmation to show before transcribing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaPlan {
    pub media_id: String,
    pub title: String,
    pub duration_ms: u64,
    pub minutes: u64,
    pub chunks_total: u32,
    pub chunks_done: u32,
    /// The calls transcribing the rest takes.
    pub calls: u32,
    /// With a metered provider and more than ten calls: confirm first.
    pub needs_confirmation: bool,
    /// The confirmation's text ("This file is 23 minutes long. ...").
    pub message: Option<String>,
    /// Offer **Use the local model**.
    pub can_use_local: bool,
    /// The file was imported before: its transcript is kept.
    pub existing: bool,
}

/// A file in `media_list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MediaSummary {
    pub media_id: String,
    pub title: String,
    pub duration_ms: u64,
    pub chunks_total: u32,
    pub chunks_done: u32,
    pub sentences: u32,
}

/// A sentence of a transcript.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranscriptSentence {
    pub n: u32,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub translation: Option<String>,
    /// Saved as an item of the learner's own.
    pub saved: bool,
}

/// Result of `media_get`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Transcript {
    pub media_id: String,
    pub lang: String,
    pub title: String,
    pub duration_ms: u64,
    pub chunks_total: u32,
    pub chunks_done: u32,
    /// "approximate timing" when the sentence times were interpolated.
    pub timing_label: Option<String>,
    pub sentences: Vec<TranscriptSentence>,
    pub untranslated: u32,
    /// **Translate all**'s confirmation ("This makes 42 calls to publik-fast, about $0.0037."),
    /// when more than ten sentences are untranslated and the provider is metered.
    pub translate_all_message: Option<String>,
}

/// Result of `media_translate_all`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TranslateAllResult {
    pub translated: u32,
}
