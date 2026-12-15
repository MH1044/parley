//! Your media in the app service (docs/modules/12-photo-vocabulary-and-your-media.md):
//! `media_import`, `media_transcribe`, `media_list`, `media_get`, `media_translate`,
//! `media_translate_all`, `media_save_sentence` and `media_play`.
//!
//! The learner's file is never copied or sent whole: it is decoded where it is, planned into
//! chunks of at most 110 s, and each chunk goes alone, in the request the learner confirmed
//! (I13), to the chosen provider or to local Whisper. Only the row, the transcript and where the
//! file was found are stored; the path never leaves this computer (it is not in a backup).
//!
//! A transcription is made chunk by chunk so no lock is held during a call: `media_transcribe_begin`
//! checks the file, the provider and the confirmation; the job opens the file and `run_chunk` makes
//! one request or one local transcription; `media_chunk_complete` writes the chunk's sentences and
//! its count together. The first failure stops the job, keeping every finished chunk, and a call
//! to `media_transcribe` again is **Continue**. Translations work the same way, a sentence at a
//! time.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::audio::cannot_play;
use super::lesson::{AiAccess, open_cache};
use super::photo::{client_for, personal_item_id};
use super::speak::Chosen;
use super::{AI_CACHE_FILE, Parley, cannot_read, not_started, open_store, session_id};
use crate::ai::{
    AiClient, AiError, BATCH_CALLS, CONFIRM_FIRST, ChunkSentences, MAX_MEDIA_MS, MEDIA_OFFLINE,
    ProviderKind, TRANSLATE_OFFLINE, Translated, chunk_for_store, lemma_keys,
    local_chunk_sentences, measured_call_line, media_minutes, transcribe_chunk,
    transcribe_confirmation, translate_all_confirmation, translate_charged,
};
use crate::api::{
    AddedWord, MediaPlan, MediaProgress, MediaSummary, Transcript, TranscriptSentence,
    TranslateAllResult,
};
use crate::audio::{LocalTranscriber, MediaError, MediaFile, MediaOpener};
use crate::content::Lang;
use crate::error::{AppError, ErrorCode};
use crate::speech::model_file;
use crate::store::{MediaRow, NewItem};

/// How much of the file **Play from here** plays at most, from the sentence on.
const PLAY_MAX_MS: u64 = 120_000;

/// "approximate timing"
pub const APPROXIMATE_TIMING: &str = "approximate timing";

fn media_error(e: MediaError) -> AppError {
    let code = match e {
        MediaError::Unreadable => ErrorCode::UnsupportedMedia,
        MediaError::TooLong => ErrorCode::FileTooLarge,
        MediaError::Missing => ErrorCode::NotFound,
    };
    AppError::new(code, e.message())
}

fn no_such_media() -> AppError {
    AppError::new(ErrorCode::NotFound, "This file is no longer in your media.")
}

fn no_such_sentence() -> AppError {
    AppError::new(ErrorCode::NotFound, "This sentence is no longer available.")
}

fn file_moved_to_transcribe() -> AppError {
    AppError::new(
        ErrorCode::NotFound,
        "The original file has moved. Import it again to transcribe it.",
    )
}

fn file_changed() -> AppError {
    AppError::new(
        ErrorCode::InvalidInput,
        "This is not the file that was imported. Import it again.",
    )
}

fn local_failed() -> AppError {
    AppError::new(
        ErrorCode::ProviderError,
        "The local speech model could not be used. Download it again in Settings > Speaking.",
    )
}

/// The error of a failed P10 call: offline asks for a connection or the local model; the rest
/// keep their messages and actions (a 402 stops the job with its message and its one link).
fn transcribe_error(e: AiError) -> AppError {
    match e {
        AiError::Offline => AppError::new(ErrorCode::Offline, MEDIA_OFFLINE),
        other => other.into(),
    }
}

/// The error of a failed P11 call.
fn translate_error(e: AiError) -> AppError {
    match e {
        AiError::Offline => AppError::new(ErrorCode::Offline, TRANSLATE_OFFLINE),
        other => other.into(),
    }
}

enum MediaWork {
    Provider {
        client: Arc<dyn AiClient>,
        model: String,
    },
    Local {
        whisper: Arc<dyn LocalTranscriber>,
        model: PathBuf,
    },
}

/// A transcription to make with no lock held: the file, who transcribes it, and where it
/// resumes.
pub struct MediaJob {
    media_id: String,
    lang: Lang,
    path: PathBuf,
    sha256: String,
    total: u32,
    next: u32,
    work: MediaWork,
    opener: Arc<dyn MediaOpener>,
    cache_path: PathBuf,
    now_ms: i64,
}

struct ChunkDone {
    sentences: ChunkSentences,
    provider: &'static str,
}

/// What one chunk gave and what it was charged.
pub struct ChunkOutcome {
    result: Result<ChunkDone, AppError>,
    charge: Option<i64>,
}

impl MediaJob {
    pub fn media_id(&self) -> &str {
        &self.media_id
    }

    /// The first chunk still to do.
    pub fn next_chunk(&self) -> u32 {
        self.next
    }

    pub fn total(&self) -> u32 {
        self.total
    }

    /// Opens the file (decoding it) and checks it is the one that was imported.
    pub fn open(&self) -> Result<Box<dyn MediaFile>, AppError> {
        let file = self.opener.open(&self.path).map_err(|e| match e {
            MediaError::Missing => file_moved_to_transcribe(),
            other => media_error(other),
        })?;
        if file.sha256() != self.sha256 || file.chunk_count() < self.total {
            return Err(file_changed());
        }
        Ok(file)
    }

    /// The one request (never retried, I4) or the one local transcription of chunk `i`; a chunk
    /// whose answer is cached makes none (I5).
    pub fn run_chunk(&self, file: &dyn MediaFile, i: u32) -> ChunkOutcome {
        let wav = file.chunk_wav(i);
        match &self.work {
            MediaWork::Provider { client, model } => {
                let cache = open_cache(&self.cache_path, self.now_ms);
                let (reply, charge) = transcribe_chunk(&**client, &cache, model, self.lang, &wav);
                let result = reply.map_err(transcribe_error).and_then(|reply| {
                    chunk_for_store(file, i, &reply.body)
                        .map(|sentences| ChunkDone {
                            sentences,
                            provider: client.kind().as_str(),
                        })
                        .ok_or_else(|| AiError::Invalid.into())
                });
                ChunkOutcome { result, charge }
            }
            MediaWork::Local { whisper, model } => {
                let (start, end) = file.chunk_span_ms(i);
                let result = whisper
                    .transcribe(model, &wav, self.lang)
                    .map_err(|_| local_failed())
                    .map(|text| ChunkDone {
                        sentences: local_chunk_sentences(&text, start as i64, (end - start) as i64),
                        provider: ProviderKind::Local.as_str(),
                    });
                ChunkOutcome {
                    result,
                    charge: None,
                }
            }
        }
    }
}

/// A P11 call to make with no lock held.
pub struct TranslateJob {
    client: Arc<dyn AiClient>,
    cache_path: PathBuf,
    now_ms: i64,
    lang: Lang,
    media_id: String,
    n: u32,
    sentence: String,
    previous: String,
}

/// What a translation call gave and what it was charged.
pub struct TranslateOutcome {
    result: Result<Translated, AiError>,
}

impl TranslateJob {
    pub fn media_id(&self) -> &str {
        &self.media_id
    }

    pub fn n(&self) -> u32 {
        self.n
    }

    /// The one request (never retried, I4).
    pub fn run(&self) -> TranslateOutcome {
        let cache = open_cache(&self.cache_path, self.now_ms);
        let (result, _charge) = translate_charged(
            &*self.client,
            &cache,
            self.lang,
            &self.sentence,
            &self.previous,
        );
        TranslateOutcome { result }
    }
}

/// What `media_translate`'s first step gives: the stored translation (no request, I5), or the
/// call to make.
pub enum TranslateBegin {
    Done(String),
    Pending(Box<TranslateJob>),
}

/// What `media_save_sentence`'s first step gives: the saved item, or the translation to make
/// first (the item's English).
pub enum SaveBegin {
    Done(AddedWord),
    Translate(Box<TranslateJob>),
}

/// The file's title: its name without the extension.
fn title_of(path: &Path) -> String {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().trim().to_string())
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "Untitled".to_string())
}

impl Parley {
    /// The computer's media opener (decoding and playing from a file).
    pub fn set_media_opener(&mut self, opener: Arc<dyn MediaOpener>) {
        self.media_opener = opener;
    }

    /// The opener, to open a file with no lock held.
    pub fn media_opener(&self) -> Arc<dyn MediaOpener> {
        self.media_opener.clone()
    }

    /// The provider that charges for chat calls, when one is chosen (publik API or the learner's
    /// own key).
    fn chat_kind(&self) -> Option<ProviderKind> {
        match self.settings.ai.provider.as_str() {
            "publik" => Some(ProviderKind::Publik),
            "own_key" => Some(ProviderKind::OwnKey),
            _ => None,
        }
    }

    /// The provider that would charge for transcription: the chosen provider, unless the
    /// learner chose the local model for speech.
    fn transcribe_kind(&self) -> Option<ProviderKind> {
        if self.settings.speaking.transcriber == "local" {
            return None;
        }
        self.chat_kind()
    }

    /// `media_import` in one call: opens the file and plans it.
    pub fn media_import(&mut self, lang: &str, path: &Path) -> Result<MediaPlan, AppError> {
        let opened = self.media_opener.open(path);
        self.media_import_opened(lang, path, opened)
    }

    /// The second step of `media_import`, with the file opened where no lock was held. A file
    /// of more than three hours, or one with no audio Parley reads, is refused; a file imported
    /// before (the same bytes) keeps its transcript and takes the new path; any other becomes a
    /// row with its chunk plan. A metered provider with more than ten chunks to do makes the
    /// plan carry the confirmation.
    pub fn media_import_opened(
        &mut self,
        lang: &str,
        path: &Path,
        opened: Result<Box<dyn MediaFile>, MediaError>,
    ) -> Result<MediaPlan, AppError> {
        let lang = self.parse_lang(lang)?;
        let file = opened.map_err(|e| match e {
            MediaError::Missing => cannot_read(),
            other => media_error(other),
        })?;
        if file.duration_ms() > MAX_MEDIA_MS {
            return Err(media_error(MediaError::TooLong));
        }
        let now = self.env.clock.now_ms();
        let title = title_of(path);
        let new_id = session_id("media", &mut *self.env.rng);
        let path_text = path.to_string_lossy().to_string();
        let store = open_store(&mut self.store)?;
        let (row, existing) = match store.media_by_sha(lang, file.sha256())? {
            Some(mut row) => {
                store.media_set_path(&row.id, Some(&path_text))?;
                row.path = Some(path_text);
                (row, true)
            }
            None => {
                let row = MediaRow {
                    id: new_id,
                    lang,
                    title,
                    file_sha256: file.sha256().to_string(),
                    path: Some(path_text),
                    duration_ms: file.duration_ms() as i64,
                    chunks_total: file.chunk_count(),
                    chunks_done: 0,
                    provider: None,
                    approximate: false,
                    imported_at: now,
                };
                store.media_insert(&row)?;
                (row, false)
            }
        };
        let calls = row.chunks_total.saturating_sub(row.chunks_done);
        let kind = self.transcribe_kind();
        let needs_confirmation = kind.is_some() && calls > BATCH_CALLS;
        let message = kind
            .filter(|_| needs_confirmation)
            .map(|kind| transcribe_confirmation(row.duration_ms as u64, calls, kind));
        let can_use_local = self.speaking.whisper.is_some();
        Ok(MediaPlan {
            media_id: row.id,
            title: row.title,
            duration_ms: row.duration_ms as u64,
            minutes: media_minutes(row.duration_ms as u64),
            chunks_total: row.chunks_total,
            chunks_done: row.chunks_done,
            calls,
            needs_confirmation,
            message,
            can_use_local,
            existing,
        })
    }

    /// The first step of `media_transcribe`: the file, the transcriber and the confirmation are
    /// checked. More than ten chunks to do with a metered provider and no `confirmed` is
    /// "Confirm the transcription first."; the local model is never asked to confirm. A job
    /// resumes at the first chunk not done.
    pub fn media_transcribe_begin(
        &mut self,
        media_id: &str,
        confirmed: bool,
        local: bool,
        ai: Option<AiAccess>,
    ) -> Result<MediaJob, AppError> {
        let row = open_store(&mut self.store)?
            .media(media_id)?
            .ok_or_else(no_such_media)?;
        let path = row.path.clone().ok_or_else(file_moved_to_transcribe)?;
        let remaining = row.chunks_total.saturating_sub(row.chunks_done);
        let chosen = self.transcriber(local, ai)?;
        let work = match chosen {
            Chosen::Provider { client, model } => {
                if remaining > BATCH_CALLS && !confirmed {
                    return Err(AppError::new(ErrorCode::InvalidInput, CONFIRM_FIRST));
                }
                MediaWork::Provider { client, model }
            }
            Chosen::Local => {
                let whisper = self.speaking.whisper.clone().ok_or_else(local_failed)?;
                MediaWork::Local {
                    whisper,
                    model: self
                        .config
                        .data_dir
                        .join(model_file(&self.settings.speaking.whisper_model)),
                }
            }
        };
        Ok(MediaJob {
            media_id: row.id,
            lang: row.lang,
            path: PathBuf::from(path),
            sha256: row.file_sha256,
            total: row.chunks_total,
            next: row.chunks_done,
            work,
            opener: self.media_opener.clone(),
            cache_path: self.config.data_dir.join(AI_CACHE_FILE),
            now_ms: self.env.clock.now_ms(),
        })
    }

    /// The last step of a chunk: its charge is counted (also when it failed), then its sentences
    /// and the count are written together. A failed chunk is the error to show; the chunks
    /// before it stay done.
    pub fn media_chunk_complete(
        &mut self,
        job: &MediaJob,
        chunk: u32,
        outcome: ChunkOutcome,
    ) -> Result<MediaProgress, AppError> {
        if let Some(charge) = outcome.charge {
            self.media_charges
                .entry(job.media_id.clone())
                .or_default()
                .push(charge);
        }
        let done = outcome.result?;
        open_store(&mut self.store)?.media_add_chunk(
            &job.media_id,
            chunk,
            done.provider,
            done.sentences.approximate,
            &done.sentences.sentences,
        )?;
        Ok(MediaProgress {
            media_id: job.media_id.clone(),
            kind: "transcribe".into(),
            done: chunk + 1,
            total: job.total,
            cost_line: self
                .media_charges
                .get(&job.media_id)
                .and_then(|charges| measured_call_line(charges)),
        })
    }

    /// `media_transcribe` in one call: the chunks one after another, `on_progress` after each.
    /// Returns the last progress.
    pub fn media_transcribe_with(
        &mut self,
        media_id: &str,
        confirmed: bool,
        local: bool,
        ai: Option<AiAccess>,
        on_progress: &mut dyn FnMut(&MediaProgress),
    ) -> Result<MediaProgress, AppError> {
        let job = self.media_transcribe_begin(media_id, confirmed, local, ai)?;
        let mut last = MediaProgress {
            media_id: media_id.to_string(),
            kind: "transcribe".into(),
            done: job.next,
            total: job.total,
            cost_line: None,
        };
        if job.next >= job.total {
            return Ok(last);
        }
        let file = job.open()?;
        for chunk in job.next..job.total {
            let outcome = job.run_chunk(&*file, chunk);
            last = self.media_chunk_complete(&job, chunk, outcome)?;
            on_progress(&last);
        }
        Ok(last)
    }

    /// The files of a language, newest first.
    pub fn media_list(&mut self, lang: &str) -> Result<Vec<MediaSummary>, AppError> {
        let lang = self.parse_lang(lang)?;
        let store = open_store(&mut self.store)?;
        let mut out = Vec::new();
        for row in store.media_list(lang)? {
            let sentences = store.media_sentences(&row.id)?.len() as u32;
            out.push(MediaSummary {
                media_id: row.id,
                title: row.title,
                duration_ms: row.duration_ms as u64,
                chunks_total: row.chunks_total,
                chunks_done: row.chunks_done,
                sentences,
            });
        }
        Ok(out)
    }

    /// A file's transcript with each sentence's translation and whether it is saved.
    pub fn media_get(&mut self, media_id: &str) -> Result<Transcript, AppError> {
        let kind = self.chat_kind();
        let store = open_store(&mut self.store)?;
        let row = store.media(media_id)?.ok_or_else(no_such_media)?;
        let sentences: Vec<TranscriptSentence> = store
            .media_sentences(media_id)?
            .into_iter()
            .map(|s| TranscriptSentence {
                n: s.n,
                start_ms: s.start_ms.max(0) as u64,
                end_ms: s.end_ms.max(0) as u64,
                text: s.text,
                translation: s.translation,
                saved: s.item_id.is_some(),
            })
            .collect();
        let untranslated = sentences.iter().filter(|s| s.translation.is_none()).count() as u32;
        let translate_all_message = kind
            .filter(|_| untranslated > BATCH_CALLS)
            .map(|kind| translate_all_confirmation(untranslated, kind));
        Ok(Transcript {
            media_id: row.id,
            lang: row.lang.as_str().to_string(),
            title: row.title,
            duration_ms: row.duration_ms as u64,
            chunks_total: row.chunks_total,
            chunks_done: row.chunks_done,
            timing_label: row.approximate.then(|| APPROXIMATE_TIMING.to_string()),
            sentences,
            untranslated,
            translate_all_message,
        })
    }

    /// The first step of `media_translate` (P11): a stored translation is returned at once, with
    /// no request; otherwise the call to make, with the sentence before as context.
    pub fn media_translate_begin(
        &mut self,
        media_id: &str,
        n: u32,
        ai: Option<AiAccess>,
    ) -> Result<TranslateBegin, AppError> {
        let store = open_store(&mut self.store)?;
        let row = store.media(media_id)?.ok_or_else(no_such_media)?;
        let sentence = store
            .media_sentence(media_id, n)?
            .ok_or_else(no_such_sentence)?;
        if let Some(done) = sentence.translation {
            return Ok(TranslateBegin::Done(done));
        }
        let previous = match n.checked_sub(1) {
            Some(before) => store
                .media_sentence(media_id, before)?
                .map(|s| s.text)
                .unwrap_or_default(),
            None => String::new(),
        };
        let client = client_for(ai, TRANSLATE_OFFLINE)?;
        Ok(TranslateBegin::Pending(Box::new(TranslateJob {
            client,
            cache_path: self.config.data_dir.join(AI_CACHE_FILE),
            now_ms: self.env.clock.now_ms(),
            lang: row.lang,
            media_id: media_id.to_string(),
            n,
            sentence: sentence.text,
            previous,
        })))
    }

    /// The last step of `media_translate`: a translation that passed T1 to T3 is stored with the
    /// sentence; any other is the error to show and nothing is stored.
    pub fn media_translate_complete(
        &mut self,
        job: &TranslateJob,
        outcome: TranslateOutcome,
    ) -> Result<String, AppError> {
        let translated = outcome.result.map_err(translate_error)?;
        open_store(&mut self.store)?.media_set_translation(&job.media_id, job.n, &translated.en)?;
        Ok(translated.en)
    }

    /// `media_translate` in one call.
    pub fn media_translate(
        &mut self,
        media_id: &str,
        n: u32,
        ai: Option<AiAccess>,
    ) -> Result<String, AppError> {
        match self.media_translate_begin(media_id, n, ai)? {
            TranslateBegin::Done(text) => Ok(text),
            TranslateBegin::Pending(job) => {
                let outcome = job.run();
                self.media_translate_complete(&job, outcome)
            }
        }
    }

    /// The sentences **Translate all** would translate, after its confirmation: more than ten
    /// with a metered provider and no `confirmed` is the confirmation's text as an
    /// `invalid_input` error ("This makes 42 calls to publik-fast, about $0.0037.").
    pub fn media_translate_all_plan(
        &mut self,
        media_id: &str,
        confirmed: bool,
    ) -> Result<Vec<u32>, AppError> {
        let kind = self.chat_kind();
        let store = open_store(&mut self.store)?;
        store.media(media_id)?.ok_or_else(no_such_media)?;
        let todo: Vec<u32> = store
            .media_sentences(media_id)?
            .into_iter()
            .filter(|s| s.translation.is_none())
            .map(|s| s.n)
            .collect();
        if let Some(kind) = kind
            && todo.len() as u32 > BATCH_CALLS
            && !confirmed
        {
            return Err(AppError::new(
                ErrorCode::InvalidInput,
                translate_all_confirmation(todo.len() as u32, kind),
            ));
        }
        Ok(todo)
    }

    /// `media_translate_all` in one call: each untranslated sentence in turn, stopping at the
    /// first failure (what was translated stays).
    pub fn media_translate_all(
        &mut self,
        media_id: &str,
        confirmed: bool,
        ai: Option<AiAccess>,
        on_progress: &mut dyn FnMut(&MediaProgress),
    ) -> Result<TranslateAllResult, AppError> {
        let todo = self.media_translate_all_plan(media_id, confirmed)?;
        let total = todo.len() as u32;
        let mut translated = 0;
        for n in todo {
            self.media_translate(media_id, n, ai.clone())?;
            translated += 1;
            on_progress(&MediaProgress {
                media_id: media_id.to_string(),
                kind: "translate".into(),
                done: translated,
                total,
                cost_line: None,
            });
        }
        Ok(TranslateAllResult { translated })
    }

    /// The first step of `media_save_sentence`: a sentence with its translation is saved at
    /// once; one without it asks for its translation first (the item's English).
    pub fn media_save_sentence_begin(
        &mut self,
        media_id: &str,
        n: u32,
        ai: Option<AiAccess>,
    ) -> Result<SaveBegin, AppError> {
        match self.media_translate_begin(media_id, n, ai)? {
            TranslateBegin::Done(_) => self
                .media_save_sentence_stored(media_id, n)
                .map(SaveBegin::Done),
            TranslateBegin::Pending(job) => Ok(SaveBegin::Translate(job)),
        }
    }

    /// Saves a sentence whose translation is stored as a phrase item of `<lang>.personal.media`
    /// with its two new cards. The same sentence is never added twice.
    pub fn media_save_sentence_stored(
        &mut self,
        media_id: &str,
        n: u32,
    ) -> Result<AddedWord, AppError> {
        let now = self.env.clock.now_ms();
        let store = open_store(&mut self.store)?;
        let row = store.media(media_id)?.ok_or_else(no_such_media)?;
        let sentence = store
            .media_sentence(media_id, n)?
            .ok_or_else(no_such_sentence)?;
        let course = self
            .content
            .get(&row.lang)
            .cloned()
            .ok_or_else(not_started)?;
        let en = sentence.translation.clone().unwrap_or_default();
        let id = personal_item_id(row.lang, "media", &sentence.text);
        let store = open_store(&mut self.store)?;
        let added = !store.personal_item_ids(row.lang, "media")?.contains(&id);
        if added {
            store.add_personal_items(
                row.lang,
                "media",
                &[NewItem {
                    id: id.clone(),
                    kind: "phrase".into(),
                    target: sentence.text.clone(),
                    en: vec![en],
                    lemmas: lemma_keys(row.lang, &course.forms, &sentence.text),
                    cefr: "A1".into(),
                    source_ref: media_id.to_string(),
                }],
                now,
            )?;
        }
        store.media_set_sentence_item(media_id, n, &id)?;
        Ok(AddedWord { item_id: id, added })
    }

    /// `media_save_sentence` in one call.
    pub fn media_save_sentence(
        &mut self,
        media_id: &str,
        n: u32,
        ai: Option<AiAccess>,
    ) -> Result<AddedWord, AppError> {
        match self.media_save_sentence_begin(media_id, n, ai)? {
            SaveBegin::Done(added) => Ok(added),
            SaveBegin::Translate(job) => {
                let outcome = job.run();
                self.media_translate_complete(&job, outcome)?;
                self.media_save_sentence_stored(media_id, n)
            }
        }
    }

    /// **Play from here**: the original file from the sentence's start, for up to two minutes. A
    /// file that is not where it was (or was restored from a backup, which keeps no path) is
    /// "The original file has moved. Import it again to play it."
    pub fn media_play(&mut self, media_id: &str, n: u32) -> Result<(), AppError> {
        let store = open_store(&mut self.store)?;
        let row = store.media(media_id)?.ok_or_else(no_such_media)?;
        let sentence = store
            .media_sentence(media_id, n)?
            .ok_or_else(no_such_sentence)?;
        let path = row.path.ok_or_else(|| media_error(MediaError::Missing))?;
        let wav = self
            .media_opener
            .clip(
                Path::new(&path),
                sentence.start_ms.max(0) as u64,
                PLAY_MAX_MS,
            )
            .map_err(media_error)?;
        self.audio.player.play(&wav, 1.0).map_err(|_| cannot_play())
    }
}
