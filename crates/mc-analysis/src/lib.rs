//! Deterministic vocal and melody analysis (`mc-analysis`, Phase 8, ADR-048).
//!
//! The pipeline, each step usable on its own:
//!
//! 1. [`track_pitch`] or the streaming [`PitchTracker`]: frame-wise fundamental
//!    frequency, clarity and level of a **monophonic** mono signal, on the `mc-dsp`
//!    MPM detector. Any sample rate from 8 kHz to 192 kHz.
//! 2. [`segment_notes`]: notes from the pitch track (onset, offset, pitch, confidence),
//!    tolerant of vibrato, split on note changes and gaps.
//! 3. [`vocal_range`]: lowest, highest and tessitura of the voiced frames.
//! 4. [`estimate_key`]: key candidates from the notes (Krumhansl-Kessler profiles), with
//!    an explicit `Insufficient` or `Ambiguous` result.
//! 5. [`suggest_transposition`]: the shift that puts a song's range in a singer's.
//! 6. [`melody_candidates`]: notes as MIDI candidates. They are analysis output, not
//!    score content: they become score content only through the `AcceptCandidate`
//!    command (ADR-013, GR-04), which is not in this crate.
//!
//! What it does not do: polyphonic transcription, chords, source separation, or any
//! machine learning (Phase 9 research). A polyphonic input gives an unreliable track;
//! low clarity marks it, nothing hides it.
//!
//! Pure (FF-03): no clocks, I/O, threads or randomness. Times are in seconds from the
//! first sample.

mod error;
mod key;
mod notes;
mod provenance;
mod range;
mod track;

pub use error::AnalysisError;
pub use key::{
    KEY_MARGIN, KEY_MIN_SCORE, KeyCandidate, KeyEstimate, KeyEvidence, MIN_KEY_NOTES,
    MIN_KEY_PITCH_CLASSES, MIN_KEY_SECONDS, estimate_key,
};
pub use notes::{MelodyCandidate, NoteConfig, SungNote, melody_candidates, segment_notes};
pub use provenance::{Provenance, provenance};
pub use range::{
    FIT_TOLERANCE, MIN_VOICED_FOR_RANGE_S, RangeError, TranspositionSuggestion, VocalRange,
    suggest_transposition, vocal_range,
};
pub use track::{PitchFrame, PitchTrack, PitchTracker, TrackerConfig, track_pitch};

/// Fractional MIDI note number of a frequency (A4 = 440 Hz = 69).
pub fn hz_to_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// Frequency of a fractional MIDI note number.
pub fn midi_to_hz(midi: f32) -> f32 {
    440.0 * 2f32.powf((midi - 69.0) / 12.0)
}
