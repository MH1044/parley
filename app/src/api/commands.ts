// Typed wrappers for every Tauri command and event.
//
// Argument and result types are defined in crates/parley-core/src/api.rs and mirrored here by hand;
// a test compares the two lists of command names, so keep COMMANDS in the same order as the Rust
// list. Arguments are passed in snake case, as the commands declare them. The UI never holds a key
// and never builds a URL of its own: it only sends intents and renders results.

import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'

/** Every command the core exposes, mirroring `parley_core::api::COMMANDS`. */
export const COMMANDS = [
  'app_start',
  'app_info',
  'file_pick',
  'data_delete_all',
  'cache_clear',
  'settings_get',
  'settings_set',
  'course_list',
  'course_start',
  'pack_status',
  'pack_download',
  'path_get',
  'skill_get',
  'placement_start',
  'placement_answer',
  'lesson_start',
  'review_start',
  'exercise_submit',
  'exercise_i_was_right',
  'lesson_finish',
  'stats_get',
  'backup_export',
  'backup_import',
  'ai_status',
  'ai_consent_accept',
  'ai_consent_decline',
  'ai_set_own_key',
  'ai_clear_own_key',
  'ai_local_probe',
  'ai_set_local',
  'ai_check_connection',
  'ai_disconnect_publik',
  'ai_reconnect_publik',
  'ai_open_link',
  // Module 07: lesson generation and course packs.
  'lesson_use_course_pack',
  'course_pack_export',
  'course_pack_import',
  'ai_lesson_checks',
  // Module 08: judging and explanations.
  'exercise_check',
  'explain_answer',
  // Module 09: listening and voices.
  'voices_list',
  'tts_play',
  'tts_stop',
  'tts_prefetch',
  'audio_status',
  'session_skip',
  // Module 10: speaking and pronunciation.
  'mic_start',
  'mic_stop',
  'recording_play',
  'speak_check',
  'whisper_models',
  'whisper_download',
  'speaking_status',
  // Module 21: Sign in with publik.
  'publik_sign_in_start',
  'publik_sign_in_check',
  // Get a plan inside the app (ADR-0018).
  'publik_get_plan',
  // Module 16: quiet without voice or AI.
  'explain_notes',
  // Module 18: placement rework.
  'placement_choose',
  // Quit part way earns the XP of the checked answers (added after testing).
  'lesson_quit',
  // The answer shown on request, the card back soon (added after testing).
  'exercise_dont_know',
  // Module 15: Practise these now.
  'practice_start',
  // I was right, just this time (added after testing).
  'exercise_right_this_once',
  // A speaking exercise checked by ear, with no AI (added after testing).
  'speak_self_check',
  // Module 11: conversation role-play.
  'scenario_list',
  'conversation_start',
  'conversation_get',
  'conversation_transcribe',
  'conversation_turn',
  'conversation_end',
  'conversation_add_word',
  'photo_vocab',
  'photo_save',
  'media_import',
  'media_transcribe',
  'media_list',
  'media_get',
  'media_translate',
  'media_translate_all',
  'media_save_sentence',
  'media_play',
  'update_check',
  // Module 23: two-voice dialogues.
  'dialogue_say',
] as const

export type Command = (typeof COMMANDS)[number]

/** The event `pack_download` reports its progress on. */
export const PACK_PROGRESS_EVENT = 'pack://progress'

/** The event every AI command that changes the status emits it on. */
export const AI_STATUS_EVENT = 'ai://status'

/** The event `tts_play` emits when the clip or the OS voice it started ends. */
export const AUDIO_ENDED_EVENT = 'audio://ended'

/** The event `mic_start` emits with the level of every 50 ms of input. */
export const MIC_LEVEL_EVENT = 'mic://level'

/** The event `mic_start` emits once when the take reaches its limit. */
export const MIC_LIMIT_EVENT = 'mic://limit'

/** The event `whisper_download` reports its progress on. */
export const MODEL_PROGRESS_EVENT = 'model://progress'

// Errors -----------------------------------------------------------------------------------------

/** What a failed command rejects with. */
export interface AppError {
  code: string
  message: string
  action: Record<string, unknown> | null
}

/** The error a command rejected with, when it has the shape of an AppError. */
export function asAppError(reason: unknown): AppError | null {
  if (typeof reason === 'object' && reason !== null && 'message' in reason) {
    const r = reason as Partial<AppError>
    return {
      code: typeof r.code === 'string' ? r.code : '',
      message: String(r.message),
      action: (r.action as Record<string, unknown> | null | undefined) ?? null,
    }
  }
  return null
}

/** The message to show for a rejected command. */
export function errorMessage(reason: unknown): string {
  return asAppError(reason)?.message ?? String(reason)
}

// Result types -----------------------------------------------------------------------------------

export interface Launch {
  onboarded: boolean
  active_course: string | null
  notice: string | null
  /**
   * The first screen is Sign in with publik (module 21): the learner has not answered it and the
   * install is not signed in. A launch without the field counts as false.
   */
  sign_in?: boolean
}

export interface AppInfo {
  version: string
  data_dir: string
  /** Units a native speaker has not reviewed yet, for the About page (module 14). */
  unreviewed?: string[]
}

/** The newer version's number, or null when there is none to offer. */
export interface UpdateStatus {
  available: string | null
}

export interface CacheCleared {
  files_removed: number
}

export interface PerLanguage {
  es: string | null
  fr: string | null
  de: string | null
}

/** settings.json (docs/ARCHITECTURE.md §4). Never holds a key. */
export interface Settings {
  schema: string
  active_course: string | null
  daily_goal_xp: number
  accent_leniency: 'lenient' | 'strict' | 'ignore'
  answer_input: 'typing' | 'word_bank'
  desired_retention: number
  new_items_per_lesson: number
  lesson_length: number
  audio: {
    voice_source: 'os' | 'natural'
    os_voice: PerLanguage
    natural_voice: PerLanguage
    slow_speed: number
    autoplay: boolean
    /** Per language, whether the path's voice note shows while there is no voice (module 16). */
    voice_note?: { es: boolean; fr: boolean; de: boolean }
    /** A tick, a low tone and chimes for answers and lesson ends (module 20); on by default. */
    answer_sounds?: boolean
  }
  speaking: {
    enabled: boolean
    transcriber: 'provider' | 'local'
    pass_threshold: number
    keep_recordings: boolean
    whisper_model: 'tiny' | 'base' | 'small'
  }
  ai: {
    provider: 'unset' | 'publik' | 'own_key' | 'local'
    fresh_lessons: boolean
    prepare_next_lesson: boolean
    stories: boolean
    share_device_name: boolean
    own_key: {
      base_url: string | null
      chat_model: string | null
      transcribe_model: string | null
      speech_model: string | null
      speech_voice: string | null
    }
    local: { base_url: string; chat_model: string | null }
  }
  /**
   * Sign in with publik (module 21): whether the first-launch screen was answered, and the switch
   * Count my use for publik. Settings without the section count as false and true.
   */
  publik?: { sign_in_offered: boolean; count_use: boolean }
  update_check: boolean
  /** Remind me each day at {time} (module 20): off by default, "19:00", only while Parley runs. */
  reminder?: { enabled: boolean; time: string }
}

export interface CourseSummary {
  lang: string
  name: string
  started: boolean
  active: boolean
  placement_done: boolean
  cefr_estimate: string | null
  skills: number
}

export type PackState = 'not_published' | 'available' | 'installed'

export interface PackStatus {
  lang: string
  state: PackState
  version: string | null
  bytes: number | null
  size: string | null
}

export interface PackProgress {
  lang: string
  bytes_done: number
  bytes_total: number
}

export type Cefr = 'A1' | 'A2'
export type SkillState = 'locked' | 'available' | 'learning' | 'practised' | 'mastered'

export interface PathSkill {
  id: string
  title: string
  can_do: string
  cefr: Cefr
  state: SkillState
  mastery: number
  tested_out: boolean
}

export interface PathUnit {
  id: string
  n: number
  title: string
  cefr: Cefr
  skills: PathSkill[]
  /** The unit's AI story node while stories are on (module 07): Fresh story (AI). */
  story?: PathStory | null
  /** One English sentence or two about the course's cast and the unit (module 19). */
  banner?: string | null
  /** The unit's written story, read with no AI (module 19). */
  written_story?: PathStory | null
  /** The unit's two-voice dialogue (module 23). */
  dialogue?: PathStory | null
}

export interface PathStory {
  skill_id: string
  available: boolean
}

/**
 * The skill Continue opens and its next lesson (module 15). A first lesson opens on the skill's
 * page; later ones start at once.
 */
export interface NextUp {
  skill_id: string
  skill_title: string
  unit_n: number
  lesson_n: number
  lessons_about: number
  first_lesson: boolean
  minutes: number
}

/** A finished unit's written story that Continue opens before the next lesson. */
export interface StoryNext {
  skill_id: string
  unit_n: number
  unit_title: string
}

export interface PathView {
  lang: string
  units: PathUnit[]
  next_skill_id: string | null
  /** What Continue starts; absent from a reply that predates module 15. */
  next?: NextUp | null
  /** A finished unit's written story not opened yet: Continue opens it first (module 19). */
  story_next?: StoryNext | null
  due: number
  streak: number
  freezes: number
  today_xp: number
  goal_xp: number
  /** This week, Monday to Sunday, for the row of dots under the streak. */
  week?: WeekDay[]
  /** The course language has a voice; without one the path shows the voice note (module 16). */
  voice?: boolean
}

/** One day of the path's week row. */
export interface WeekDay {
  local_date: string
  active: boolean
  frozen: boolean
  future: boolean
}

export interface Word {
  target: string
  en: string
}

export interface SkillDetail {
  id: string
  title: string
  can_do: string
  cefr: Cefr
  grammar_note: string | null
  unit_title: string
  state: SkillState
  mastery: number
  words: Word[]
  opened_by: string | null
  /** The skill's next lesson and about how many minutes it takes (module 15). */
  lesson_n?: number
  lessons_about?: number
  minutes?: number
}

export type Facet = 'receptive' | 'productive'
export type Origin = 'template' | 'ai' | 'course_pack'

interface ExerciseBase {
  id: string
  item_id: string
  facet: Facet
  origin: Origin
}

/** One exercise: the common fields and its type's own (schemas/lesson.schema.json). */
export type Exercise = ExerciseBase &
  (
    | { type: 'pick_meaning'; prompt_target: string; options: string[]; answer_index: number }
    | {
        type: 'translate_to_target'
        prompt_en: string
        target: string
        accepted: string[]
        tiles?: string[]
      }
    | { type: 'translate_to_en'; prompt_target: string; accepted: string[] }
    | { type: 'listen_type'; text: string; accepted: string[] }
    | { type: 'speak'; text: string; prompt_en: string }
    | { type: 'fill_gap'; sentence: string; answer: string; full_sentence: string; hint_en: string; sentence_en?: string }
    | {
        type: 'match_pairs'
        pairs: [string, string][]
        /** The order the English sides are shown in: pair indexes, never 0, 1, 2, … */
        english_order?: number[]
        /** A quick round (module 22): the seconds it lasts, with eight pairs. */
        timed_seconds?: number
      }
  )

/** A learner's answer: typed text, the index of a chosen option, or matched pair indexes. */
export type Answer = { text: string } | { choice: number } | { pairs: [number, number][] }

export type Verdict = 'correct' | 'almost' | 'typo' | 'wrong' | 'unchecked'

export interface Grade {
  verdict: Verdict
  tags: string[]
  message: string | null
  corrected: string | null
  words: string[]
  rating: number | null
  /** The AI judge's reason, on a verdict it gave (module 08). */
  explanation?: string | null
  /** The exercise's first accepted answer, under a judged wrong (module 08). */
  expected?: string | null
  /** Why an unchecked answer has no verdict: the AI judge's call failed (module 08). */
  judge_error?: AppError | null
  /** The line the result shows besides the verdict (module 20): praise, or what the answer is. */
  feedback?: Feedback | null
}

/** A result's line (module 20); the interface turns `kind` into the en.json line. */
export interface Feedback {
  kind:
    | 'came_back'
    | 'tricky'
    | 'article'
    | 'accents'
    | 'plain'
    | 'meaning'
    | 'word'
    | 'gap'
    | 'answer'
    | 'pairs'
  variant: number
  target?: string | null
  meaning?: string | null
  again_soon: boolean
}

/** The result of `explain_answer`. */
export interface Explained {
  text: string
  tip: string | null
  cached: boolean
}

export interface PlacementQuestion {
  session_id: string
  n: number
  /** How many questions the test asks: "Question {n} of {total}" (module 18). */
  total?: number
  skill_id: string
  exercise: Exercise
  /** The English of a fill-the-gap question's sentence (module 18). */
  sentence_en?: string | null
}

export interface PlacementOutcome {
  estimate: number
  label: string
  tested_out: number
  /** Questions answered right, and asked: "You got 7 of 15." (module 18) */
  right?: number
  asked?: number
  start_skill_id: string
  start_unit: number
  start_unit_title: string
}

export interface PlacementStep {
  next: PlacementQuestion | null
  result: PlacementOutcome | null
}

export interface Attribution {
  exercise_id: string
  author: string
}

export interface LessonStarted {
  session_id: string
  kind: 'lesson' | 'review' | 'story' | 'dialogue'
  skill_id: string | null
  origin: Origin
  exercises: Exercise[]
  attributions: Attribution[]
  notice: string | null
  /** Why a fresh lesson could not be written; the lesson came from the course pack (module 07). */
  ai_error?: AppError | null
  /** The story of a story session; its questions are answered as q1, q2, … (module 07). */
  story?: Story | null
  /** A written story's reading view (module 19); none for an AI or imported story. */
  reading?: Reading | null
  /** A two-voice dialogue (module 23); its choices are answered as q1 and q2. */
  dialogue?: DialogueView | null
  /** New verbs with their present forms, shown above each verb's first exercise. */
  form_cards?: FormCard[]
  /** The course language has a voice; without one there is no Play, Slow or autoplay (module 16). */
  voice?: boolean
  /** The skill a lesson practises, for the lesson's header (module 15); none for a review. */
  skill_title?: string | null
}

/** A new verb's form card: "Pouvoir – to be able to: je peux, tu peux, nous pouvons." */
export interface FormCard {
  item_id: string
  lemma: string
  meaning: string
  forms: string[]
}

/** One line a person says in a dialogue, with its English (module 23). */
export interface Spoken {
  target: string
  en: string
}

/** A dialogue line: the partner's, or the learner's turn as three options in a drawn order. */
export type DialogueLine =
  | { speaker: 'partner'; target: string; en: string }
  | { speaker: 'you'; options: Spoken[] }

/** A two-voice dialogue as `lesson_start` gives it (module 23). */
export interface DialogueView {
  title: string
  title_en: string
  setting_en: string
  partner: string
  beta: boolean
  lines: DialogueLine[]
}

/** One piece of a written story's paragraph (module 19). */
export type Span =
  | { kind: 'text'; text: string }
  | { kind: 'word'; surface: string; lemma: string | null; en: string }
  | { kind: 'name'; surface: string }
  | { kind: 'number'; surface: string; digits: string | null }

/** A written story with every word's English, each paragraph's English, and whether it is Beta. */
export interface Reading {
  paragraphs: Span[][]
  paragraphs_en: string[]
  beta: boolean
}

export interface StoryQuestion {
  question_en: string
  options: string[]
  answer_index: number
  paragraph: number
}

export interface Story {
  title: string
  title_en: string
  paragraphs: string[]
  questions: StoryQuestion[]
}

export interface CoursePackSummary {
  bytes: number
  lessons: number
  stories: number
  exercises: number
}

export interface CoursePackReport {
  lessons: number
  stories: number
  dropped: number
  message: string
}

export interface LessonChecks {
  lessons: number
  valid: number
  planned: number
  message: string | null
}

/** One line of a lesson end's word lists: "la veste: jacket". */
export interface WordLine {
  item_id: string
  target: string
  meaning: string
}

export interface LessonSummary {
  xp: number
  /** Answers graded correct. */
  correct: number
  /** Answers with a verdict (correct, typo, almost or wrong): "{correct} of {checked} correct". */
  checked: number
  /** Answers left Not checked, counted apart and never as wrong: "{unchecked} not checked". */
  unchecked: number
  /** Exercises in the run. */
  total: number
  streak: number
  freezes: number
  record_week: boolean
  message: string | null
  daily_xp: number
  goal_xp: number
  /** This session took the day across the daily goal (module 15): "Goal reached". */
  goal_reached_now?: boolean
  /** A lesson's skill before and after it (module 15); null for a review, practice or story. */
  skill?: SkillOutcome | null
  /** The lesson took the unit's last skill to practised: "Unit 4 complete: Around town". */
  unit_complete?: UnitComplete | null
  /** Words you learned: the vocabulary this lesson introduced (module 15). */
  learned?: WordLine[]
  /** Words to watch: the items answered wrong, each once. */
  to_watch?: WordLine[]
  /** About how many minutes Practise these now takes; null when nothing is to watch. */
  practice_minutes?: number | null
  /** This session earned a streak freeze (module 15). */
  freeze_earned?: boolean
  /** The XP a lesson with no wrong answer earned on top (already in xp): "+5 perfect bonus". */
  perfect_bonus?: number
  /** The quick round of this lesson, when it was played (module 22). */
  quick_round?: { matched: number; pairs: number }
}

/** A lesson's skill at its end (module 15). */
export interface SkillOutcome {
  id: string
  title: string
  /** The can-do line told to the learner: "You can now ask the way." */
  can_now: string
  state_before: SkillState
  state_after: SkillState
  mastered_now: boolean
  /** The next lesson, answered right, would master the skill: "1 more lesson to master Greetings." */
  one_more_to_master?: boolean
}

/** The unit a lesson completed, and the skill whose story it ends with (module 15). */
export interface UnitComplete {
  n: number
  title: string
  story_skill_id: string
  /** The unit has a written story to read now (module 19). */
  written_story?: boolean
}

export interface StatsDay {
  local_date: string
  xp: number
  active: boolean
  frozen: boolean
}

export interface SkillProgress {
  id: string
  title: string
  state: SkillState
  mastery: number
}

export interface Stats {
  lang: string
  empty: boolean
  streak: number
  freezes: number
  days: StatsDay[]
  week_xp: number
  record_week_xp: number
  words_known: number
  vocab_items: number
  skills: SkillProgress[]
  cefr_estimate: string | null
  recall_rate: number | null
  reviews_30: number
}

export interface ExportSummary {
  bytes: number
  courses: number
  cards: number
  reviews: number
}

export interface ImportReport {
  courses: number
  items: number
  cards: number
  reviews: number
  skipped_cards: number
}

export type AiProvider = 'unset' | 'publik' | 'own_key' | 'local'

/** What the interface knows about AI. It never holds a key. */
export interface AiStatus {
  provider: AiProvider
  needs_consent: boolean
  connected: boolean
  claim_state: string | null
  balance_micros: number | null
  balance_line: string | null
  cost_sentence: string | null
  claim_url: string | null
  add_credit_url: string | null
  top_up_url: string | null
  needs_credit: boolean
  last_charge_micros: number | null
  last_request_id: string | null
  starter_remaining_micros: number | null
  week_used_micros: number | null
  week_budget_micros: number | null
  week_resets_at: string | null
  own_key_stored: boolean
  local_model: string | null
  /**
   * The install is signed in with publik (module 21), whatever the provider. A status without the
   * field counts as false.
   */
  signed_in?: boolean
}

/** Where Sign in with publik stands (module 21). */
export type SignInState = 'waiting' | 'signed_in' | 'unreachable' | 'failed'

/**
 * The result of `publik_sign_in_start` and `publik_sign_in_check`: `waiting` when publik's sign-in
 * page, shown inside the app, was closed before the learner was signed in, `signed_in`, `unreachable` (publik did not answer) or `failed` (an error
 * answer, or a build without an app token), with the core's message for the last two.
 */
export interface SignInStep {
  state: SignInState
  message: string | null
}

/** A model a local server offers, with its size in bytes when the server says. */
export interface LocalModel {
  name: string
  bytes: number | null
}

/** The result of the connection check. */
export interface ConnectionCheck {
  ok: boolean
  charge_micros: number | null
  message: string
}

/** The learner's own OpenAI-compatible endpoint. The key goes to the keychain and never comes back. */
export interface OwnKeyInput {
  base_url: string
  key: string
  chat_model: string
  transcribe_model: string | null
  speech_model: string | null
  speech_voice: string | null
}

/** The links of publik API the core holds; the interface names one, never a URL. */
export type AiLink = 'claim' | 'top_up' | 'add_credit' | 'releases'

/** One voice of `voices_list`: an installed OS voice, or the natural voice the settings name. */
export interface Voice {
  id: string
  name: string
  source: 'os' | 'natural'
  installed: boolean
}

export type VoiceSource = 'os' | 'natural'

/** The result of `tts_play`. */
export interface TtsPlayed {
  source: VoiceSource
  /** The natural sentence came from the audio cache. */
  cached: boolean
  /** "Natural voice unavailable, using the system voice." after a fallback. */
  notice: string | null
  /** The AI error to show as a banner (a 402). */
  ai_error: AppError | null
}

/** The result of `tts_prefetch`. */
export interface Prefetched {
  prefetched: boolean
}

/** The result of `audio_status`. */
export interface AudioStatus {
  /** "Natural voices cost about $0.00054 a sentence (measured)." */
  cost_line: string
  /** Until when listening exercises are off (ms since the epoch), while they are. */
  listen_off_until: number | null
}

/** The result of `mic_stop`: the take's id and its length after trimming. */
export interface Recording {
  id: string
  duration_ms: number
}

export type WordStatus = 'ok' | 'missed' | 'substituted'

/** One expected word of a speaking check, the heard word matched with it, and its status. */
export interface WordResult {
  expected: string
  heard: string | null
  status: WordStatus
}

/** The result of `speak_check` (module 10). */
export interface SpeakResult {
  words: WordResult[]
  extra: string[]
  score: number
  pass: boolean
  /** The transcript, with whisper.cpp's [...] spans removed. */
  heard: string
  /** The grade the result sheet shows: the first scored take's when this one rated nothing. */
  grade: Grade
  rated: boolean
  transcriber: 'provider' | 'local'
  cached: boolean
  notice: string | null
}

/** One local Whisper model of `whisper_models`. */
export interface ModelInfo {
  name: string
  bytes: number
  /** "148.0 MB". */
  size: string
  downloaded: boolean
  chosen: boolean
}

/** The payload of `model://progress`. */
export interface ModelProgress {
  name: string
  bytes_done: number
  bytes_total: number
}

/** The result of `speaking_status`. */
export interface SpeakingStatus {
  /** "Speaking checks cost about $0.00054 a take (measured)." */
  cost_line: string
  /** Until when speaking exercises are off (ms since the epoch), while they are. */
  speak_off_until: number | null
  /** This build has local Whisper. */
  local_available: boolean
  /** Why local speech recognition is not offered, when the platform never offers it (Android). */
  local_notice: string | null
  /** A microphone exists. */
  microphone: boolean
}

/** The payload of `mic://level`: the level of 50 ms of input, −60 to 0 dBFS. */
export interface MicLevel {
  dbfs: number
}

// Commands, in COMMANDS order --------------------------------------------------------------------

/**
 * Calls a command. A synchronous failure becomes a rejected promise, so every wrapper can be
 * awaited the same way.
 */
function call<T>(command: Command, args?: Record<string, unknown>): Promise<T> {
  try {
    return Promise.resolve(args === undefined ? invoke<T>(command) : invoke<T>(command, args))
  } catch (reason) {
    return Promise.reject(reason)
  }
}

/** The first command of a launch: whether onboarding is done, and any notice. */
export function appStart(): Promise<Launch> {
  return call<Launch>('app_start')
}

/** The running version and the app data directory. */
export function appInfo(): Promise<AppInfo> {
  return call<AppInfo>('app_info')
}

/** The native file dialog for a backup; the chosen path, or null when cancelled. */
export function filePick(
  kind:
    | 'backup_export'
    | 'backup_import'
    | 'course_pack_export'
    | 'course_pack_import'
    | 'photo'
    | 'media',
): Promise<string | null> {
  return call<string | null>('file_pick', { kind })
}

export function dataDeleteAll(confirmText: string): Promise<null> {
  return call<null>('data_delete_all', { confirm_text: confirmText })
}

export function cacheClear(kind: 'ai' | 'audio' | 'all'): Promise<CacheCleared> {
  return call<CacheCleared>('cache_clear', { kind })
}

export function settingsGet(): Promise<Settings> {
  return call<Settings>('settings_get')
}

/** Changes settings: an object of settings keys, nested objects merged key by key. */
export function settingsSet(patch: Record<string, unknown>): Promise<Settings> {
  return call<Settings>('settings_set', { patch })
}

export function courseList(): Promise<CourseSummary[]> {
  return call<CourseSummary[]>('course_list')
}

export function courseStart(lang: string): Promise<CourseSummary> {
  return call<CourseSummary>('course_start', { lang })
}

export function packStatus(lang: string): Promise<PackStatus> {
  return call<PackStatus>('pack_status', { lang })
}

/** Downloads the course pack; progress arrives on `pack://progress` (see onPackProgress). */
export function packDownload(lang: string): Promise<PackStatus> {
  return call<PackStatus>('pack_download', { lang })
}

export function pathGet(lang: string): Promise<PathView> {
  return call<PathView>('path_get', { lang })
}

export function skillGet(skillId: string): Promise<SkillDetail> {
  return call<SkillDetail>('skill_get', { skill_id: skillId })
}

export function placementStart(lang: string): Promise<PlacementQuestion> {
  return call<PlacementQuestion>('placement_start', { lang })
}

export function placementAnswer(sessionId: string, answer: Answer): Promise<PlacementStep> {
  return call<PlacementStep>('placement_answer', { session_id: sessionId, answer })
}

/** Start at Unit {n} (`fromUnitOne` false) or Start at Unit 1, once the test has ended. */
export function placementChoose(sessionId: string, fromUnitOne: boolean): Promise<CourseSummary> {
  return call<CourseSummary>('placement_choose', { session_id: sessionId, from_unit_one: fromUnitOne })
}

export function lessonStart(
  skillId: string,
  mode: 'learn' | 'review' | 'story' | 'written_story' | 'dialogue',
): Promise<LessonStarted> {
  return call<LessonStarted>('lesson_start', { skill_id: skillId, mode })
}

export function lessonUseCoursePack(skillId: string): Promise<LessonStarted> {
  return call<LessonStarted>('lesson_use_course_pack', { skill_id: skillId })
}

export function coursePackExport(lang: string, destPath: string): Promise<CoursePackSummary> {
  return call<CoursePackSummary>('course_pack_export', { lang, dest_path: destPath })
}

export function coursePackImport(srcPath: string): Promise<CoursePackReport> {
  return call<CoursePackReport>('course_pack_import', { src_path: srcPath })
}

export function aiLessonChecks(): Promise<LessonChecks> {
  return call<LessonChecks>('ai_lesson_checks')
}

export function reviewStart(lang: string, limit: number): Promise<LessonStarted> {
  return call<LessonStarted>('review_start', { lang, limit })
}

export function exerciseSubmit(
  sessionId: string,
  exerciseId: string,
  answer: Answer,
  responseMs: number | null,
  usedHint: boolean,
): Promise<Grade> {
  return call<Grade>('exercise_submit', {
    session_id: sessionId,
    exercise_id: exerciseId,
    answer,
    response_ms: responseMs,
    used_hint: usedHint,
  })
}

/** I don't know: wrong, with the answer to show; the card comes back soon. */
export function exerciseDontKnow(
  sessionId: string,
  exerciseId: string,
  responseMs: number | null,
): Promise<Grade> {
  return call<Grade>('exercise_dont_know', {
    session_id: sessionId,
    exercise_id: exerciseId,
    response_ms: responseMs,
  })
}

/** I said it right: a speaking exercise checked by ear, offline. */
export function speakSelfCheck(sessionId: string, exerciseId: string): Promise<Grade> {
  return call<Grade>('speak_self_check', { session_id: sessionId, exercise_id: exerciseId })
}

/** I was right, Just this time: right now, not accepted from now on. */
export function exerciseRightThisOnce(sessionId: string, exerciseId: string): Promise<Grade> {
  return call<Grade>('exercise_right_this_once', { session_id: sessionId, exercise_id: exerciseId })
}

export function exerciseIWasRight(sessionId: string, exerciseId: string): Promise<Grade> {
  return call<Grade>('exercise_i_was_right', { session_id: sessionId, exercise_id: exerciseId })
}

/** Check with AI and Try again: asks the AI judge about an unchecked answer. */
export function exerciseCheck(sessionId: string, exerciseId: string): Promise<Grade> {
  return call<Grade>('exercise_check', { session_id: sessionId, exercise_id: exerciseId })
}

/** Explain: why an answer was almost right or wrong. */
export function explainAnswer(sessionId: string, exerciseId: string): Promise<Explained> {
  return call<Explained>('explain_answer', { session_id: sessionId, exercise_id: exerciseId })
}

/** A word a skill teaches and its first English meaning. */
export interface ExplainNotes {
  /** A correct answer to the exercise. */
  answer: string
  /** For a vocabulary item, the word and its first meaning. */
  word: Word | null
  /** The skill the exercise's item belongs to, and its grammar note. */
  skill_title: string
  grammar_note: string | null
}

/** Explain without AI (module 16): the answer, the word's meaning and the skill's note. */
export function explainNotes(sessionId: string, exerciseId: string): Promise<ExplainNotes> {
  return call<ExplainNotes>('explain_notes', { session_id: sessionId, exercise_id: exerciseId })
}

/** What quitting part way earned: 1 XP for each correct, almost or typo answer. */
export interface LessonPaused {
  xp: number
  correct: number
  daily_xp: number
}

/** Quit part way: the checked answers keep their XP; the lesson is not finished. */
export function lessonQuit(sessionId: string): Promise<LessonPaused> {
  return call<LessonPaused>('lesson_quit', { session_id: sessionId })
}

/** Practise these now: a short review session over the given items, offline. */
export function practiceStart(itemIds: string[]): Promise<LessonStarted> {
  return call<LessonStarted>('practice_start', { item_ids: itemIds })
}

export function lessonFinish(sessionId: string): Promise<LessonSummary> {
  return call<LessonSummary>('lesson_finish', { session_id: sessionId })
}

export function statsGet(lang: string): Promise<Stats> {
  return call<Stats>('stats_get', { lang })
}

export function backupExport(destPath: string): Promise<ExportSummary> {
  return call<ExportSummary>('backup_export', { dest_path: destPath })
}

export function backupImport(srcPath: string): Promise<ImportReport> {
  return call<ImportReport>('backup_import', { src_path: srcPath })
}

/** The AI status; `refresh` is true when Settings > AI opens (one wallet refresh on publik API). */
export function aiStatus(refresh: boolean): Promise<AiStatus> {
  return call<AiStatus>('ai_status', { refresh })
}

/** The learner said yes to publik API: provisions this computer when it must. */
export function aiConsentAccept(): Promise<AiStatus> {
  return call<AiStatus>('ai_consent_accept')
}

/** Not now: sends nothing, changes nothing. */
export function aiConsentDecline(): Promise<AiStatus> {
  return call<AiStatus>('ai_consent_decline')
}

export function aiSetOwnKey(input: OwnKeyInput): Promise<AiStatus> {
  return call<AiStatus>('ai_set_own_key', {
    base_url: input.base_url,
    key: input.key,
    chat_model: input.chat_model,
    transcribe_model: input.transcribe_model,
    speech_model: input.speech_model,
    speech_voice: input.speech_voice,
  })
}

export function aiClearOwnKey(): Promise<AiStatus> {
  return call<AiStatus>('ai_clear_own_key')
}

/** The models a local server offers, largest first. */
export function aiLocalProbe(baseUrl: string): Promise<LocalModel[]> {
  return call<LocalModel[]>('ai_local_probe', { base_url: baseUrl })
}

/** Chooses the local server and a model, or none (the largest it offers). */
export function aiSetLocal(baseUrl: string, chatModel: string | null): Promise<AiStatus> {
  return call<AiStatus>('ai_set_local', { base_url: baseUrl, chat_model: chatModel })
}

export function aiCheckConnection(): Promise<ConnectionCheck> {
  return call<ConnectionCheck>('ai_check_connection')
}

export function aiDisconnectPublik(): Promise<AiStatus> {
  return call<AiStatus>('ai_disconnect_publik')
}

export function aiReconnectPublik(): Promise<AiStatus> {
  return call<AiStatus>('ai_reconnect_publik')
}

/** One request for the newest release; offline, up to date and the setting off all answer null. */
export function updateCheck(): Promise<UpdateStatus> {
  return call<UpdateStatus>('update_check')
}

/** Opens the claim, top-up or add-credit link, or the releases page, in the browser. */
export function aiOpenLink(kind: AiLink): Promise<null> {
  return call<null>('ai_open_link', { kind })
}

/** The installed OS voices of a language, then the natural voice when natural voices are on. */
export function voicesList(lang: string): Promise<Voice[]> {
  return call<Voice[]>('voices_list', { lang })
}

/**
 * Reads a sentence aloud; resolves once it has started. `audio://ended` follows when it ends.
 * `sessionId` is null outside a lesson.
 */
export function ttsPlay(
  text: string,
  lang: string,
  slow: boolean,
  sessionId: string | null,
): Promise<TtsPlayed> {
  return call<TtsPlayed>('tts_play', { text, lang, slow, session_id: sessionId })
}

/**
 * Reads one line of a dialogue with the voice of its speaker, 0 for the partner and 1 for the
 * learner (module 23). System voices only: nothing is requested and nothing costs.
 */
export function dialogueSay(text: string, lang: string, speaker: 0 | 1): Promise<TtsPlayed> {
  return call<TtsPlayed>('dialogue_say', { text, lang, speaker })
}

export function ttsStop(): Promise<null> {
  return call<null>('tts_stop', {})
}

/** Fetches the next exercise's sentence into the audio cache when natural voices are on. */
export function ttsPrefetch(sessionId: string, exerciseId: string): Promise<Prefetched> {
  return call<Prefetched>('tts_prefetch', { session_id: sessionId, exercise_id: exerciseId })
}

export function audioStatus(): Promise<AudioStatus> {
  return call<AudioStatus>('audio_status', {})
}

/** Can't listen now (`listen`) or Can't speak now (`speak`): off for 60 minutes. */
export function sessionSkip(kind: 'listen' | 'speak'): Promise<null> {
  return call<null>('session_skip', { kind })
}

/**
 * Starts a take of at most `maxS` seconds (15 for an exercise). `mic://level` follows every 50 ms
 * and `mic://limit` once at the limit.
 */
export function micStart(maxS: 15 | 30): Promise<null> {
  return call<null>('mic_start', { max_s: maxS })
}

/** Stops the take; it is kept on this computer and sent nowhere. */
export function micStop(): Promise<Recording> {
  return call<Recording>('mic_stop', {})
}

/** Replay my take. */
export function recordingPlay(recordingId: string): Promise<null> {
  return call<null>('recording_play', { recording_id: recordingId })
}

/** Check: transcribes the take and scores it; `local` is Use the local model. */
export function speakCheck(
  sessionId: string,
  exerciseId: string,
  recordingId: string,
  local: boolean,
): Promise<SpeakResult> {
  return call<SpeakResult>('speak_check', {
    session_id: sessionId,
    exercise_id: exerciseId,
    recording_id: recordingId,
    local,
  })
}

export function whisperModels(): Promise<ModelInfo[]> {
  return call<ModelInfo[]>('whisper_models', {})
}

/** Downloads a local Whisper model; progress arrives on `model://progress` (see onModelProgress). */
export function whisperDownload(name: string): Promise<ModelInfo[]> {
  return call<ModelInfo[]>('whisper_download', { name })
}

export function speakingStatus(): Promise<SpeakingStatus> {
  return call<SpeakingStatus>('speaking_status', {})
}

/**
 * Sign in with publik: sets this computer up with publik when it has no key, reads the wallet once,
 * and shows publik's sign-in page inside the app, in a child window (the web view opens no URL
 * and the browser never opens). The answer comes when that window has closed and the wallet has
 * been read again. Chooses no AI provider.
 */
export function publikSignInStart(): Promise<SignInStep> {
  return call<SignInStep>('publik_sign_in_start')
}

/** One sign-in check: one wallet read. */
export function publikSignInCheck(): Promise<SignInStep> {
  return call<SignInStep>('publik_sign_in_check')
}

/**
 * Get a plan, pressed on a 402: shows publik's plan page inside the app and answers with the
 * status once it has closed and the wallet has been read again. `insideUrl` is the page the 402
 * named (`action.inside_url`); the core checks it is a publik page again, or reads a fresh one.
 * The browser opens the top-up link only when publik gives no inside page.
 */
export function publikGetPlan(insideUrl: string | null): Promise<AiStatus> {
  return call<AiStatus>('publik_get_plan', { inside_url: insideUrl })
}

// Events -----------------------------------------------------------------------------------------

/**
 * Listens to download progress until the returned function is called. Called only while a pack
 * download runs; where events are not available the handler is simply never called.
 */
export async function onPackProgress(
  handler: (progress: PackProgress) => void,
): Promise<() => void> {
  try {
    const unlisten = await listen<PackProgress>(PACK_PROGRESS_EVENT, (event) =>
      handler(event.payload),
    )
    return unlisten
  } catch {
    return () => {}
  }
}

/**
 * Listens for the end of a clip or of the OS voice until the returned function is called. Where
 * events are not available the handler is simply never called.
 */
export async function onAudioEnded(handler: () => void): Promise<() => void> {
  try {
    const unlisten = await listen<null>(AUDIO_ENDED_EVENT, () => handler())
    return typeof unlisten === 'function' ? unlisten : () => {}
  } catch {
    return () => {}
  }
}

/**
 * Listens to the microphone's level while a take is recorded, until the returned function is
 * called. Where events are not available the handler is simply never called.
 */
export async function onMicLevel(handler: (level: MicLevel) => void): Promise<() => void> {
  try {
    const unlisten = await listen<MicLevel>(MIC_LEVEL_EVENT, (event) => handler(event.payload))
    return typeof unlisten === 'function' ? unlisten : () => {}
  } catch {
    return () => {}
  }
}

/**
 * Listens for a take reaching its limit, until the returned function is called. Where events are
 * not available the handler is simply never called.
 */
export async function onMicLimit(handler: () => void): Promise<() => void> {
  try {
    const unlisten = await listen<unknown>(MIC_LIMIT_EVENT, () => handler())
    return typeof unlisten === 'function' ? unlisten : () => {}
  } catch {
    return () => {}
  }
}

/**
 * Listens to a model download's progress until the returned function is called. Where events are
 * not available the handler is simply never called.
 */
export async function onModelProgress(
  handler: (progress: ModelProgress) => void,
): Promise<() => void> {
  try {
    const unlisten = await listen<ModelProgress>(MODEL_PROGRESS_EVENT, (event) =>
      handler(event.payload),
    )
    return typeof unlisten === 'function' ? unlisten : () => {}
  } catch {
    return () => {}
  }
}

/**
 * Listens to AI status changes until the returned function is called. Where events are not
 * available the handler is simply never called.
 */
export async function onAiStatus(handler: (status: AiStatus) => void): Promise<() => void> {
  try {
    const unlisten = await listen<AiStatus>(AI_STATUS_EVENT, (event) => handler(event.payload))
    return typeof unlisten === 'function' ? unlisten : () => {}
  } catch {
    return () => {}
  }
}

// Module 11: conversation role-play ------------------------------------------------------------

/** The event a streamed turn emits with the reply as far as it has been read. */
export const CONVERSATION_DELTA_EVENT = 'conversation://delta'

/** The event a turn emits when its streamed text must go: the answer could not be used. */
export const CONVERSATION_WITHDRAWN_EVENT = 'conversation://withdrawn'

export interface ConversationDelta {
  conversation_id: string
  text: string
}

export interface ScenarioGoal {
  id: string
  text_en: string
}

export interface Unfinished {
  conversation_id: string
  turn: number
  cap: number
  /** "Continue: {scenario}, turn {n}". */
  label: string
}

export interface ScenarioInfo {
  id: string
  title_en: string
  cefr: Cefr
  partner_role_en: string
  learner_role_en: string
  setting_en: string
  goals: ScenarioGoal[]
  turn_cap: number
  unfinished: Unfinished | null
}

export interface ScenarioList {
  scenarios: ScenarioInfo[]
  /** A conversation can be started now. */
  ready: boolean
  /** AI is not set up: the short AI panel opens before anything else. */
  needs_setup: boolean
  /** Why not, when it is neither: "Conversations need a connection or a local model." */
  message: string | null
}

export interface Correction {
  original: string
  corrected: string
  explanation_en: string
  tags: string[]
}

export interface GoalStatus {
  id: string
  text_en: string
  done: boolean
}

export interface TurnView {
  n: number
  role: 'learner' | 'partner'
  text: string
  text_en: string | null
  correction: Correction | null
  input_mode: 'typed' | 'spoken' | null
  /** Words of a partner's turn outside the learner's words and the syllabus. */
  new_words: string[]
}

export interface ConversationState {
  id: string
  scenario_id: string
  lang: string
  title_en: string
  setting_en: string
  partner_role_en: string
  learner_role_en: string
  /** The learner's turns so far. */
  turn: number
  cap: number
  /** "Turn {n} of {cap}". */
  turn_label: string
  goals: GoalStatus[]
  turns: TurnView[]
  /** The turn limit is reached or the conversation has ended: the input is off. */
  closed: boolean
  ended: boolean
  cost_micros: number
  /** "This conversation: {amount}". */
  cost_line: string
}

export interface TurnResult {
  reply: string
  reply_en: string
  correction: Correction | null
  goals_done: string[]
  end: boolean
  new_words: string[]
  turn: number
  cap: number
  cost_micros: number
}

export interface Transcribed {
  text: string
  transcriber: 'provider' | 'local'
  cached: boolean
  notice: string | null
}

export interface SummaryMistake {
  original: string
  corrected: string
  explanation_en: string
}

export interface SummaryItem {
  id: string
  target: string
  en: string
  kind: 'vocab' | 'phrase'
}

export interface ConversationSummary {
  conversation_id: string
  /** Null for the offline summary. */
  summary_en: string | null
  mistakes: SummaryMistake[]
  items: SummaryItem[]
  goals: GoalStatus[]
  turns: number
  xp: number
  cost_micros: number
  cost_line: string
  fallback: boolean
  /** Why the AI summary could not be had. */
  error: AppError | null
}

export interface AddedWord {
  item_id: string
  added: boolean
}

export function scenarioList(lang: string): Promise<ScenarioList> {
  return call<ScenarioList>('scenario_list', { lang })
}

/** Starts a conversation; its opening is stored and no AI call is made. */
export function conversationStart(lang: string, scenarioId: string): Promise<ConversationState> {
  return call<ConversationState>('conversation_start', { lang, scenario_id: scenarioId })
}

/** Resumes a conversation. */
export function conversationGet(conversationId: string): Promise<ConversationState> {
  return call<ConversationState>('conversation_get', { conversation_id: conversationId })
}

/** What the learner said in a take, as text. */
export function conversationTranscribe(
  conversationId: string,
  recordingId: string,
  local: boolean,
): Promise<Transcribed> {
  return call<Transcribed>('conversation_transcribe', {
    conversation_id: conversationId,
    recording_id: recordingId,
    local,
  })
}

/** One turn; the reply streams on conversation://delta until this returns. */
export function conversationTurn(
  conversationId: string,
  text: string,
  spoken: boolean,
): Promise<TurnResult> {
  return call<TurnResult>('conversation_turn', { conversation_id: conversationId, text, spoken })
}

/** Ends the conversation and makes its summary; called again it is Summarise again. */
export function conversationEnd(conversationId: string): Promise<ConversationSummary> {
  return call<ConversationSummary>('conversation_end', { conversation_id: conversationId })
}

/** Add to reviews on a new word of a partner's turn. */
export function conversationAddWord(
  conversationId: string,
  turn: number,
  word: string,
): Promise<AddedWord> {
  return call<AddedWord>('conversation_add_word', {
    conversation_id: conversationId,
    turn,
    word,
  })
}

/** Listens to a streamed turn's reply until the returned function is called. */
export async function onConversationDelta(
  handler: (delta: ConversationDelta) => void,
): Promise<() => void> {
  try {
    const unlisten = await listen<ConversationDelta>(CONVERSATION_DELTA_EVENT, (event) =>
      handler(event.payload),
    )
    return typeof unlisten === 'function' ? unlisten : () => {}
  } catch {
    return () => {}
  }
}

/** Listens for a turn's streamed text being withdrawn until the returned function is called. */
export async function onConversationWithdrawn(
  handler: (conversationId: string) => void,
): Promise<() => void> {
  try {
    const unlisten = await listen<{ conversation_id: string }>(
      CONVERSATION_WITHDRAWN_EVENT,
      (event) => handler(event.payload.conversation_id),
    )
    return typeof unlisten === 'function' ? unlisten : () => {}
  } catch {
    return () => {}
  }
}

// Photo vocabulary and your media (module 12) -----------------------------------------------------

/** A word found in a photo, after V2 to V6. */
export interface PhotoWord {
  en: string
  /** The noun with its definite article: `die Tasse`. */
  target: string
  article: string
  /** `m`, `f` or `n`. */
  gender: string
  /** The plural with its article: `die Tassen`. */
  plural: string
  confidence: number
  /** At least half sure: shown ticked. */
  ticked: boolean
}

export interface PhotoResult {
  words: PhotoWord[]
  cached: boolean
  charge_micros: number | null
  width: number
  height: number
}

export interface PhotoWordIn {
  en: string
  target: string
  article: string
  gender: string
  plural: string
}

export interface PhotoSaved {
  added: number
  already: number
}

export interface MediaPlan {
  media_id: string
  title: string
  duration_ms: number
  minutes: number
  chunks_total: number
  chunks_done: number
  calls: number
  needs_confirmation: boolean
  /** "This file is 23 minutes long. Transcribing it with publik API makes 13 calls ..." */
  message: string | null
  can_use_local: boolean
  existing: boolean
}

export interface MediaSummary {
  media_id: string
  title: string
  duration_ms: number
  chunks_total: number
  chunks_done: number
  sentences: number
}

export interface TranscriptSentence {
  n: number
  start_ms: number
  end_ms: number
  text: string
  translation: string | null
  saved: boolean
}

export interface Transcript {
  media_id: string
  lang: string
  title: string
  duration_ms: number
  chunks_total: number
  chunks_done: number
  /** "approximate timing" when the sentence times were interpolated. */
  timing_label: string | null
  sentences: TranscriptSentence[]
  untranslated: number
  /** "This makes 42 calls to publik-fast, about $0.0037." above ten untranslated sentences. */
  translate_all_message: string | null
}

export interface MediaProgress {
  media_id: string
  kind: 'transcribe' | 'translate'
  done: number
  total: number
  /** "about $0.0033 a call (measured)" after the first paid call. */
  cost_line: string | null
}

export const MEDIA_PROGRESS_EVENT = 'media://progress'

/** The words in the photo at `imagePath` (a path from `filePick('photo')`). */
export function photoVocab(lang: string, imagePath: string): Promise<PhotoResult> {
  return call<PhotoResult>('photo_vocab', { lang, image_path: imagePath })
}

/** Save to my words: each becomes a vocabulary item with two new cards. */
export function photoSave(lang: string, words: PhotoWordIn[]): Promise<PhotoSaved> {
  return call<PhotoSaved>('photo_save', { lang, words })
}

/** Imports the file at `path`; a long file with a metered provider returns the confirmation. */
export function mediaImport(lang: string, path: string): Promise<MediaPlan> {
  return call<MediaPlan>('media_import', { lang, path })
}

/** Transcribes (or, called again, continues); `confirmed` answers the batch confirmation. */
export function mediaTranscribe(
  mediaId: string,
  confirmed: boolean,
  local: boolean,
): Promise<MediaProgress> {
  return call<MediaProgress>('media_transcribe', { media_id: mediaId, confirmed, local })
}

export function mediaList(lang: string): Promise<MediaSummary[]> {
  return call<MediaSummary[]>('media_list', { lang })
}

export function mediaGet(mediaId: string): Promise<Transcript> {
  return call<Transcript>('media_get', { media_id: mediaId })
}

/** A sentence in English; a stored translation makes no request. */
export function mediaTranslate(mediaId: string, n: number): Promise<string> {
  return call<string>('media_translate', { media_id: mediaId, n })
}

/** Translate all; above ten calls with a metered provider it needs `confirmed`. */
export function mediaTranslateAll(
  mediaId: string,
  confirmed: boolean,
): Promise<{ translated: number }> {
  return call<{ translated: number }>('media_translate_all', {
    media_id: mediaId,
    confirmed,
  })
}

/** Saves a sentence as an item of your own (translating it first when it has no translation). */
export function mediaSaveSentence(mediaId: string, n: number): Promise<AddedWord> {
  return call<AddedWord>('media_save_sentence', { media_id: mediaId, n })
}

/** Play from here: the original file from the sentence. */
export function mediaPlay(mediaId: string, n: number): Promise<void> {
  return call<void>('media_play', { media_id: mediaId, n })
}

/** Listens to a transcription's or translation's progress until the returned function is called. */
export async function onMediaProgress(
  handler: (progress: MediaProgress) => void,
): Promise<() => void> {
  try {
    const unlisten = await listen<MediaProgress>(MEDIA_PROGRESS_EVENT, (event) =>
      handler(event.payload),
    )
    return typeof unlisten === 'function' ? unlisten : () => {}
  } catch {
    return () => {}
  }
}
