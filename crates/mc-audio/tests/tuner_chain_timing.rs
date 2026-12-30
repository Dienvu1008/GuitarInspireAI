//! ADR-047: time per window of the tuner chain (high-pass, MPM detector, reading gate),
//! release build: `cargo test -p mc-audio --release --test tuner_chain_timing -- --ignored --nocapture`.
//! Lives here because domain crates take no clock (FF-03); the chain itself is `mc-dsp`.

use mc_dsp::{DetectorConfig, GateConfig, HighPass, PitchDetector, TunerGate};
use std::f32::consts::PI;
use std::time::Instant;

#[test]
#[ignore = "timing; run in release on the reference machine"]
fn tuner_chain_time_per_window() {
    let sr = 48_000.0f32;
    let n = (10.0 * sr) as usize;
    let signal: Vec<f32> = (0..n)
        .map(|i| 0.3 * (2.0 * PI * 110.0 * i as f32 / sr).sin())
        .collect();
    let config = DetectorConfig::guitar(sr);
    let (window, hop) = (config.window, config.window / 4);
    let mut det = PitchDetector::new(config);
    let mut hp = HighPass::new(45.0, sr);
    let mut gate = TunerGate::new(GateConfig::guitar());
    let mut frame = vec![0.0f32; window];
    let mut windows = 0usize;
    let start = Instant::now();
    let mut pos = 0;
    while pos + window <= n {
        for (f, s) in frame.iter_mut().zip(&signal[pos..pos + window]) {
            *f = hp.process(*s);
        }
        let est = det.process(&frame);
        std::hint::black_box(gate.update(PitchDetector::rms(&frame), est, hop as f32 / sr));
        windows += 1;
        pos += hop;
    }
    let per = start.elapsed().as_secs_f64() * 1e6 / windows as f64;
    println!(
        "{windows} windows, {per:.1} us per window; one hop is {:.0} us",
        hop as f64 / f64::from(sr) * 1e6
    );
}
