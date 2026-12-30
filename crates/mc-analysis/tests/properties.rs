//! Invariants of note segmentation and key estimation over arbitrary pitch tracks.

use mc_analysis::{
    KeyEstimate, NoteConfig, PitchFrame, PitchTrack, TrackerConfig, estimate_key, segment_notes,
};
use proptest::prelude::*;

fn track(frames: Vec<Option<f32>>) -> PitchTrack {
    let config = TrackerConfig::voice(48_000.0);
    let hop = config.hop as f64 / 48_000.0;
    PitchTrack {
        config,
        frames: frames
            .into_iter()
            .enumerate()
            .map(|(i, hz)| PitchFrame {
                time: 0.02 + i as f64 * hop,
                hz,
                clarity: if hz.is_some() { 0.9 } else { 0.0 },
                level_db: -20.0,
            })
            .collect(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    /// Notes are in time order, do not overlap, lie inside the track, are at least the
    /// shortest length, and have a finite pitch and a confidence in 0..=1.
    #[test]
    fn notes_are_ordered_and_inside_the_track(
        frames in proptest::collection::vec(
            proptest::option::weighted(0.8, 70.0f32..1000.0), 0..600)
    ) {
        let t = track(frames);
        let cfg = NoteConfig::voice();
        let notes = segment_notes(&t, &cfg);
        let (first, last) = match (t.frames.first(), t.frames.last()) {
            (Some(a), Some(b)) => (a.time, b.time + t.hop_seconds()),
            _ => { prop_assert!(notes.is_empty()); return Ok(()); }
        };
        for w in notes.windows(2) {
            prop_assert!(w[0].end <= w[1].start + 1e-9);
        }
        for n in &notes {
            prop_assert!(n.start >= first - 1e-9 && n.end <= last + 1e-9);
            prop_assert!(n.duration() >= cfg.min_note_s - 1e-9);
            prop_assert!(n.midi.is_finite());
            prop_assert!((0.0..=1.0).contains(&n.confidence));
        }
        // Key estimation never panics and keeps its candidates ordered.
        match estimate_key(&notes) {
            KeyEstimate::Insufficient(_) => {}
            KeyEstimate::Ambiguous { candidates, .. } | KeyEstimate::Confident { candidates, .. } => {
                prop_assert_eq!(candidates.len(), 3);
                prop_assert!(candidates[0].score >= candidates[1].score);
                prop_assert!(candidates[1].score >= candidates[2].score);
            }
        }
    }
}
