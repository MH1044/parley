//! P10, media transcription (docs/PUBLIK-INTEGRATION.md §6.12; docs/modules/12-photo-vocabulary-
//! and-your-media.md): the request of one chunk, the transcript that comes back turned into
//! sentences with times, the cost lines of the batch confirmation, and the loop that does a file's
//! chunks one at a time.
//!
//! A chunk is at most 110 s of 16 kHz mono WAV, sent alone; its answer is cached under the chunk's
//! SHA-256, the language and the response format, so no chunk is ever paid for twice (I5). The
//! loop stops at the first failure and keeps what was finished: each chunk's sentences and its
//! count are written together, so **Continue** resumes at the next chunk and nothing is repeated.
//! Sentence times are the segments' times plus the chunk's offset when the answer has segments
//! (`verbose_json`); without them they are interpolated by characters over the chunk and the
//! transcript is labelled "approximate timing".

use serde_json::{Value, json};
use unicode_segmentation::UnicodeSegmentation;

use super::cache::{Cache, CacheEntry, cache_key, cache_key_json, canonical_json, idempotency_key};
use super::client::{AiClient, AiError, ProviderKind, TranscribeRequest};
use super::money::format_dollars;
use super::sha256_hex;
use super::transcribe::heard_text;
use crate::audio::MediaFile;
use crate::content::Lang;
use crate::store::{NewSentence, Store};

/// The cache key's feature (version 1).
pub const MEDIA_TRANSCRIBE_FEATURE: &str = "media_transcribe";
const MEDIA_TRANSCRIBE_VERSION: u32 = 1;
/// The request's timeout per chunk.
pub const MEDIA_TIMEOUT_S: u64 = 120;
/// A file longer than this is refused.
pub const MAX_MEDIA_MS: u64 = 3 * 60 * 60 * 1000;
/// A batch of more metered calls than this waits for a confirmation (§8).
pub const BATCH_CALLS: u32 = 10;
/// The planning price of transcription, in micros per minute ($0.006), until a measurement exists.
pub const TRANSCRIBE_MICROS_PER_MINUTE: i64 = 6_000;
/// The planning price of one P11 translation ($0.000087), in micros.
pub const TRANSLATE_MICROS: i64 = 87;

/// "Confirm the transcription first."
pub const CONFIRM_FIRST: &str = "Confirm the transcription first.";
/// "Transcription needs a connection or the local model."
pub const MEDIA_OFFLINE: &str = "Transcription needs a connection or the local model.";

/// The response format asked for: `verbose_json` for `whisper-1`, which answers it with segments;
/// `json` for every other model, whose sentence times are then interpolated. The module's live
/// check of which published models return segments has not been run, so only the model known to
/// is asked for them.
pub fn media_response_format(model: &str) -> &'static str {
    if model == "whisper-1" {
        "verbose_json"
    } else {
        "json"
    }
}

/// Whole minutes, rounded to the nearest.
pub fn media_minutes(duration_ms: u64) -> u64 {
    (duration_ms + 30_000) / 60_000
}

/// The estimate of transcribing a file: $0.006 a minute, in micros (23 minutes is 138,000).
pub fn transcribe_estimate_micros(duration_ms: u64) -> i64 {
    (duration_ms / 10) as i64
}

/// The provider's name in a confirmation: "publik API" or "your provider".
fn provider_name(kind: ProviderKind) -> &'static str {
    match kind {
        ProviderKind::Publik => "publik API",
        ProviderKind::OwnKey | ProviderKind::Local => "your provider",
    }
}

/// "This file is {n} minutes long. Transcribing it with publik API makes {c} calls to
/// ai.transcribe, about {amount} (estimate)."
pub fn transcribe_confirmation(duration_ms: u64, calls: u32, kind: ProviderKind) -> String {
    let minutes = media_minutes(duration_ms);
    let unit = if minutes == 1 { "minute" } else { "minutes" };
    format!(
        "This file is {minutes} {unit} long. Transcribing it with {} makes {calls} calls to ai.transcribe, about {} (estimate).",
        provider_name(kind),
        format_dollars(transcribe_estimate_micros(duration_ms))
    )
}

/// "about {amount} a call (measured)": the mean of the charges of this file's calls so far.
pub fn measured_call_line(charges: &[i64]) -> Option<String> {
    if charges.is_empty() {
        return None;
    }
    let n = charges.len() as i128;
    let sum: i128 = charges.iter().map(|c| i128::from(*c)).sum();
    let mean = i64::try_from((2 * sum + n).div_euclid(2 * n)).unwrap_or(i64::MAX);
    Some(format!("about {} a call (measured)", format_dollars(mean)))
}

/// "This makes {n} calls to publik-fast, about {amount}." (n × $0.000087).
pub fn translate_all_confirmation(calls: u32, kind: ProviderKind) -> String {
    let target = match kind {
        ProviderKind::Publik => "publik-fast",
        ProviderKind::OwnKey | ProviderKind::Local => "your provider",
    };
    format!(
        "This makes {calls} calls to {target}, about {}.",
        format_dollars(i64::from(calls) * TRANSLATE_MICROS)
    )
}

/// The canonical key JSON of a chunk's transcript: input {"chunk_sha256", "language", "format"}.
pub fn media_key_json(
    provider: ProviderKind,
    model: &str,
    chunk_sha256: &str,
    lang: Lang,
    format: &str,
) -> String {
    cache_key_json(
        MEDIA_TRANSCRIBE_FEATURE,
        MEDIA_TRANSCRIBE_VERSION,
        provider,
        model,
        &json!({ "chunk_sha256": chunk_sha256, "language": lang.as_str(), "format": format }),
    )
}

/// §6.12: as P6's request (file `chunk.wav`, the language, temperature 0, no prompt) with the
/// response format chosen for the model, timeout 120 s, and the idempotency key at `attempt`.
pub fn media_chunk_request(
    provider: ProviderKind,
    model: &str,
    wav: &[u8],
    lang: Lang,
    attempt: u32,
) -> TranscribeRequest {
    let format = media_response_format(model);
    let key_json = media_key_json(provider, model, &sha256_hex(wav), lang, format);
    TranscribeRequest {
        model: model.to_string(),
        audio: wav.to_vec(),
        file_name: "chunk.wav".to_string(),
        mime: "audio/wav".to_string(),
        language: lang.as_str().to_string(),
        response_format: format.to_string(),
        temperature: 0.0,
        timeout_s: MEDIA_TIMEOUT_S,
        idempotency_key: Some(idempotency_key(&key_json, attempt.max(1))),
    }
}

/// A chunk's answer, as the cache keeps it or the provider gave it.
#[derive(Debug, Clone, PartialEq)]
pub struct ChunkReply {
    pub body: Value,
    pub cached: bool,
    pub charge_micros: Option<i64>,
}

/// The one request for a chunk, or its cached answer (no request, I5). A reply without a `text`
/// string is unusable: nothing is stored and one attempt is counted, so Try again is a new
/// request. Returns the result and the charge (also for an unusable reply).
pub fn transcribe_chunk(
    client: &dyn AiClient,
    cache: &Cache,
    model: &str,
    lang: Lang,
    wav: &[u8],
) -> (Result<ChunkReply, AiError>, Option<i64>) {
    let kind = client.kind();
    let format = media_response_format(model);
    let key_json = media_key_json(kind, model, &sha256_hex(wav), lang, format);
    let key = cache_key(&key_json);
    if let Some(stored) = cache.get(&key)
        && let Ok(body) = serde_json::from_str::<Value>(&stored)
    {
        return (
            Ok(ChunkReply {
                body,
                cached: true,
                charge_micros: None,
            }),
            None,
        );
    }
    let attempt = cache.attempts(&key).saturating_add(1);
    let reply = match client.transcribe(media_chunk_request(kind, model, wav, lang, attempt)) {
        Ok(reply) => reply,
        Err(AiError::Invalid) => {
            let _ = cache.add_attempt(&key);
            return (Err(AiError::Invalid), None);
        }
        Err(other) => return (Err(other), None),
    };
    if !reply.body.get("text").is_some_and(Value::is_string) {
        let _ = cache.add_attempt(&key);
        return (Err(AiError::Invalid), reply.charge_micros);
    }
    let _ = cache.put(&CacheEntry {
        key: &key,
        provider: kind,
        model,
        prompt_id: MEDIA_TRANSCRIBE_FEATURE,
        prompt_version: MEDIA_TRANSCRIBE_VERSION,
        response: &canonical_json(&reply.body),
        charge_micros: reply.charge_micros,
    });
    let charge = reply.charge_micros;
    (
        Ok(ChunkReply {
            body: reply.body,
            cached: false,
            charge_micros: charge,
        }),
        charge,
    )
}

/// The sentences of a chunk's answer, and whether their times were interpolated.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChunkSentences {
    pub sentences: Vec<NewSentence>,
    pub approximate: bool,
}

/// UAX #29 sentences of `text`, trimmed, with no empty ones.
pub fn split_sentences(text: &str) -> Vec<String> {
    text.unicode_sentences()
        .map(str::trim)
        .filter(|s| s.chars().any(char::is_alphanumeric))
        .map(str::to_string)
        .collect()
}

/// `sentences` spread over [start_ms, end_ms] in proportion to their characters.
fn spread(sentences: Vec<String>, start_ms: i64, end_ms: i64) -> Vec<NewSentence> {
    let total: i128 = sentences
        .iter()
        .map(|s| s.chars().count() as i128)
        .sum::<i128>()
        .max(1);
    let span = i128::from((end_ms - start_ms).max(0));
    let mut before: i128 = 0;
    sentences
        .into_iter()
        .map(|text| {
            let own = text.chars().count() as i128;
            let from = i128::from(start_ms) + span * before / total;
            let to = i128::from(start_ms) + span * (before + own) / total;
            before += own;
            NewSentence {
                start_ms: from as i64,
                end_ms: to as i64,
                text,
            }
        })
        .collect()
}

/// The segments of a `verbose_json` answer: (start, end, text), or none when the answer has no
/// usable segments.
fn segments_of(body: &Value) -> Option<Vec<(f64, f64, String)>> {
    let list = body.get("segments")?.as_array()?;
    if list.is_empty() {
        return None;
    }
    let mut segments = Vec::with_capacity(list.len());
    for segment in list {
        let start = segment.get("start")?.as_f64()?;
        let end = segment.get("end")?.as_f64()?;
        let text = segment.get("text")?.as_str()?;
        if !start.is_finite() || !end.is_finite() || start < 0.0 || end < start {
            return None;
        }
        segments.push((start, end, text.to_string()));
    }
    Some(segments)
}

/// The sentences of one chunk's answer. With segments: each segment's text is split into
/// sentences (UAX #29) whose times lie within the segment's, which are the segment's own plus
/// `offset_ms`. Without: the whole text is split and the sentences are spread over the chunk
/// (`offset_ms` to `offset_ms + chunk_ms`) by characters, and the result is approximate. None when
/// the answer has no `text`.
pub fn chunk_sentences(body: &Value, offset_ms: i64, chunk_ms: i64) -> Option<ChunkSentences> {
    let text = body.get("text")?.as_str()?;
    if let Some(segments) = segments_of(body) {
        let mut sentences = Vec::new();
        for (start, end, segment) in segments {
            let from = offset_ms + (start * 1000.0).round() as i64;
            let to = offset_ms + (end * 1000.0).round() as i64;
            sentences.extend(spread(split_sentences(&heard_text(&segment)), from, to));
        }
        return Some(ChunkSentences {
            sentences,
            approximate: false,
        });
    }
    Some(ChunkSentences {
        sentences: spread(
            split_sentences(&heard_text(text)),
            offset_ms,
            offset_ms + chunk_ms,
        ),
        approximate: true,
    })
}

/// The sentences of a local transcription: text only, so always approximate.
pub fn local_chunk_sentences(text: &str, offset_ms: i64, chunk_ms: i64) -> ChunkSentences {
    chunk_sentences(&json!({ "text": text }), offset_ms, chunk_ms)
        .expect("a body with text has sentences")
}

/// A chunk's sentences as the store keeps them, from its answer.
pub fn chunk_for_store(file: &dyn MediaFile, chunk: u32, body: &Value) -> Option<ChunkSentences> {
    let (start, end) = file.chunk_span_ms(chunk);
    chunk_sentences(body, start as i64, (end - start) as i64)
}

/// Transcribes the file's chunks one at a time through `client`, from the first not yet done to
/// the last, writing each chunk's sentences and its count together. Stops at the first error and
/// returns it, keeping every chunk finished before it; called again it resumes at the next chunk.
/// `on_progress(done, total)` runs after each chunk.
pub fn transcribe_media(
    client: &dyn AiClient,
    cache: &Cache,
    store: &mut Store,
    media_id: &str,
    file: &dyn MediaFile,
    model: &str,
    on_progress: &mut dyn FnMut(u32, u32),
) -> Result<(), AiError> {
    let row = store
        .media(media_id)
        .ok()
        .flatten()
        .ok_or(AiError::Invalid)?;
    let total = row.chunks_total.min(file.chunk_count());
    for chunk in row.chunks_done..total {
        let (reply, _charge) =
            transcribe_chunk(client, cache, model, row.lang, &file.chunk_wav(chunk));
        let reply = reply?;
        let sentences = chunk_for_store(file, chunk, &reply.body).ok_or(AiError::Invalid)?;
        store
            .media_add_chunk(
                media_id,
                chunk,
                client.kind().as_str(),
                sentences.approximate,
                &sentences.sentences,
            )
            .map_err(|_| AiError::Invalid)?;
        on_progress(chunk + 1, total);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_estimate_is_six_thousandths_of_a_dollar_a_minute() {
        let ms = 23 * 60_000;
        assert_eq!(transcribe_estimate_micros(ms), 138_000);
        assert_eq!(
            transcribe_confirmation(ms, 13, ProviderKind::Publik),
            "This file is 23 minutes long. Transcribing it with publik API makes 13 calls to ai.transcribe, about $0.14 (estimate)."
        );
        assert_eq!(
            translate_all_confirmation(42, ProviderKind::Publik),
            "This makes 42 calls to publik-fast, about $0.0037."
        );
        assert_eq!(
            measured_call_line(&[3000, 3100]).as_deref(),
            Some("about $0.0031 a call (measured)")
        );
        assert_eq!(measured_call_line(&[]), None);
    }

    #[test]
    fn segments_give_times_plus_the_offset_and_text_alone_is_interpolated() {
        let body = json!({
            "text": "Hola. ¿Qué tal? Bien.",
            "segments": [{"start": 1.0, "end": 4.0, "text": " Hola. ¿Qué tal? Bien."}]
        });
        let with = chunk_sentences(&body, 100_000, 110_000).unwrap();
        assert!(!with.approximate);
        let texts: Vec<&str> = with.sentences.iter().map(|s| s.text.as_str()).collect();
        assert_eq!(texts, ["Hola.", "¿Qué tal?", "Bien."]);
        assert_eq!(with.sentences[0].start_ms, 101_000);
        assert_eq!(with.sentences[2].end_ms, 104_000);
        assert!(
            with.sentences
                .windows(2)
                .all(|w| w[0].end_ms <= w[1].start_ms)
        );

        let plain = chunk_sentences(&json!({"text": "Una frase. Otra frase."}), 0, 10_000).unwrap();
        assert!(plain.approximate);
        assert_eq!(plain.sentences.len(), 2);
        assert_eq!(plain.sentences[0].start_ms, 0);
        assert_eq!(plain.sentences[1].end_ms, 10_000);
        assert!(chunk_sentences(&json!({"words": 1}), 0, 1).is_none());
    }
}
