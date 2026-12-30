# ADR-048 `mc-analysis`: the deterministic vocal and melody analysis foundation (Phase 8)

Status: Accepted (autonomous mission authorization, the user's message of 2026-12-30). The user has not reviewed it. **Synthetic evidence only.** It covers the analysis core only. Recording, audio in the project format (Q-16), the FFI and the UI are not part of it.
Date: 2026-12-30
Related documents: [ADR-013](ADR-013-ai-provenance-candidate-layer.md) (candidates and provenance), [ADR-029](ADR-029-tuner-pitch-detection.md) (MPM detector), [ADR-047](ADR-047-tuner-noise-gate.md) (`HighPass`), [dependency-rules.md](../dependency-rules.md) (the planned `mc-analysis` row), [implementation-phases.md](../../roadmap/implementation-phases.md) (Phase 8).

## Context

Phase 8 aims at:
- recording vocals;
- pitch tracking;
- a range estimate;
- a key estimate from the notes;
- transposition suggestions;
- melody-to-MIDI candidates.

Its prerequisites are ADR-013 implemented, the `mc-analysis` crate, recording support in `mc-audio`, audio assets in the project format (a minor bump), and the decision Q-16 (embedded or external audio).

None of those prerequisites is needed for the analysis itself. Recording needs a microphone run, and project audio needs the user's Q-16 answer. So this ADR builds the analysis on samples in memory, behind stable functions, and leaves the rest open.

`mc-dsp` already has an allocation-free MPM detector (ADR-029) and, since ADR-047, a high-pass. Both are reused, not copied.

## Decision

A new domain crate `mc-analysis`:
- **Dependencies:** `mc-theory` and `mc-dsp` only (the dependency-rules row). No external crates. Dev-only: `proptest`, `assert_no_alloc`, `criterion`.
- **Purity:** pure under FF-03 (its own copy of the domain `clippy.toml`). It compiles for wasm32 (FF-04).

| Step | API | Method |
|---|---|---|
| Pitch tracking | `track_pitch`, streaming `PitchTracker` | 50 Hz high-pass, then MPM over windows of about 40 ms (next power of two), quarter-window hop, 65 to 1100 Hz, clarity ≥ 0.7, silence below -50 dBFS. Any rate from 8 to 192 kHz. The streaming tracker does not allocate per block. |
| Notes | `segment_notes`, `NoteConfig` | 120 ms moving median (removes single-frame octave errors, smooths vibrato). A note runs while voiced (40 ms gaps bridged). It splits when the smoothed pitch stays 70 cents from the note's running median for 50 ms. Notes shorter than 80 ms are dropped. Each note has a median pitch, a spread (MAD in cents) and a confidence. |
| Range | `vocal_range` | 5th and 95th percentiles of voiced frames; tessitura 25th to 75th. At least 1 s voiced, else `RangeError::Insufficient`. |
| Key | `estimate_key` | Krumhansl-Kessler profiles, correlated with pitch-class weights (duration × confidence). `Insufficient` below 6 notes, 4 pitch classes or 2 weighted seconds. `Ambiguous` unless the best correlation is ≥ 0.55 and ≥ 0.05 above the next. Three candidates either way; `signature()` gives the key signature. |
| Transposition | `suggest_transposition` | The smallest shift in ±12 that fits the song into the range (0 when it already fits), then the one nearest the tessitura; otherwise the least overflow. |
| Candidates | `melody_candidates`, `provenance` | Notes rounded to MIDI with their offset and confidence. `Provenance` records the producer, version and FNV-1a hashes of the samples and of every setting. |

**Candidates and GR-04.** Nothing here writes score content. ADR-013's generic `Candidate<T>` and the `AcceptCandidate` command are not implemented. Which crate holds them is a separate decision (it touches `mc-score` or `mc-app`). `Provenance` is the part of ADR-013 that only the producer can fill, so it is here.

**Not supported, and said so.**
- Polyphony, chords, source separation and ML. Phase 9 is research.
- A polyphonic or noisy input gives low clarity and few voiced frames. Nothing is invented.

## Alternatives

- **YIN or pYIN for vocals.** ADR-029 measured MPM as more accurate on synthetic signals. pYIN's HMM smoothing helps on real voices, but it costs more and needs probability tables. It can be revisited on real recordings.
- **Note segmentation by an HMM (as in Tony, or pYIN notes).** More robust on real singing, and more parameters. The median-and-hysteresis method is small, explainable and deterministic, and it passes the synthetic set. It stays the baseline against which an HMM must prove better.
- **Temperley or Bayesian key profiles.** Similar accuracy on short melodies. Krumhansl-Kessler is the standard reference. Ambiguity is reported rather than hidden.
- **Putting `Candidate<T>` here.** The accept side needs it as well, and the dependency rules forbid analysis from depending on score mutation (ADR-013). So it waits for its own decision.

## Acceptance (synthetic; `crates/mc-analysis/tests/analysis.rs`, `properties.rs`; all pass)

| Id | Case | Criterion | Result |
|---|---|---|---|
| V1 | Steady voice-like tones at 82 to 988 Hz, at 16, 22.05, 44.1, 48 and 96 kHz | ≥ 95% voiced; median error ≤ 3 cents (≤ 8 cents with fewer than 20 samples per period) | Pass. Worst: 5.2 cents at 988 Hz and 16 kHz |
| V2 | Frame times | Window centres, one hop apart; exact count | Pass |
| V3 | Streaming against offline, blocks of 1, 37, 512 and 4096 samples | Identical frames | Pass |
| V4 | Streaming allocation | None per block | Pass |
| V5 | Silence; a tone at -60 dBFS | No voiced frame, no note | Pass |
| V6 | White noise at -30 and -10 dBFS | < 2% voiced; no note | Pass |
| V7 | Level -40 to -3 dBFS | One note within 3 cents | Pass |
| V8 | Vibrato 5.5 Hz ±50 cents | One note, centre within 10 cents, spread ≥ 15 cents | Pass |
| V9 | C major scale, 50 ms gaps, 22.05 and 48 kHz | 8 notes, ≤ 15 cents, onsets ≤ 30 ms | Pass |
| V10 | The same scale legato | 8 notes, ≤ 15 cents, boundaries ≤ 50 ms | Pass |
| V11 | One-octave glide over 1 s | Frames within 20 cents of the true pitch; notes flagged by confidence or spread | Pass |
| V12 | Invalid rate, configuration, NaN; short or empty input | Typed errors; empty track | Pass |
| V13 | Melody A2 to Eb4; 0.5 s only | Range ends within a semitone; `Insufficient` | Pass |
| V14 | Phrases in C, G and D major, A and E minor; 3 notes; a chromatic run | Right tonic and mode, confident; `Insufficient`; `Ambiguous`. Signatures of A minor, E minor and G flat major | Pass |
| V15 | Transposition | A song too high moves down and fits; a song that fits stays; four octaves cannot fit | Pass |
| V16 | Melody candidates | Rounded, offsets ≤ 15 cents, confidence filter | Pass |
| V17 | Provenance | Deterministic; changes with one sample or one setting | Pass |
| P1 | 128 random pitch tracks | Notes ordered, not overlapping, inside the track, ≥ 80 ms, finite pitch, confidence in 0..=1; key candidates ordered | Pass |

Throughput (criterion, release, reference machine):
- `track_pitch` on 10 s at 48 kHz: 19.0 ms, about 525 times real time;
- `segment_notes` on 10 s: 0.29 ms;
- `estimate_key`: 0.6 µs.

Memory: the offline track reserves its exact frame count. The streaming tracker holds two windows and the detector's buffers.

## Consequences

- The FFI, a vocal-analysis screen and recording can build on these functions. The streaming tracker fits a recording callback's consumer thread, because it does not allocate.
- Real voices are untested. Breath, consonants, formants and room noise may need a different clarity gate and note settings. These are config fields, not constants in the code.
- Key estimates on short melodies are often ambiguous between relative keys. The API reports that instead of guessing.

## Open (not done by this ADR)

- Recording in `mc-audio` (device check) and audio in the project format (Q-16, the user's decision).
- ADR-013 `Candidate<T>` and `AcceptCandidate`.
- A real-voice test set with agreed thresholds before any claim about real singing.
- FFI and UI.

## Reconsideration conditions

- Real-voice results fail the thresholds that will be agreed then.
- Phase 9 brings a learned pitch or note model that beats this baseline on an agreed test set.
