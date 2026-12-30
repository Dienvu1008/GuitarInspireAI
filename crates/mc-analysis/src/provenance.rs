use crate::{NoteConfig, TrackerConfig};

/// Where an analysis result came from (ADR-013): the producer, its version, and hashes
/// of the input samples and of every parameter. Equal input and settings give equal
/// values on every platform, so a result can be traced and reproduced. The generic
/// `Candidate<T>` of ADR-013 is not in this crate; it can carry this value unchanged.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Provenance {
    pub producer: &'static str,
    pub version: &'static str,
    /// FNV-1a 64 over the samples' bit patterns, little-endian.
    pub source_hash: u64,
    /// FNV-1a 64 over the tracker and note settings' bit patterns.
    pub parameters_hash: u64,
}

/// The provenance of an analysis of `samples` with these settings.
pub fn provenance(samples: &[f32], tracker: &TrackerConfig, notes: &NoteConfig) -> Provenance {
    let mut source = Fnv::new();
    for s in samples {
        source.write(&s.to_bits().to_le_bytes());
    }
    let mut params = Fnv::new();
    for v in [
        tracker.sample_rate,
        tracker.min_hz,
        tracker.max_hz,
        tracker.clarity_gate,
        tracker.silence_db,
        tracker.highpass_hz,
        notes.split_cents,
    ] {
        params.write(&v.to_bits().to_le_bytes());
    }
    for v in [tracker.window as u64, tracker.hop as u64] {
        params.write(&v.to_le_bytes());
    }
    for v in [
        notes.min_note_s,
        notes.max_gap_s,
        notes.smooth_s,
        notes.split_hold_s,
    ] {
        params.write(&v.to_bits().to_le_bytes());
    }
    Provenance {
        producer: env!("CARGO_PKG_NAME"),
        version: env!("CARGO_PKG_VERSION"),
        source_hash: source.0,
        parameters_hash: params.0,
    }
}

struct Fnv(u64);

impl Fnv {
    fn new() -> Self {
        Fnv(0xcbf2_9ce4_8422_2325)
    }

    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.0 ^= u64::from(*b);
            self.0 = self.0.wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}
