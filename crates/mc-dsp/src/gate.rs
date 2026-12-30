//! Input conditioning and a reading gate for the tuner (ADR-047).
//!
//! The detector ([`crate::PitchDetector`]) answers "is this window periodic, and at
//! what lag". Steady background noise can be periodic too: on the Android phone a
//! passing motorbike reached clarity 0.87 (ADR-044 P7). This module adds what tells a
//! plucked or bowed note from that, without touching the frequency itself:
//!
//! - [`HighPass`]: a second-order Butterworth high-pass (default 45 Hz) that removes DC
//!   and rumble below the lowest string. Its phase shift does not change a period, so
//!   it moves no frequency.
//! - [`TunerGate`]: a state machine over successive windows.
//!   - *Closed*: tracks the noise floor. It opens only on an **onset**: the level rises
//!     by at least `onset_db` within `onset_frames`, to at least `open_db` above the
//!     floor. Noise that swells slowly (traffic, an engine) never opens it.
//!   - *Armed*: waits up to `arm_frames` for `stable_frames` estimates within
//!     `stable_cents` of their median.
//!   - *Locked*: publishes each estimate that stays within `track_cents` of the last
//!     published one and within `drift_cents` of the pitch it locked on, while the
//!     level stays `close_db` above the floor. Up to `hold_frames` missing or jumping
//!     estimates are tolerated; a drift beyond `drift_cents` closes. A new onset
//!     re-arms (and so re-anchors).
//!     The floor is frozen while locked, so a sustained note (or a calibrated tone)
//!     keeps the lock.
//!
//! A published frequency is always the detector's own estimate for that window; the
//! gate only decides whether to publish it. Allocation-free after `new`; no clocks
//! (the caller passes the frame period), no I/O; wasm-compatible (FF-04).

use crate::Estimate;

/// Most estimates the stability check can compare (`stable_frames` is clamped to it).
pub const MAX_STABLE_FRAMES: usize = 8;
/// Most frames of level history for the onset check (`onset_frames` is clamped to it).
pub const MAX_ONSET_FRAMES: usize = 16;

/// Second-order Butterworth high-pass (RBJ biquad, Q = 1/sqrt(2)), direct form I.
#[derive(Clone, Copy, Debug)]
pub struct HighPass {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl HighPass {
    /// A high-pass at `corner_hz` for `sample_rate`. A corner at or below 0, or at or
    /// above Nyquist, gives a pass-through filter.
    pub fn new(corner_hz: f32, sample_rate: f32) -> Self {
        let pass = HighPass {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        };
        if !(corner_hz > 0.0 && corner_hz < sample_rate / 2.0) {
            return pass;
        }
        // Coefficients in f64: at 45 Hz / 48 kHz the poles sit close to 1.
        let w = 2.0 * std::f64::consts::PI * f64::from(corner_hz) / f64::from(sample_rate);
        let alpha = w.sin() / (2.0 * std::f64::consts::FRAC_1_SQRT_2);
        let cos = w.cos();
        let a0 = 1.0 + alpha;
        HighPass {
            b0: ((1.0 + cos) / 2.0 / a0) as f32,
            b1: (-(1.0 + cos) / a0) as f32,
            b2: ((1.0 + cos) / 2.0 / a0) as f32,
            a1: (-2.0 * cos / a0) as f32,
            a2: ((1.0 - alpha) / a0) as f32,
            ..pass
        }
    }

    /// Filters one sample.
    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        // Flush denormals so a long silence does not slow the loop.
        self.y1 = if y.abs() < 1e-30 { 0.0 } else { y };
        self.y1
    }

    /// Filters `samples` in place.
    pub fn process_slice(&mut self, samples: &mut [f32]) {
        for s in samples {
            *s = self.process(*s);
        }
    }

    pub fn reset(&mut self) {
        self.x1 = 0.0;
        self.x2 = 0.0;
        self.y1 = 0.0;
        self.y2 = 0.0;
    }
}

/// Gate settings (ADR-047). [`GateConfig::guitar`] holds the defaults the tests use.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GateConfig {
    /// High-pass corner for [`HighPass`] (the caller builds the filter).
    pub highpass_hz: f32,
    /// Rise that counts as an onset, in dB.
    pub onset_db: f32,
    /// Window of the onset check, in frames (clamped to [`MAX_ONSET_FRAMES`]).
    pub onset_frames: usize,
    /// Level above the noise floor needed to open, in dB.
    pub open_db: f32,
    /// Level above the floor needed to stay locked, in dB (hysteresis below `open_db`).
    pub close_db: f32,
    /// Estimates that must agree before the first reading (clamped to
    /// [`MAX_STABLE_FRAMES`], at least 1).
    pub stable_frames: usize,
    /// Agreement band of the stability check, in cents around the median.
    pub stable_cents: f32,
    /// Frames to wait for stability after an onset.
    pub arm_frames: usize,
    /// Largest change between published readings while locked, in cents.
    pub track_cents: f32,
    /// Largest distance from the pitch the gate locked on, in cents. A string being
    /// tuned moves less than this per pluck; a reading that drifts further belongs to
    /// something else (the decaying note pulled toward steady noise), so the gate closes.
    pub drift_cents: f32,
    /// Missing or jumping estimates tolerated while locked.
    pub hold_frames: usize,
    /// How fast the floor rises while closed, in dB per second (it falls at once).
    pub floor_rise_db_per_s: f32,
    /// Levels below this (dBFS) count as silence for the floor.
    pub min_level_db: f32,
}

impl GateConfig {
    /// Defaults for a guitar at the tuner's hop (about 10.7 ms at 512 / 48 kHz).
    pub fn guitar() -> Self {
        GateConfig {
            highpass_hz: 45.0,
            onset_db: 9.0,
            onset_frames: 5,
            open_db: 10.0,
            close_db: 8.0,
            stable_frames: 3,
            stable_cents: 30.0,
            arm_frames: 30,
            track_cents: 25.0,
            drift_cents: 50.0,
            hold_frames: 4,
            floor_rise_db_per_s: 6.0,
            min_level_db: -90.0,
        }
    }
}

/// Where the gate is (for diagnostics and the UI).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GateState {
    Closed,
    Armed,
    Locked,
}

/// The gate's answer for one window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GatedReading {
    /// The detector's estimate for this window when the gate publishes it.
    pub hz: Option<f32>,
    /// The detector's clarity, unchanged.
    pub clarity: f32,
    pub state: GateState,
}

/// The reading gate (see the module documentation).
#[derive(Clone, Debug)]
pub struct TunerGate {
    config: GateConfig,
    state: GateState,
    floor_db: Option<f32>,
    levels: [f32; MAX_ONSET_FRAMES],
    level_count: usize,
    level_next: usize,
    recent: [f32; MAX_STABLE_FRAMES],
    recent_count: usize,
    armed_for: usize,
    misses: usize,
    last: f32,
    anchor: f32,
}

impl TunerGate {
    pub fn new(config: GateConfig) -> Self {
        TunerGate {
            config,
            state: GateState::Closed,
            floor_db: None,
            levels: [0.0; MAX_ONSET_FRAMES],
            level_count: 0,
            level_next: 0,
            recent: [0.0; MAX_STABLE_FRAMES],
            recent_count: 0,
            armed_for: 0,
            misses: 0,
            last: 0.0,
            anchor: 0.0,
        }
    }

    pub fn config(&self) -> &GateConfig {
        &self.config
    }

    pub fn state(&self) -> GateState {
        self.state
    }

    /// The tracked noise floor in dBFS (`None` before the first window).
    pub fn floor_db(&self) -> Option<f32> {
        self.floor_db
    }

    /// Forgets everything (a new input stream).
    pub fn reset(&mut self) {
        *self = TunerGate::new(self.config);
    }

    /// One window: its RMS (after the high-pass), the detector's estimate, and the frame
    /// period in seconds (hop / sample rate).
    pub fn update(&mut self, rms: f32, estimate: Estimate, frame_seconds: f32) -> GatedReading {
        let c = self.config;
        let level = level_db(rms, c.min_level_db);
        let onset = self.onset(level);
        let floor = *self.floor_db.get_or_insert(level);
        let above = level - floor;

        // A new onset (re)arms the gate, also while locked (the next pluck).
        if onset && above >= c.open_db {
            self.state = GateState::Armed;
            self.armed_for = 0;
            self.recent_count = 0;
        }
        let out = match self.state {
            GateState::Closed => None,
            GateState::Armed => self.armed(estimate, above),
            GateState::Locked => self.locked(estimate, above),
        };
        // The floor follows the level while nothing is locked: down at once, up
        // slowly. Frozen while locked, so a held note keeps the lock.
        if self.state != GateState::Locked {
            let risen = floor + c.floor_rise_db_per_s * frame_seconds.max(0.0);
            self.floor_db = Some(level.min(risen));
        }
        self.push_level(level);
        GatedReading {
            hz: out,
            clarity: estimate.clarity,
            state: self.state,
        }
    }

    fn armed(&mut self, estimate: Estimate, above: f32) -> Option<f32> {
        let c = self.config;
        self.armed_for += 1;
        if self.armed_for > c.arm_frames || above < c.close_db {
            self.close();
            return None;
        }
        let hz = estimate.hz.filter(|h| h.is_finite() && *h > 0.0)?;
        let n = c.stable_frames.clamp(1, MAX_STABLE_FRAMES);
        if self.recent_count < n {
            self.recent[self.recent_count] = hz;
            self.recent_count += 1;
        } else {
            self.recent.copy_within(1..n, 0);
            self.recent[n - 1] = hz;
        }
        if self.recent_count < n {
            return None;
        }
        // The median of a copy: `recent` keeps its time order for the next shift.
        let mut sorted = [0.0f32; MAX_STABLE_FRAMES];
        sorted[..n].copy_from_slice(&self.recent[..n]);
        let median = median_of(&mut sorted[..n]);
        if self.recent[..n]
            .iter()
            .all(|h| crate::cents(*h, median).abs() <= c.stable_cents)
        {
            self.state = GateState::Locked;
            self.misses = 0;
            self.last = hz;
            self.anchor = median;
            return Some(hz);
        }
        None
    }

    fn locked(&mut self, estimate: Estimate, above: f32) -> Option<f32> {
        let c = self.config;
        if above < c.close_db {
            self.close();
            return None;
        }
        let hz = estimate.hz.filter(|h| h.is_finite() && *h > 0.0);
        if hz.is_some_and(|h| crate::cents(h, self.anchor).abs() > c.drift_cents) {
            self.close();
            return None;
        }
        match hz {
            Some(hz) if crate::cents(hz, self.last).abs() <= c.track_cents => {
                self.misses = 0;
                self.last = hz;
                Some(hz)
            }
            _ => {
                self.misses += 1;
                if self.misses > c.hold_frames {
                    self.close();
                }
                None
            }
        }
    }

    fn close(&mut self) {
        self.state = GateState::Closed;
        self.recent_count = 0;
        self.armed_for = 0;
        self.misses = 0;
    }

    /// True when `level` is at least `onset_db` above the lowest level of the last
    /// `onset_frames` windows.
    fn onset(&self, level: f32) -> bool {
        let n = self
            .config
            .onset_frames
            .clamp(1, MAX_ONSET_FRAMES)
            .min(self.level_count);
        if n == 0 {
            return false;
        }
        let mut lowest = f32::MAX;
        for k in 0..n {
            let i = (self.level_next + MAX_ONSET_FRAMES - 1 - k) % MAX_ONSET_FRAMES;
            lowest = lowest.min(self.levels[i]);
        }
        level - lowest >= self.config.onset_db
    }

    fn push_level(&mut self, level: f32) {
        self.levels[self.level_next] = level;
        self.level_next = (self.level_next + 1) % MAX_ONSET_FRAMES;
        self.level_count = (self.level_count + 1).min(MAX_ONSET_FRAMES);
    }
}

/// RMS in dBFS, floored at `min_db`.
fn level_db(rms: f32, min_db: f32) -> f32 {
    if rms > 0.0 && rms.is_finite() {
        (20.0 * rms.log10()).max(min_db)
    } else {
        min_db
    }
}

/// Median of a small slice, sorted in place (insertion sort; no allocation).
fn median_of(v: &mut [f32]) -> f32 {
    for i in 1..v.len() {
        let mut j = i;
        while j > 0 && v[j - 1] > v[j] {
            v.swap(j - 1, j);
            j -= 1;
        }
    }
    v[v.len() / 2]
}
