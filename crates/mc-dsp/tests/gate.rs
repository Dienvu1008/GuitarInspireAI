//! ADR-047 acceptance on synthetic signals: the tuner chain (high-pass, MPM detector,
//! reading gate) as the tuner thread runs it. Synthetic only: real-microphone
//! rejection is still a device check (ADR-044 P7, Hardware Validation Backlog).
//!
//! Signals are deterministic (a fixed-seed xorshift), so every run is identical.

use mc_dsp::{DetectorConfig, GateConfig, GateState, HighPass, PitchDetector, TunerGate, cents};
use std::f32::consts::PI;

const SR: f32 = 48_000.0;

/// Deterministic white noise in -1..1.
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

/// A plucked string: six decaying harmonics, peak `amp`, starting at `start` seconds.
fn pluck(out: &mut [f32], hz: f32, start: f32, amp: f32) {
    let harmonics = [1.0f32, 0.6, 0.4, 0.25, 0.15, 0.1];
    let s0 = (start * SR) as usize;
    for (h, a) in harmonics.iter().enumerate() {
        let f = hz * (h as f32 + 1.0);
        if f >= SR / 2.0 {
            break;
        }
        for (i, s) in out.iter_mut().enumerate().skip(s0) {
            let t = (i - s0) as f32 / SR;
            *s += amp * a / 2.5 * (-1.5 * t * (h as f32 + 1.0)).exp() * (2.0 * PI * f * t).sin();
        }
    }
}

fn add_noise(out: &mut [f32], amp: f32, seed: u64) {
    let mut n = Noise(seed);
    for s in out.iter_mut() {
        *s += amp * n.next();
    }
}

/// Engine-like noise: a harmonic series on a drifting firing frequency, with an
/// amplitude envelope `env(t)` and broadband noise. Quasi-periodic (high clarity),
/// with no sharp onset.
fn engine(out: &mut [f32], base_hz: f32, env: impl Fn(f32) -> f32, seed: u64) {
    let mut n = Noise(seed);
    let mut phase = 0.0f32;
    for (i, s) in out.iter_mut().enumerate() {
        let t = i as f32 / SR;
        let f = base_hz * (1.0 + 0.04 * (2.0 * PI * 0.3 * t).sin());
        phase += 2.0 * PI * f / SR;
        let mut v = 0.0;
        for h in 1..=8 {
            v += (phase * h as f32).sin() / h as f32;
        }
        *s += env(t) * (0.6 * v + 0.2 * n.next());
    }
}

/// Mains hum: 50 Hz and its first harmonics.
fn hum(out: &mut [f32], amp: f32) {
    for (i, s) in out.iter_mut().enumerate() {
        let t = i as f32 / SR;
        *s += amp
            * ((2.0 * PI * 50.0 * t).sin()
                + 0.5 * (2.0 * PI * 100.0 * t).sin()
                + 0.3 * (2.0 * PI * 150.0 * t).sin());
    }
}

/// (time of the window's end in seconds, the raw estimate, the gated reading).
struct Frame {
    t: f32,
    raw: Option<f32>,
    hz: Option<f32>,
    state: GateState,
}

/// The tuner chain over `signal`, as `mc-audio`'s tuner loop runs it.
fn run(signal: &[f32], config: GateConfig) -> Vec<Frame> {
    let det_cfg = DetectorConfig::guitar(SR);
    let window = det_cfg.window;
    let hop = window / 4;
    let mut det = PitchDetector::new(det_cfg);
    let mut hp = HighPass::new(config.highpass_hz, SR);
    let mut gate = TunerGate::new(config);
    let filtered: Vec<f32> = signal.iter().map(|s| hp.process(*s)).collect();
    let mut out = Vec::new();
    let mut pos = 0;
    while pos + window <= filtered.len() {
        let frame = &filtered[pos..pos + window];
        let est = det.process(frame);
        let g = gate.update(PitchDetector::rms(frame), est, hop as f32 / SR);
        out.push(Frame {
            t: (pos + window) as f32 / SR,
            raw: est.hz,
            hz: g.hz,
            state: g.state,
        });
        pos += hop;
    }
    out
}

fn published(frames: &[Frame]) -> Vec<f32> {
    frames.iter().filter_map(|f| f.hz).collect()
}

fn median(mut v: Vec<f32>) -> f32 {
    v.sort_by(f32::total_cmp);
    v[v.len() / 2]
}

/// A pluck at 0.5 s after quiet noise: (median published Hz, latency from onset to
/// the first reading in ms).
fn pluck_case(hz: f32, noise_db: f32, seed: u64) -> (Option<f32>, Option<f32>) {
    let mut sig = vec![0.0f32; (2.5 * SR) as usize];
    add_noise(&mut sig, db(noise_db), seed);
    pluck(&mut sig, hz, 0.5, 0.5);
    let frames = run(&sig, GateConfig::guitar());
    let first = frames
        .iter()
        .find(|f| f.hz.is_some())
        .map(|f| (f.t - 0.5) * 1000.0);
    let p = published(&frames);
    ((!p.is_empty()).then(|| median(p)), first)
}

fn tol(hz: f32) -> f32 {
    if hz < 120.0 { 5.0 } else { 2.0 }
}

/// G1: clean plucks over E2..E6 in standard tuning and on the low strings of other
/// tunings: within the ADR-029 bands, first reading within 100 ms (A8).
#[test]
fn g1_clean_plucks_are_accurate_and_fast() {
    let cases = [
        ("E2", 82.4069),
        ("A2", 110.0),
        ("D3", 146.8324),
        ("G3", 195.9977),
        ("B3", 246.9417),
        ("E4", 329.6276),
        ("E5", 659.2551),
        ("E6", 1318.51),
        ("drop D: D2", 73.4162),
        ("half step down: Eb2", 77.7817),
        ("open G: G2", 97.9989),
        ("DADGAD: A3", 220.0),
    ];
    for (name, hz) in cases {
        let (m, lat) = pluck_case(hz, -70.0, 1);
        let m = m.unwrap_or_else(|| panic!("{name}: no reading"));
        let err = cents(m, hz).abs();
        assert!(err <= tol(hz), "{name}: {m:.3} Hz, {err:.2} cents");
        let lat = lat.unwrap();
        assert!(lat <= 100.0, "{name}: first reading after {lat:.0} ms");
    }
}

/// G2: the gate never changes a frequency: every published value is the raw estimate
/// of its window.
#[test]
fn g2_published_values_are_the_raw_estimates() {
    let mut sig = vec![0.0f32; (2.0 * SR) as usize];
    add_noise(&mut sig, db(-60.0), 3);
    pluck(&mut sig, 110.0, 0.3, 0.5);
    let frames = run(&sig, GateConfig::guitar());
    assert!(frames.iter().any(|f| f.hz.is_some()));
    for f in &frames {
        if let Some(hz) = f.hz {
            assert_eq!(Some(hz), f.raw);
        }
    }
}

/// G3: a sustained tone switched on (a calibrated tone generator) locks and stays
/// locked for 5 s.
#[test]
fn g3_a_sustained_tone_stays_locked() {
    let n = (6.0 * SR) as usize;
    let mut sig = vec![0.0f32; n];
    add_noise(&mut sig, db(-70.0), 5);
    for (i, s) in sig.iter_mut().enumerate().skip((0.5 * SR) as usize) {
        *s += 0.3 * (2.0 * PI * 440.0 * i as f32 / SR).sin();
    }
    let frames = run(&sig, GateConfig::guitar());
    let after: Vec<&Frame> = frames.iter().filter(|f| f.t > 0.7).collect();
    let locked = after
        .iter()
        .filter(|f| f.state == GateState::Locked)
        .count();
    assert_eq!(locked, after.len(), "the lock dropped on a steady tone");
    assert!(cents(median(published(&frames)), 440.0).abs() <= 2.0);
}

/// G4: constant white noise at several levels: no reading at all over 10 s.
#[test]
fn g4_steady_noise_gives_no_reading() {
    for (level, seed) in [(-50.0, 11), (-30.0, 12), (-15.0, 13)] {
        let mut sig = vec![0.0f32; (10.0 * SR) as usize];
        add_noise(&mut sig, db(level), seed);
        let frames = run(&sig, GateConfig::guitar());
        assert!(
            published(&frames).is_empty(),
            "noise at {level} dBFS published"
        );
    }
}

/// G5: engine-like noise (quasi-periodic, the P7 motorbike), steady and swelling over
/// 3 s from -50 to -15 dBFS and back: no reading. The raw detector does fire on it,
/// which is the problem the gate exists for.
#[test]
fn g5_engine_noise_without_an_onset_gives_no_reading() {
    for base in [75.0f32, 95.0, 120.0] {
        let n = (8.0 * SR) as usize;
        let mut swell = vec![0.0f32; n];
        engine(
            &mut swell,
            base,
            |t| {
                let x = (t / 4.0).min(2.0 - t / 4.0).max(0.0); // 0 → 1 at 4 s → 0
                db(-50.0 + 35.0 * x)
            },
            21,
        );
        let mut steady = vec![0.0f32; n];
        engine(&mut steady, base, |_| db(-20.0), 22);
        for (what, sig) in [("swell", &swell), ("steady", &steady)] {
            let frames = run(sig, GateConfig::guitar());
            let raw = frames.iter().filter(|f| f.raw.is_some()).count();
            assert!(
                raw > 50,
                "{what} {base} Hz: the raw detector should fire ({raw})"
            );
            assert!(
                published(&frames).is_empty(),
                "{what} {base} Hz: {} readings published",
                published(&frames).len()
            );
        }
    }
}

/// G6: a pluck over steady engine noise 15 dB below it is read correctly.
#[test]
fn g6_a_pluck_over_engine_noise_is_read() {
    for hz in [82.4069f32, 110.0, 196.0, 329.63] {
        let mut sig = vec![0.0f32; (3.0 * SR) as usize];
        engine(&mut sig, 95.0, |_| db(-30.0), 31);
        pluck(&mut sig, hz, 1.0, 0.5);
        let frames = run(&sig, GateConfig::guitar());
        let before: Vec<f32> = frames
            .iter()
            .filter(|f| f.t < 1.0)
            .filter_map(|f| f.hz)
            .collect();
        assert!(before.is_empty(), "{hz}: published before the pluck");
        let p = published(&frames);
        assert!(!p.is_empty(), "{hz}: no reading");
        // As the note decays the engine pulls the estimate; the drift bound closes the
        // gate before a reading strays far.
        let worst = p.iter().map(|h| cents(*h, hz).abs()).fold(0.0f32, f32::max);
        assert!(worst <= 50.0, "{hz}: a reading {worst:.1} cents off");
        let err = cents(median(p), hz).abs();
        assert!(err <= tol(hz) + 3.0, "{hz}: {err:.2} cents");
    }
}

/// G7: mains hum 20 dB below the pluck does not pull the reading.
#[test]
fn g7_hum_does_not_move_the_reading() {
    for hz in [82.4069f32, 110.0, 146.83] {
        let mut sig = vec![0.0f32; (2.5 * SR) as usize];
        hum(&mut sig, db(-26.0));
        pluck(&mut sig, hz, 0.5, 0.5);
        let frames = run(&sig, GateConfig::guitar());
        let p = published(&frames);
        assert!(!p.is_empty(), "{hz}: no reading");
        let err = cents(median(p), hz).abs();
        assert!(err <= tol(hz), "{hz}: {err:.2} cents");
    }
}

/// G8: white noise 15 dB below the pluck: still read, within the band plus 3 cents.
#[test]
fn g8_a_pluck_in_white_noise_is_read() {
    for hz in [82.4069f32, 110.0, 246.94, 659.26] {
        let (m, _) = pluck_case(hz, -24.0, 41);
        let m = m.unwrap_or_else(|| panic!("{hz}: no reading"));
        assert!(cents(m, hz).abs() <= tol(hz) + 3.0, "{hz}: {m}");
    }
}

/// G9: transients (a knock, a click) are not periodic and give no reading.
#[test]
fn g9_clicks_give_no_reading() {
    let mut sig = vec![0.0f32; (4.0 * SR) as usize];
    add_noise(&mut sig, db(-60.0), 51);
    let mut n = Noise(52);
    for k in 0..6 {
        let s0 = ((0.5 + 0.6 * k as f32) * SR) as usize;
        for i in 0..(0.01 * SR) as usize {
            let t = i as f32 / SR;
            sig[s0 + i] += 0.8 * (-400.0 * t).exp() * n.next();
        }
    }
    let frames = run(&sig, GateConfig::guitar());
    assert!(published(&frames).is_empty(), "{:?}", published(&frames));
}

/// G10: the next pluck on another string is followed, and the old one released.
#[test]
fn g10_successive_strings_are_followed() {
    let mut sig = vec![0.0f32; (4.0 * SR) as usize];
    add_noise(&mut sig, db(-70.0), 61);
    pluck(&mut sig, 110.0, 0.5, 0.5);
    pluck(&mut sig, 146.8324, 2.0, 0.5);
    let frames = run(&sig, GateConfig::guitar());
    let first: Vec<f32> = frames
        .iter()
        .filter(|f| f.t > 0.7 && f.t < 1.9)
        .filter_map(|f| f.hz)
        .collect();
    let second: Vec<f32> = frames
        .iter()
        .filter(|f| f.t > 2.2)
        .filter_map(|f| f.hz)
        .collect();
    assert!(cents(median(first), 110.0).abs() <= 5.0);
    assert!(cents(median(second), 146.8324).abs() <= 2.0);
}

/// G11: the high-pass passes the lowest string and removes DC and rumble.
#[test]
fn g11_highpass_response() {
    let gain = |hz: f32| {
        let mut hp = HighPass::new(45.0, SR);
        let n = (2.0 * SR) as usize;
        let mut peak = 0.0f32;
        for i in 0..n {
            let y = hp.process((2.0 * PI * hz * i as f32 / SR).sin());
            if i > n / 2 {
                peak = peak.max(y.abs());
            }
        }
        20.0 * peak.log10()
    };
    // Butterworth at 45 Hz: -3 dB at the corner, flat on the strings.
    assert!((gain(45.0) + 3.0).abs() < 0.3, "{}", gain(45.0));
    assert!(gain(73.42) > -1.2, "D2 {}", gain(73.42));
    assert!(gain(82.41) > -0.8, "E2 {}", gain(82.41));
    assert!(gain(20.0) < -13.0, "20 Hz {}", gain(20.0));
    let mut hp = HighPass::new(45.0, SR);
    let mut y = 0.0;
    for _ in 0..(SR as usize) {
        y = hp.process(0.5);
    }
    assert!(y.abs() < 1e-4, "DC left: {y}");
    // An out-of-range corner passes the signal through.
    let mut pass = HighPass::new(0.0, SR);
    assert_eq!(pass.process(0.25), 0.25);
}
