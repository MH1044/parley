//! The chunk plan of a decoded media file (docs/PUBLIK-INTEGRATION.md §6.12): chunks of at most
//! 110 s (3,520,044 bytes of WAV), each cut at the quietest 200 ms window between 90 s and 110 s
//! after the previous cut, so a cut falls between words and not inside one. A file that fits in
//! one chunk is not cut.

/// The sample rate of decoded media.
pub const MEDIA_RATE_HZ: usize = 16_000;
/// A chunk is never longer than this many samples (110 s).
pub const MAX_CHUNK_SAMPLES: usize = 110 * MEDIA_RATE_HZ;
/// The earliest a cut may fall after the previous one (90 s).
pub const MIN_CHUNK_SAMPLES: usize = 90 * MEDIA_RATE_HZ;
/// The quietest window looked for is this long (200 ms).
pub const QUIET_WINDOW_SAMPLES: usize = 200 * MEDIA_RATE_HZ / 1000;

/// Where a file's chunks end, in samples.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaPlan {
    /// The decoded file's length in samples.
    pub total: usize,
    /// The sample each chunk but the last ends at (and the next starts at), in order.
    pub cuts: Vec<usize>,
}

impl MediaPlan {
    /// Each chunk as (start, end) samples; an empty file has none.
    pub fn chunks(&self) -> Vec<(usize, usize)> {
        if self.total == 0 {
            return Vec::new();
        }
        let mut start = 0;
        let mut chunks = Vec::with_capacity(self.cuts.len() + 1);
        for cut in &self.cuts {
            chunks.push((start, *cut));
            start = *cut;
        }
        chunks.push((start, self.total));
        chunks
    }
}

/// The cut after `pos`: the middle of the quietest 200 ms window (lowest sum of absolute sample
/// values) that starts 90 s or more after `pos` and ends by 110 s after it; when several windows
/// tie, the middle of the first run of them.
fn cut_after(samples: &[i16], pos: usize) -> usize {
    let first = pos + MIN_CHUNK_SAMPLES;
    let last = pos + MAX_CHUNK_SAMPLES - QUIET_WINDOW_SAMPLES;
    let energy_of = |from: usize| -> i64 {
        samples[from..from + QUIET_WINDOW_SAMPLES]
            .iter()
            .map(|s| i64::from(*s).abs())
            .sum()
    };
    let mut energy = energy_of(first);
    let mut best = energy;
    let (mut best_first, mut best_last) = (first, first);
    for start in first + 1..=last {
        energy += i64::from(samples[start + QUIET_WINDOW_SAMPLES - 1]).abs()
            - i64::from(samples[start - 1]).abs();
        if energy < best {
            best = energy;
            best_first = start;
            best_last = start;
        } else if energy == best && best_last + 1 == start {
            best_last = start;
        }
    }
    (best_first + best_last) / 2 + QUIET_WINDOW_SAMPLES / 2
}

/// The chunk plan of `decoded` (16 kHz mono).
pub fn plan_media(decoded: &[i16]) -> MediaPlan {
    let mut cuts = Vec::new();
    let mut pos = 0;
    while decoded.len() - pos > MAX_CHUNK_SAMPLES {
        pos = cut_after(decoded, pos);
        cuts.push(pos);
    }
    MediaPlan {
        total: decoded.len(),
        cuts,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A loud square wave with silent gaps of `gap_ms` starting at each of `gaps_at` (seconds).
    fn speechlike(seconds: usize, gaps_at: &[usize], gap_ms: usize) -> Vec<i16> {
        let mut samples: Vec<i16> = (0..seconds * MEDIA_RATE_HZ)
            .map(|i| if i % 80 < 40 { 6_000 } else { -6_000 })
            .collect();
        for second in gaps_at {
            let from = second * MEDIA_RATE_HZ;
            for s in &mut samples[from..from + gap_ms * MEDIA_RATE_HZ / 1000] {
                *s = 0;
            }
        }
        samples
    }

    #[test]
    fn a_short_file_is_one_chunk_and_an_empty_one_has_none() {
        let plan = plan_media(&speechlike(100, &[], 0));
        assert!(plan.cuts.is_empty());
        assert_eq!(plan.chunks(), [(0, 100 * MEDIA_RATE_HZ)]);
        assert!(plan_media(&[]).chunks().is_empty());
        let exactly = plan_media(&vec![1; MAX_CHUNK_SAMPLES]);
        assert_eq!(exactly.chunks().len(), 1);
    }

    #[test]
    fn cuts_fall_in_the_quietest_window_between_90_and_110_seconds() {
        // Gaps of 300 ms every 106 s, as the module's long-file case.
        let gaps: Vec<usize> = (1..=3).map(|k| 106 * k).collect();
        let plan = plan_media(&speechlike(400, &gaps, 300));
        assert_eq!(plan.cuts.len(), 3);
        for (cut, at) in plan.cuts.iter().zip(&gaps) {
            let from = at * MEDIA_RATE_HZ;
            let to = from + 300 * MEDIA_RATE_HZ / 1000;
            assert!(*cut >= from && *cut <= to, "{cut} outside {from}..{to}");
        }
        assert!(
            plan.chunks()
                .iter()
                .all(|(start, end)| end - start <= MAX_CHUNK_SAMPLES)
        );
    }
}
