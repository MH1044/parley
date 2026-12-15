//! Decoding the learner's own audio and video files (docs/modules/12-photo-vocabulary-and-your-
//! media.md): `symphonia` probes the container (MP3, AAC and M4A, MP4, FLAC, OGG Vorbis, WAV, MKV),
//! decodes the first audio track (video frames are never read), mixes it to mono and resamples it
//! to 16 kHz in blocks, so a file of any length never holds its audio at the source rate.
//!
//! [`FileMedia`] implements [`MediaOpener`]: `open` decodes a whole file and plans its chunks,
//! `clip` decodes only the part **Play from here** needs, seeking first where the container
//! allows it. A file longer than three hours is refused as soon as its length is known; the file
//! is only read, never modified or copied.

use std::fs::File;
use std::io::Read;
use std::path::Path;

use parley_core::audio::{MediaError, MediaFile, MediaOpener};
use sha2::{Digest, Sha256};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, SeekMode, SeekTo};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;

use crate::capture::downmix;
use crate::chunk::{MEDIA_RATE_HZ, MediaPlan, plan_media};
use crate::resample::resample_to_16k;
use crate::wav::wav_16k_mono;

/// The longest file, in milliseconds (3 hours).
const MAX_MS: u64 = 3 * 60 * 60 * 1000;
/// Source audio is resampled in blocks of this many seconds (a whole number of seconds, so every
/// block gives exactly 16,000 samples a second and the blocks join without drift).
const BLOCK_SECONDS: usize = 10;

/// The desktop's [`MediaOpener`].
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FileMedia;

/// A decoded file: 16 kHz mono samples, its SHA-256 and its chunk plan.
pub struct DecodedFile {
    samples: Vec<i16>,
    sha256: String,
    plan: MediaPlan,
}

fn ms_of(samples: usize) -> u64 {
    (samples * 1000 / MEDIA_RATE_HZ) as u64
}

impl MediaFile for DecodedFile {
    fn duration_ms(&self) -> u64 {
        ms_of(self.samples.len())
    }

    fn sha256(&self) -> &str {
        &self.sha256
    }

    fn chunk_count(&self) -> u32 {
        self.plan.chunks().len() as u32
    }

    fn chunk_span_ms(&self, i: u32) -> (u64, u64) {
        let (start, end) = self.plan.chunks()[i as usize];
        (ms_of(start), ms_of(end))
    }

    fn chunk_wav(&self, i: u32) -> Vec<u8> {
        let (start, end) = self.plan.chunks()[i as usize];
        wav_16k_mono(&self.samples[start..end])
    }
}

fn open_file(path: &Path) -> Result<File, MediaError> {
    File::open(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            MediaError::Missing
        } else {
            MediaError::Unreadable
        }
    })
}

/// The SHA-256 of the file's bytes, read in pieces.
fn file_sha256(path: &Path) -> Result<String, MediaError> {
    let mut file = open_file(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1 << 20];
    loop {
        let read = file.read(&mut buffer).map_err(|_| MediaError::Unreadable)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(hasher
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}

/// What decoding gave: the 16 kHz mono samples and the time of the first one.
struct Decoded {
    samples: Vec<i16>,
    offset_ms: u64,
}

/// Decodes the first audio track. With `window` = (start_ms, max_ms) only that part is kept: the
/// container is asked to seek near the start, and decoding stops once the end is reached.
fn decode(path: &Path, window: Option<(u64, u64)>) -> Result<Decoded, MediaError> {
    let file = open_file(path)?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .map_err(|_| MediaError::Unreadable)?
        .format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some())
        .ok_or(MediaError::Unreadable)?;
    let track_id = track.id;
    let params = track.codec_params.clone();
    let rate = params.sample_rate.unwrap_or(0) as usize;
    if rate == 0 {
        return Err(MediaError::Unreadable);
    }
    if let Some(frames) = params.n_frames
        && frames * 1000 / rate as u64 > MAX_MS
    {
        return Err(MediaError::TooLong);
    }
    let mut decoder = symphonia::default::get_codecs()
        .make(&params, &DecoderOptions::default())
        .map_err(|_| MediaError::Unreadable)?;

    // Seek near the start of a window; where the container cannot, decode from the beginning.
    let mut offset_ms = 0;
    if let Some((start_ms, _)) = window
        && start_ms > 0
    {
        let time = Time::new(start_ms / 1000, (start_ms % 1000) as f64 / 1000.0);
        if let Ok(seeked) = format.seek(
            SeekMode::Coarse,
            SeekTo::Time {
                time,
                track_id: Some(track_id),
            },
        ) && let Some(base) = params.time_base
        {
            let at = base.calc_time(seeked.actual_ts);
            offset_ms = at.seconds * 1000 + (at.frac * 1000.0) as u64;
            decoder.reset();
        }
    }
    let end_samples = window.map(|(start, max)| {
        ((start.saturating_sub(offset_ms) + max) as usize) * MEDIA_RATE_HZ / 1000
    });

    let block = rate * BLOCK_SECONDS;
    let mut pending: Vec<i16> = Vec::new();
    let mut out: Vec<i16> = Vec::new();
    let max_samples = MAX_MS as usize * MEDIA_RATE_HZ / 1000;
    let mut too_long = false;
    while let Ok(packet) = format.next_packet() {
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(SymError::DecodeError(_)) => continue,
            Err(_) => break,
        };
        let spec = *decoded.spec();
        let channels = spec.channels.count() as u16;
        let mut samples = SampleBuffer::<i16>::new(decoded.capacity() as u64, spec);
        samples.copy_interleaved_ref(decoded);
        pending.extend(downmix(samples.samples(), channels));
        while pending.len() >= block {
            let rest = pending.split_off(block);
            out.extend(resample_to_16k(&pending, rate as u32));
            pending = rest;
        }
        if out.len() > max_samples {
            too_long = true;
            break;
        }
        if end_samples.is_some_and(|end| out.len() >= end) {
            break;
        }
    }
    if too_long {
        return Err(MediaError::TooLong);
    }
    if !pending.is_empty() {
        out.extend(resample_to_16k(&pending, rate as u32));
    }
    if out.is_empty() {
        return Err(MediaError::Unreadable);
    }
    if let Some((start_ms, max_ms)) = window {
        let from =
            (start_ms.saturating_sub(offset_ms) as usize * MEDIA_RATE_HZ / 1000).min(out.len());
        let to = (from + max_ms as usize * MEDIA_RATE_HZ / 1000).min(out.len());
        let kept = out[from..to].to_vec();
        return Ok(Decoded {
            samples: kept,
            offset_ms: offset_ms.max(start_ms),
        });
    }
    Ok(Decoded {
        samples: out,
        offset_ms,
    })
}

impl MediaOpener for FileMedia {
    fn open(&self, path: &Path) -> Result<Box<dyn MediaFile>, MediaError> {
        let decoded = decode(path, None)?;
        if ms_of(decoded.samples.len()) > MAX_MS {
            return Err(MediaError::TooLong);
        }
        let plan = plan_media(&decoded.samples);
        Ok(Box::new(DecodedFile {
            sha256: file_sha256(path)?,
            samples: decoded.samples,
            plan,
        }))
    }

    fn clip(&self, path: &Path, start_ms: u64, max_ms: u64) -> Result<Vec<u8>, MediaError> {
        let decoded = decode(path, Some((start_ms, max_ms)))?;
        let _ = decoded.offset_ms;
        Ok(wav_16k_mono(&decoded.samples))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decode::tests::wav;

    fn temp_file(name: &str, bytes: &[u8]) -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        (dir, path)
    }

    #[test]
    fn a_wav_is_decoded_to_16k_mono_with_its_sha256() {
        let tone: Vec<i16> = (0..96_000).map(|i| ((i % 50) * 200) as i16).collect();
        let (_dir, path) = temp_file("tone.wav", &wav(&tone, 1, 48_000));
        let file = FileMedia.open(&path).unwrap();
        assert_eq!(file.duration_ms(), 2_000);
        assert_eq!(file.chunk_count(), 1);
        assert_eq!(file.chunk_span_ms(0), (0, 2_000));
        assert_eq!(file.chunk_wav(0).len(), 44 + 32_000 * 2);
        assert_eq!(file.sha256().len(), 64);
    }

    #[test]
    fn a_text_file_named_mp3_is_unreadable_and_a_missing_one_is_missing() {
        let (_dir, path) = temp_file("notes.mp3", b"This is only text, not audio at all.");
        assert_eq!(FileMedia.open(&path).err(), Some(MediaError::Unreadable));
        let gone = path.with_file_name("gone.mp3");
        assert_eq!(FileMedia.open(&gone).err(), Some(MediaError::Missing));
        assert_eq!(
            FileMedia.clip(&gone, 0, 1_000).err(),
            Some(MediaError::Missing)
        );
    }

    #[test]
    fn a_clip_starts_where_asked() {
        // Two seconds of one level, then two of another, at 16 kHz.
        let mut samples = vec![1_000i16; 32_000];
        samples.extend(vec![-3_000i16; 32_000]);
        let (_dir, path) = temp_file("steps.wav", &wav(&samples, 1, 16_000));
        let clip = FileMedia.clip(&path, 2_000, 1_000).unwrap();
        assert_eq!(clip.len(), 44 + 32_000);
        let first = i16::from_le_bytes([clip[44], clip[45]]);
        assert_eq!(first, -3_000);
    }
}
