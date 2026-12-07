//! DTOs exchanged with Dart (interop-architecture section 7). Plain values only; ids and
//! counters are `i64` (maps to Dart `int`; `u64` would map to `BigInt`, ADR-005
//! amendment 2). Conversions into application types live here; every musical rule is
//! checked by the core, never by this module.

use mc_app::types::{BeatId, NoteEffects, NoteId, Stroke, TrackId};
use mc_app::{
    BeatAddress, ClipBeat, ClipNote, CommandError, DurationSpec, InstrumentSpecInput, OpenError,
    SaveError,
};

/// Error returned to Dart. `rule` is the domain rule id when one applies (for example
/// `H-04`), otherwise a short category such as `save` or `layout`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApiError {
    pub rule: String,
    pub message: String,
}

impl ApiError {
    pub(crate) fn new(rule: &str, message: impl Into<String>) -> Self {
        ApiError {
            rule: rule.to_string(),
            message: message.into(),
        }
    }
}

impl From<CommandError> for ApiError {
    fn from(e: CommandError) -> Self {
        ApiError::new(e.rule(), e.to_string())
    }
}

impl From<SaveError> for ApiError {
    fn from(e: SaveError) -> Self {
        let rule = match e {
            SaveError::WouldDropUnknownContent { .. } => "U2",
            SaveError::NoLocation => "save-location",
            SaveError::Store(_) => "save",
        };
        ApiError::new(rule, e.to_string())
    }
}

impl From<OpenError> for ApiError {
    fn from(e: OpenError) -> Self {
        let rule = match e {
            OpenError::Store(_) => "open",
            OpenError::Load(_) => "load",
        };
        ApiError::new(rule, e.to_string())
    }
}

pub(crate) fn track_id(raw: i64) -> TrackId {
    TrackId::from_raw(raw as u64)
}

pub(crate) fn note_id(raw: i64) -> NoteId {
    NoteId::from_raw(raw as u64)
}

/// Address of a beat: written location plus its stable id (checked by the core).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BeatAddressDto {
    pub track: i64,
    pub bar: u32,
    pub voice: u32,
    pub beat: i64,
}

impl BeatAddressDto {
    pub(crate) fn to_app(self) -> BeatAddress {
        BeatAddress {
            track: track_id(self.track),
            bar: self.bar as usize,
            voice: self.voice as usize,
            beat: BeatId::from_raw(self.beat as u64),
        }
    }
}

/// Written duration: base exponent (0 whole ... 8), dots, optional tuplet ratio.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DurationDto {
    pub base: u8,
    pub dots: u8,
    /// `actual:normal`, for example 3:2 for a triplet. `None` for no tuplet.
    pub tuplet: Option<TupletDto>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TupletDto {
    pub actual: u8,
    pub normal: u8,
}

impl DurationDto {
    pub(crate) fn to_app(self) -> DurationSpec {
        DurationSpec {
            base: self.base,
            dots: self.dots,
            tuplet: self.tuplet.map(|t| (t.actual, t.normal)),
        }
    }
}

/// Fretted instrument; tuning lists string 1 (highest) first, for example "E4".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstrumentDto {
    pub tuning: Vec<String>,
    pub fret_count: u8,
    pub capo: u8,
}

impl InstrumentDto {
    pub(crate) fn to_app(&self) -> InstrumentSpecInput {
        InstrumentSpecInput {
            tuning: self.tuning.clone(),
            fret_count: self.fret_count,
            capo: self.capo,
        }
    }
}

/// Master bar properties. The key signature is kept as it is in the document.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MasterBarDto {
    pub numerator: u8,
    pub denominator: u8,
    pub pickup: bool,
    pub repeat_start: bool,
    pub repeat_end: Option<u8>,
    pub alternate_endings: Vec<u8>,
    pub marker: Option<String>,
}

/// Every editing command the Phase 3 editor sends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CommandDto {
    InsertMasterBars {
        at: u32,
        count: u32,
    },
    RemoveMasterBars {
        at: u32,
        count: u32,
    },
    SetMasterBar {
        index: u32,
        bar: MasterBarDto,
    },
    /// Offset is `offset_num / offset_den` of a whole note; bpm in quarter notes per minute.
    SetTempo {
        bar: u32,
        offset_num: i64,
        offset_den: i64,
        bpm: u32,
    },
    RemoveTempo {
        bar: u32,
        offset_num: i64,
        offset_den: i64,
    },
    InsertBeat {
        track: i64,
        bar: u32,
        voice: u32,
        index: u32,
        duration: DurationDto,
    },
    RemoveBeat {
        beat: BeatAddressDto,
    },
    SetBeatDuration {
        beat: BeatAddressDto,
        duration: DurationDto,
    },
    SetNote {
        beat: BeatAddressDto,
        string: u8,
        fret: u8,
    },
    RemoveNote {
        beat: BeatAddressDto,
        note: i64,
    },
    SetTie {
        beat: BeatAddressDto,
        note: i64,
        tie: bool,
    },
    /// Every flag of the note (ADR-035): send them all, the ones not changed included.
    SetNoteEffects {
        beat: BeatAddressDto,
        note: i64,
        let_ring: bool,
        dead: bool,
        accent: bool,
        palm_mute: bool,
        string_percussive: bool,
    },
    /// Sets (`Some`) or clears (`None`) the stroke direction of a beat (ADR-035).
    SetBeatStroke {
        beat: BeatAddressDto,
        stroke: Option<StrokeDto>,
    },
    AddVoice {
        track: i64,
        bar: u32,
    },
    RemoveVoice {
        track: i64,
        bar: u32,
        voice: u32,
    },
    /// Moves notes in bars `from_bar..=to_bar` by `delta` frets.
    ShiftFrets {
        track: i64,
        from_bar: u32,
        to_bar: u32,
        delta: i16,
    },
    AddTrack {
        name: String,
        instrument: InstrumentDto,
    },
    RemoveTrack {
        track: i64,
    },
    RenameTrack {
        track: i64,
        name: String,
    },
    SetInstrument {
        track: i64,
        instrument: InstrumentDto,
    },
    MoveTrack {
        track: i64,
        to: u32,
    },
    /// Applies a pattern of the session library (ADR-034 section 7). See
    /// `preview_pattern` for what it would write.
    ApplyPattern {
        args: crate::api::pattern::ApplyPatternDto,
    },
    /// Library commands (ADR-034, 6a-5): each is one undo step and one revision and
    /// changes only the pattern library. A created id is in OutcomeDto.
    NewPattern {
        name: String,
        /// Thumb and fingers (voices 1 and 2); otherwise one strum lane.
        two_lanes: bool,
        length_numerator: i64,
        length_denominator: i64,
        meter: Option<crate::api::pattern_grid::MeterDto>,
    },
    RemovePattern {
        pattern: i64,
    },
    /// One grid edit; see pattern_grid for the view it changes.
    EditPattern {
        pattern: i64,
        edit: crate::api::pattern_grid::GridEditDto,
    },
    DefineGesture {
        name: String,
        strike: crate::api::pattern_grid::GridStrikeDto,
    },
    /// Makes a gesture from the strike of a step and uses it there, in one step.
    GestureFromStep {
        pattern: i64,
        lane: crate::api::pattern_grid::PatternLaneDto,
        index: u32,
        name: String,
    },
    RenameGesture {
        gesture: i64,
        name: String,
    },
    ChangeGesture {
        gesture: i64,
        strike: crate::api::pattern_grid::GridStrikeDto,
    },
    RemoveGesture {
        gesture: i64,
    },
    /// `keep_pitches`: notes keep their sound (frets move); otherwise frets are kept.
    Retune {
        track: i64,
        instrument: InstrumentDto,
        keep_pitches: bool,
    },
    /// Inserts a copied run of beats at `index` of a voice (ADR-030). All or nothing;
    /// one undo step; never creates bars.
    PasteBeats {
        track: i64,
        bar: u32,
        voice: u32,
        index: u32,
        beats: Vec<ClipBeatDto>,
    },
    /// Removes the beats of one voice from (`from_bar`, `from_index`) to (`to_bar`,
    /// `to_index`), both inclusive, possibly across bars (ADR-030 cut).
    RemoveBeats {
        track: i64,
        voice: u32,
        from_bar: u32,
        from_index: u32,
        to_bar: u32,
        to_index: u32,
    },
}

/// Stroke direction of a beat (ADR-035).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrokeDto {
    Down,
    Up,
}

impl StrokeDto {
    pub(crate) fn to_app(self) -> Stroke {
        match self {
            StrokeDto::Down => Stroke::Down,
            StrokeDto::Up => Stroke::Up,
        }
    }

    pub(crate) fn from_app(s: Stroke) -> Self {
        match s {
            Stroke::Down => StrokeDto::Down,
            Stroke::Up => StrokeDto::Up,
        }
    }
}

/// A note of a clipboard fragment: strings and frets, not pitches; no ids (ADR-030).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClipNoteDto {
    pub string: u8,
    pub fret: u8,
    pub tie: bool,
    pub let_ring: bool,
    pub dead: bool,
    pub accent: bool,
    pub palm_mute: bool,
    pub string_percussive: bool,
}

/// A beat of a clipboard fragment: written duration, notes and stroke; no ids
/// (ADR-030, ADR-035).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ClipBeatDto {
    pub duration: DurationDto,
    pub notes: Vec<ClipNoteDto>,
    pub stroke: Option<StrokeDto>,
}

impl ClipBeatDto {
    pub(crate) fn to_app(&self) -> ClipBeat {
        ClipBeat {
            duration: self.duration.to_app(),
            notes: self
                .notes
                .iter()
                .map(|n| ClipNote {
                    string: n.string,
                    fret: n.fret,
                    tie: n.tie,
                    effects: NoteEffects {
                        let_ring: n.let_ring,
                        dead: n.dead,
                        accent: n.accent,
                        palm_mute: n.palm_mute,
                        string_percussive: n.string_percussive,
                    },
                })
                .collect(),
            stroke: self.stroke.map(StrokeDto::to_app),
        }
    }

    pub(crate) fn from_app(b: ClipBeat) -> Self {
        ClipBeatDto {
            duration: DurationDto {
                base: b.duration.base,
                dots: b.duration.dots,
                tuplet: b
                    .duration
                    .tuplet
                    .map(|(actual, normal)| TupletDto { actual, normal }),
            },
            notes: b
                .notes
                .into_iter()
                .map(|n| ClipNoteDto {
                    string: n.string,
                    fret: n.fret,
                    tie: n.tie,
                    let_ring: n.effects.let_ring,
                    dead: n.effects.dead,
                    accent: n.effects.accent,
                    palm_mute: n.effects.palm_mute,
                    string_percussive: n.effects.string_percussive,
                })
                .collect(),
            stroke: b.stroke.map(StrokeDto::from_app),
        }
    }
}

/// Invalidation hint (ADR-006). Consumers re-query summary, beats or layout.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EventKindDto {
    TrackAdded {
        track: i64,
    },
    TrackRemoved {
        track: i64,
    },
    TrackChanged {
        track: i64,
    },
    TracksReordered,
    MasterBarsInserted {
        at: u32,
        count: u32,
    },
    MasterBarsRemoved {
        at: u32,
        count: u32,
    },
    MasterBarsChanged {
        start: u32,
        end: u32,
    },
    BarContentChanged {
        track: i64,
        start: u32,
        end: u32,
    },
    TempoMapChanged,
    TiesRemoved {
        track: i64,
        notes: Vec<i64>,
    },
    DocumentSaved,
    DirtyChanged {
        dirty: bool,
    },
    UndoAvailabilityChanged {
        can_undo: bool,
        can_redo: bool,
    },
    HistoryApplied,
    /// The pattern library changed (a library command, or undo or redo of one): the
    /// UI re-queries the patterns, gestures and grid (ADR-034, 6a-5).
    PatternLibraryChanged,
    /// Playback transport state changed (session state, ADR-028). The revision is
    /// unchanged on the carrying event.
    PlaybackStateChanged {
        state: PlaybackStateDto,
    },
    /// A track was soloed or unsoloed (session state, ADR-032).
    SoloChanged {
        track: i64,
        soloed: bool,
    },
    /// A track's volume (0..=127) or pan (-63..=63) changed (session state, ADR-032).
    MixChanged {
        track: i64,
        volume: u8,
        pan: i16,
    },
    /// A track was muted or unmuted (session state, ADR-028).
    MuteChanged {
        track: i64,
        muted: bool,
    },
    /// The user tempo factor changed (session state, ADR-028). Hundredths of normal
    /// speed (100 = 1.0x), 25..=200 in steps of 5.
    TempoFactorChanged {
        hundredths: u16,
    },
}

/// Playback transport state mirrored to Dart (ADR-028).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackStateDto {
    Stopped,
    Playing,
    /// Playback could not run; the message is read with `EngineHandle::last_error`.
    Failed,
}

/// A playback position update for the UI cursor (60 Hz stream, ADR-028). All fields map
/// to Dart `int`/`bool` (ADR-005 amendment 2: never `u64`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PositionDto {
    /// Tick on the current timeline (i64, non-negative in a running timeline).
    pub tick: i64,
    pub playing: bool,
    pub state: PlaybackStateDto,
}

/// Counters of the audio engine for benchmarks and device runs (ADR-044 L2 and L3), not
/// for the UI. All fields are `i64` for Dart `int` (ADR-005 amendment 2: never `u64`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EngineStatsDto {
    /// Output latency the system reports for the stream, in microseconds, as of the last
    /// callback (0 before the first one).
    pub output_latency_us: i64,
    pub sample_rate: i64,
    pub callbacks: i64,
    /// Callbacks that came more than 1.5 periods after the previous one (an under-run proxy).
    pub late_callbacks: i64,
    /// The longest gap between two callbacks, in microseconds.
    pub max_interval_us: i64,
    /// The longest time one callback took, in microseconds.
    pub max_callback_us: i64,
    pub device_errors: i64,
    pub device_rebuilds: i64,
}

/// A tuner reading for the UI (ADR-029). `hz` and `cents` are `f64` for Dart `double`;
/// `string` is the 1-based nearest open string of the active track (0 when no match).
/// `clarity` 0..1; `has_pitch` false means no confident pitch right now (show "—").
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TunerReadingDto {
    pub has_pitch: bool,
    pub hz: f64,
    pub clarity: f64,
    /// Nearest open string, 1-based; 0 when `has_pitch` is false.
    pub string: i64,
    /// Cents off the nearest string (positive is sharp); 0 when `has_pitch` is false.
    pub cents: f64,
    /// Target frequency of the nearest string, Hz.
    pub target_hz: f64,
    /// Monotonic counter so the UI can tell the tuner is producing readings.
    pub updates: i64,
}

/// One voicing of a chord for the chord finder (ADR-029 T6). `frets` is per string,
/// string 1 first; `-1` is a muted string, `0` an open string, `>0` a fretted fret.
/// `chartText` is the chord-chart shape (string 6 first), e.g. "x32010".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VoicingDto {
    pub frets: Vec<i32>,
    pub chart_text: String,
    pub fingers: i32,
    /// Lowest and highest fretted fret, or -1 when the voicing is all open/muted.
    pub lowest_fret: i32,
    pub highest_fret: i32,
}

/// Result of a chord-finder query (ADR-029 T6): the canonical symbol, the spelled chord
/// tones, and up to the requested number of voicings for the track's tuning and capo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChordResultDto {
    /// Canonical chord symbol (e.g. "Cmaj7").
    pub symbol: String,
    /// Spelled chord tones, e.g. ["C","E","G"].
    pub tones: Vec<String>,
    pub voicings: Vec<VoicingDto>,
}

/// One played bar for the cursor's tick-to-x mapping (ADR-028). Ticks are `i64`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PlayedBarDto {
    /// Playback order after repeat and volta expansion, from 0.
    pub order: i64,
    /// Score master-bar index this played bar came from.
    pub master_bar: i64,
    pub start_tick: i64,
    pub length_ticks: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EventDto {
    /// Per document, gapless, starting at 1.
    pub seq: i64,
    pub revision: i64,
    /// Command id that caused the event; `None` for undo, redo and save.
    pub correlation: Option<i64>,
    pub kind: EventKindDto,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutcomeDto {
    pub revision: i64,
    pub events: Vec<EventDto>,
    /// What `ApplyPattern` wrote; `None` for other commands.
    pub pattern: Option<crate::api::pattern::PatternReportDto>,
    /// The pattern a library command created (`NewPattern`), if any.
    pub created_pattern: Option<i64>,
    /// The gesture a library command created (`DefineGesture`, `GestureFromStep`).
    pub created_gesture: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TrackSummaryDto {
    pub id: i64,
    pub name: String,
    pub instrument: InstrumentDto,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiagnosticDto {
    pub rule: String,
    pub track: i64,
    pub bar: u32,
    pub voice: u32,
    /// "underfull" or "overfull".
    pub kind: String,
}

/// Document state for the shell: tracks, bars, history and save state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentSummaryDto {
    pub revision: i64,
    pub dirty: bool,
    /// Closing would lose work: dirty, except an untouched new document (ADR-030).
    pub unsaved_work: bool,
    pub can_undo: bool,
    pub can_redo: bool,
    /// File path of the document, `None` until saved.
    pub location: Option<String>,
    /// Unknown content (U1); non-empty means Save over the original is refused (U2).
    pub unknown_content: Vec<String>,
    pub tracks: Vec<TrackSummaryDto>,
    pub master_bars: Vec<MasterBarDto>,
    pub diagnostics: Vec<DiagnosticDto>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NoteDto {
    pub id: i64,
    pub string: u8,
    pub fret: u8,
    pub tie: bool,
    pub let_ring: bool,
    pub dead: bool,
    pub accent: bool,
    pub palm_mute: bool,
    pub string_percussive: bool,
}

/// One beat with its notes and stroke (inspector and editor queries).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BeatDto {
    pub id: i64,
    pub duration: DurationDto,
    pub notes: Vec<NoteDto>,
    pub stroke: Option<StrokeDto>,
}
