use crate::AnalysisError;
use mc_dsp::{DetectorConfig, HighPass, PitchDetector};

/// Pitch tracking settings. [`TrackerConfig::voice`] gives the defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrackerConfig {
    pub sample_rate: f32,
    /// Analysis window in samples (at least 256).
    pub window: usize,
    /// Step between windows in samples (1..=window).
    pub hop: usize,
    /// Lowest and highest fundamental searched, in Hz.
    pub min_hz: f32,
    pub max_hz: f32,
    /// Least detector clarity for a voiced frame (0..=1).
    pub clarity_gate: f32,
    /// Frames quieter than this (dBFS, after the high-pass) are unvoiced.
    pub silence_db: f32,
    /// High-pass corner applied to the input, in Hz; 0 turns it off.
    pub highpass_hz: f32,
}

impl TrackerConfig {
    /// Singing voice defaults: about 40 ms windows (the next power of two), a quarter
    /// window hop, 65 Hz (C2, a low bass) to 1100 Hz (C#6, above a soprano's high C),
    /// clarity 0.7, silence below -50 dBFS, and a 50 Hz high-pass against hum and DC.
    pub fn voice(sample_rate: f32) -> Self {
        let window = ((0.04 * sample_rate).ceil().max(256.0) as usize).next_power_of_two();
        TrackerConfig {
            sample_rate,
            window,
            hop: window / 4,
            min_hz: 65.0,
            max_hz: 1100.0,
            clarity_gate: 0.7,
            silence_db: -50.0,
            highpass_hz: 50.0,
        }
    }

    fn validate(&self) -> Result<(), AnalysisError> {
        let sr = self.sample_rate;
        if !(sr.is_finite() && (8_000.0..=192_000.0).contains(&sr)) {
            return Err(AnalysisError::SampleRate(sr));
        }
        let bad = |m: &str| Err(AnalysisError::Config(m.to_string()));
        if self.window < 256 {
            return bad("window must be at least 256 samples");
        }
        if self.hop == 0 || self.hop > self.window {
            return bad("hop must be 1..=window");
        }
        if !(self.min_hz.is_finite() && self.max_hz.is_finite())
            || self.min_hz <= 0.0
            || self.max_hz <= self.min_hz
            || self.max_hz >= sr / 2.0
        {
            return bad("0 < min_hz < max_hz < sample_rate / 2 is required");
        }
        // MPM needs at least two periods of the lowest pitch in a window.
        if sr / self.min_hz * 2.0 > self.window as f32 {
            return bad("the window must hold two periods of min_hz");
        }
        if !(0.0..=1.0).contains(&self.clarity_gate) {
            return bad("clarity_gate must be in 0..=1");
        }
        if !self.silence_db.is_finite() || !self.highpass_hz.is_finite() || self.highpass_hz < 0.0 {
            return bad("silence_db and highpass_hz must be finite, highpass_hz >= 0");
        }
        Ok(())
    }
}

/// One analysis window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PitchFrame {
    /// Time of the window's centre, in seconds from the first sample.
    pub time: f64,
    /// Fundamental frequency, or `None` (unvoiced: silent, noisy or unclear).
    pub hz: Option<f32>,
    /// Detector clarity 0..=1, also for unvoiced frames.
    pub clarity: f32,
    /// RMS level of the window in dBFS (after the high-pass), at least -120.
    pub level_db: f32,
}

/// The frames of a whole signal.
#[derive(Clone, Debug, PartialEq)]
pub struct PitchTrack {
    pub config: TrackerConfig,
    pub frames: Vec<PitchFrame>,
}

impl PitchTrack {
    /// Seconds between frames.
    pub fn hop_seconds(&self) -> f64 {
        self.config.hop as f64 / f64::from(self.config.sample_rate)
    }

    /// Seconds of voiced frames (frames times the hop).
    pub fn voiced_seconds(&self) -> f64 {
        self.frames.iter().filter(|f| f.hz.is_some()).count() as f64 * self.hop_seconds()
    }
}

/// A streaming pitch tracker for recording workflows: push blocks of samples as they
/// arrive, get a frame each hop. Allocation-free after [`PitchTracker::new`]. Latency of
/// a frame: half a window after its centre, plus up to one hop.
pub struct PitchTracker {
    config: TrackerConfig,
    detector: PitchDetector,
    highpass: HighPass,
    ring: Vec<f32>,
    frame: Vec<f32>,
    write: usize,
    filled: usize,
    since_hop: usize,
    consumed: u64,
}

impl std::fmt::Debug for PitchTracker {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PitchTracker")
            .field("config", &self.config)
            .field("consumed", &self.consumed)
            .finish_non_exhaustive()
    }
}

impl PitchTracker {
    pub fn new(config: TrackerConfig) -> Result<Self, AnalysisError> {
        config.validate()?;
        let detector = PitchDetector::new(DetectorConfig {
            window: config.window,
            sample_rate: config.sample_rate,
            min_hz: config.min_hz,
            max_hz: config.max_hz,
            clarity_gate: config.clarity_gate,
            // The level gate is applied here in dB; the detector's own floor is off.
            silence_floor: 0.0,
        });
        Ok(PitchTracker {
            config,
            detector,
            highpass: HighPass::new(config.highpass_hz, config.sample_rate),
            ring: vec![0.0; config.window],
            frame: vec![0.0; config.window],
            write: 0,
            filled: 0,
            since_hop: 0,
            consumed: 0,
        })
    }

    pub fn config(&self) -> &TrackerConfig {
        &self.config
    }

    /// Feeds `samples` and calls `emit` for every completed frame, in order. A NaN or
    /// infinite sample is an error, and nothing after it is consumed.
    pub fn push(
        &mut self,
        samples: &[f32],
        mut emit: impl FnMut(PitchFrame),
    ) -> Result<(), AnalysisError> {
        let n = self.config.window;
        for (i, &s) in samples.iter().enumerate() {
            if !s.is_finite() {
                return Err(AnalysisError::NonFinite(self.consumed as usize + i));
            }
        }
        for &s in samples {
            self.ring[self.write] = self.highpass.process(s);
            self.write = (self.write + 1) % n;
            self.consumed += 1;
            if self.filled < n {
                self.filled += 1;
                if self.filled < n {
                    continue;
                }
                // The first full window is a frame; the hop counts from here.
                self.since_hop = self.config.hop;
            }
            self.since_hop += 1;
            if self.since_hop >= self.config.hop {
                self.since_hop = 0;
                emit(self.analyse());
            }
        }
        Ok(())
    }

    fn analyse(&mut self) -> PitchFrame {
        let n = self.config.window;
        // Oldest sample first.
        let (tail, head) = self.ring.split_at(self.write);
        self.frame[..head.len()].copy_from_slice(head);
        self.frame[head.len()..].copy_from_slice(tail);
        let rms = PitchDetector::rms(&self.frame);
        let level_db = if rms > 0.0 {
            (20.0 * rms.log10()).max(-120.0)
        } else {
            -120.0
        };
        let start = self.consumed - n as u64;
        let time = (start as f64 + n as f64 / 2.0) / f64::from(self.config.sample_rate);
        if level_db < self.config.silence_db {
            return PitchFrame {
                time,
                hz: None,
                clarity: 0.0,
                level_db,
            };
        }
        let est = self.detector.process(&self.frame);
        PitchFrame {
            time,
            hz: est.hz,
            clarity: est.clarity,
            level_db,
        }
    }
}

/// Tracks the pitch of a whole mono signal. An input shorter than one window gives an
/// empty track.
pub fn track_pitch(samples: &[f32], config: &TrackerConfig) -> Result<PitchTrack, AnalysisError> {
    let mut tracker = PitchTracker::new(*config)?;
    let expected = if samples.len() >= config.window {
        (samples.len() - config.window) / config.hop + 1
    } else {
        0
    };
    let mut frames = Vec::with_capacity(expected);
    tracker.push(samples, |f| frames.push(f))?;
    Ok(PitchTrack {
        config: *config,
        frames,
    })
}
