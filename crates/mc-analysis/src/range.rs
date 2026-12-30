use crate::{PitchTrack, hz_to_midi};
use std::fmt;

/// Least voiced time for a range estimate, in seconds.
pub const MIN_VOICED_FOR_RANGE_S: f64 = 1.0;

/// A singer's range from the voiced frames of a recording, as fractional MIDI numbers.
/// The extremes are percentiles, so a crack or a single wrong frame does not set them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VocalRange {
    /// 5th percentile of the voiced pitch.
    pub lowest: f32,
    /// 95th percentile.
    pub highest: f32,
    /// 25th to 75th percentile: where the voice spent half its time (tessitura).
    pub tessitura_low: f32,
    pub tessitura_high: f32,
    /// The voiced time the estimate rests on, in seconds.
    pub voiced_seconds: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RangeError {
    /// Less voiced time than [`MIN_VOICED_FOR_RANGE_S`]; the value is what there was.
    Insufficient { voiced_seconds: f64 },
}

impl fmt::Display for RangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Insufficient { voiced_seconds } => write!(
                f,
                "{voiced_seconds:.2} s of voiced sound; at least {MIN_VOICED_FOR_RANGE_S} s is needed"
            ),
        }
    }
}

impl std::error::Error for RangeError {}

/// The range of the voiced frames of `track`.
pub fn vocal_range(track: &PitchTrack) -> Result<VocalRange, RangeError> {
    let mut pitches: Vec<f32> = track
        .frames
        .iter()
        .filter_map(|f| f.hz.map(hz_to_midi))
        .collect();
    let voiced_seconds = pitches.len() as f64 * track.hop_seconds();
    if voiced_seconds < MIN_VOICED_FOR_RANGE_S {
        return Err(RangeError::Insufficient { voiced_seconds });
    }
    pitches.sort_by(f32::total_cmp);
    let at = |q: f32| {
        let i = ((pitches.len() - 1) as f32 * q).round() as usize;
        pitches[i]
    };
    Ok(VocalRange {
        lowest: at(0.05),
        highest: at(0.95),
        tessitura_low: at(0.25),
        tessitura_high: at(0.75),
        voiced_seconds,
    })
}

/// A transposition that moves a song's range into a singer's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TranspositionSuggestion {
    /// Semitones to shift the song by (-12..=12).
    pub semitones: i8,
    /// The shifted song lies inside the singer's range (lowest to highest).
    pub fits: bool,
    /// Semitones of the shifted song outside the singer's range (0 when it fits).
    pub outside: u8,
}

/// Sort key of a shift: (does not fit, size or overflow, distance from the tessitura,
/// size, upward).
type Rank = (u8, f32, f32, u8, bool);

/// Overflow (semitones) still counted as fitting: the range ends are percentiles.
pub const FIT_TOLERANCE: f32 = 0.5;

/// The shift in -12..=12 that keeps the song (MIDI `song_low..=song_high`) inside the
/// singer's range: the smallest shift that fits (0 when the song already fits), the one
/// nearer the tessitura on a tie, down before up. When no shift fits, the one with the
/// least overflow.
pub fn suggest_transposition(
    singer: &VocalRange,
    song_low: u8,
    song_high: u8,
) -> TranspositionSuggestion {
    let (lo, hi) = (
        song_low.min(song_high) as f32,
        song_low.max(song_high) as f32,
    );
    let centre = (singer.tessitura_low + singer.tessitura_high) / 2.0;
    // Order: a shift that fits beats one that does not; among fitting shifts the
    // smallest (no transposition when the song already fits), then the one nearer the
    // tessitura; among the others the least overflow. Last, down before up.
    let mut best: Option<(Rank, f32, i8)> = None;
    for shift in -12i8..=12 {
        let (a, b) = (lo + f32::from(shift), hi + f32::from(shift));
        let overflow = (singer.lowest - a).max(0.0) + (b - singer.highest).max(0.0);
        let fits = overflow <= FIT_TOLERANCE;
        let distance = ((a + b) / 2.0 - centre).abs();
        let rank = if fits {
            (0, f32::from(shift.unsigned_abs()), distance, 0, shift > 0)
        } else {
            (1, overflow, distance, shift.unsigned_abs(), shift > 0)
        };
        if best.as_ref().is_none_or(|(r, _, _)| rank < *r) {
            best = Some((rank, overflow, shift));
        }
    }
    let (_, overflow, semitones) = best.expect("25 shifts");
    TranspositionSuggestion {
        semitones,
        fits: overflow <= FIT_TOLERANCE,
        outside: overflow.round().clamp(0.0, 255.0) as u8,
    }
}
