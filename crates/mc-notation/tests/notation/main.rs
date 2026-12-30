//! Notation staff tests (ADR-041 section 8): L2 to L6 and L10.

mod check;
mod fonts;
mod page;
mod random;
mod samples;
mod svg;

use mc_notation::{
    LayoutMetrics, ScoreLayout, ShownTrack, StaffConfiguration, layout_score_systems,
    layout_score_with, outline_score_with,
};
use mc_score::Score;

pub fn both(score: &Score) -> Vec<ShownTrack> {
    score
        .tracks()
        .map(|t| ShownTrack {
            track: t.id(),
            staves: StaffConfiguration::NOTATION_AND_TAB,
        })
        .collect()
}

pub fn layout(score: &Score, m: &LayoutMetrics) -> ScoreLayout {
    layout_score_with(score, &both(score), m).expect("layout")
}

fn inputs() -> Vec<(&'static str, Score, bool)> {
    samples::all()
}

fn metrics_variants() -> Vec<LayoutMetrics> {
    vec![
        LayoutMetrics::default(),
        LayoutMetrics {
            width: 520.0,
            ..LayoutMetrics::default()
        },
    ]
}

#[test]
fn l2_l3_l4_s11_inputs_and_fixtures_have_no_violation() {
    for (name, score, _) in inputs() {
        for m in metrics_variants() {
            let l = layout(&score, &m);
            let r = check::check(&score, &l);
            assert!(r.notes > 0 || name == "rests", "{name}: no notes checked");
            assert!(
                r.violations.is_empty(),
                "{name} width {}:\n{}",
                m.width,
                r.summary()
            );
        }
    }
}

#[test]
fn l2_l3_l4_random_scores_have_no_violation() {
    let m = LayoutMetrics::default();
    let (mut notes, mut checks) = (0, 0);
    for seed in 0..300 {
        let score = random::random_score(seed);
        let l = layout(&score, &m);
        let r = check::check(&score, &l);
        notes += r.notes;
        checks += r.rule_checks;
        assert!(r.violations.is_empty(), "seed {seed}:\n{}", r.summary());
    }
    assert!(
        notes > 3000 && checks > 20000,
        "{notes} notes, {checks} checks"
    );
}

/// `bars` whole-note bars of the chord D3 G3 D4 sounding (string 4 open, string 3 open,
/// string 2 fret 3), each tied from the previous bar.
fn tied_chord_chain(bars: usize) -> Score {
    use mc_score::{BeatRef, FrettedInstrument, InstrumentSpec, MasterBar};
    use mc_theory::fretted::{Fret, FretPosition, StringIndex};
    use mc_theory::{BaseValue, NoteValue, Tempo};
    let mut s = Score::new(
        "Chain",
        InstrumentSpec::Fretted(FrettedInstrument::standard_guitar()),
        MasterBar::default(),
        Tempo::from_bpm(100).unwrap(),
    )
    .unwrap();
    s.insert_master_bars(1, bars - 1, MasterBar::default())
        .unwrap();
    let t = s.track_at(0).unwrap().id();
    for bar in 0..bars {
        let (beat, _) = s
            .insert_beat(t, bar, 0, 0, NoteValue::plain(BaseValue::WHOLE))
            .unwrap();
        let r = BeatRef {
            track: t,
            bar,
            voice: 0,
            beat,
        };
        for (string, fret) in [(4, 0), (3, 0), (2, 3)] {
            let p = FretPosition {
                string: StringIndex::new(string).unwrap(),
                fret: Fret(fret),
            };
            let (id, _) = s.set_note(r, p).unwrap();
            if bar > 0 {
                s.set_tie(r, id, true).unwrap();
            }
        }
    }
    s
}

/// EP5 coverage: the random scores at a narrow width (about one bar per system) break
/// ties across systems, and every half is checked (no vacuous rule).
#[test]
fn ep5_ties_across_system_breaks_are_checked() {
    let m = LayoutMetrics {
        width: 400.0,
        ..LayoutMetrics::default()
    };
    let mut halves = 0;
    for seed in 0..300 {
        let score = random::random_score(seed);
        let r = check::check(&score, &layout(&score, &m));
        // The EP5 rules. At this width a dense bar can be wider than its system and
        // is compressed (beats overlap, a limit older than 6c-6); every rule is
        // checked at the normal widths by the L2 to L4 tests.
        let ties: Vec<_> = r
            .violations
            .iter()
            .filter(|(rule, _)| rule.starts_with("tie"))
            .collect();
        assert!(ties.is_empty(), "seed {seed}: {ties:?}");
        halves += r.tie_halves;
    }
    // A chord of three notes tied through eight bars, one bar per system: 7 breaks.
    let chain = tied_chord_chain(8);
    let narrow = LayoutMetrics {
        width: 200.0,
        ..LayoutMetrics::default()
    };
    let l = layout(&chain, &narrow);
    assert_eq!(l.systems.len(), 8, "one bar per system");
    let r = check::check(&chain, &l);
    assert!(r.violations.is_empty(), "chain:\n{}", r.summary());
    assert_eq!(
        r.tie_halves,
        7 * 3 * 2,
        "every break, both halves, three strings"
    );
    halves += r.tie_halves;
    assert!(halves > 20, "{halves} tie halves at system breaks");
}

/// Fret numbers on one string of one TAB stave that overlap horizontally (boxes
/// centred on the glyph x, `width` wide). Numbers in the same column (two voices on
/// one string at one onset) are not counted: they share a position by design.
fn overlapping_frets(l: &ScoreLayout) -> (usize, Vec<String>) {
    use mc_notation::GlyphKind;
    let mut checked = 0;
    let mut bad = Vec::new();
    for sys in &l.systems {
        for st in sys
            .staves
            .iter()
            .filter(|s| s.kind == mc_notation::StaveKind::Tab)
        {
            let mut by_string: std::collections::BTreeMap<i64, Vec<(f32, f32)>> =
                Default::default();
            for g in &st.layout.glyphs {
                if let GlyphKind::Fret { .. } = g.kind {
                    by_string
                        .entry((g.y * 100.0).round() as i64)
                        .or_default()
                        .push((g.x - g.width / 2.0, g.x + g.width / 2.0));
                }
            }
            for v in by_string.values_mut() {
                v.sort_by(|a, b| a.0.total_cmp(&b.0));
                for w in v.windows(2) {
                    checked += 1;
                    let same_column = ((w[0].0 + w[0].1) - (w[1].0 + w[1].1)).abs() < 0.01;
                    if !same_column && w[0].1 > w[1].0 + 0.01 {
                        bad.push(format!(
                            "system {} track {}: {:.2}..{:.2} and {:.2}..{:.2}",
                            sys.index,
                            st.track.raw(),
                            w[0].0,
                            w[0].1,
                            w[1].0,
                            w[1].1
                        ));
                    }
                }
            }
        }
    }
    (checked, bad)
}

/// ADR-041 PR3: at the print metrics (A4, staff scale 0.6) the notation checks find no
/// violation and TAB fret numbers on one string do not overlap.
#[test]
fn pr3_engraving_holds_at_the_print_staff_size() {
    let m = mc_notation::PageSetup::default().metrics();
    assert!((m.string_spacing - 7.2).abs() < 1e-4);
    let (mut notes, mut pairs) = (0, 0);
    let mut scores: Vec<(String, Score)> = inputs()
        .into_iter()
        .map(|(n, s, _)| (n.to_string(), s))
        .collect();
    scores.extend((0..300).map(|seed| (format!("seed {seed}"), random::random_score(seed))));
    for (name, score) in &scores {
        let l = layout(score, &m);
        let r = check::check(score, &l);
        notes += r.notes;
        assert!(r.violations.is_empty(), "{name}:\n{}", r.summary());
        let (n, bad) = overlapping_frets(&l);
        pairs += n;
        assert!(
            bad.is_empty(),
            "{name}: overlapping frets\n{}",
            bad.join("\n")
        );
    }
    assert!(
        notes > 3000 && pairs > 3000,
        "{notes} notes, {pairs} fret pairs"
    );
}

/// The fret-overlap check catches overlap: with every fret box eight times wider,
/// neighbouring numbers on one string collide.
#[test]
fn pr3_fret_overlap_check_catches_a_collision() {
    let m = mc_notation::PageSetup::default().metrics();
    let score = samples::scale();
    let clean = layout(&score, &m);
    assert!(overlapping_frets(&clean).1.is_empty());
    let mut l = clean.clone();
    for sys in &mut l.systems {
        for st in &mut sys.staves {
            for g in &mut st.layout.glyphs {
                g.width *= 8.0;
            }
        }
    }
    assert!(!overlapping_frets(&l).1.is_empty());
}

/// The random scores exercise what the checks look at (no vacuous property).
#[test]
#[ignore = "diagnosis: prints one random score's notation facts (S11_SEED)"]
fn print_random_facts() {
    let seed: u64 = option_env!("S11_SEED")
        .and_then(|s| s.parse().ok())
        .unwrap_or(8);
    let score = random::random_score(seed);
    let l = layout(&score, &LayoutMetrics::default());
    println!("{}", check::check(&score, &l).summary());
    for sys in &l.systems {
        for st in sys
            .staves
            .iter()
            .filter(|s| s.kind == mc_notation::StaveKind::Notation)
        {
            for n in &st.layout.notation.facts.notes {
                println!(
                    "bar {} v{} b{} {} pos {} head x {:.2}..{:.2} ledgers {:?}",
                    n.bar,
                    n.voice,
                    n.beat,
                    n.written,
                    n.position,
                    n.head.x,
                    n.head.right(),
                    n.ledgers
                        .iter()
                        .map(|l| (l.x1, l.x2, l.y1))
                        .collect::<Vec<_>>()
                );
            }
        }
    }
}

/// ADR-041 section 15: crossed voices, a second, unisons; on screen and print sizes.
#[test]
fn s15_voices_meeting_at_one_onset() {
    let score = samples::voices_meeting();
    for m in [
        LayoutMetrics::default(),
        mc_notation::PageSetup::default().metrics(),
    ] {
        let l = layout(&score, &m);
        let r = check::check(&score, &l);
        assert!(r.violations.is_empty(), "{}", r.summary());
        let st = l.systems[0]
            .staves
            .iter()
            .find(|s| s.kind == mc_notation::StaveKind::Notation)
            .unwrap();
        let n = &st.layout.notation;
        let head = |bar: usize, voice: usize, beat: usize| {
            n.facts
                .notes
                .iter()
                .find(|f| f.bar == bar && f.voice == voice && f.beat == beat)
                .unwrap()
                .head
        };
        let stem = |bar: usize, voice: usize, beat: usize| {
            n.facts
                .stems
                .iter()
                .find(|s| s.bar == bar && s.voice == voice && s.beat == beat)
                .unwrap()
                .x
        };
        let eps = 0.01;
        // Crossed: the up-stem voice moves right of the down-stem voice.
        let (up, down) = (head(0, 0, 0), head(0, 1, 0));
        assert!(up.x >= down.right() - eps, "crossed {up:?} {down:?}");
        // A second: the down-stem voice moves right; the stems line up.
        let (up, down) = (head(0, 0, 1), head(0, 1, 1));
        assert!(down.x >= up.right() - eps, "second {up:?} {down:?}");
        let t = mc_notation::smufl::DEFAULTS.stem_thickness * n.staff_space;
        assert!((stem(0, 0, 1) - stem(0, 1, 1)).abs() <= t + eps);
        // A unison of two quarters shares one head.
        assert_eq!(head(0, 0, 2), head(0, 1, 2));
        // A third: nothing moves.
        assert!((head(0, 0, 3).x - head(0, 1, 3).x).abs() < eps);
        // A unison with different heads: side by side.
        let (up, down) = (head(1, 0, 0), head(1, 1, 0));
        assert!(down.x >= up.right() - eps, "unison {up:?} {down:?}");
    }
}

/// ADR-041 section 15: two down-stem voices at one onset are set side by side: a
/// second, a unison with another head, and a third (where a stem would cross a head).
#[test]
fn s15_two_down_stem_voices() {
    let score = samples::three_voices();
    for m in [
        LayoutMetrics::default(),
        mc_notation::PageSetup::default().metrics(),
    ] {
        let l = layout(&score, &m);
        let r = check::check(&score, &l);
        assert!(r.violations.is_empty(), "{}", r.summary());
        let n = &l.systems[0]
            .staves
            .iter()
            .find(|s| s.kind == mc_notation::StaveKind::Notation)
            .unwrap()
            .layout
            .notation;
        let head = |voice: usize, beat: usize| {
            n.facts
                .notes
                .iter()
                .find(|f| f.bar == 0 && f.voice == voice && f.beat == beat)
                .unwrap()
                .head
        };
        let eps = 0.01;
        assert!(head(2, 0).x >= head(1, 0).right() - eps, "second");
        assert!(head(2, 1).x >= head(1, 1).right() - eps, "unison");
        // Beat 3 of voice 3 is index 3 (after the eighth and its rest).
        assert!(head(2, 3).x >= head(1, 2).right() - eps, "third");
    }
}

/// Section 15 negative control: with the voices put back in one place, the check sees
/// the collision.
#[test]
fn s15_voices_apart_check_catches_a_collision() {
    let score = samples::voices_meeting();
    let mut l = layout(&score, &LayoutMetrics::default());
    let st = l.systems[0]
        .staves
        .iter_mut()
        .find(|s| s.kind == mc_notation::StaveKind::Notation)
        .unwrap();
    let facts = &mut st.layout.notation.facts;
    let x = facts
        .notes
        .iter()
        .find(|f| f.bar == 0 && f.voice == 0 && f.beat == 1)
        .unwrap()
        .head
        .x;
    for f in facts.notes.iter_mut() {
        if f.bar == 0 && f.voice == 1 && f.beat == 1 {
            f.head.x = x;
        }
    }
    assert!(check::check(&score, &l).has("voices-apart"));
}

#[test]
fn random_scores_cover_the_rules() {
    let m = LayoutMetrics::default();
    let (mut acc, mut ties, mut seconds, mut tuplets, mut two_voices, mut ledgers, mut keys) =
        (0, 0, 0, 0, 0, 0, 0);
    let mut met = 0;
    for seed in 0..300 {
        let score = random::random_score(seed);
        let l = layout(&score, &m);
        for sys in &l.systems {
            for st in &sys.staves {
                let f = &st.layout.notation.facts;
                acc += f.notes.iter().filter(|n| n.accidental.is_some()).count();
                ties += st.layout.notation.ties.len();
                seconds += f.notes.iter().filter(|n| n.displaced).count();
                tuplets += f.tuplets.len();
                two_voices += f.stems.iter().filter(|s| s.voice == 1).count();
                // Section 15: heads moved off their anchor for the other voice (a head
                // not displaced by a second in its own chord sits centred on the
                // anchor unless it was moved).
                met += f
                    .notes
                    .iter()
                    .filter(|n| {
                        !n.displaced
                            && f.anchors.iter().any(|a| {
                                (a.bar, a.voice, a.beat) == (n.bar, n.voice, n.beat)
                                    && (n.head.x - (a.x - n.head.w / 2.0)).abs() > 0.1 * n.head.w
                            })
                    })
                    .count();
                ledgers += f.notes.iter().filter(|n| !n.ledgers.is_empty()).count();
                keys += f.key_signs;
            }
        }
    }
    for (what, n) in [
        ("accidentals", acc),
        ("ties", ties),
        ("seconds", seconds),
        ("tuplets", tuplets),
        ("second-voice stems", two_voices),
        ("voices moved apart", met),
        ("ledger lines", ledgers),
        ("key signs", keys),
    ] {
        assert!(n >= 20, "only {n} {what}");
    }
}

#[test]
fn l10_windowed_layout_equals_the_full_layout_and_runs_repeat() {
    let m = LayoutMetrics {
        width: 520.0,
        ..LayoutMetrics::default()
    };
    for (name, score, _) in inputs() {
        let full = layout(&score, &m);
        assert_eq!(full, layout(&score, &m), "{name}: two runs differ");
        let outline = outline_score_with(&score, &both(&score), &m).unwrap();
        assert_eq!(outline.systems.len(), full.systems.len());
        for i in 0..outline.systems.len() {
            let one = layout_score_systems(&score, &outline, i..i + 1, &m).unwrap();
            assert_eq!(one[0], full.systems[i], "{name}: system {i}");
        }
    }
}

/// The `notation_keys` fixture (used by the CLI for app review) is the S11 `keys`
/// input: the same layout.
#[test]
fn notation_keys_fixture_equals_the_s11_input() {
    let m = LayoutMetrics::default();
    let fixture = mc_score::fixtures::notation_keys();
    assert_eq!(
        svg::canonical(&layout(&fixture, &m)),
        svg::canonical(&layout(&samples::keys(), &m))
    );
}

// ------------------------------------------------------------------ 6c-4 hits

/// H1 and H2 on one layout: coverage, boxes, no overlap within a voice, and the same
/// addressing as the TAB stave.
fn check_hits(name: &str, score: &Score, l: &ScoreLayout) -> usize {
    use mc_notation::{HitTarget, StaveKind};
    use std::collections::BTreeMap;
    let mut regions = 0;
    for sys in &l.systems {
        for track in score.tracks() {
            let of = |k| {
                sys.staves
                    .iter()
                    .find(|s| s.track == track.id() && s.kind == k)
            };
            let (Some(n), Some(tab)) = (of(StaveKind::Notation), of(StaveKind::Tab)) else {
                continue;
            };
            let tab_ids: BTreeMap<(usize, usize, usize), _> = tab
                .layout
                .hits
                .iter()
                .filter_map(|h| match h.target {
                    HitTarget::Beat {
                        voice,
                        beat,
                        beat_id,
                    } => Some(((h.bar, voice, beat), beat_id)),
                    HitTarget::Append { .. } => None,
                })
                .collect();
            let facts = &n.layout.notation.facts;
            let key = |h: &mc_notation::HitRegion| match h.target {
                HitTarget::Beat {
                    voice,
                    beat,
                    beat_id,
                } => ((h.bar, voice, beat), beat_id),
                HitTarget::Append { .. } => panic!("{name}: an append region on notation"),
            };
            let mut beat_regions: BTreeMap<(usize, usize, usize), Vec<mc_notation::Rect>> =
                BTreeMap::new();
            for h in &n.layout.hits {
                regions += 1;
                let (k, id) = key(h);
                assert_eq!(
                    tab_ids.get(&k),
                    Some(&id),
                    "{name}: {k:?} addressed as on TAB"
                );
                let r = h.rect;
                assert!(
                    r.x >= -0.01 && r.y >= -0.01 && r.bottom() <= n.layout.height + 0.01,
                    "{name}: {k:?} in the box"
                );
                if h.string == 0 {
                    beat_regions.entry(k).or_default().push(r);
                } else {
                    let note = facts
                        .notes
                        .iter()
                        .find(|f| (f.bar, f.voice, f.beat) == k && f.string == h.string)
                        .unwrap_or_else(|| panic!("{name}: head region for a missing note {k:?}"));
                    let hd = note.head;
                    assert!(
                        r.x <= hd.x
                            && r.right() >= hd.right()
                            && r.y <= hd.y + 0.01
                            && r.bottom() >= hd.bottom().min(n.layout.height) - 0.01,
                        "{name}: {k:?} head region contains the head"
                    );
                }
            }
            // One beat region per notated beat; one head region per note.
            let beats: std::collections::BTreeSet<_> = facts
                .anchors
                .iter()
                .map(|a| (a.bar, a.voice, a.beat))
                .collect();
            assert_eq!(
                beat_regions
                    .keys()
                    .copied()
                    .collect::<std::collections::BTreeSet<_>>(),
                beats,
                "{name}"
            );
            assert!(
                beat_regions.values().all(|v| v.len() == 1),
                "{name}: one beat region each"
            );
            let heads = n.layout.hits.iter().filter(|h| h.string > 0).count();
            assert_eq!(heads, facts.notes.len(), "{name}: one head region per note");
            // Beat regions of one voice do not overlap.
            let mut by_voice: BTreeMap<usize, Vec<mc_notation::Rect>> = BTreeMap::new();
            for (k, v) in &beat_regions {
                by_voice.entry(k.1).or_default().push(v[0]);
            }
            for rects in by_voice.values() {
                for (i, a) in rects.iter().enumerate() {
                    for b in &rects[i + 1..] {
                        assert!(
                            a.right() <= b.x + 0.01 || b.right() <= a.x + 0.01,
                            "{name}: beat regions overlap"
                        );
                    }
                }
            }
        }
    }
    regions
}

#[test]
fn h1_h2_notation_hit_regions_cover_and_address_every_beat() {
    let m = LayoutMetrics::default();
    let mut regions = 0;
    for (name, score, _) in inputs() {
        regions += check_hits(name, &score, &layout(&score, &m));
    }
    for seed in 0..300 {
        let score = random::random_score(seed);
        regions += check_hits(&format!("seed {seed}"), &score, &layout(&score, &m));
    }
    assert!(regions > 5000, "{regions} regions");
}

#[test]
fn h3_hit_test_prefers_heads_then_the_voice() {
    use mc_notation::{HitTarget, StaveKind};
    let m = LayoutMetrics::default();
    let (mut heads, mut columns, mut two_voice) = (0, 0, 0);
    let mut inputs = inputs();
    inputs.extend((0..100).map(|s| ("random", random::random_score(s), false)));
    for (name, score, _) in inputs {
        let l = layout(&score, &m);
        for sys in &l.systems {
            for st in sys.staves.iter().filter(|s| s.kind == StaveKind::Notation) {
                let lay = &st.layout;
                let voice_of = |h: &mc_notation::HitRegion| match h.target {
                    HitTarget::Beat { voice, .. } | HitTarget::Append { voice } => voice,
                };
                for n in &lay.notation.facts.notes {
                    // At a head's centre: a head region of that note's voice, or a
                    // coinciding head of another voice (crossing voices, ADR-041 8).
                    let (cx, cy) = (n.head.x + n.head.w / 2.0, n.head.y + n.head.h / 2.0);
                    let h = lay.hit_test(cx, cy, n.voice).expect("a region");
                    assert!(h.string > 0, "{name}: a head wins at its centre");
                    if voice_of(h) == n.voice {
                        heads += 1;
                    }
                }
                for b in lay.hits.iter().filter(|h| h.string == 0) {
                    // At the bottom of the column, away from every head: the beat region.
                    let (x, y) = (b.rect.x + b.rect.w / 2.0, b.rect.bottom() - 0.5);
                    if lay
                        .hits
                        .iter()
                        .any(|h| h.string > 0 && h.rect.contains(x, y))
                    {
                        continue;
                    }
                    let v = voice_of(b);
                    let got = lay.hit_test(x, y, v).expect("a region");
                    assert_eq!(got.string, 0, "{name}");
                    assert_eq!(voice_of(got), v, "{name}: the given voice is preferred");
                    columns += 1;
                    let others = lay
                        .hits
                        .iter()
                        .filter(|h| h.string == 0 && voice_of(h) != v && h.rect.contains(x, y))
                        .count();
                    if others > 0 {
                        two_voice += 1;
                    }
                }
                // Outside every region (left of the header, above nothing).
                assert!(lay.hit_test(-5.0, -5.0, 0).is_none(), "{name}");
            }
        }
    }
    assert!(
        heads > 1000 && columns > 500 && two_voice > 20,
        "{heads} {columns} {two_voice}"
    );
}

// ------------------------------------------------------------------ L5 breakages

/// One input with every feature a breakage needs, laid out and checked clean.
fn clean(name: &str) -> (Score, ScoreLayout) {
    let (_, score, _) = inputs().into_iter().find(|(n, _, _)| *n == name).unwrap();
    let l = layout(&score, &LayoutMetrics::default());
    assert!(check::check(&score, &l).violations.is_empty());
    (score, l)
}

/// Applies `corrupt` to the first notation staff where it changes something, and
/// expects a violation of `rule`.
fn expect_caught(
    name: &str,
    rule: &str,
    corrupt: impl Fn(&mut mc_notation::NotationStaff) -> bool,
) {
    let (score, mut l) = clean(name);
    let mut changed = false;
    'outer: for sys in &mut l.systems {
        for st in &mut sys.staves {
            if st.kind == mc_notation::StaveKind::Notation && corrupt(&mut st.layout.notation) {
                changed = true;
                break 'outer;
            }
        }
    }
    assert!(
        changed,
        "{rule}: the breakage found nothing to corrupt in {name}"
    );
    let r = check::check(&score, &l);
    assert!(
        r.has(rule),
        "{rule} not caught in {name}; got:\n{}",
        r.summary()
    );
}

#[test]
fn l5_stem_rule() {
    expect_caught("scale", "stem-direction", |n| {
        n.facts.stems.first_mut().map(|s| s.up = !s.up).is_some()
    });
}

#[test]
fn l5_no_bar_reset() {
    expect_caught("keys", "accidental", |n| {
        n.facts
            .notes
            .iter_mut()
            .find(|x| x.accidental.is_some())
            .map(|x| x.accidental = None)
            .is_some()
    });
}

#[test]
fn l5_accidental_touches() {
    expect_caught("keys", "accidental-clearance", |n| {
        n.facts
            .notes
            .iter_mut()
            .find(|x| x.accidental_box.is_some())
            .map(|x| {
                let head = x.head;
                let b = x.accidental_box.as_mut().unwrap();
                b.x = head.x - b.w / 2.0;
            })
            .is_some()
    });
}

#[test]
fn l5_no_seconds() {
    expect_caught("chords", "second-sides", |n| {
        n.facts
            .notes
            .iter_mut()
            .find(|x| x.displaced)
            .map(|x| x.displaced = false)
            .is_some()
    });
}

#[test]
fn l5_dot_on_line() {
    expect_caught("tuplets", "dot-in-space", |n| {
        let top = n.lines_top;
        n.facts
            .notes
            .iter_mut()
            .find(|x| !x.dots.is_empty())
            .map(|x| x.dots[0].1 = top)
            .is_some()
    });
}

#[test]
fn l5_short_ledger() {
    expect_caught("scale", "ledger-extension", |n| {
        n.facts
            .notes
            .iter_mut()
            .find(|x| !x.ledgers.is_empty())
            .map(|x| {
                let head = x.head;
                x.ledgers[0].x2 = head.right();
            })
            .is_some()
    });
}

#[test]
fn l5_no_headroom() {
    expect_caught("scale", "inside-staff-box", |n| {
        n.glyphs
            .first_mut()
            .map(|g| g.y = -5.0 * n.staff_space)
            .is_some()
    });
}

#[test]
fn l5_no_tuplet_number() {
    expect_caught("tuplets", "tuplet-number", |n| {
        n.facts.tuplets.pop().is_some()
    });
}

#[test]
fn l5_tuplet_touches() {
    expect_caught("tuplets", "tuplet-clearance", |n| {
        let head = n.facts.notes.first().map(|x| x.head);
        match (head, n.facts.tuplets.first_mut()) {
            (Some(h), Some(t)) => {
                t.rect.x = h.x;
                t.rect.y = h.y;
                true
            }
            _ => false,
        }
    });
}

#[test]
fn l5_tuplet_by_window() {
    expect_caught("tuplets", "beam-groups", |n| {
        let Some(i) = n.facts.beams.iter().position(|b| b.beats.len() > 2) else {
            return false;
        };
        let mut g = n.facts.beams[i].clone();
        let rest = g.beats.split_off(2);
        n.facts.beams[i].beats = g.beats;
        g.beats = rest;
        n.facts.beams.push(g);
        true
    });
}

#[test]
fn l5_no_bar_rest() {
    // feature_rich has bars without beats (the `rests` input has rests as beats).
    expect_caught("feature_rich", "bar-rest", |n| {
        n.facts.bar_rests.pop().is_some()
    });
}

/// EP2 and EP3 coverage: over the random scores at two widths, courtesy signatures,
/// cancelling naturals and double bar lines all occur, and every check passes there.
#[test]
fn ep2_ep3_courtesy_naturals_and_double_bars_occur() {
    let (mut courtesy, mut cancelled, mut doubles) = (0, 0, 0);
    for width in [1000.0, 600.0] {
        let m = LayoutMetrics {
            width,
            ..LayoutMetrics::default()
        };
        for seed in 0..300 {
            let score = random::random_score(seed);
            let l = layout(&score, &m);
            let r = check::check(&score, &l);
            assert!(
                r.violations.is_empty(),
                "seed {seed} width {width}:\n{}",
                r.summary()
            );
            for sys in &l.systems {
                for st in sys
                    .staves
                    .iter()
                    .filter(|s| s.kind == mc_notation::StaveKind::Notation)
                {
                    let f = &st.layout.notation.facts;
                    courtesy += f.courtesy.len();
                    cancelled += f.cancellations.iter().filter(|c| !c.1.is_empty()).count();
                    let thin: Vec<f32> = st
                        .layout
                        .notation
                        .lines
                        .iter()
                        .filter(|x| x.kind == mc_notation::EngravedLineKind::BarLine)
                        .map(|x| x.x1)
                        .collect();
                    let sep = 0.56 * st.layout.notation.staff_space;
                    doubles += thin
                        .iter()
                        .filter(|a| thin.iter().any(|b| (*b - *a - sep).abs() < 0.01))
                        .count();
                }
            }
        }
    }
    assert!(
        courtesy > 20 && cancelled > 20 && doubles > 20,
        "{courtesy} courtesy, {cancelled} cancellations, {doubles} double bar lines"
    );
}

/// EP3: a missing cancelling natural is caught.
#[test]
fn l5_no_cancelling_natural() {
    expect_caught("keys", "key-cancellation", |n| {
        let Some(i) = n
            .glyphs
            .iter()
            .position(|g| g.glyph == mc_notation::smufl::SmuflGlyph::AccidentalNatural)
        else {
            return false;
        };
        n.glyphs.remove(i);
        true
    });
}

/// EP3: a key change without its double bar line is caught.
#[test]
fn l5_no_double_bar_line() {
    expect_caught("keys", "double-bar-line", |n| {
        let thin: Vec<usize> = (0..n.lines.len())
            .filter(|i| n.lines[*i].kind == mc_notation::EngravedLineKind::BarLine)
            .collect();
        let sep = 0.56 * n.staff_space;
        let Some(&i) = thin.iter().find(|i| {
            thin.iter()
                .any(|j| (n.lines[*j].x1 - n.lines[**i].x1 - sep).abs() < 0.01)
        }) else {
            return false;
        };
        n.lines.remove(i);
        true
    });
}

/// EP2: a system whose next one starts with a change, but without its courtesy, is
/// caught. `feature_rich` changes key and time at its last bar; the test takes the
/// first width at which that bar starts a system.
#[test]
fn l5_no_courtesy() {
    let score = mc_score::fixtures::feature_rich();
    let (m, mut l) = (300..1000)
        .step_by(10)
        .map(|w| LayoutMetrics {
            width: w as f32,
            ..LayoutMetrics::default()
        })
        .map(|m| (m, layout(&score, &m)))
        .find(|(_, l)| {
            l.systems
                .iter()
                .flat_map(|s| &s.staves)
                .any(|s| !s.layout.notation.facts.courtesy.is_empty())
        })
        .expect("a width with a courtesy");
    assert!(
        check::check(&score, &l).violations.is_empty(),
        "width {}",
        m.width
    );
    let st = l
        .systems
        .iter_mut()
        .flat_map(|s| &mut s.staves)
        .find(|s| !s.layout.notation.facts.courtesy.is_empty())
        .unwrap();
    st.layout.notation.facts.courtesy.clear();
    assert!(check::check(&score, &l).has("courtesy"));
}

/// EP5: a tie of the wrong height is caught.
#[test]
fn l5_tie_height() {
    expect_caught("keys", "tie-shape", |n| {
        n.ties.first_mut().map(|t| t.height *= 2.0).is_some()
    });
}

/// EP5: a tie into the next system without its outgoing half is caught. In `keys` the
/// first system's only tie is the half leaving bar 5.
#[test]
fn l5_no_outgoing_half_tie() {
    expect_caught("keys", "tie-across-systems", |n| n.ties.pop().is_some());
}

/// EP4: a bar-filling rest moved off the bar's centre is caught.
#[test]
fn l5_off_centre_bar_rest() {
    expect_caught("rests", "centred-bar-rest", |n| {
        let sp = n.staff_space;
        n.facts
            .rests
            .iter_mut()
            .find(|x| x.bar == 0)
            .map(|x| x.rect.x += sp)
            .is_some()
    });
}

#[test]
fn l5_double_key() {
    expect_caught("keys", "key-signature", |n| {
        if n.facts.key_signs == 0 {
            return false;
        }
        n.facts.key_signs += 1;
        true
    });
}

// ------------------------------------------------------------------ L6 boundary

/// ADR-040: `mc-notation` takes spellings and accidentals from `mc-theory` only.
#[test]
fn l6_no_spelling_or_accidental_rule_in_mc_notation() {
    let sources = [
        ("layout.rs", include_str!("../../src/layout.rs")),
        ("engrave.rs", include_str!("../../src/engrave.rs")),
        ("semantic.rs", include_str!("../../src/semantic.rs")),
        ("display.rs", include_str!("../../src/display.rs")),
        ("staff.rs", include_str!("../../src/staff.rs")),
    ];
    let forbidden = [
        "from_semitone_sharp",
        "from_semitone_flat",
        "natural_semitone",
        ".alteration(",
        "with_semitone",
        "AccidentalState",
        "fn spell",
    ];
    for (file, text) in sources {
        // Comments may name the rules; code may not use them.
        let code: String = text
            .lines()
            .filter(|l| !l.trim_start().starts_with("//"))
            .collect::<Vec<_>>()
            .join("\n");
        for f in forbidden {
            assert!(!code.contains(f), "{file} uses {f}");
        }
        // Only the semantic layer calls the mc-theory rules.
        if file != "semantic.rs" {
            for f in ["bar_accidentals", "tie_continuation", ".spell("] {
                assert!(!code.contains(f), "{file} calls {f}");
            }
        }
    }
}

// ------------------------------------------------------------------ L10 goldens

fn golden_of(name: &str) -> &'static str {
    match name {
        "scale" => include_str!("golden/scale.txt"),
        "keys" => include_str!("golden/keys.txt"),
        "chords" => include_str!("golden/chords.txt"),
        "rhythm" => include_str!("golden/rhythm.txt"),
        "tuplets" => include_str!("golden/tuplets.txt"),
        "rests" => include_str!("golden/rests.txt"),
        "feature_rich" => include_str!("golden/feature_rich.txt"),
        _ => "",
    }
}

#[test]
fn l10_canonical_layouts_match_the_goldens() {
    let m = LayoutMetrics::default();
    let mut failed = Vec::new();
    for (name, score, _) in inputs() {
        let golden = golden_of(name);
        if name == "techniques" || name == "small" {
            continue;
        }
        let text = svg::canonical(&layout(&score, &m));
        if text != golden.replace("\r\n", "\n") {
            println!("----- BEGIN {name} -----\n{text}----- END {name} -----");
            failed.push(name);
        }
    }
    assert!(
        failed.is_empty(),
        "goldens differ (printed above): {failed:?}"
    );
}

#[test]
#[ignore = "prints the review SVGs at 2x (L12); split them with the BEGIN/END markers"]
fn print_review_svgs() {
    let m = svg::scaled(2.0);
    for (name, score, _) in inputs() {
        if name == "small" {
            continue;
        }
        let l = layout(&score, &m);
        println!(
            "----- BEGIN {name}.svg -----\n{}----- END {name}.svg -----",
            svg::render(&l)
        );
    }
}

/// TAB rhythm items of a stave: stems and beams, rests, rhythm dots, tuplet numbers.
fn rhythm_items(lay: &mc_notation::SystemLayout) -> usize {
    use mc_notation::{GlyphKind, LineKind};
    lay.lines
        .iter()
        .filter(|l| matches!(l.kind, LineKind::Stem | LineKind::Beam))
        .count()
        + lay
            .glyphs
            .iter()
            .filter(|g| {
                matches!(
                    g.kind,
                    GlyphKind::Rest { .. } | GlyphKind::Dot | GlyphKind::Tuplet { .. }
                )
            })
            .count()
}

/// EP6 (ADR-041 section 13, choice 2): a track whose notation is shown has no rhythm
/// under its TAB, and that TAB stave is shorter by `below_staff - string_spacing`; a
/// TAB-only track in the same view keeps its rhythm.
#[test]
fn ep6_the_tab_rhythm_is_hidden_under_shown_notation() {
    use mc_notation::{ShownTrack, StaffConfiguration, StaveKind};
    let m = LayoutMetrics::default();
    let mut hidden_staves = 0;
    let mut kept = 0;
    let mut scores = inputs();
    scores.push((
        "two tracks",
        mc_score::fixtures::reference(mc_score::fixtures::Shape {
            tracks: 2,
            bars: 8,
            beats: 8,
            notes_per_beat: 2,
        }),
        false,
    ));
    for (name, score, _) in scores {
        let tracks: Vec<mc_score::TrackId> = score.tracks().map(|t| t.id()).collect();
        // Track 1 with notation, the others TAB only.
        let shown: Vec<ShownTrack> = tracks
            .iter()
            .enumerate()
            .map(|(i, t)| ShownTrack {
                track: *t,
                staves: if i == 0 {
                    StaffConfiguration::NOTATION_AND_TAB
                } else {
                    StaffConfiguration::TAB
                },
            })
            .collect();
        let with = layout_score_with(&score, &shown, &m).unwrap();
        let tab_only = mc_notation::layout_score(&score, &tracks, &m).unwrap();
        // Line breaks differ with notation shown, so totals per track are compared.
        let total = |l: &mc_notation::ScoreLayout, t| -> usize {
            l.systems
                .iter()
                .flat_map(|s| &s.staves)
                .filter(|s| s.kind == StaveKind::Tab && s.track == t)
                .map(|s| rhythm_items(&s.layout))
                .sum()
        };
        let tab_height = |l: &mc_notation::ScoreLayout, t| {
            l.systems
                .iter()
                .flat_map(|s| &s.staves)
                .find(|s| s.kind == StaveKind::Tab && s.track == t)
                .unwrap()
                .layout
                .height
        };
        let first = tracks[0];
        assert_eq!(total(&with, first), 0, "{name}: rhythm under notation");
        let shorter = tab_height(&tab_only, first) - tab_height(&with, first);
        assert!(
            (shorter - (m.below_staff - m.string_spacing)).abs() < 1e-3,
            "{name}: {shorter}"
        );
        hidden_staves += usize::from(total(&tab_only, first) > 0);
        for t in &tracks[1..] {
            assert_eq!(
                total(&with, *t),
                total(&tab_only, *t),
                "{name}: TAB-only track"
            );
            kept += total(&tab_only, *t);
        }
    }
    assert!(hidden_staves > 5 && kept > 10, "{hidden_staves} {kept}");
}

/// EP1 report (ADR-041 section 13): bars per system, notation and TAB on every track,
/// at the screen metrics and at the print metrics (A4).
#[test]
#[ignore = "prints the EP1 spacing report"]
fn print_ep1_spacing() {
    let mut scores: Vec<(String, Score)> = inputs()
        .into_iter()
        .map(|(n, s, _)| (n.to_string(), s))
        .collect();
    scores.push((
        "TYPICAL".into(),
        mc_score::fixtures::reference(mc_score::fixtures::TYPICAL),
    ));
    let print = mc_notation::PageSetup::default().metrics();
    for (name, score) in &scores {
        let mut row = Vec::new();
        for (label, m) in [("screen", LayoutMetrics::default()), ("print", print)] {
            let o = outline_score_with(score, &both(score), &m).unwrap();
            let bars: Vec<usize> = o.systems.iter().map(|s| s.end_bar - s.first_bar).collect();
            let shown: Vec<String> = bars.iter().take(6).map(usize::to_string).collect();
            row.push(format!(
                "{label}: {} systems, first {:?}",
                o.systems.len(),
                shown
            ));
        }
        println!("EP1 {name}: {}", row.join("; "));
    }
}

/// The golden review (ADR-041 decision 6 amendment, section 13 choice 3): for each
/// golden, the old and new canonical dumps compared by item kind. Asserts that the
/// musical content is unchanged (every `note` line, and every fret's number and string
/// row), and prints the changed lines per kind for the attribution to EP items.
#[test]
#[ignore = "prints the 6c-6 golden review"]
fn print_golden_review() {
    use std::collections::BTreeMap;
    let m = LayoutMetrics::default();
    let kind = |l: &str| l.split_whitespace().next().unwrap_or("").to_string();
    for (name, score, _) in inputs() {
        let old = golden_of(name).replace("\r\n", "\n");
        if old.is_empty() {
            continue;
        }
        let new = svg::canonical(&layout(&score, &m));
        // Invariants: notes and fret values with their rows.
        let pick = |t: &str, k: &str| -> Vec<String> {
            t.lines()
                .filter(|l| l.trim_start().starts_with(k))
                .map(str::to_string)
                .collect()
        };
        assert_eq!(
            pick(&old, "note "),
            pick(&new, "note "),
            "{name}: notes changed"
        );
        let frets = |t: &str| -> Vec<(String, String)> {
            pick(t, "fret ")
                .iter()
                .map(|l| {
                    let w: Vec<&str> = l.split_whitespace().collect();
                    (w[1].to_string(), w[3].to_string())
                })
                .collect()
        };
        assert_eq!(
            frets(&old),
            frets(&new),
            "{name}: fret numbers or rows changed"
        );
        // Changed lines per kind (multiset difference both ways).
        let count = |t: &str| {
            let mut c: BTreeMap<String, i64> = BTreeMap::new();
            for l in t.lines() {
                *c.entry(l.trim().to_string()).or_default() += 1;
            }
            c
        };
        let (a, b) = (count(&old), count(&new));
        let mut removed: BTreeMap<String, i64> = BTreeMap::new();
        let mut added: BTreeMap<String, i64> = BTreeMap::new();
        for (l, n) in &a {
            let d = n - b.get(l).copied().unwrap_or(0);
            if d > 0 {
                *removed.entry(kind(l)).or_default() += d;
            }
        }
        for (l, n) in &b {
            let d = n - a.get(l).copied().unwrap_or(0);
            if d > 0 {
                *added.entry(kind(l)).or_default() += d;
            }
        }
        // Glyph and line names that appear or disappear (not only move).
        let names = |t: &str, k: &str| -> BTreeMap<String, i64> {
            let mut c = BTreeMap::new();
            for l in pick(t, k) {
                let w: Vec<&str> = l.split_whitespace().collect();
                *c.entry(w[1].to_string()).or_default() += 1;
            }
            c
        };
        let mut delta = Vec::new();
        for k in ["glyph ", "line "] {
            let (o, n) = (names(&old, k), names(&new, k));
            for g in o
                .keys()
                .chain(n.keys())
                .collect::<std::collections::BTreeSet<_>>()
            {
                let d = n.get(g).copied().unwrap_or(0) - o.get(g).copied().unwrap_or(0);
                if d != 0 {
                    delta.push(format!("{}{g} {d:+}", k.trim()));
                }
            }
        }
        // Where kinds keep their count, pair lines in order and record which fields
        // changed: x (horizontal), y (vertical), or a size (w, h, height, thickness).
        let mut fields: BTreeMap<String, BTreeMap<&'static str, usize>> = BTreeMap::new();
        for k in [
            "bar ", "fret ", "glyph ", "line ", "beam ", "tie ", "stave ", "system ",
        ] {
            // The naturals and bar lines EP3 adds are counted above; pair the rest.
            let keep = |l: &String| !l.contains("accidentalNatural") && !l.contains(" BarLine ");
            let (o, n): (Vec<String>, Vec<String>) = (
                pick(&old, k).into_iter().filter(keep).collect(),
                pick(&new, k).into_iter().filter(keep).collect(),
            );
            if o.len() != n.len() {
                continue;
            }
            for (x, y) in o.iter().zip(&n) {
                if x == y {
                    continue;
                }
                let (xs, ys): (Vec<&str>, Vec<&str>) = (
                    x.split_whitespace().collect(),
                    y.split_whitespace().collect(),
                );
                let roles: &[&'static str] = match k.trim() {
                    "bar" => &["", "", "", "x", "", "size"],
                    "fret" => &["", "", "x", "y"],
                    "glyph" => &["", "", "x", "y"],
                    "line" => &["", "", "x", "y", "x", "y", "size"],
                    "beam" => &["", "x", "y", "x", "y", "size"],
                    "tie" => &["", "x", "x", "y", ""],
                    "stave" => &["", "", "", "", "", "y", "", "size"],
                    _ => &["", "", "", "y", "", "size"],
                };
                let mut which: Vec<&str> = xs
                    .iter()
                    .zip(&ys)
                    .enumerate()
                    .filter(|(_, (a, b))| a != b)
                    .map(|(i, _)| roles.get(i).copied().unwrap_or("other"))
                    .collect();
                which.sort_unstable();
                which.dedup();
                *fields
                    .entry(k.trim().to_string())
                    .or_default()
                    .entry(match which.as_slice() {
                        ["x"] => "x",
                        ["y"] => "y",
                        ["size"] => "size",
                        _ => "mixed",
                    })
                    .or_default() += 1;
            }
        }
        println!("FIELDS {name}: {fields:?}");
        let ties = (pick(&old, "tie ").len(), pick(&new, "tie ").len());
        println!(
            "REVIEW {name}: {} -> {} lines; removed {removed:?}; added {added:?}; kinds appearing or disappearing {delta:?}; ties {} -> {}",
            old.lines().count(),
            new.lines().count(),
            ties.0,
            ties.1
        );
    }
}
