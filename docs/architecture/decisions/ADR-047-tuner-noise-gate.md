# ADR-047 Tuner input conditioning and reading gate (Phase 7, P7)

Status: Accepted (autonomous mission authorization, the user's message of 2026-12-30). The user has not reviewed it. **Synthetic evidence only.** Real-microphone rejection is still the device check ADR-044 P7.
Date: 2026-12-30
Related documents: [ADR-029](ADR-029-tuner-pitch-detection.md) (detector, A8, A9), [ADR-044](ADR-044-phase-7-android-scope-and-criteria.md) (P7), GR-03, GR-05, FF-04, FF-16.

## Context

The tuner publishes the MPM detector's estimate whenever its clarity passes the gate (0.6 in Rust, a 0.75 floor in Dart on Android). On the Note 10+ (slice 7-2), passing motorbikes produced readings with clarity up to 0.87. Engine noise is quasi-periodic, so clarity alone cannot reject it. A higher clarity floor would also drop real low strings, which have lower clarity than a sine.

Requirements for any fix:
- No frequency shift and no loss of accuracy on clean input (ADR-029 A9: ≤ 2 cents on D3..E4, ≤ 5 cents on E2 and A2).
- First reading within about 100 ms of a note (A8).
- Sustained tones keep reading (P5 uses a tone generator; players hold notes).
- Low strings stay intact: drop C is 65.4 Hz, the detector range starts at 70 Hz.
- Deterministic, allocation-free, adjustable, and reusable on desktop.

## Options considered

| Option | For | Against |
|---|---|---|
| Higher clarity floor | Trivial | Engines reach 0.87; low plucked strings fall below it first |
| Absolute level gate | Simple | Phone gain and room noise vary by 30 dB; loud noise passes |
| Adaptive noise floor and level gate | Follows the room | A held note becomes "the floor" and is cut off |
| Band-pass or notch filters | Remove hum and rumble | Engines and voices sit inside the guitar band; a notch near a string moves no pitch but costs level |
| Spectral subtraction or noise suppression | Strong on broadband noise | Changes the spectrum the detector sees; latency; complexity; unpredictable on harmonics |
| **Onset, stability and level hysteresis gate (chosen)**, plus a 45 Hz high-pass | Uses what tells a string from noise: an attack, a stable pitch, a level above the room | Needs an attack: a note that starts softly (a slow bow, a swell pedal) is not read |
| ML noise classification | Possibly best | Not deterministic; out of scope before Phase 8 |

## Decision

`mc-dsp` gains `HighPass` and `TunerGate` (`crates/mc-dsp/src/gate.rs`). `mc-audio`'s tuner loop runs `HighPass` on the sample stream and `TunerGate::update` on each window after the detector. The published frequency is always the detector's own estimate for that window; the gate only decides whether to publish it.

- **High-pass**: second-order Butterworth at 45 Hz. Removes DC and rumble. Measured: -3 dB at 45 Hz, better than -1.2 dB at D2, -13 dB or more at 20 Hz, no DC left.
- **Closed**: the noise floor follows the level. It falls at once and rises at 6 dB/s. The gate opens on an onset: a rise of at least 9 dB within 5 frames, to at least 10 dB above the floor.
- **Armed** (at most 30 frames, about 320 ms): waits for 3 estimates within 30 cents of their median.
- **Locked**: each reading must be within 25 cents of the last and within 50 cents of the locked pitch (the anchor). The level must stay 8 dB above the floor, which is frozen while locked. Up to 4 missing or jumping frames are tolerated. A new onset re-arms and re-anchors.
- `GateConfig::guitar()` holds these values. Every one is a field, so they can be tuned after the device check.

## Acceptance (synthetic, `crates/mc-dsp/tests/gate.rs`, all pass)

| Id | Case | Criterion | Result |
|---|---|---|---|
| G1 | Clean plucks: E2, A2, D3, G3, B3, E4, E5, E6; D2 (drop D), Eb2, G2 (open G), A3 | ADR-029 bands; first reading ≤ 100 ms | Error ≤ 0.04 cents; first reading 76 ms for every pitch |
| G2 | Published values | Equal to the raw estimate of the window | Equal |
| G3 | Sustained 440 Hz tone, 5 s | Locked every frame after 0.2 s | Locked |
| G4 | White noise at -50, -30, -15 dBFS, 10 s each | No reading | None |
| G5 | Engine-like noise (75, 95, 120 Hz harmonic series, drifting): steady at -20 dBFS, and swelling from -50 to -15 dBFS over 4 s | No reading, while the raw detector fires (>50 frames) | None |
| G6 | Pluck over steady engine noise | Nothing before the pluck; median within band + 3 cents; no reading > 50 cents off | Pass (E2, A2, G3, E4) |
| G7 | Mains hum (50, 100, 150 Hz) 20 dB below the pluck | ADR-029 bands | Pass |
| G8 | White noise 15 dB below the pluck | Band + 3 cents | Pass |
| G9 | Six clicks | No reading | None |
| G10 | A2, then D3 | Each read in turn | Pass |
| G11 | High-pass response | As above | Pass |
| — | Allocation | None per window (`no_alloc`) | None |
| — | Time per window (release, reference machine) | Far below one hop (10.7 ms) | 25.4 µs |

Found while testing, and fixed before acceptance: the first version tracked each reading against the previous one only. On a decaying note over engine noise, the reading drifted toward the engine (-30, -60, -113 cents) while staying "locked". The drift bound (50 cents from the anchor) and the higher close level (8 dB) removed it.

## Consequences

- A note must start with an attack to be read. Plucks, picks and tone generators switched on have one. A slow volume swell does not.
- While a note is locked, the floor is frozen. A noise that starts during a held note is not seen until the lock ends.
- Turning a peg moves the pitch by at most 50 cents per pluck before the gate closes; plucking again re-anchors it.
- Polyphonic input (a strummed chord) is not supported, as before. The gate locks on whatever stable estimate the detector gives, or on nothing.
- The Dart clarity floor on Android (0.75) stays until the device check shows whether it is still needed.

## Verification still needed (Hardware Validation Backlog, "Tuner")

On the phone, in a quiet room and with traffic noise:
- no reading in silence or noise;
- all six strings read right;
- the lock holds on a sustained note;
- the first reading is quick enough by feel.

Until that run, P7 stays open in ADR-044.

## Reconsideration conditions

- The device check shows rejection or latency outside these results.
- A Phase 8 analysis (`mc-analysis`) needs the same gate. It should then move to a shared module, not be copied.
