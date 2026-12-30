//! TAB layout of one track.
//!
//! 1. Measure every bar: one column per distinct beat onset across all voices; a
//!    column's natural width grows with the time to the next onset (logarithmic
//!    duration spacing) and is at least as wide as its widest fret number.
//! 2. Break into systems greedily by natural width (at least one bar per system).
//! 3. Justify: column widths are scaled so each system fills the content width. The
//!    last system is left at natural width when it would be stretched by more than a
//!    third.
//! 4. Emit lines, glyphs and hit regions per system.
//!
//! Layout is deterministic for identical inputs (bounded-contexts section 7). Floats
//! are used only for geometry; musical time stays rational (ADR-011).

use crate::display::*;
use crate::engrave::BarGeometry;
use crate::{LayoutMetrics, NotationError, ShownTrack, StaffConfiguration, StaveKind};
use mc_score::{BarContent, Beat, MasterBar, Score, Track, TrackId};
use mc_theory::{Rational, TimeSignature};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Lays out every bar of `track`. The same as the single stave of
/// [`layout_score`] with only this track (ADR-031 M1).
pub fn layout_tab(
    score: &Score,
    track: TrackId,
    metrics: &LayoutMetrics,
) -> Result<TabLayout, NotationError> {
    let layout = layout_score(score, &[track], metrics)?;
    let strings = score
        .track(track)
        .expect("checked")
        .fretted()
        .tuning
        .string_count();
    Ok(TabLayout {
        track,
        strings,
        width: layout.width,
        height: layout.height,
        systems: layout
            .systems
            .into_iter()
            .map(|s| s.staves.into_iter().next().expect("one stave").layout)
            .collect(),
    })
}

/// Lays out every bar of the shown `tracks` together (ADR-031): each system has one
/// stave per track, in score order (duplicates ignored). Bar lines and beats that
/// start together line up across staves; bars are as wide as the busiest track needs.
///
/// Equal to [`outline_score`] followed by [`layout_score_systems`] for every system;
/// large scores should use those two to lay out only the systems in view.
pub fn layout_score(
    score: &Score,
    tracks: &[TrackId],
    metrics: &LayoutMetrics,
) -> Result<ScoreLayout, NotationError> {
    layout_score_with(score, &tab_only(tracks), metrics)
}

/// [`layout_score`] with the staves of each shown track (ADR-038): a track with
/// notation gets a notation stave above its TAB stave. With TAB only on every track
/// the result is exactly [`layout_score`]'s (ADR-041 L1).
pub fn layout_score_with(
    score: &Score,
    tracks: &[ShownTrack],
    metrics: &LayoutMetrics,
) -> Result<ScoreLayout, NotationError> {
    let shown = shown_tracks(score, tracks, metrics)?;
    let plans = plan_all(score, &shown, metrics)?;
    let widths: Vec<BarWidths> = plans.iter().map(BarPlan::widths).collect();
    let outline = break_systems(score, &shown, &widths, metrics);
    let systems = emit_systems(score, &shown, &outline.systems, metrics, |range| {
        Ok(plans[range].iter().collect())
    })?;
    Ok(ScoreLayout {
        tracks: outline.tracks,
        width: outline.width,
        height: outline.height,
        systems,
    })
}

fn tab_only(tracks: &[TrackId]) -> Vec<ShownTrack> {
    tracks.iter().map(|t| ShownTrack::tab(*t)).collect()
}

/// Line breaking of the shown `tracks` for the whole score (ADR-031 fallback 2):
/// which bars each system holds, its justification and its height, without emitting
/// any lines, glyphs or hit regions. Cheap enough to recompute per revision; pair it
/// with [`layout_score_systems`] for the systems in view.
pub fn outline_score(
    score: &Score,
    tracks: &[TrackId],
    metrics: &LayoutMetrics,
) -> Result<ScoreOutline, NotationError> {
    outline_score_with(score, &tab_only(tracks), metrics)
}

/// [`outline_score`] with the staves of each shown track (ADR-038).
pub fn outline_score_with(
    score: &Score,
    tracks: &[ShownTrack],
    metrics: &LayoutMetrics,
) -> Result<ScoreOutline, NotationError> {
    let shown = shown_tracks(score, tracks, metrics)?;
    let plans = plan_all(score, &shown, metrics)?;
    let widths: Vec<BarWidths> = plans.iter().map(BarPlan::widths).collect();
    Ok(break_systems(score, &shown, &widths, metrics))
}

/// The staves of one system: (position of the stave's track among the shown tracks,
/// height), in emission order.
pub(crate) type SystemStaves = Vec<(usize, f32)>;

/// [`outline_score_with`] and the staves of every system, for pagination (ADR-041
/// section 11). Each stave is (position of its track among the shown tracks, height),
/// in the order `layout_score_systems` emits them: tracks in score order, notation
/// before TAB. The heights are the ones emitted, computed without emitting anything.
pub(crate) fn outline_with_staves(
    score: &Score,
    tracks: &[ShownTrack],
    metrics: &LayoutMetrics,
) -> Result<(ScoreOutline, Vec<SystemStaves>), NotationError> {
    let shown = shown_tracks(score, tracks, metrics)?;
    let plans = plan_all(score, &shown, metrics)?;
    let widths: Vec<BarWidths> = plans.iter().map(BarPlan::widths).collect();
    let outline = break_systems(score, &shown, &widths, metrics);
    let staves = outline
        .systems
        .iter()
        .map(|s| stave_heights(&shown, &widths[s.first_bar..s.end_bar], metrics))
        .collect();
    Ok((outline, staves))
}

/// Bar widths kept between revisions (ADR-031 fallback 1): a bar is measured again
/// only when its content in a shown track, its master bar, the previous bar's time
/// signature, the shown tracks or the metrics changed. Edits copy only what they
/// change (ADR-016), so after a note edit one bar is measured, not the whole score.
///
/// The cache holds the bar contents it keyed on, so an `Arc` it compares cannot be
/// freed and its address reused by different content.
///
/// Key of a bar (ADR-041 decision 3): the content `Arc` of each shown track; the
/// master bar; the previous bar's time signature and key; each shown track's instrument
/// (tuning, capo, fret count) and staff configuration; and, on notation staves, the
/// spellings of ties entering the bar, and the ties leaving it into the next bar (EP5,
/// ADR-041 section 13). The metrics key the whole cache. The font
/// metrics and the layout constants are compiled in, so one process never sees two
/// versions of them.
#[derive(Debug, Default)]
pub struct LayoutCache {
    metrics: Option<LayoutMetrics>,
    bars: Vec<Option<CachedBar>>,
    last_measured: usize,
}

#[derive(Debug)]
struct CachedBar {
    contents: Vec<Arc<BarContent>>,
    master: MasterBar,
    previous: Option<(TimeSignature, mc_theory::KeySignature)>,
    instruments: Vec<mc_score::InstrumentSpec>,
    staves: Vec<StaffConfiguration>,
    entering: Vec<Vec<(usize, u8, mc_theory::SpelledPitch)>>,
    leaving: Vec<Vec<(usize, u8)>>,
    widths: BarWidths,
}

/// Key mutations for the L9 test: each one leaves a key component out, and the test
/// shows the cached outline then differs from a fresh one.
#[cfg(test)]
pub(crate) mod key_mutation {
    use std::cell::Cell;
    thread_local! {
        pub static SKIP: Cell<Option<&'static str>> = const { Cell::new(None) };
    }
    pub fn skip(part: &str) -> bool {
        SKIP.with(|s| s.get() == Some(part))
    }
}

#[cfg(not(test))]
mod key_mutation {
    #[inline(always)]
    pub fn skip(_: &str) -> bool {
        false
    }
}

impl LayoutCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Bars measured by the last [`outline_score_cached`] call (the others came from
    /// the cache).
    pub fn last_measured(&self) -> usize {
        self.last_measured
    }
}

/// [`outline_score`] using and updating `cache`; the result is identical.
pub fn outline_score_cached(
    score: &Score,
    tracks: &[TrackId],
    metrics: &LayoutMetrics,
    cache: &mut LayoutCache,
) -> Result<ScoreOutline, NotationError> {
    outline_score_cached_with(score, &tab_only(tracks), metrics, cache)
}

/// [`outline_score_with`] using and updating `cache`; the result is identical.
pub fn outline_score_cached_with(
    score: &Score,
    tracks: &[ShownTrack],
    metrics: &LayoutMetrics,
    cache: &mut LayoutCache,
) -> Result<ScoreOutline, NotationError> {
    let shown = shown_tracks(score, tracks, metrics)?;
    if cache.metrics != Some(*metrics) {
        cache.bars.clear();
        cache.metrics = Some(*metrics);
    }
    let count = score.master_bar_count();
    cache.bars.resize_with(count, || None);
    let master_bars = score.master_bars();
    let instruments: Vec<mc_score::InstrumentSpec> = shown
        .tracks
        .iter()
        .map(|t| t.instrument().clone())
        .collect();
    let mut widths = Vec::with_capacity(count);
    let mut measured = 0;
    for b in 0..count {
        let master = &master_bars[b];
        let previous = b
            .checked_sub(1)
            .map(|p| (master_bars[p].time_signature, master_bars[p].key));
        let contents = || {
            shown
                .tracks
                .iter()
                .map(|t| t.bar_shared(b).expect("H-02: bars aligned"))
        };
        let entering: Vec<Vec<(usize, u8, mc_theory::SpelledPitch)>> = shown
            .tracks
            .iter()
            .zip(&shown.staves)
            .map(|(t, s)| {
                if s.notation {
                    crate::semantic::entering_ties(score, t, b)
                } else {
                    Vec::new()
                }
            })
            .collect();
        // EP5: a tie leaving the bar adds reach, so the next bar's first-beat ties
        // are part of the key on notation staves.
        let leaving: Vec<Vec<(usize, u8)>> = shown
            .tracks
            .iter()
            .zip(&shown.staves)
            .map(|(t, s)| {
                if s.notation {
                    crate::semantic::leaving_ties(t, b)
                } else {
                    Vec::new()
                }
            })
            .collect();
        let skip = key_mutation::skip;
        let hit = cache.bars[b].as_ref().filter(|c| {
            (skip("master") || c.master == *master)
                && (skip("previous") || c.previous == previous)
                && c.contents.len() == shown.tracks.len()
                && (skip("contents")
                    || c.contents
                        .iter()
                        .zip(contents())
                        .all(|(a, b)| Arc::ptr_eq(a, b)))
                && (skip("instruments") || c.instruments == instruments)
                && (skip("staves") || c.staves == shown.staves)
                && (skip("entering") || c.entering == entering)
                && (skip("leaving") || c.leaving == leaving)
        });
        let w = match hit {
            Some(c) => c.widths.clone(),
            None => {
                measured += 1;
                let w = plan_bar(score, &shown, b, metrics)?.widths();
                cache.bars[b] = Some(CachedBar {
                    contents: contents().cloned().collect(),
                    master: master.clone(),
                    previous,
                    instruments: instruments.clone(),
                    staves: shown.staves.clone(),
                    entering,
                    leaving,
                    widths: w.clone(),
                });
                w
            }
        };
        widths.push(w);
    }
    cache.last_measured = measured;
    Ok(break_systems(score, &shown, &widths, metrics))
}

/// Lays out the systems `range` of `outline`, exactly as [`layout_score`] would. Only
/// the bars of those systems are measured again. `outline` must come from the same
/// score, tracks and metrics; a mismatch that would address missing bars or tracks
/// is an error, not a panic.
pub fn layout_score_systems(
    score: &Score,
    outline: &ScoreOutline,
    range: std::ops::Range<usize>,
    metrics: &LayoutMetrics,
) -> Result<Vec<ScoreSystem>, NotationError> {
    if outline.staves.len() != outline.tracks.len() {
        return Err(NotationError::StaleOutline);
    }
    let requested: Vec<ShownTrack> = outline
        .tracks
        .iter()
        .zip(&outline.staves)
        .map(|(t, s)| ShownTrack {
            track: *t,
            staves: *s,
        })
        .collect();
    let shown = shown_tracks(score, &requested, metrics)?;
    if shown.tracks.len() != outline.tracks.len() || outline.bar_count != score.master_bar_count() {
        return Err(NotationError::StaleOutline);
    }
    let range = range.start.min(outline.systems.len())..range.end.min(outline.systems.len());
    let wanted = &outline.systems[range];
    let plans_of = |bars: std::ops::Range<usize>| -> Result<Vec<BarPlan>, NotationError> {
        bars.map(|b| plan_bar(score, &shown, b, metrics)).collect()
    };
    let mut owned: Vec<Vec<BarPlan>> = Vec::with_capacity(wanted.len());
    for s in wanted {
        owned.push(plans_of(s.first_bar..s.end_bar)?);
    }
    let mut k = 0;
    emit_systems(score, &shown, wanted, metrics, |_| {
        let group = owned[k].iter().collect();
        k += 1;
        Ok(group)
    })
}

/// The shown tracks in score order with their staves.
struct Shown<'a> {
    tracks: Vec<&'a Track>,
    staves: Vec<StaffConfiguration>,
}

impl Shown<'_> {
    fn any_notation(&self) -> bool {
        self.staves.iter().any(|s| s.notation)
    }
}

/// The shown tracks in score order, after validating metrics and ids. A track listed
/// twice keeps its first configuration.
fn shown_tracks<'a>(
    score: &'a Score,
    tracks: &[ShownTrack],
    metrics: &LayoutMetrics,
) -> Result<Shown<'a>, NotationError> {
    metrics.validate()?;
    for t in tracks {
        score
            .track(t.track)
            .ok_or(NotationError::UnknownTrack(t.track))?;
        if !t.staves.notation && !t.staves.tab {
            return Err(NotationError::NoStaves(t.track));
        }
    }
    let mut shown = Shown {
        tracks: Vec::new(),
        staves: Vec::new(),
    };
    for t in score.tracks() {
        if let Some(s) = tracks.iter().find(|s| s.track == t.id()) {
            shown.tracks.push(t);
            shown.staves.push(s.staves);
        }
    }
    if shown.tracks.is_empty() {
        return Err(NotationError::NoTracks);
    }
    Ok(shown)
}

fn plan_all(
    score: &Score,
    shown: &Shown,
    metrics: &LayoutMetrics,
) -> Result<Vec<BarPlan>, NotationError> {
    (0..score.master_bar_count())
        .map(|b| plan_bar(score, shown, b, metrics))
        .collect()
}

/// Height of one stave: the space above, the strings, and the space below (the same
/// value `emit_system` reports, without emitting anything).
fn stave_height(strings: u8, rhythm: bool, m: &LayoutMetrics) -> f32 {
    m.above_staff + (strings as f32 - 1.0) * m.string_spacing + tab_below(rhythm, m)
}

/// Space below the bottom string: room for the rhythm, or, when the notation stave
/// carries the rhythm (EP6), one string gap for the bottom string's fret numbers.
fn tab_below(rhythm: bool, m: &LayoutMetrics) -> f32 {
    if rhythm {
        m.below_staff
    } else {
        m.string_spacing
    }
}

/// Extra header width (layout units) for the notation clef and key signature of a
/// system starting at `bar`; 0 when no shown track has notation.
fn header_extra(score: &Score, shown: &Shown, bar: usize, m: &LayoutMetrics) -> f32 {
    if !shown.any_notation() {
        return 0.0;
    }
    let fifths = score.master_bars()[bar].key.fifths();
    (crate::engrave::header_sp(fifths) * m.staff_space() - m.header_width).max(0.0)
}

/// Notation box of one track in a system: (space above the top line, total height),
/// in layout units, from the reach of the system's bars (ADR-038 decision 5).
fn notation_box(widths: &[BarWidths], track: usize, m: &LayoutMetrics) -> (f32, f32) {
    use crate::engrave::{BOX_MIN_SP, BOX_PAD_SP, clef_reach};
    let (clef_above, clef_below) = clef_reach();
    let reach = widths.iter().filter_map(|w| w.reach[track]);
    let above = reach.clone().map(|r| r.0).fold(clef_above, f32::max);
    let below = reach.map(|r| r.1).fold(clef_below, f32::max);
    let above = (above + BOX_PAD_SP).max(BOX_MIN_SP);
    let below = (below + BOX_PAD_SP).max(BOX_MIN_SP);
    let sp = m.staff_space();
    (above * sp, (above + 4.0 + below) * sp)
}

/// Height of a system: every stave of every shown track.
fn system_height(shown: &Shown, widths: &[BarWidths], m: &LayoutMetrics) -> f32 {
    shown
        .tracks
        .iter()
        .zip(&shown.staves)
        .enumerate()
        .map(|(i, (t, s))| {
            let notation = if s.notation {
                notation_box(widths, i, m).1
            } else {
                0.0
            };
            let tab = if s.tab {
                stave_height(t.fretted().tuning.string_count(), !s.notation, m)
            } else {
                0.0
            };
            notation + tab
        })
        .sum()
}

/// The staves of one system in emission order: (track position, height). The same
/// heights as [`system_height`] adds up, and as `emit_systems` emits.
fn stave_heights(shown: &Shown, widths: &[BarWidths], m: &LayoutMetrics) -> SystemStaves {
    let mut out = Vec::new();
    for (i, (t, s)) in shown.tracks.iter().zip(&shown.staves).enumerate() {
        if s.notation {
            out.push((i, notation_box(widths, i, m).1));
        }
        if s.tab {
            out.push((
                i,
                stave_height(t.fretted().tuning.string_count(), !s.notation, m),
            ));
        }
    }
    out
}

fn break_systems(
    score: &Score,
    shown: &Shown,
    plans: &[BarWidths],
    metrics: &LayoutMetrics,
) -> ScoreOutline {
    let mut systems = Vec::new();
    let mut y = 0.0f32;
    let mut start = 0;
    while start < plans.len() {
        let extra = header_extra(score, shown, start, metrics);
        let available = metrics.content_width() - extra;
        // EP2: a system ending before bar `e` keeps room for `e`'s courtesy signs.
        let courtesy_at = |e: usize| plans.get(e).map_or(0.0, |p| p.courtesy);
        let mut end = start + 1;
        let mut used = plans[start].natural();
        while end < plans.len() && used + plans[end].natural() + courtesy_at(end + 1) <= available {
            used += plans[end].natural();
            end += 1;
        }
        let courtesy = courtesy_at(end);
        let height = system_height(shown, &plans[start..end], metrics);
        systems.push(OutlineSystem {
            index: systems.len(),
            y,
            height,
            first_bar: start,
            end_bar: end,
            scale: system_scale(
                &plans[start..end],
                end == plans.len(),
                metrics,
                extra + courtesy,
            ),
            header_extra: extra,
            courtesy,
        });
        y += height + metrics.system_gap;
        start = end;
    }
    let height = if systems.is_empty() {
        0.0
    } else {
        y - metrics.system_gap
    };
    ScoreOutline {
        tracks: shown.tracks.iter().map(|t| t.id()).collect(),
        staves: shown.staves.clone(),
        width: metrics.width,
        height,
        bar_count: score.master_bar_count(),
        systems,
    }
}

/// Emits the given outline systems. `plans_for` returns the bar plans of each system
/// in turn (borrowed from a full plan list, or measured for just that system).
fn emit_systems<'p>(
    score: &Score,
    shown: &Shown,
    systems: &[OutlineSystem],
    metrics: &LayoutMetrics,
    mut plans_for: impl FnMut(std::ops::Range<usize>) -> Result<Vec<&'p BarPlan>, NotationError>,
) -> Result<Vec<ScoreSystem>, NotationError> {
    let ctxs: Vec<Ctx> = shown
        .tracks
        .iter()
        .enumerate()
        .map(|(stave, track)| Ctx {
            m: metrics,
            track,
            stave,
            strings: track.fretted().tuning.string_count(),
            master: score.master_bars(),
            rhythm: !shown.staves[stave].notation,
        })
        .collect();
    let mut out = Vec::with_capacity(systems.len());
    for sys in systems {
        let bars = sys.first_bar..sys.end_bar;
        let group = plans_for(bars.clone())?;
        let mut staves = Vec::with_capacity(ctxs.len());
        let mut top = 0.0f32;
        for (ctx, config) in ctxs.iter().zip(&shown.staves) {
            let diagnostic_bars: BTreeSet<usize> = score
                .track_diagnostics(ctx.track.id(), bars.clone())
                .map_err(|_| NotationError::Overflow)?
                .into_iter()
                .map(|d| d.bar)
                .collect();
            if config.notation {
                let widths: Vec<BarWidths> = group.iter().map(|p| p.widths()).collect();
                let (above, height) = notation_box(&widths, ctx.stave, metrics);
                let layout =
                    ctx.emit_notation(sys, sys.y + top, &group, above, height, &diagnostic_bars);
                staves.push(Stave {
                    track: ctx.track.id(),
                    kind: StaveKind::Notation,
                    strings: ctx.strings,
                    top,
                    layout,
                });
                top += height;
            }
            if config.tab {
                let layout = ctx.emit_system(sys, sys.y + top, &group, &diagnostic_bars);
                let height = layout.height;
                staves.push(Stave {
                    track: ctx.track.id(),
                    kind: StaveKind::Tab,
                    strings: ctx.strings,
                    top,
                    layout,
                });
                top += height;
            }
        }
        out.push(ScoreSystem {
            index: sys.index,
            y: sys.y,
            height: top,
            staves,
        });
    }
    Ok(out)
}

/// The courtesy signatures at the end of `sys`, whose last bar ends at `x` (EP2): for
/// the next system's first bar, when the outline kept room for them.
fn courtesy_of(
    masters: &[MasterBar],
    sys: &OutlineSystem,
    x: f32,
) -> Option<crate::engrave::Courtesy> {
    let b = sys.end_bar;
    if sys.courtesy <= 0.0 || b == 0 || b >= masters.len() {
        return None;
    }
    let (old, new) = (&masters[b - 1], &masters[b]);
    Some(crate::engrave::Courtesy {
        bar: b,
        key: (old.key != new.key).then_some((old.key, new.key)),
        time: (old.time_signature != new.time_signature).then_some(new.time_signature),
        x,
    })
}

/// Justification factor of a system's flexible width, shared by all its staves. The
/// last system stays at natural width when it would stretch by more than a third.
/// The header shows a key change in the system's first bar, so that bar does not keep
/// its key-change space (ADR-041 section 8).
fn system_scale(plans: &[BarWidths], is_last: bool, m: &LayoutMetrics, header_extra: f32) -> f32 {
    let fixed: f32 = plans
        .iter()
        .map(|p| p.fixed_left + p.fixed_right)
        .sum::<f32>()
        - plans.first().map_or(0.0, |p| p.key_reserve);
    let flexible: f32 = plans.iter().map(|p| p.flexible).sum();
    let target = m.content_width() - header_extra - fixed;
    let scale = if flexible > 0.0 {
        target / flexible
    } else {
        1.0
    };
    if is_last && scale > 4.0 / 3.0 {
        1.0
    } else {
        scale
    }
}

fn to_f32(r: Rational) -> f32 {
    (r.numerator() as f64 / r.denominator() as f64) as f32
}

/// One track's beats in a measured bar.
struct StavePlan {
    /// Onset of every beat, per voice.
    voice_onsets: Vec<Vec<Rational>>,
    /// Column index of every beat, per voice.
    voice_cols: Vec<Vec<usize>>,
}

/// Measured bar before justification, shared by every stave of a system.
struct BarPlan {
    bar: usize,
    /// Per shown track, in stave order.
    staves: Vec<StavePlan>,
    /// Natural width per column (scaled during justification). Columns are the
    /// distinct onsets of all voices of all shown tracks, ascending (ADR-031 5.1), so
    /// beats that start together line up across staves.
    columns: Vec<f32>,
    /// Per column: the anchor's distance from the column's left edge (natural width),
    /// for a column with notation content; `None` for a TAB-only column, which is
    /// centred (EP1).
    lefts: Vec<Option<f32>>,
    /// Per column with notation content: the room its anchor needs on the left and
    /// right. A system squeezed below its natural width (scale < 1) takes the slack
    /// above this first, so engraved items never overlap (ADR-041 section 15); `None`
    /// for a TAB-only column, which scales as before (L1).
    mins: Vec<Option<(f32, f32)>>,
    /// Width of the time signature, repeat start sign and left padding.
    fixed_left: f32,
    fixed_right: f32,
    show_time_signature: bool,
    /// Natural flexible width: the column sum, or the empty-bar width.
    flexible: f32,
    /// Width of the time signature (TAB's, or wider for notation).
    time_signature_width: f32,
    /// Room kept for a key change shown in the bar (notation only; 0 otherwise). Not
    /// used when the bar starts a system: the header shows the key.
    key_reserve: f32,
    /// Width of the courtesy signatures the previous system needs when this bar starts
    /// a system (EP2); 0 without notation or without a change.
    courtesy: f32,
    /// Some shown track has notation (the double bar line, EP3 and choice 1).
    any_notation: bool,
    /// Per shown track: its notation plan and the column of each planned beat.
    notation: Vec<Option<(crate::engrave::NotationPlan, Vec<usize>)>>,
}

impl BarPlan {
    fn widths(&self) -> BarWidths {
        BarWidths {
            fixed_left: self.fixed_left,
            flexible: self.flexible,
            fixed_right: self.fixed_right,
            key_reserve: self.key_reserve,
            courtesy: self.courtesy,
            reach: self
                .notation
                .iter()
                .map(|n| n.as_ref().map(|(p, _)| (p.above, p.below)))
                .collect(),
        }
    }
}

/// What line breaking needs of a bar: its fixed and flexible natural widths, and the
/// vertical reach of each shown track's notation (staff spaces).
#[derive(Clone, Debug, PartialEq)]
struct BarWidths {
    fixed_left: f32,
    flexible: f32,
    fixed_right: f32,
    key_reserve: f32,
    courtesy: f32,
    reach: Vec<Option<(f32, f32)>>,
}

impl BarWidths {
    fn natural(&self) -> f32 {
        self.fixed_left + self.flexible + self.fixed_right
    }
}

fn plan_bar(
    score: &Score,
    shown: &Shown,
    b: usize,
    m: &LayoutMetrics,
) -> Result<BarPlan, NotationError> {
    let tracks = &shown.tracks;
    let master = &score.master_bars()[b];
    let nominal = score.nominal_bar_duration(b).expect("bar exists");
    // Onsets per voice of every track, computed once (each rational addition reduces
    // by gcd). With one track this is exactly the single-track plan.
    let mut end = nominal;
    let mut track_onsets: Vec<Vec<Vec<Rational>>> = Vec::with_capacity(tracks.len());
    for track in tracks {
        let content = track.bar(b).expect("H-02: bars aligned");
        let mut voice_onsets = Vec::with_capacity(content.voices.len());
        for voice in &content.voices {
            let mut t = Rational::ZERO;
            let mut list = Vec::with_capacity(voice.beats.len());
            for beat in &voice.beats {
                list.push(t);
                t = t
                    .checked_add(beat.value.length())
                    .ok_or(NotationError::Overflow)?;
            }
            end = end.max(t);
            voice_onsets.push(list);
        }
        track_onsets.push(voice_onsets);
    }
    let mut onsets: Vec<Rational> = track_onsets.iter().flatten().flatten().copied().collect();
    onsets.sort_unstable();
    onsets.dedup();
    let mut widest = vec![0.0f32; onsets.len()];
    let mut staves = Vec::with_capacity(tracks.len());
    for (track, voice_onsets) in tracks.iter().zip(track_onsets) {
        let content = track.bar(b).expect("H-02: bars aligned");
        let voice_cols: Vec<Vec<usize>> = voice_onsets
            .iter()
            .map(|list| {
                list.iter()
                    .map(|t| onsets.binary_search(t).expect("collected above"))
                    .collect()
            })
            .collect();
        for (voice, cols) in content.voices.iter().zip(&voice_cols) {
            for (beat, &c) in voice.beats.iter().zip(cols) {
                for n in &beat.notes {
                    let w = fret_glyph_width(n.position().fret.0, n.tie, n.effects.dead, m);
                    widest[c] = widest[c].max(w);
                }
            }
        }
        staves.push(StavePlan {
            voice_onsets,
            voice_cols,
        });
    }
    // Notation: plan each notation track and record the room its content needs on
    // each side of the anchor TAB uses (ADR-038 decision 4, EP1).
    let sp = m.staff_space();
    let mut sides: Vec<Option<(f32, f32)>> = vec![None; onsets.len()];
    let mut notation = Vec::with_capacity(tracks.len());
    for ((track, config), stave) in tracks.iter().zip(&shown.staves).zip(&staves) {
        if !config.notation {
            notation.push(None);
            continue;
        }
        let notated = crate::semantic::notate_bar(score, track, b)?;
        let cols: Vec<usize> = notated
            .iter()
            .map(|nb| stave.voice_cols[nb.voice][nb.beat])
            .collect();
        let plan = crate::engrave::plan(notated, master);
        for (i, &c) in cols.iter().enumerate() {
            let (l, r) = plan.reserve(i);
            let side = sides[c].get_or_insert((0.0, 0.0));
            side.0 = side.0.max(l * sp);
            side.1 = side.1.max(r * sp);
        }
        notation.push(Some((plan, cols)));
    }
    let mut columns = Vec::with_capacity(onsets.len());
    let mut lefts = Vec::with_capacity(onsets.len());
    let mut mins = Vec::with_capacity(onsets.len());
    for (i, onset) in onsets.iter().enumerate() {
        let next = onsets.get(i + 1).copied().unwrap_or(end);
        let gap = to_f32(next.checked_sub(*onset).ok_or(NotationError::Overflow)?);
        let factor = (1.0 + m.duration_spacing * (gap * 16.0).log2()).max(0.6);
        let least = m.min_column_width * factor;
        match sides[i] {
            // TAB only in this column: centred, exactly as before notation (L1).
            None => {
                columns.push(least.max(widest[i] + 2.0 * m.glyph_padding));
                lefts.push(None);
                mins.push(None);
            }
            // EP1: the anchor sits where the left side needs it; the column is as
            // wide as both sides, or the duration's width, whichever is more.
            Some((l, r)) => {
                let left = l.max(widest[i] / 2.0) + m.glyph_padding;
                let right = r.max(widest[i] / 2.0) + m.glyph_padding;
                let width = least.max(left + right);
                columns.push(width);
                lefts.push(Some(left + (width - left - right) / 2.0));
                mins.push(Some((left, right)));
            }
        }
    }
    let previous = b.checked_sub(1).map(|p| &score.master_bars()[p]);
    let show_time_signature = previous.is_none_or(|p| p.time_signature != master.time_signature);
    let any_notation = shown.any_notation();
    let time_signature_width = if any_notation {
        m.time_signature_width
            .max(crate::engrave::time_signature_sp(master) * sp)
    } else {
        m.time_signature_width
    };
    let key_reserve = match previous {
        Some(p) if any_notation && crate::semantic::key_changes(master, previous) => {
            crate::engrave::key_change_sp(p.key, master.key) * sp
        }
        _ => 0.0,
    };
    // EP2: what the system before needs at its end when this bar starts a system.
    let courtesy = match previous {
        Some(p) if any_notation => crate::engrave::courtesy_sp(p, master) * sp,
        _ => 0.0,
    };
    let fixed_left = m.bar_padding
        + if show_time_signature {
            time_signature_width
        } else {
            0.0
        }
        + if master.repeat_start {
            m.repeat_width
        } else {
            0.0
        }
        + key_reserve;
    let fixed_right = m.bar_padding
        + if master.repeat_end.is_some() {
            m.repeat_width
        } else {
            0.0
        };
    let flexible = if columns.is_empty() {
        m.empty_bar_width
    } else {
        columns.iter().sum()
    };
    Ok(BarPlan {
        bar: b,
        staves,
        columns,
        lefts,
        mins,
        fixed_left,
        fixed_right,
        show_time_signature,
        flexible,
        time_signature_width,
        key_reserve,
        courtesy,
        any_notation,
        notation,
    })
}

/// Width of a bar in its system. A system's first bar does not keep its key-change
/// room: the header shows the key.
fn bar_width(plan: &BarPlan, first_in_system: bool, scale: f32) -> f32 {
    let saving = if first_in_system {
        plan.key_reserve
    } else {
        0.0
    };
    (plan.fixed_left - saving) + plan.flexible * scale + plan.fixed_right
}

/// Columns and signs of one bar, shared by its TAB and notation staves so both line up
/// (ADR-038 decision 4). With TAB only, these are exactly the positions TAB used
/// before notation existed (ADR-041 L1).
#[allow(clippy::too_many_arguments)]
fn bar_geometry(
    m: &LayoutMetrics,
    masters: &[MasterBar],
    plan: &BarPlan,
    x: f32,
    width: f32,
    scale: f32,
    first_in_system: bool,
    last_in_system: bool,
) -> BarGeometry {
    let master = &masters[plan.bar];
    let end = x + width;
    let mut barlines = Vec::new();
    let mut repeat_dots = Vec::new();
    let mut cursor = x;
    // EP3: a double thin bar line before a key change, only with notation shown
    // (choice 1). The second line sits in the bar before, within its padding. Repeat
    // signs keep their own lines.
    let separation = (crate::smufl::DEFAULTS.barline_separation
        + crate::smufl::DEFAULTS.thin_barline_thickness)
        * m.staff_space();
    let key_change_at = |b: usize| {
        b > 0
            && b < masters.len()
            && masters[b].key != masters[b - 1].key
            && !masters[b].repeat_start
            && masters[b - 1].repeat_end.is_none()
    };
    let double_left = (plan.any_notation && !first_in_system && key_change_at(plan.bar))
        .then_some(x - separation);
    let is_last_bar = plan.bar + 1 == masters.len();
    let double_right =
        (plan.any_notation && last_in_system && !is_last_bar && key_change_at(plan.bar + 1))
            .then_some(end - separation);
    if let Some(dx) = double_left {
        barlines.push((dx, false));
    }
    if master.repeat_start {
        barlines.push((x + 1.0, true));
        barlines.push((x + 4.0, false));
        repeat_dots.push(x + m.repeat_width * 0.75);
        cursor += m.repeat_width;
    } else {
        barlines.push((x, false));
    }
    let key_x = if plan.key_reserve > 0.0 && !first_in_system {
        let kx = cursor;
        cursor += plan.key_reserve;
        Some(kx)
    } else {
        None
    };
    let time_signature_centre = if plan.show_time_signature {
        let c = cursor + m.bar_padding * 0.5 + plan.time_signature_width * 0.5;
        cursor += plan.time_signature_width;
        Some(c)
    } else {
        None
    };
    cursor += m.bar_padding;
    let content_start = cursor;
    let is_final = plan.bar + 1 == masters.len();
    if master.repeat_end.is_some() {
        repeat_dots.push(end - m.repeat_width * 0.75);
        barlines.push((end - 4.0, false));
        barlines.push((end - 1.0, true));
    } else if is_final {
        barlines.push((end - 4.0, false));
        barlines.push((end - 1.0, true));
    } else if last_in_system {
        if let Some(dx) = double_right {
            barlines.push((dx, false));
        }
        barlines.push((end, false));
    }
    let mut columns = Vec::with_capacity(plan.columns.len());
    let mut centres = Vec::with_capacity(plan.columns.len());
    let mut cx = content_start;
    let squeeze = squeeze_factor(plan, scale);
    for (k, (w, left)) in plan.columns.iter().zip(&plan.lefts).enumerate() {
        // Section 15: squeezed, a notation column keeps its least room and gives up
        // its slack; otherwise (and always for TAB only) the plain scaled width.
        let (bw, anchor) = match (squeeze, plan.mins[k], left) {
            (Some(s), Some((l, r)), _) => {
                let bw = l + r + (w - l - r) * s;
                (bw, Some(l + (bw - l - r) / 2.0))
            }
            (_, _, Some(l)) => (w * scale, Some(l * scale)),
            (_, _, None) => (w * scale, None),
        };
        let bx = cx;
        columns.push((bx, bw));
        // A column without notation stays centred by the same expression as before
        // notation existed (L1); with notation the anchor is at its left share.
        centres.push(match anchor {
            None => bx + bw / 2.0,
            Some(a) => bx + a,
        });
        cx += bw;
    }
    let content_end = if plan.columns.is_empty() {
        content_start + m.empty_bar_width * scale
    } else {
        cx
    };
    BarGeometry {
        bar: plan.bar,
        content_start,
        content_end,
        centres,
        columns,
        time_signature_centre,
        key_x,
        barlines,
        repeat_dots,
        last_in_system,
        double_left,
        double_right,
    }
}

/// For a bar squeezed below its natural width (`scale` < 1) with notation columns: the
/// share of their slack (width above their least room) they keep, so the bar's columns
/// still sum to the scaled width. 0 when even the least room does not fit: the columns
/// then keep their least room and the bar runs long, rather than overlap. `None` when
/// the bar is not squeezed or has no notation column (plain scaling, L1).
fn squeeze_factor(plan: &BarPlan, scale: f32) -> Option<f32> {
    if scale >= 1.0 || plan.mins.iter().all(Option::is_none) {
        return None;
    }
    let mut budget = 0.0f32;
    let (mut need, mut slack) = (0.0f32, 0.0f32);
    for (w, min) in plan.columns.iter().zip(&plan.mins) {
        budget += w * scale;
        match min {
            Some((l, r)) => {
                need += l + r;
                slack += w - l - r;
            }
            None => budget -= w * scale,
        }
    }
    if slack <= 0.0 {
        return Some(0.0);
    }
    Some(((budget - need) / slack).clamp(0.0, 1.0))
}

fn fret_glyph_width(fret: u8, tied: bool, dead: bool, m: &LayoutMetrics) -> f32 {
    if dead {
        return m.digit_width;
    }
    let digits = if fret >= 100 {
        3.0
    } else if fret >= 10 {
        2.0
    } else {
        1.0
    };
    digits * m.digit_width + if tied { 1.2 * m.digit_width } else { 0.0 }
}

/// Emits one stave: `track` is the `stave`-th track of the bar plans.
struct Ctx<'a> {
    m: &'a LayoutMetrics,
    track: &'a Track,
    stave: usize,
    strings: u8,
    master: &'a [MasterBar],
    /// Stems, beams, dots, rests and tuplet numbers under (and, for a second voice,
    /// over) the TAB. Off on a track whose notation is shown, which carries the rhythm
    /// (ADR-041 section 13, EP6).
    rhythm: bool,
}

struct Out {
    lines: Vec<Line>,
    glyphs: Vec<Glyph>,
    hits: Vec<HitRegion>,
    /// Beat count per voice in written order across the system, so palm-mute runs can
    /// join over bar lines and end at the system end (ADR-035).
    seq: Vec<usize>,
    /// Palm-muted beats of the system: (voice, sequence, x, every note muted).
    palm: Vec<(usize, usize, f32, bool)>,
}

impl Out {
    /// "P.M." glyphs: one per run of consecutive fully muted beats of a voice, and
    /// one per partly muted beat. Runs never cross the end of the system.
    fn emit_palm_mute(&mut self, y: f32, m: &LayoutMetrics) {
        let label = m.digit_width * 3.0;
        let mut marks = std::mem::take(&mut self.palm);
        marks.sort_by_key(|m| (m.0, m.1));
        let mut i = 0;
        while i < marks.len() {
            let (voice, _, x, full) = marks[i];
            if !full {
                self.glyph(GlyphKind::PalmMute { run: false }, x, y, label);
                i += 1;
                continue;
            }
            let mut j = i;
            while j + 1 < marks.len()
                && marks[j + 1].0 == voice
                && marks[j + 1].1 == marks[j].1 + 1
                && marks[j + 1].3
            {
                j += 1;
            }
            let (start, end) = (x - label / 2.0, marks[j].2 + label / 2.0);
            let width = (end - start).max(label);
            self.glyph(
                GlyphKind::PalmMute { run: true },
                start + width / 2.0,
                y,
                width,
            );
            i = j + 1;
        }
    }
}

impl Out {
    fn line(&mut self, kind: LineKind, x1: f32, y1: f32, x2: f32, y2: f32) {
        self.lines.push(Line {
            kind,
            x1,
            y1,
            x2,
            y2,
        });
    }

    fn glyph(&mut self, kind: GlyphKind, x: f32, y: f32, width: f32) {
        self.glyphs.push(Glyph { kind, x, y, width });
    }
}

impl Ctx<'_> {
    fn staff_top(&self) -> f32 {
        self.m.above_staff
    }

    fn string_y(&self, string: u8) -> f32 {
        self.staff_top() + (string as f32 - 1.0) * self.m.string_spacing
    }

    fn staff_bottom(&self) -> f32 {
        self.string_y(self.strings)
    }

    /// One stave of a system, in stave coordinates (`y` is the system's document y).
    /// `scale` is shared by every stave of the system so bar lines line up.
    fn emit_system(
        &self,
        sys: &OutlineSystem,
        y: f32,
        plans: &[&BarPlan],
        diagnostic_bars: &BTreeSet<usize>,
    ) -> SystemLayout {
        let (index, scale, header_extra) = (sys.index, sys.scale, sys.header_extra);
        let m = self.m;
        let mut out = Out {
            lines: Vec::new(),
            glyphs: Vec::new(),
            hits: Vec::new(),
            seq: Vec::new(),
            palm: Vec::new(),
        };
        let top = self.staff_top();
        let bottom = self.staff_bottom();
        let middle = (top + bottom) / 2.0;

        // Header: TAB clef on every system, open-string names on the first.
        let header_x = m.margin_left;
        out.glyph(
            GlyphKind::TabClef,
            header_x + m.header_width * 0.65,
            middle,
            m.header_width * 0.5,
        );
        if index == 0 {
            for (i, p) in self.track.fretted().tuning.strings().iter().enumerate() {
                let string = i as u8 + 1;
                let name = p.to_string();
                let name = name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '-');
                out.glyph(
                    GlyphKind::StringName {
                        string,
                        name: name.to_string(),
                    },
                    header_x + m.digit_width * 0.6,
                    self.string_y(string),
                    m.digit_width * name.len() as f32,
                );
            }
        }

        let mut x = m.margin_left + m.header_width + header_extra;
        let mut bars = Vec::with_capacity(plans.len());
        for (k, plan) in plans.iter().enumerate() {
            let width = bar_width(plan, k == 0, scale);
            let last_in_system = k + 1 == plans.len();
            let geo = bar_geometry(
                m,
                self.master,
                plan,
                x,
                width,
                scale,
                k == 0,
                last_in_system,
            );
            self.emit_bar(&mut out, plan, &geo, x, width);
            if k == 0 {
                out.glyph(
                    GlyphKind::BarNumber {
                        number: plan.bar + 1,
                    },
                    x + m.digit_width,
                    top - m.above_staff * 0.35,
                    m.digit_width * digits(plan.bar + 1) as f32,
                );
            }
            bars.push(BarLayout {
                bar: plan.bar,
                x,
                width,
                diagnostic: diagnostic_bars.contains(&plan.bar),
            });
            x += width;
        }
        out.emit_palm_mute(top - m.above_staff * 0.6, m);
        // EP2: the courtesy area after the last bar (0 with TAB only): the strings run
        // over it, and a courtesy time signature is centred where notation has its own.
        if let Some(c) = courtesy_of(self.master, sys, x)
            && let Some(ts) = c.time
        {
            let (old, new) = (&self.master[c.bar - 1], &self.master[c.bar]);
            let centre = crate::engrave::courtesy_time_centre_sp(old, new).expect("changes");
            out.glyph(
                GlyphKind::TimeSignature {
                    numerator: ts.numerator(),
                    denominator: ts.denominator(),
                },
                x + centre * m.staff_space(),
                (top + bottom) / 2.0,
                m.time_signature_width,
            );
        }
        let string_end = x + sys.courtesy;
        let staff_start = m.margin_left;
        for s in 1..=self.strings {
            let sy = self.string_y(s);
            out.lines.insert(
                (s - 1) as usize,
                Line {
                    kind: LineKind::String,
                    x1: staff_start,
                    y1: sy,
                    x2: string_end,
                    y2: sy,
                },
            );
        }
        SystemLayout {
            index,
            y,
            height: bottom + tab_below(self.rhythm, m),
            staff_top: top,
            bars,
            lines: out.lines,
            glyphs: out.glyphs,
            hits: out.hits,
            notation: NotationStaff::default(),
        }
    }

    /// The notation stave of this track in a system, in stave coordinates; bars and
    /// columns are those of the TAB stave (the same geometry).
    fn emit_notation(
        &self,
        sys: &OutlineSystem,
        y: f32,
        plans: &[&BarPlan],
        above: f32,
        height: f32,
        diagnostic_bars: &BTreeSet<usize>,
    ) -> SystemLayout {
        let m = self.m;
        let mut x = m.margin_left + m.header_width + sys.header_extra;
        let mut bars = Vec::with_capacity(plans.len());
        let mut parts = Vec::with_capacity(plans.len());
        let mut beat_hits = Vec::new();
        for (k, plan) in plans.iter().enumerate() {
            let width = bar_width(plan, k == 0, sys.scale);
            let geo = bar_geometry(
                m,
                self.master,
                plan,
                x,
                width,
                sys.scale,
                k == 0,
                k + 1 == plans.len(),
            );
            let (np, cols) = plan.notation[self.stave]
                .as_ref()
                .expect("notation planned");
            // Beat regions: the beat's column (TAB's x range) over the stave box.
            let content = self.track.bar(plan.bar).expect("H-02");
            for (i, pb) in np.beats.iter().enumerate() {
                let (bx, bw) = geo.columns[cols[i]];
                beat_hits.push(HitRegion {
                    rect: Rect {
                        x: bx,
                        y: 0.0,
                        w: bw,
                        h: height,
                    },
                    bar: plan.bar,
                    string: 0,
                    target: HitTarget::Beat {
                        voice: pb.voice,
                        beat: pb.beat,
                        beat_id: content.voices[pb.voice].beats[pb.beat].id,
                    },
                });
            }
            parts.push((np, cols.as_slice(), geo, &self.master[plan.bar]));
            bars.push(BarLayout {
                bar: plan.bar,
                x,
                width,
                diagnostic: diagnostic_bars.contains(&plan.bar),
            });
            x += width;
        }
        let stave = crate::engrave::Stave {
            sp: m.staff_space(),
            lines_top: above,
            header_x: m.margin_left,
            key: self.master[sys.first_bar].key,
            plans: parts,
            masters: self.master,
            courtesy: courtesy_of(self.master, sys, x),
        };
        let notation = stave.emit(x + sys.courtesy);
        // Head regions first (one per note, the head's box grown by a pad), then the
        // beat regions; `hit_test` prefers heads (ADR-041 section 10).
        let pad = crate::engrave::HEAD_HIT_PAD_SP * m.staff_space();
        let beat_id = |bar: usize, voice: usize, beat: usize| {
            self.track.bar(bar).expect("H-02").voices[voice].beats[beat].id
        };
        let mut hits: Vec<HitRegion> = notation
            .facts
            .notes
            .iter()
            .map(|n| HitRegion {
                rect: Rect {
                    x: n.head.x - pad,
                    y: (n.head.y - pad).max(0.0),
                    w: n.head.w + 2.0 * pad,
                    h: n.head.h + 2.0 * pad,
                },
                bar: n.bar,
                string: n.string,
                target: HitTarget::Beat {
                    voice: n.voice,
                    beat: n.beat,
                    beat_id: beat_id(n.bar, n.voice, n.beat),
                },
            })
            .collect();
        for h in &mut hits {
            h.rect.h = h.rect.h.min(height - h.rect.y);
        }
        hits.extend(beat_hits);
        SystemLayout {
            index: sys.index,
            y,
            height,
            staff_top: above,
            bars,
            lines: Vec::new(),
            glyphs: Vec::new(),
            hits,
            notation,
        }
    }

    fn emit_bar(&self, out: &mut Out, plan: &BarPlan, geo: &BarGeometry, x: f32, width: f32) {
        let m = self.m;
        let master = &self.master[plan.bar];
        let top = self.staff_top();
        let bottom = self.staff_bottom();
        let middle = (top + bottom) / 2.0;
        let end = x + width;
        let last_in_system = geo.last_in_system;

        // Left bar line or repeat start (thick, thin, dots).
        if master.repeat_start {
            out.line(LineKind::ThickBarLine, x + 1.0, top, x + 1.0, bottom);
            out.line(LineKind::BarLine, x + 4.0, top, x + 4.0, bottom);
            out.glyph(
                GlyphKind::RepeatDots,
                x + m.repeat_width * 0.75,
                middle,
                2.0,
            );
        } else {
            out.line(LineKind::BarLine, x, top, x, bottom);
        }
        // EP3: the double bar line before a key change (notation shown only).
        for dx in [geo.double_left, geo.double_right].into_iter().flatten() {
            out.line(LineKind::BarLine, dx, top, dx, bottom);
        }
        if let Some(centre) = geo.time_signature_centre {
            out.glyph(
                GlyphKind::TimeSignature {
                    numerator: master.time_signature.numerator(),
                    denominator: master.time_signature.denominator(),
                },
                centre,
                middle,
                plan.time_signature_width,
            );
        }
        let content_start = geo.content_start;

        // Right side: repeat end, final bar line or system end line.
        let is_final = plan.bar + 1 == self.master.len();
        if let Some(count) = master.repeat_end {
            out.glyph(
                GlyphKind::RepeatDots,
                end - m.repeat_width * 0.75,
                middle,
                2.0,
            );
            out.line(LineKind::BarLine, end - 4.0, top, end - 4.0, bottom);
            out.line(LineKind::ThickBarLine, end - 1.0, top, end - 1.0, bottom);
            out.glyph(
                GlyphKind::RepeatCount { count },
                end - m.repeat_width,
                top - m.string_spacing * 0.8,
                m.digit_width * 2.0,
            );
        } else if is_final {
            out.line(LineKind::BarLine, end - 4.0, top, end - 4.0, bottom);
            out.line(LineKind::ThickBarLine, end - 1.0, top, end - 1.0, bottom);
        } else if last_in_system {
            out.line(LineKind::BarLine, end, top, end, bottom);
        }

        // Volta bracket and marker above the staff.
        if !master.alternate_endings.is_empty() {
            let vy = top - m.above_staff * 0.6;
            out.line(LineKind::Volta, x + 2.0, vy, end - 2.0, vy);
            out.line(
                LineKind::Volta,
                x + 2.0,
                vy,
                x + 2.0,
                vy + m.string_spacing * 0.6,
            );
            out.glyph(
                GlyphKind::Volta {
                    endings: master.alternate_endings.clone(),
                },
                x + 2.0 + m.digit_width * 1.5,
                vy + m.string_spacing * 0.5,
                m.digit_width * 2.0 * master.alternate_endings.len() as f32,
            );
        }
        if let Some(text) = &master.marker {
            out.glyph(
                GlyphKind::Marker { text: text.clone() },
                x + m.bar_padding + m.digit_width * text.chars().count() as f32 * 0.5,
                top - m.above_staff * 0.85,
                m.digit_width * text.chars().count() as f32,
            );
        }

        // Columns (shared with the notation stave).
        let col_x = &geo.columns;
        let content_end = geo.content_end;
        let inner_end = end
            - m.bar_padding.min(width)
            - if master.repeat_end.is_some() {
                m.repeat_width
            } else {
                0.0
            };

        let content = self.track.bar(plan.bar).expect("H-02");
        let stave = &plan.staves[self.stave];
        for (v, voice) in content.voices.iter().enumerate() {
            let mut placed = Vec::with_capacity(voice.beats.len());
            for (k, beat) in voice.beats.iter().enumerate() {
                let t = stave.voice_onsets[v][k];
                let col = stave.voice_cols[v][k];
                let (bx, bw) = col_x[col];
                let center = geo.centres[col];
                for note in &beat.notes {
                    let p = note.position();
                    let x_mark = note.effects.dead || note.effects.string_percussive;
                    out.glyph(
                        GlyphKind::Fret {
                            fret: p.fret.0,
                            tied: note.tie,
                            dead: x_mark,
                            let_ring: note.effects.let_ring,
                        },
                        center,
                        self.string_y(p.string.get()),
                        fret_glyph_width(p.fret.0, note.tie, x_mark, m),
                    );
                }
                self.emit_technique_marks(out, v, beat, center);
                for s in 1..=self.strings {
                    out.hits.push(HitRegion {
                        rect: self.string_rect(bx, bw, s),
                        bar: plan.bar,
                        string: s,
                        target: HitTarget::Beat {
                            voice: v,
                            beat: k,
                            beat_id: beat.id,
                        },
                    });
                }
                placed.push((center, t, beat));
            }
            if self.rhythm {
                self.emit_rhythm(out, master, v, &placed);
            }
            // Append slot after the last beat (the whole content area when empty).
            let (ax, aw) = if voice.beats.is_empty() {
                (
                    content_start,
                    (content_end.max(inner_end) - content_start).max(1.0),
                )
            } else {
                (content_end, (end - content_end).max(1.0))
            };
            for s in 1..=self.strings {
                out.hits.push(HitRegion {
                    rect: self.string_rect(ax, aw, s),
                    bar: plan.bar,
                    string: s,
                    target: HitTarget::Append { voice: v },
                });
            }
        }
    }

    /// Marks above the staff for one beat (ADR-035): stroke arrow, accent and "S" in
    /// one row; palm mute is collected for the system's "P.M." row.
    fn emit_technique_marks(&self, out: &mut Out, voice: usize, beat: &Beat, center: f32) {
        let m = self.m;
        let row = self.staff_top() - m.above_staff * 0.3;
        if let Some(stroke) = beat.stroke {
            out.glyph(
                GlyphKind::Stroke {
                    up: stroke == mc_score::Stroke::Up,
                },
                center - m.digit_width,
                row,
                m.digit_width,
            );
        }
        if beat.notes.iter().any(|n| n.effects.accent) {
            out.glyph(GlyphKind::Accent, center, row, m.digit_width);
        }
        if beat.notes.iter().any(|n| n.effects.string_percussive) {
            out.glyph(
                GlyphKind::StringPercussive,
                center + m.digit_width,
                row,
                m.digit_width,
            );
        }
        if out.seq.len() <= voice {
            out.seq.resize(voice + 1, 0);
        }
        let seq = out.seq[voice];
        out.seq[voice] += 1;
        let muted = beat.notes.iter().filter(|n| n.effects.palm_mute).count();
        if muted > 0 {
            out.palm
                .push((voice, seq, center, muted == beat.notes.len()));
        }
    }

    fn string_rect(&self, x: f32, w: f32, string: u8) -> Rect {
        let h = self.m.string_spacing;
        Rect {
            x,
            y: self.string_y(string) - h / 2.0,
            w,
            h,
        }
    }

    /// Stems, beams, flags, dots, rests and tuplet numbers of one voice. Voice 0 has
    /// its rhythm below the staff, other voices above.
    fn emit_rhythm(
        &self,
        out: &mut Out,
        master: &MasterBar,
        voice: usize,
        placed: &[(f32, Rational, &Beat)],
    ) {
        let m = self.m;
        let down = voice == 0;
        let dir = if down { 1.0 } else { -1.0 };
        let base_y = if down {
            self.staff_bottom() + m.string_spacing * 0.4
        } else {
            self.staff_top() - m.string_spacing * 0.4
        };
        let stem_end = |exponent: u8| {
            let len = if exponent == 1 {
                m.stem_length * 0.5
            } else {
                m.stem_length
            };
            base_y + dir * len
        };
        let beam_gap = m.string_spacing * 0.35;
        let stub = m.digit_width * 1.2;
        let window = beam_window(master);

        // Stems, dots and rests.
        for (x, _, beat) in placed {
            let e = beat.value.base().exponent();
            let dots = beat.value.dots();
            if beat.notes.is_empty() {
                out.glyph(
                    GlyphKind::Rest { exponent: e, dots },
                    *x,
                    base_y + dir * m.stem_length * 0.6,
                    m.digit_width,
                );
                continue;
            }
            if e >= 1 {
                out.line(LineKind::Stem, *x, base_y, *x, stem_end(e));
            }
            for d in 0..dots {
                out.glyph(
                    GlyphKind::Dot,
                    x + m.digit_width * (0.7 + 0.5 * d as f32),
                    stem_end(e.max(1)) - dir * m.string_spacing * 0.3,
                    2.0,
                );
            }
        }

        // Beam groups: consecutive non-rest beats shorter than a quarter whose onsets
        // fall in the same beam window.
        let mut i = 0;
        while i < placed.len() {
            let levels = |k: usize| -> u8 {
                let b = placed[k].2;
                if b.notes.is_empty() {
                    0
                } else {
                    b.value.base().exponent().saturating_sub(2)
                }
            };
            if levels(i) == 0 {
                i += 1;
                continue;
            }
            let group_window = window_index(placed[i].1, window);
            let mut j = i + 1;
            while j < placed.len()
                && levels(j) > 0
                && window_index(placed[j].1, window) == group_window
            {
                j += 1;
            }
            let members: Vec<(f32, u8)> = (i..j).map(|k| (placed[k].0, levels(k))).collect();
            let y_at = |level: u8| stem_end(2) - dir * (level as f32 - 1.0) * beam_gap;
            let max_level = members.iter().map(|(_, l)| *l).max().unwrap_or(0);
            for level in 1..=max_level {
                let y = y_at(level);
                if members.len() == 1 {
                    let (x, _) = members[0];
                    out.line(LineKind::Beam, x, y, x + stub, y);
                    continue;
                }
                for k in 0..members.len() {
                    let (x, l) = members[k];
                    if l < level {
                        continue;
                    }
                    let next = members.get(k + 1).filter(|(_, nl)| *nl >= level);
                    let prev = k
                        .checked_sub(1)
                        .map(|p| members[p])
                        .filter(|(_, pl)| *pl >= level);
                    if let Some((nx, _)) = next {
                        out.line(LineKind::Beam, x, y, *nx, y);
                    } else if prev.is_none() {
                        let toward = if k + 1 < members.len() { stub } else { -stub };
                        out.line(LineKind::Beam, x, y, x + toward, y);
                    }
                }
            }
            i = j;
        }

        // Tuplet numbers: runs of beats with the same ratio, `actual` beats per group.
        let mut i = 0;
        while i < placed.len() {
            let Some(tuplet) = placed[i].2.value.tuplet() else {
                i += 1;
                continue;
            };
            let mut j = i + 1;
            while j < placed.len()
                && j - i < tuplet.actual() as usize
                && placed[j].2.value.tuplet() == Some(tuplet)
            {
                j += 1;
            }
            let cx = (placed[i].0 + placed[j - 1].0) / 2.0;
            out.glyph(
                GlyphKind::Tuplet {
                    actual: tuplet.actual(),
                },
                cx,
                stem_end(2) + dir * m.string_spacing * 0.8,
                m.digit_width * digits(tuplet.actual() as usize) as f32,
            );
            i = j;
        }
    }
}

/// Beam grouping window: a dotted quarter in compound meters (6/8, 9/8, 12/8 ...),
/// otherwise a quarter note.
fn beam_window(master: &MasterBar) -> Rational {
    let ts = master.time_signature;
    let (n, d) = (ts.numerator(), ts.denominator());
    if d >= 8 && n > 3 && n % 3 == 0 {
        Rational::new(3, d as i64).expect("non-zero")
    } else {
        Rational::new(1, 4).expect("non-zero")
    }
}

fn window_index(onset: Rational, window: Rational) -> i64 {
    let q = onset.checked_div(window).unwrap_or(Rational::ZERO);
    q.numerator().div_euclid(q.denominator())
}

fn digits(n: usize) -> usize {
    n.to_string().len()
}
