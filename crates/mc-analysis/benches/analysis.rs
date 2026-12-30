//! Throughput of the analysis pipeline (ADR-048): `cargo bench -p mc-analysis`.

use criterion::{Criterion, criterion_group, criterion_main};
use mc_analysis::{NoteConfig, TrackerConfig, estimate_key, segment_notes, track_pitch};
use std::f32::consts::PI;
use std::hint::black_box;

fn melody(sr: f32, secs: f32) -> Vec<f32> {
    let n = (secs * sr) as usize;
    let mut phase = 0.0f32;
    (0..n)
        .map(|i| {
            let t = i as f32 / sr;
            let key = [60.0f32, 62.0, 64.0, 65.0, 67.0, 69.0, 71.0, 72.0][(t / 0.4) as usize % 8];
            let f = 440.0 * 2f32.powf((key - 69.0) / 12.0);
            phase += 2.0 * PI * f / sr;
            0.4 * (phase.sin() + 0.5 * (2.0 * phase).sin())
        })
        .collect()
}

fn bench(c: &mut Criterion) {
    let sr = 48_000.0;
    let sig = melody(sr, 10.0);
    let config = TrackerConfig::voice(sr);
    c.bench_function("track_pitch 10 s at 48 kHz", |b| {
        b.iter(|| track_pitch(black_box(&sig), &config).unwrap())
    });
    let track = track_pitch(&sig, &config).unwrap();
    c.bench_function("segment_notes 10 s", |b| {
        b.iter(|| segment_notes(black_box(&track), &NoteConfig::voice()))
    });
    let notes = segment_notes(&track, &NoteConfig::voice());
    c.bench_function("estimate_key", |b| {
        b.iter(|| estimate_key(black_box(&notes)))
    });
}

criterion_group!(benches, bench);
criterion_main!(benches);
