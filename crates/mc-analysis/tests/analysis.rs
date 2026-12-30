//! ADR-048 acceptance on synthetic signals (V1 to V14). Deterministic: a fixed-seed
//! xorshift for noise. Synthetic only: real voices (breath, formants, consonants) are
//! not measured here; ADR-048 lists that as open.

use mc_analysis::{
    AnalysisError, KeyEstimate, NoteConfig, PitchTracker, TrackerConfig, VocalRange, estimate_key,
    hz_to_midi, melody_candidates, midi_to_hz, segment_notes, suggest_transposition, track_pitch,
    vocal_range,
};
use mc_theory::{Mode, PitchClass};
use std::f64::consts::PI;

struct Noise(u64);
impl Noise {
    fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        ((self.0 >> 40) as f32 / (1u64 << 24) as f32) * 2.0 - 1.0
    }
}

fn db(x: f32) -> f32 {
    10f32.powf(x / 20.0)
}

/// A voice-like tone: eight harmonics falling 6 dB per octave, following the
/// fundamental `f0(t)` (Hz) with continuous phase, at peak `amp`, over `secs`.
fn voice(sr: f32, secs: f64, amp: f32, f0: impl Fn(f64) -> Option<f64>) -> Vec<f32> {
    let n = (secs * f64::from(sr)) as usize;
    let mut phase = 0.0f64;
    let norm: f64 = (1..=8).map(|h| 1.0 / h as f64).sum();
    (0..n)
        .map(|i| {
            let t = i as f64 / f64::from(sr);
            match f0(t) {
                Some(f) => {
                    phase += 2.0 * PI * f / f64::from(sr);
                    let mut v = 0.0;
                    for h in 1..=8 {
                        if f * h as f64 >= f64::from(sr) / 2.0 {
                            break;
                        }
                        v += (phase * h as f64).sin() / h as f64;
                    }
                    (v / norm) as f32 * amp
                }
                None => 0.0,
            }
        })
        .collect()
}

fn add_noise(s: &mut [f32], amp: f32, seed: u64) {
    let mut n = Noise(seed);
    for x in s {
        *x += amp * n.next();
    }
}

fn cents(a: f32, b: f32) -> f32 {
    1200.0 * (a / b).log2()
}

const RATES: [f32; 5] = [16_000.0, 22_050.0, 44_100.0, 48_000.0, 96_000.0];

/// V1: steady tones from 80 Hz to 1 kHz at every rate: >= 95 % of frames voiced, the
/// median frame error within 3 cents.
#[test]
fn v1_steady_tones_at_every_sample_rate() {
    for sr in RATES {
        for hz in [82.41f64, 110.0, 196.0, 261.63, 440.0, 659.26, 987.77] {
            let sig = voice(sr, 1.0, 0.5, |_| Some(hz));
            let t = track_pitch(&sig, &TrackerConfig::voice(sr)).unwrap();
            let voiced: Vec<f32> = t.frames.iter().filter_map(|f| f.hz).collect();
            let share = voiced.len() as f32 / t.frames.len() as f32;
            assert!(share >= 0.95, "{sr} Hz rate, {hz} Hz: {share:.2} voiced");
            let mut errs: Vec<f32> = voiced.iter().map(|v| cents(*v, hz as f32).abs()).collect();
            errs.sort_by(f32::total_cmp);
            let med = errs[errs.len() / 2];
            // A lag method resolves a period to a fraction of a sample: with fewer than
            // 20 samples per period (high notes at 16 and 22 kHz) the bound is wider.
            let bound = if f64::from(sr) / hz >= 20.0 { 3.0 } else { 8.0 };
            assert!(med <= bound, "{sr} Hz rate, {hz} Hz: median {med:.2} cents");
        }
    }
}

/// V2: frame times are window centres, one hop apart, and the count is exact.
#[test]
fn v2_frame_times_and_count() {
    let sr = 48_000.0;
    let c = TrackerConfig::voice(sr);
    let sig = voice(sr, 0.5, 0.5, |_| Some(220.0));
    let t = track_pitch(&sig, &c).unwrap();
    assert_eq!(t.frames.len(), (sig.len() - c.window) / c.hop + 1);
    let first = c.window as f64 / 2.0 / f64::from(sr);
    assert!((t.frames[0].time - first).abs() < 1e-9);
    for w in t.frames.windows(2) {
        assert!((w[1].time - w[0].time - t.hop_seconds()).abs() < 1e-9);
    }
}

/// V3: the streaming tracker equals the whole-signal one, whatever the block size.
#[test]
fn v3_streaming_equals_offline() {
    let sr = 44_100.0;
    let c = TrackerConfig::voice(sr);
    let sig = voice(sr, 1.2, 0.4, |t| Some(150.0 + 100.0 * t));
    let whole = track_pitch(&sig, &c).unwrap().frames;
    for block in [1usize, 37, 512, 4096] {
        let mut tr = PitchTracker::new(c).unwrap();
        let mut frames = Vec::new();
        for chunk in sig.chunks(block) {
            tr.push(chunk, |f| frames.push(f)).unwrap();
        }
        assert_eq!(frames, whole, "block {block}");
    }
}

/// V4: the streaming tracker does not allocate per block (recording workflows).
#[test]
fn v4_streaming_does_not_allocate() {
    use assert_no_alloc::assert_no_alloc;
    let sr = 48_000.0;
    let mut tr = PitchTracker::new(TrackerConfig::voice(sr)).unwrap();
    let sig = voice(sr, 1.0, 0.5, |_| Some(330.0));
    let mut count = 0usize;
    for chunk in sig.chunks(480) {
        assert_no_alloc(|| tr.push(chunk, |_| count += 1)).unwrap();
    }
    assert!(count > 0);
}

#[cfg(debug_assertions)]
#[global_allocator]
static ALLOCATOR: assert_no_alloc::AllocDisabler = assert_no_alloc::AllocDisabler;

/// V5: silence and quiet input give no voiced frame and no note.
#[test]
fn v5_silence_gives_nothing() {
    let sr = 48_000.0;
    let silent = vec![0.0f32; 48_000];
    let t = track_pitch(&silent, &TrackerConfig::voice(sr)).unwrap();
    assert!(t.frames.iter().all(|f| f.hz.is_none()));
    assert!(segment_notes(&t, &NoteConfig::voice()).is_empty());
    let quiet = voice(sr, 1.0, db(-60.0), |_| Some(220.0));
    let t = track_pitch(&quiet, &TrackerConfig::voice(sr)).unwrap();
    assert!(
        t.frames.iter().all(|f| f.hz.is_none()),
        "below -50 dBFS is silence"
    );
}

/// V6: white noise gives under 2 % voiced frames and no note.
#[test]
fn v6_noise_gives_no_notes() {
    let sr = 48_000.0;
    for (level, seed) in [(-30.0, 1), (-10.0, 2)] {
        let mut sig = vec![0.0f32; 96_000];
        add_noise(&mut sig, db(level), seed);
        let t = track_pitch(&sig, &TrackerConfig::voice(sr)).unwrap();
        let voiced = t.frames.iter().filter(|f| f.hz.is_some()).count() as f32;
        assert!(
            voiced / (t.frames.len() as f32) < 0.02,
            "{level} dBFS: {voiced} voiced"
        );
        assert!(segment_notes(&t, &NoteConfig::voice()).is_empty());
    }
}

/// V7: amplitude from -40 to -3 dBFS does not change the reading.
#[test]
fn v7_amplitude_independence() {
    let sr = 48_000.0;
    for level in [-40.0f32, -20.0, -3.0] {
        let sig = voice(sr, 1.0, db(level), |_| Some(246.94));
        let t = track_pitch(&sig, &TrackerConfig::voice(sr)).unwrap();
        let notes = segment_notes(&t, &NoteConfig::voice());
        assert_eq!(notes.len(), 1, "{level} dBFS");
        assert!(cents(midi_to_hz(notes[0].midi), 246.94).abs() <= 3.0);
    }
}

/// V8: vibrato (5.5 Hz, ±50 cents) is one note at its centre, with a visible spread.
#[test]
fn v8_vibrato_is_one_note() {
    let sr = 48_000.0;
    let centre = 293.66; // D4
    let sig = voice(sr, 2.0, 0.5, |t| {
        Some(centre * 2f64.powf(0.5 / 12.0 * (2.0 * PI * 5.5 * t).sin()))
    });
    let t = track_pitch(&sig, &TrackerConfig::voice(sr)).unwrap();
    let notes = segment_notes(&t, &NoteConfig::voice());
    assert_eq!(notes.len(), 1, "{notes:?}");
    assert!(cents(midi_to_hz(notes[0].midi), centre as f32).abs() <= 10.0);
    assert!(
        notes[0].spread_cents >= 15.0,
        "spread {}",
        notes[0].spread_cents
    );
    assert_eq!(notes[0].nearest().0, 62);
}

/// A C major scale (C4..C5) of 0.3 s notes, with or without 50 ms of silence between.
fn scale(sr: f32, gap: f64) -> (Vec<f32>, Vec<(f64, f32)>) {
    let keys = [60, 62, 64, 65, 67, 69, 71, 72];
    let step = 0.3 + gap;
    let truth: Vec<(f64, f32)> = keys
        .iter()
        .enumerate()
        .map(|(i, k)| (0.1 + i as f64 * step, *k as f32))
        .collect();
    let t2 = truth.clone();
    let sig = voice(sr, 0.1 + keys.len() as f64 * step + 0.2, 0.5, move |t| {
        t2.iter()
            .find(|(s, _)| t >= *s && t < *s + 0.3)
            .map(|(_, k)| f64::from(midi_to_hz(*k)))
    });
    (sig, truth)
}

/// V9: separated notes: eight notes, each within 15 cents, onsets within 30 ms.
#[test]
fn v9_separated_notes() {
    for sr in [22_050.0f32, 48_000.0] {
        let (sig, truth) = scale(sr, 0.05);
        let t = track_pitch(&sig, &TrackerConfig::voice(sr)).unwrap();
        let notes = segment_notes(&t, &NoteConfig::voice());
        assert_eq!(notes.len(), 8, "{sr}: {notes:?}");
        for (n, (start, key)) in notes.iter().zip(&truth) {
            assert!((n.midi - key).abs() * 100.0 <= 15.0, "{n:?} vs {key}");
            assert!((n.start - start).abs() <= 0.03, "{n:?} onset vs {start}");
        }
    }
}

/// V10: legato (no silence): eight notes, boundaries within 50 ms.
#[test]
fn v10_legato_notes() {
    let sr = 48_000.0;
    let (sig, truth) = scale(sr, 0.0);
    let t = track_pitch(&sig, &TrackerConfig::voice(sr)).unwrap();
    let notes = segment_notes(&t, &NoteConfig::voice());
    assert_eq!(notes.len(), 8, "{notes:?}");
    for (n, (start, key)) in notes.iter().zip(&truth) {
        assert!((n.midi - key).abs() * 100.0 <= 15.0, "{n:?} vs {key}");
        assert!((n.start - start).abs() <= 0.05, "{n:?} onset vs {start}");
    }
}

/// V11: a one-octave glide over 1 s is tracked within 20 cents frame by frame, and
/// whatever notes it yields have a low confidence or a large spread.
#[test]
fn v11_glissando() {
    let sr = 48_000.0;
    let f = |t: f64| 220.0 * 2f64.powf(t.clamp(0.0, 1.0));
    let sig = voice(sr, 1.0, 0.5, move |t| Some(f(t)));
    let t = track_pitch(&sig, &TrackerConfig::voice(sr)).unwrap();
    for fr in &t.frames {
        if let Some(hz) = fr.hz {
            // The window covers ±half a window; compare with the pitch at its centre.
            let err = cents(hz, f(fr.time) as f32).abs();
            assert!(err <= 20.0, "t {:.3}: {err:.1} cents", fr.time);
        }
    }
    for n in segment_notes(&t, &NoteConfig::voice()) {
        assert!(n.confidence < 0.9 || n.spread_cents > 10.0, "{n:?}");
    }
}

/// V12: invalid input and configuration are errors; short input is an empty track.
#[test]
fn v12_invalid_inputs() {
    for sr in [0.0f32, f32::NAN, 4_000.0, 400_000.0] {
        let mut c = TrackerConfig::voice(48_000.0);
        c.sample_rate = sr;
        assert!(matches!(
            track_pitch(&[0.0; 4096], &c),
            Err(AnalysisError::SampleRate(_))
        ));
    }
    let base = TrackerConfig::voice(48_000.0);
    for c in [
        TrackerConfig {
            window: 128,
            ..base
        },
        TrackerConfig { hop: 0, ..base },
        TrackerConfig {
            hop: base.window + 1,
            ..base
        },
        TrackerConfig {
            min_hz: 0.0,
            ..base
        },
        TrackerConfig {
            max_hz: 30_000.0,
            ..base
        },
        TrackerConfig {
            min_hz: 30.0,
            ..base
        }, // two periods no longer fit
        TrackerConfig {
            clarity_gate: 1.5,
            ..base
        },
        TrackerConfig {
            highpass_hz: f32::NAN,
            ..base
        },
    ] {
        assert!(
            matches!(track_pitch(&[0.0; 4096], &c), Err(AnalysisError::Config(_))),
            "{c:?}"
        );
    }
    let mut sig = vec![0.0f32; 4096];
    sig[1000] = f32::NAN;
    assert_eq!(
        track_pitch(&sig, &base),
        Err(AnalysisError::NonFinite(1000))
    );
    assert!(track_pitch(&[0.1; 100], &base).unwrap().frames.is_empty());
    assert!(track_pitch(&[], &base).unwrap().frames.is_empty());
}

/// V13: vocal range from a melody spanning A2..E4 is within a semitone of the truth;
/// too little voiced time is reported, not guessed.
#[test]
fn v13_vocal_range() {
    let sr = 48_000.0;
    let keys: Vec<f32> = (45..=64).step_by(2).map(|k| k as f32).collect(); // A2..E4
    let k2 = keys.clone();
    let sig = voice(sr, keys.len() as f64 * 0.4, 0.5, move |t| {
        k2.get((t / 0.4) as usize)
            .map(|k| f64::from(midi_to_hz(*k)))
    });
    let t = track_pitch(&sig, &TrackerConfig::voice(sr)).unwrap();
    let r: VocalRange = vocal_range(&t).unwrap();
    assert!((r.lowest - 45.0).abs() <= 1.0, "{r:?}");
    assert!((r.highest - 63.0).abs() <= 1.0, "{r:?}");
    assert!(r.tessitura_low > r.lowest && r.tessitura_high < r.highest);
    let short = voice(sr, 0.5, 0.5, |_| Some(220.0));
    let t = track_pitch(&short, &TrackerConfig::voice(sr)).unwrap();
    assert!(vocal_range(&t).is_err());
}

/// Notes of a melody, for the key tests: (MIDI, seconds).
fn sing(melody: &[(i32, f64)]) -> Vec<mc_analysis::SungNote> {
    let sr = 22_050.0;
    let mut starts = Vec::new();
    let mut t = 0.0;
    for (k, d) in melody {
        starts.push((t, *k, *d));
        t += d + 0.05;
    }
    let s2 = starts.clone();
    let sig = voice(sr, t + 0.2, 0.5, move |t| {
        s2.iter()
            .find(|(s, _, d)| t >= *s && t < s + d)
            .map(|(_, k, _)| f64::from(midi_to_hz(*k as f32)))
    });
    let tr = track_pitch(&sig, &TrackerConfig::voice(sr)).unwrap();
    segment_notes(&tr, &NoteConfig::voice())
}

/// V14: key estimation: tonal melodies are found (tonic and mode); too little is
/// insufficient; a chromatic run is ambiguous.
#[test]
fn v14_key_estimation() {
    let q = 0.4;
    // Tonic-heavy phrases: arpeggio, scale, cadence back to the tonic.
    let phrase = |tonic: i32, minor: bool| -> Vec<(i32, f64)> {
        let third = if minor { 3 } else { 4 };
        let sixth = if minor { 8 } else { 9 };
        // The leading tone in both: major, and the harmonic minor.
        let seventh = 11;
        let steps = [
            0, third, 7, 12, 7, third, 0, 2, third, 5, 7, sixth, seventh, 12, 7, 0,
        ];
        steps.iter().map(|s| (tonic + s, q)).collect()
    };
    for (tonic, minor, name) in [
        (60, false, "C major"),
        (67, false, "G major"),
        (57, true, "A minor"),
        (62, false, "D major"),
        (64, true, "E minor"),
    ] {
        let notes = sing(&phrase(tonic, minor));
        let est = estimate_key(&notes);
        let key = est.key().unwrap_or_else(|| panic!("{name}: {est:?}"));
        assert_eq!(
            key.tonic,
            PitchClass::from_semitone(tonic),
            "{name}: {est:?}"
        );
        assert_eq!(
            key.mode,
            if minor { Mode::Minor } else { Mode::Major },
            "{name}"
        );
    }
    let few = sing(&[(60, q), (64, q), (67, q)]);
    assert!(matches!(estimate_key(&few), KeyEstimate::Insufficient(_)));
    let chromatic: Vec<(i32, f64)> = (60..72).map(|k| (k, q)).collect();
    assert!(matches!(
        estimate_key(&sing(&chromatic)),
        KeyEstimate::Ambiguous { .. }
    ));
    // The signature of a key: A minor and C major have none; E minor has one sharp.
    let am = mc_analysis::KeyCandidate {
        tonic: PitchClass::from_semitone(9),
        mode: Mode::Minor,
        score: 1.0,
    };
    assert_eq!(am.signature().fifths(), 0);
    let em = mc_analysis::KeyCandidate {
        tonic: PitchClass::from_semitone(4),
        mode: Mode::Minor,
        score: 1.0,
    };
    assert_eq!(em.signature().fifths(), 1);
    let gb = mc_analysis::KeyCandidate {
        tonic: PitchClass::from_semitone(6),
        mode: Mode::Major,
        score: 1.0,
    };
    assert_eq!(gb.signature().fifths(), -6);
}

/// V15: transposition: a song too high for the singer moves down into the range.
#[test]
fn v15_transposition() {
    let alto = VocalRange {
        lowest: 53.0,
        highest: 74.0,
        tessitura_low: 57.0,
        tessitura_high: 69.0,
        voiced_seconds: 10.0,
    };
    let s = suggest_transposition(&alto, 60, 79); // C4..G5
    assert!(s.fits, "{s:?}");
    assert!(
        s.semitones < 0 && 79 + i32::from(s.semitones) <= 74,
        "{s:?}"
    );
    let ok = suggest_transposition(&alto, 58, 70);
    assert_eq!(ok.semitones, 0, "{ok:?}");
    let wide = suggest_transposition(&alto, 40, 90); // four octaves cannot fit
    assert!(!wide.fits && wide.outside > 0, "{wide:?}");
}

/// V16: melody candidates keep confident notes, rounded, with their offset.
#[test]
fn v16_melody_candidates() {
    let notes = sing(&[(60, 0.4), (62, 0.4), (64, 0.4)]);
    let c = melody_candidates(&notes, 0.5);
    assert_eq!(c.iter().map(|n| n.midi).collect::<Vec<_>>(), [60, 62, 64]);
    for n in &c {
        assert!(n.cents.abs() <= 15.0 && n.duration > 0.3 && n.confidence >= 0.5);
    }
    assert!(melody_candidates(&notes, 1.1).is_empty());
    assert!((hz_to_midi(440.0) - 69.0).abs() < 1e-5);
}

/// V17: provenance is deterministic and sees every input sample and setting.
#[test]
fn v17_provenance() {
    use mc_analysis::provenance;
    let sr = 48_000.0;
    let sig = voice(sr, 0.2, 0.5, |_| Some(220.0));
    let (t, n) = (TrackerConfig::voice(sr), NoteConfig::voice());
    let a = provenance(&sig, &t, &n);
    assert_eq!(a, provenance(&sig, &t, &n));
    assert_eq!((a.producer, a.version), ("mc-analysis", "0.1.0"));
    let mut other = sig.clone();
    other[123] += 1e-6;
    assert_ne!(a.source_hash, provenance(&other, &t, &n).source_hash);
    let n2 = NoteConfig {
        split_cents: 71.0,
        ..n
    };
    let p2 = provenance(&sig, &t, &n2);
    assert_eq!(a.source_hash, p2.source_hash);
    assert_ne!(a.parameters_hash, p2.parameters_hash);
}
