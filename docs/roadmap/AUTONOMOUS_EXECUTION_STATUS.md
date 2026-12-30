# Autonomous execution status

Updated 2026-12-30 (second pass). Every claim below comes from a command run in the session or from a document in this repository. Statuses are kept apart: **Impl** (implemented), **Auto** (automated tests pass locally), **CI** (GitHub Actions green), **HW** (verified on a device), **Prod** (production ready).

## Completed (with evidence)

| Item | Impl | Auto | CI | HW | Evidence |
|---|---|---|---|---|---|
| Phases 1 to 6d | yes | yes | yes | n/a | `docs/roadmap/phase-*-exit-report.md` |
| Spike S12, Android half | yes | yes | yes | yes | `spikes/s12-android/README.md`, Samsung SM-N975F |
| Slice 7-1 | yes | yes | yes | yes | ADR-044 section 11.1 |
| Slice 7-2 | yes | yes | yes | P1 to P4 | ADR-044 section 11.2; P5, P6 accepted gaps; P7 open |
| Slice 7-3 | yes | yes | yes | yes | ADR-044 section 11.3 |
| Slice 7-4 part 1 (compact shell, edit pad) | yes | yes | see CI note | no | ADR-044 section 11.4 |
| Dependabot configuration | yes | n/a | runs | n/a | `.github/dependabot.yml`; it opened its first PRs on 2026-12-30 |
| serde 1.0.229 yanked: pinned to 1.0.230 | yes | yes | yes (#174) | n/a | on main |
| Print: track names, labels once per system, voices meeting, squeezed bars, two down-stem voices | yes | yes | yes (#174; down-stem part pending) | n/a | ADR-041 section 15 |
| Slice 7-5 part 1: SAF open, save, Save As, imports, exports; F2 restore; F5 size | yes | yes (26 tests) | yes for part 1 (#174) | no | ADR-046, ADR-044 section 11.5 |
| Tuner reading gate (P7 part 1) | yes | yes (G1 to G11) | yes (#175) | no | ADR-047 |
| mc-analysis foundation (Phase 8) | yes | yes (V1 to V17, P1) | yes (#176) | n/a | ADR-048 |
| U4/U6 integration test, U5 frame recording | yes | yes on Windows | pending | no | `app/integration_test/compact_test.dart` |

## CI note

CI runs #159 to #161 (`838e43e`, `588ad6e`, `6d03f31`) failed only in the cargo-deny job: serde 1.0.229 had been yanked from crates.io after #158. The other jobs (governance, bridge, android, musicxml-schema) passed on #161. The fix is the serde pin on this branch. The Dependabot PRs opened on 2026-12-30 fail for the same reason and need a rebase after the fix. None has been merged.

## Partial

- Phase 7: 7-1 to 7-3 done; 7-4 part 1 done without a device; 7-5 and 7-6 not started.
- P7 (tuner noise): the clarity floor of 0.75 is not enough (measured noise reached 0.87).
- cpal: vendored in `third_party/cpal`; an upstream request is pending.

## Missing

- 7-5 rest: autosave on Android and its budget; device run.
- 7-6 measurement and exit report.
- iOS (deferred by the user).
- Phase 8 beyond the analysis core: ADR-013 `Candidate<T>` and `AcceptCandidate`, recording, Q-16 (the user), FFI and UI, a real-voice test set.
- Phases 9 to 11 (research and ecosystem; not started).

## Known bugs and limits

- Screen: a bar number on every track's TAB stave (print fixed, ADR-041 section 15).
- Guitar Pro: GP 5.10, GPX and GP7 refused.
- `file_selector_android` has no save dialog (read from its source); replaced by ADR-046.

## Unverified assumptions

- ADR-044 U5: the 66 ms single-frame limit is the agent's reading.
- Weekly workflow not re-run after the portability fixes.
- P2 phone-call case untested.

## Hardware Validation Backlog

These items are deferred because the phone is unavailable. They are not failed work. None is complete until the evidence in the last column exists. The exact procedures are in [phase-7-device-validation.md](phase-7-device-validation.md).

| Item | Why hardware | Automated work done | Procedure | Expected | Evidence to close |
|---|---|---|---|---|---|
| U4 | Real touch input and the Android view system | Widget tests (`app/test/compact_shell_test.dart`); integration test `app/integration_test/compact_test.dart` passes on Windows at 412x915 with the real core | Install the release APK, open a score, enter 5 notes with the pad, undo 2, redo 1, switch screens | Same score as the widget test; no crash | Screen recording or log, and the saved file |
| U5 | Frame times depend on the GPU and the device | The same integration test records frame times (Windows debug, phone-sized: build p99 6.8 ms; not U5 evidence) | `flutter run --profile`, scroll TYPICAL for 30 s, record the DevTools performance timeline | p99 ≤ 33 ms (ADR-044) | Exported timeline and the p99 number |
| Landscape | Physical layout, insets, notch | Widget test at 800×360, no overflow | Rotate the phone on each screen | No clipped controls | Screenshots |
| SAF | Real document providers and permissions | 22 contract tests (ADR-046) | Open and Save As through the system dialog, then reopen after a restart | File readable, persisted permission | Log and the file on the device |
| Tuner | Real microphone and noise | Synthetic tests in `mc-dsp` | P7 procedure in ADR-044 in a quiet room, then with noise | No reading in silence; correct strings | Log of readings |
| Audio | Device latency and background | 7-3 measured once | Probe `p1_app_playback.dart` 10 min, background 5 min | 0 XRuns, latency ≤ 30 ms | `P1 stats` log |
| Lifecycle | Suspend and resume of the real process | Foreground service code, focus handling | Play, lock the screen 2 min, unlock; kill from recents, reopen | Playback state correct; document restored | Log |

## Evidence gaps (accepted by the user)

P5 and P6 (calibrated tone), H1 (second device).

## External dependencies

Phone over USB or wireless adb. A quiet room for P7. A Guitar Pro-written fixture. Legal review for Guitar Pro import.

## Recommended order

1. The device runs in [phase-7-device-validation.md](phase-7-device-validation.md) when the phone is back (U4, U5, U6, F1, F3, F4, P7, H2), then the Phase 7 exit report (7-6, H3).
2. Owner decisions: Q-16 (audio in projects), where ADR-013 `Candidate<T>` and `AcceptCandidate` live, U5's 66 ms single-frame limit, and a review of the ADRs accepted under the mission authorization (046, 047, 048, and ADR-041 section 15).
3. Then Phase 8: `Candidate<T>` and `AcceptCandidate`, recording in `mc-audio`, FFI and a vocal-analysis screen, and a real-voice test set.
4. Phase 9 to 11 are research and ecosystem work. Each starts with a timeboxed plan and thresholds agreed with the owner (implementation-phases.md).