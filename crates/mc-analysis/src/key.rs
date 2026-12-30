use crate::SungNote;
use mc_theory::{KeySignature, Mode, PitchClass};

/// Krumhansl-Kessler key profiles (Krumhansl 1990), from the tonic up.
const MAJOR: [f32; 12] = [
    6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
];
const MINOR: [f32; 12] = [
    6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
];

/// Least evidence for a key estimate.
pub const MIN_KEY_NOTES: usize = 6;
pub const MIN_KEY_PITCH_CLASSES: usize = 4;
pub const MIN_KEY_SECONDS: f64 = 2.0;
/// A best correlation at least this high, and at least [`KEY_MARGIN`] above the next
/// candidate, is confident; otherwise the estimate is ambiguous.
pub const KEY_MIN_SCORE: f32 = 0.55;
pub const KEY_MARGIN: f32 = 0.05;

/// One key and how well the notes fit it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyCandidate {
    pub tonic: PitchClass,
    pub mode: Mode,
    /// Pearson correlation of the notes' pitch-class weights with the key profile
    /// (-1..=1).
    pub score: f32,
}

impl KeyCandidate {
    /// The key signature: the major key's place on the circle of fifths (a minor key
    /// uses its relative major). Six accidentals are written as flats (G flat, E flat
    /// minor).
    pub fn signature(&self) -> KeySignature {
        let major_tonic = match self.mode {
            Mode::Major => i32::from(self.tonic.value()),
            Mode::Minor => i32::from(self.tonic.value()) + 3,
        };
        let fifths = (major_tonic * 7).rem_euclid(12);
        let fifths = if fifths >= 6 { fifths - 12 } else { fifths };
        KeySignature::new(fifths as i8, self.mode).expect("-6..=5 is a valid key")
    }
}

/// What the estimate rests on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyEvidence {
    pub notes: usize,
    pub pitch_classes: usize,
    /// Note time weighted by confidence, in seconds.
    pub weighted_seconds: f64,
}

/// A key estimate. It says when the notes do not support one.
#[derive(Clone, Debug, PartialEq)]
pub enum KeyEstimate {
    /// Too few notes, pitch classes or seconds (see the `MIN_KEY_*` constants).
    Insufficient(KeyEvidence),
    /// No candidate stands out; the best three, in order.
    Ambiguous {
        candidates: Vec<KeyCandidate>,
        evidence: KeyEvidence,
    },
    /// The best candidate stands out; it comes first, then the next two.
    Confident {
        candidates: Vec<KeyCandidate>,
        evidence: KeyEvidence,
    },
}

impl KeyEstimate {
    /// The best candidate when the estimate is confident.
    pub fn key(&self) -> Option<KeyCandidate> {
        match self {
            Self::Confident { candidates, .. } => candidates.first().copied(),
            _ => None,
        }
    }
}

/// Estimates the key of `notes`: each note adds its duration times its confidence to
/// its pitch class, and the 24 major and minor profiles are correlated with the result.
pub fn estimate_key(notes: &[SungNote]) -> KeyEstimate {
    let mut weights = [0.0f64; 12];
    let mut count = 0usize;
    for n in notes {
        let w = n.duration() * f64::from(n.confidence);
        if w.is_nan() || w <= 0.0 || !n.midi.is_finite() {
            continue;
        }
        let pc = (n.midi.round() as i32).rem_euclid(12) as usize;
        weights[pc] += w;
        count += 1;
    }
    let evidence = KeyEvidence {
        notes: count,
        pitch_classes: weights.iter().filter(|w| **w > 0.0).count(),
        weighted_seconds: weights.iter().sum(),
    };
    if evidence.notes < MIN_KEY_NOTES
        || evidence.pitch_classes < MIN_KEY_PITCH_CLASSES
        || evidence.weighted_seconds < MIN_KEY_SECONDS
    {
        return KeyEstimate::Insufficient(evidence);
    }
    let observed: [f32; 12] = weights.map(|w| w as f32);
    let mut all = Vec::with_capacity(24);
    for tonic in 0..12 {
        for (mode, profile) in [(Mode::Major, &MAJOR), (Mode::Minor, &MINOR)] {
            let rotated: [f32; 12] = std::array::from_fn(|i| profile[(i + 12 - tonic) % 12]);
            all.push(KeyCandidate {
                tonic: PitchClass::from_semitone(tonic as i32),
                mode,
                score: pearson(&observed, &rotated),
            });
        }
    }
    // Highest score first; equal scores in a fixed order (tonic, then major first).
    all.sort_by(|a, b| b.score.total_cmp(&a.score));
    let candidates: Vec<KeyCandidate> = all.into_iter().take(3).collect();
    let (best, next) = (candidates[0].score, candidates[1].score);
    if best >= KEY_MIN_SCORE && best - next >= KEY_MARGIN {
        KeyEstimate::Confident {
            candidates,
            evidence,
        }
    } else {
        KeyEstimate::Ambiguous {
            candidates,
            evidence,
        }
    }
}

fn pearson(x: &[f32; 12], y: &[f32; 12]) -> f32 {
    let mx = x.iter().sum::<f32>() / 12.0;
    let my = y.iter().sum::<f32>() / 12.0;
    let (mut sxy, mut sxx, mut syy) = (0.0f32, 0.0f32, 0.0f32);
    for i in 0..12 {
        let (dx, dy) = (x[i] - mx, y[i] - my);
        sxy += dx * dy;
        sxx += dx * dx;
        syy += dy * dy;
    }
    if sxx <= 0.0 || syy <= 0.0 {
        0.0
    } else {
        sxy / (sxx * syy).sqrt()
    }
}
