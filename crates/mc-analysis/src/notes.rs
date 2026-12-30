use crate::{PitchTrack, hz_to_midi};

/// Note segmentation settings. [`NoteConfig::voice`] gives the defaults.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NoteConfig {
    /// Shortest note kept, in seconds.
    pub min_note_s: f64,
    /// Unvoiced time that ends a note, in seconds.
    pub max_gap_s: f64,
    /// Length of the moving median that removes single-frame octave errors and smooths
    /// vibrato, in seconds.
    pub smooth_s: f64,
    /// Distance of the smoothed pitch from the note's pitch that starts a new note, in
    /// cents. Wider than a normal vibrato (about ±50 cents), narrower than a semitone
    /// step plus vibrato.
    pub split_cents: f32,
    /// How long the pitch must stay past `split_cents` to split, in seconds.
    pub split_hold_s: f64,
}

impl NoteConfig {
    pub fn voice() -> Self {
        NoteConfig {
            min_note_s: 0.08,
            max_gap_s: 0.04,
            smooth_s: 0.12,
            split_cents: 70.0,
            split_hold_s: 0.05,
        }
    }
}

/// One sung (or played) note found in a pitch track.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SungNote {
    /// Onset and offset, in seconds (frame centres).
    pub start: f64,
    pub end: f64,
    /// Median pitch as a fractional MIDI number (69.0 = A4).
    pub midi: f32,
    /// Spread of the pitch inside the note, in cents (the median absolute deviation):
    /// small for a held note, larger with vibrato, large in a glide.
    pub spread_cents: f32,
    /// 0..=1: the mean clarity times the share of voiced frames, lowered by a large
    /// spread. A glide or a breathy note is reported, with a low confidence.
    pub confidence: f32,
}

impl SungNote {
    pub fn duration(&self) -> f64 {
        self.end - self.start
    }

    /// The nearest equal-tempered note and the offset from it in cents.
    pub fn nearest(&self) -> (u8, f32) {
        let n = self.midi.round().clamp(0.0, 127.0);
        (n as u8, (self.midi - n) * 100.0)
    }
}

/// Notes of a pitch track, in time order. Frames are first smoothed with a moving median
/// (in MIDI units), then grouped: a note runs while frames are voiced (gaps up to
/// `max_gap_s` are bridged) and the smoothed pitch stays within `split_cents` of the
/// note's running median; a pitch held past that for `split_hold_s` starts a new note.
pub fn segment_notes(track: &PitchTrack, config: &NoteConfig) -> Vec<SungNote> {
    let hop = track.hop_seconds();
    let frames = &track.frames;
    if frames.is_empty() || hop <= 0.0 {
        return Vec::new();
    }
    let raw: Vec<Option<f32>> = frames.iter().map(|f| f.hz.map(hz_to_midi)).collect();
    let smooth = moving_median(&raw, ((config.smooth_s / hop).round() as usize).max(1));
    let max_gap = (config.max_gap_s / hop).round() as usize;
    let hold = ((config.split_hold_s / hop).round() as usize).max(1);

    let mut notes = Vec::new();
    let mut current: Option<Building> = None;
    let mut gap = 0usize;
    for (i, p) in smooth.iter().enumerate() {
        match (p, current.as_mut()) {
            (Some(p), None) => current = Some(Building::new(i, *p)),
            (Some(p), Some(b)) => {
                gap = 0;
                let centre = b.centre();
                if (p - centre).abs() * 100.0 > config.split_cents {
                    b.away += 1;
                    if b.away >= hold {
                        // The note ended where the pitch left it.
                        let split = i + 1 - b.away;
                        let done = current.take().expect("some");
                        finish(&mut notes, done, split, track, config);
                        let mut next = Building::new(split, smooth[split].unwrap_or(*p));
                        for (k, q) in smooth.iter().enumerate().take(i + 1).skip(split + 1) {
                            if let Some(q) = q {
                                next.push(k, *q);
                            }
                        }
                        current = Some(next);
                    }
                } else {
                    b.away = 0;
                    b.push(i, *p);
                }
            }
            (None, Some(_)) => {
                gap += 1;
                if gap > max_gap {
                    let done = current.take().expect("some");
                    let end = done.last + 1;
                    finish(&mut notes, done, end, track, config);
                    gap = 0;
                }
            }
            (None, None) => {}
        }
    }
    if let Some(done) = current {
        let end = done.last + 1;
        finish(&mut notes, done, end, track, config);
    }
    notes
}

/// Notes as melody candidates (ADR-013): analysis output that becomes score content only
/// through `AcceptCandidate` (GR-04). Rounded to the nearest note; the offset and the
/// confidence come along so the user can judge them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MelodyCandidate {
    pub start: f64,
    pub duration: f64,
    pub midi: u8,
    pub cents: f32,
    pub confidence: f32,
}

/// The notes with confidence at least `min_confidence`, as candidates.
pub fn melody_candidates(notes: &[SungNote], min_confidence: f32) -> Vec<MelodyCandidate> {
    notes
        .iter()
        .filter(|n| n.confidence >= min_confidence)
        .map(|n| {
            let (midi, cents) = n.nearest();
            MelodyCandidate {
                start: n.start,
                duration: n.duration(),
                midi,
                cents,
                confidence: n.confidence,
            }
        })
        .collect()
}

struct Building {
    first: usize,
    last: usize,
    pitches: Vec<f32>,
    away: usize,
}

impl Building {
    fn new(i: usize, p: f32) -> Self {
        Building {
            first: i,
            last: i,
            pitches: vec![p],
            away: 0,
        }
    }

    fn push(&mut self, i: usize, p: f32) {
        self.last = i;
        self.pitches.push(p);
    }

    /// The running median of the note so far (over at most the last 64 frames, so a
    /// slow drift is followed and the cost stays bounded).
    fn centre(&self) -> f32 {
        let from = self.pitches.len().saturating_sub(64);
        median(&self.pitches[from..])
    }
}

/// Closes a note over frames `b.first..end` of `track`, if it is long enough.
fn finish(
    notes: &mut Vec<SungNote>,
    b: Building,
    end: usize,
    track: &PitchTrack,
    config: &NoteConfig,
) {
    let hop = track.hop_seconds();
    let frames = &track.frames[b.first..end.min(track.frames.len())];
    if frames.is_empty() {
        return;
    }
    let duration = frames.len() as f64 * hop;
    if duration < config.min_note_s {
        return;
    }
    let raw: Vec<f32> = frames.iter().filter_map(|f| f.hz.map(hz_to_midi)).collect();
    if raw.is_empty() {
        return;
    }
    let midi = median(&raw);
    let deviations: Vec<f32> = raw.iter().map(|p| (p - midi).abs() * 100.0).collect();
    let spread = median(&deviations);
    let voiced = raw.len() as f32 / frames.len() as f32;
    let clarity = frames
        .iter()
        .filter(|f| f.hz.is_some())
        .map(|f| f.clarity)
        .sum::<f32>()
        / raw.len() as f32;
    // A spread of 50 cents (a wide vibrato) costs a quarter of the confidence; a glide
    // spreading 200 cents or more keeps none of it.
    let steadiness = (1.0 - spread / 200.0).clamp(0.0, 1.0);
    let start = frames[0].time;
    notes.push(SungNote {
        start,
        end: start + duration,
        midi,
        spread_cents: spread,
        confidence: (clarity * voiced * steadiness).clamp(0.0, 1.0),
    });
}

/// Moving median over `len` frames (centred) of the voiced values; an unvoiced frame
/// stays unvoiced, and only voiced neighbours count.
fn moving_median(values: &[Option<f32>], len: usize) -> Vec<Option<f32>> {
    let half = len / 2;
    let mut scratch = Vec::with_capacity(len + 1);
    values
        .iter()
        .enumerate()
        .map(|(i, v)| {
            v.map(|own| {
                scratch.clear();
                let lo = i.saturating_sub(half);
                let hi = (i + half + 1).min(values.len());
                scratch.extend(values[lo..hi].iter().flatten().copied());
                if scratch.is_empty() {
                    own
                } else {
                    median(&scratch)
                }
            })
        })
        .collect()
}

pub(crate) fn median(v: &[f32]) -> f32 {
    let mut s = v.to_vec();
    s.sort_by(f32::total_cmp);
    let n = s.len();
    if n == 0 {
        return f32::NAN;
    }
    if n % 2 == 1 {
        s[n / 2]
    } else {
        (s[n / 2 - 1] + s[n / 2]) / 2.0
    }
}
