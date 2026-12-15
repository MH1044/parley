//! Photo vocabulary in the app service (docs/modules/12-photo-vocabulary-and-your-media.md):
//! `photo_vocab` and `photo_save`.
//!
//! The photo is read from the path the learner picked and lives only in memory: it is prepared
//! (turned upright, shrunk, written again as a JPEG with no metadata) and sent in the one request
//! the learner started after consenting to AI (I12, I13), and nothing of it is written anywhere.
//! Like the other AI features the call is made in two steps so it holds no lock: `photo_vocab_begin`
//! checks the course and the provider and reads the file; the job's `run` prepares the photo and
//! makes the request on a thread with nothing locked.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use super::lesson::{AiAccess, open_cache};
use super::{AI_CACHE_FILE, Course, Parley, cannot_read, not_started, open_store};
use crate::ai::{
    AiClient, AiError, LOCAL_NO_IMAGES, PHOTO_OFFLINE, PhotoCtx, lemma_keys, local_rejects_images,
    photo_words_charged, sha256_hex,
};
use crate::api::{PhotoResult, PhotoSaved, PhotoWordIn};
use crate::content::{Cefr, Lang};
use crate::error::{AppError, ErrorCode};
use crate::grading::normalise;
use crate::image_prep::{PHOTO_LIMIT_BYTES, prepare_photo};
use crate::store::NewItem;

/// The error of a failed P9 call: a local server that refuses the image part, and offline, have
/// their own lines; the rest keep their messages and actions.
fn photo_error(e: AiError) -> AppError {
    if local_rejects_images(&e) {
        return AppError::new(ErrorCode::ProviderError, LOCAL_NO_IMAGES);
    }
    match e {
        AiError::Offline => AppError::new(ErrorCode::Offline, PHOTO_OFFLINE),
        other => other.into(),
    }
}

/// The provider's client for a photo, or why one cannot be had: no provider or no consent is
/// `needs_consent` (the interface opens the short AI panel first, I12).
pub(super) fn client_for(
    ai: Option<AiAccess>,
    offline: &'static str,
) -> Result<Arc<dyn AiClient>, AppError> {
    let needs_consent = || AppError::from(AiError::NeedsConsent);
    match ai {
        None => Err(needs_consent()),
        Some(Err(AiError::Offline | AiError::LocalDown { .. })) => {
            Err(AppError::new(ErrorCode::Offline, offline))
        }
        Some(Err(other)) => Err(other.into()),
        Some(Ok(client)) => {
            if client.status().needs_consent {
                Err(needs_consent())
            } else {
                Ok(client)
            }
        }
    }
}

/// The id of a personal item: `<lang>.personal.<source>#p:` and 12 hex digits of the target's
/// normal form.
pub(super) fn personal_item_id(lang: Lang, source: &str, target: &str) -> String {
    let hash = sha256_hex(normalise(lang, target).as_bytes());
    format!("{}.personal.{source}#p:{}", lang.as_str(), &hash[..12])
}

/// A P9 call to make with no lock held: the photo's bytes as read, and what the prompt needs.
pub struct PhotoJob {
    client: Arc<dyn AiClient>,
    cache_path: PathBuf,
    now_ms: i64,
    ctx: PhotoCtx,
    course: Arc<Course>,
    bytes: Vec<u8>,
}

impl PhotoJob {
    /// Prepares the photo and makes the one request (never retried, I4); a cache hit makes none
    /// (I5). The photo is dropped when the job is.
    pub fn run(&self) -> Result<PhotoResult, AppError> {
        let prepared = prepare_photo(&self.bytes, PHOTO_LIMIT_BYTES)?;
        let cache = open_cache(&self.cache_path, self.now_ms);
        let (found, _charge) = photo_words_charged(
            &*self.client,
            &cache,
            &self.ctx,
            &prepared,
            &self.course.forms,
        );
        let found = found.map_err(photo_error)?;
        Ok(PhotoResult {
            words: found.value,
            cached: found.cached,
            charge_micros: found.charge_micros,
            width: prepared.width,
            height: prepared.height,
        })
    }
}

impl Parley {
    pub(super) fn parse_lang(&self, lang: &str) -> Result<Lang, AppError> {
        let lang: Lang = lang.parse().map_err(|_| {
            AppError::new(
                ErrorCode::InvalidInput,
                format!("Unknown value {lang} for lang."),
            )
        })?;
        if !self.content.contains_key(&lang) {
            return Err(not_started());
        }
        Ok(lang)
    }

    /// The course level the prompts are written for: the placement's estimate, else A1.
    pub(super) fn course_cefr(&mut self, lang: Lang) -> Cefr {
        open_store(&mut self.store)
            .ok()
            .and_then(|store| store.course(lang).ok().flatten())
            .and_then(|row| row.cefr_estimate)
            .map_or(
                Cefr::A1,
                |level| {
                    if level == "A2" { Cefr::A2 } else { Cefr::A1 }
                },
            )
    }

    /// The first step of `photo_vocab`: the course and the provider are checked and the file is
    /// read. The photo is never copied or stored.
    pub fn photo_vocab_begin(
        &mut self,
        lang: &str,
        image_path: &Path,
        ai: Option<AiAccess>,
    ) -> Result<PhotoJob, AppError> {
        let lang = self.parse_lang(lang)?;
        let client = client_for(ai, PHOTO_OFFLINE)?;
        let bytes = self.env.fs.read(image_path).map_err(|_| cannot_read())?;
        let course = self.content.get(&lang).cloned().ok_or_else(not_started)?;
        let cefr = self.course_cefr(lang);
        Ok(PhotoJob {
            client,
            cache_path: self.config.data_dir.join(AI_CACHE_FILE),
            now_ms: self.env.clock.now_ms(),
            ctx: PhotoCtx {
                lang,
                cefr,
                variety: course.syllabus.variety.clone(),
            },
            course,
            bytes,
        })
    }

    /// `photo_vocab` in one call (the two steps back to back, for callers that hold the service).
    pub fn photo_vocab(
        &mut self,
        lang: &str,
        image_path: &Path,
        ai: Option<AiAccess>,
    ) -> Result<PhotoResult, AppError> {
        self.photo_vocab_begin(lang, image_path, ai)?.run()
    }

    /// `photo_save`: each word becomes a vocabulary item of `<lang>.personal.photo` with its two
    /// new cards. A word already saved is left as it is.
    pub fn photo_save(
        &mut self,
        lang: &str,
        words: &[PhotoWordIn],
    ) -> Result<PhotoSaved, AppError> {
        let lang = self.parse_lang(lang)?;
        let course = self.content.get(&lang).cloned().ok_or_else(not_started)?;
        let cefr = self.course_cefr(lang);
        let now = self.env.clock.now_ms();
        let store = open_store(&mut self.store)?;
        let existing = store.personal_item_ids(lang, "photo")?;
        let mut items: Vec<NewItem> = Vec::new();
        let mut already = 0;
        for word in words {
            let target = word.target.trim();
            let en = word.en.trim();
            if target.is_empty() || en.is_empty() {
                return Err(AppError::new(
                    ErrorCode::InvalidInput,
                    "Each word needs its English and its target.",
                ));
            }
            let id = personal_item_id(lang, "photo", target);
            if existing.contains(&id) || items.iter().any(|item| item.id == id) {
                already += 1;
                continue;
            }
            items.push(NewItem {
                id,
                kind: "vocab".into(),
                target: target.to_string(),
                en: vec![en.to_string()],
                lemmas: lemma_keys(lang, &course.forms, target),
                cefr: cefr.as_str().to_string(),
                source_ref: String::new(),
            });
        }
        store.add_personal_items(lang, "photo", &items, now)?;
        Ok(PhotoSaved {
            added: items.len() as u32,
            already,
        })
    }
}
