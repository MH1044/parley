//! Acceptance tests of module 12 in the audio crate (docs/modules/12-photo-vocabulary-and-your-
//! media.md, Acceptance tests 12 and 13): a file that is not audio is refused with the
//! unreadable-audio message, and a generated 23-minute file is decoded and planned into 13 chunks
//! of at most 110 s and 3,520,044 bytes, each cut inside the 300 ms gaps of its speech-like tone.
//!
//! References: the spec and docs/PUBLIK-INTEGRATION.md §6.12 (chunks at most 110 s, cut at the
//! quietest 200 ms window between 90 s and 110 s after the previous cut). The file is true by
//! construction: a loud tone with 12 silent gaps, one every 106 s.

use std::fs;

use parley_audio::{FileMedia, MEDIA_RATE_HZ, plan_media, wav_16k_mono};
use parley_core::audio::{MediaError, MediaOpener};

/// 12 silent gaps of 300 ms, one starting every 106 s, in a 23-minute square wave.
fn long_file() -> (Vec<i16>, Vec<u64>) {
    let seconds = 23 * 60;
    let mut samples: Vec<i16> = (0..seconds * MEDIA_RATE_HZ)
        .map(|i| if i % 80 < 40 { 6_000 } else { -6_000 })
        .collect();
    let mut starts = Vec::new();
    for k in 1..=12usize {
        let from = 106 * k * MEDIA_RATE_HZ;
        for s in &mut samples[from..from + 300 * MEDIA_RATE_HZ / 1000] {
            *s = 0;
        }
        starts.push(106_000 * k as u64);
    }
    (samples, starts)
}

/// Test 12: a text file renamed `.mp3` gives the unreadable-audio message; a file that is not there
/// is missing.
#[test]
fn t12_a_text_file_named_mp3_is_not_audio() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("notes.mp3");
    fs::write(&path, "These are my notes for Tuesday, not a recording.\n").unwrap();
    let error = FileMedia.open(&path).err().expect("a refusal");
    assert_eq!(error, MediaError::Unreadable);
    assert_eq!(
        error.to_string(),
        "Parley can't read this file's audio. It reads MP3, AAC or M4A, MP4, FLAC, OGG Vorbis, WAV, and MKV with those codecs."
    );
    assert_eq!(
        FileMedia.open(&dir.path().join("gone.mp3")).err(),
        Some(MediaError::Missing)
    );
}

/// Test 13: the generated 23-minute file is 13 chunks, each at most 110 s and 3,520,044 bytes, cut
/// inside the gaps (±100 ms).
#[test]
fn t13_a_23_minute_file_is_13_chunks_cut_in_the_gaps() {
    let (samples, gaps) = long_file();
    let plan = plan_media(&samples);
    assert_eq!(plan.chunks().len(), 13);

    // Through the whole path: a WAV file on disk, decoded, planned and cut into WAVs.
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("episode.wav");
    fs::write(&path, wav_16k_mono(&samples)).unwrap();
    let file = FileMedia.open(&path).expect("the file opens");
    assert_eq!(file.duration_ms(), 23 * 60_000);
    assert_eq!(file.sha256().len(), 64);
    assert_eq!(file.chunk_count(), 13);
    let mut previous_end = 0;
    for i in 0..13 {
        let (start, end) = file.chunk_span_ms(i);
        assert_eq!(start, previous_end, "chunks follow each other");
        assert!(end - start <= 110_000, "chunk {i} is {} ms", end - start);
        let wav = file.chunk_wav(i);
        assert!(wav.len() <= 3_520_044, "chunk {i} is {} bytes", wav.len());
        assert_eq!(&wav[..4], b"RIFF");
        if i < 12 {
            let gap = gaps[i as usize];
            assert!(
                end + 100 >= gap && end <= gap + 300 + 100,
                "cut {i} at {end} ms is outside the gap at {gap} ms"
            );
        }
        previous_end = end;
    }
    assert_eq!(previous_end, 23 * 60_000);
}

/// A clip starts where it is asked to and is at most as long as asked.
#[test]
fn a_clip_is_cut_from_the_file() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("two-steps.wav");
    let mut samples = vec![1_000i16; 3 * MEDIA_RATE_HZ];
    samples.extend(vec![-2_000i16; 3 * MEDIA_RATE_HZ]);
    fs::write(&path, wav_16k_mono(&samples)).unwrap();
    let clip = FileMedia.clip(&path, 3_000, 2_000).expect("a clip");
    assert_eq!(clip.len(), 44 + 2 * 32_000);
    assert_eq!(i16::from_le_bytes([clip[44], clip[45]]), -2_000);
}
