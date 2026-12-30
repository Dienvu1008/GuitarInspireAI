# Autonomous execution status

Written 2026-12-07 at `main` = `df7e6b3`. Every claim below comes from a command run in this session or from a document in this repository.

## Completed (with evidence)

| Item | Evidence |
|---|---|
| Phases 1 to 6d | `docs/roadmap/phase-*-exit-report.md` |
| Portability fixes (zip host byte, `#[path]`) | commit `363602c` |
| Spike S12, Android half | `spikes/s12-android/README.md`, run on Samsung SM-N975F |
| ADR-042 to ADR-045 | `docs/architecture/decisions/`, accepted by the user |
| Slice 7-1 (CI android job, signing, probes) | ADR-044 section 11.1, B1 to B5 met |
| Slice 7-2 (foreground service, audio focus, permissions) | ADR-044 section 11.2, P1 to P4 met on device |
| Slice 7-3 (low-latency output, `stats()`) | ADR-044 section 11.3, L1 to L4 met, 24.7 to 26.6 ms, 0 XRuns in 10 min |
| Test baseline | `cargo test --workspace --all-features --locked`: 638 passed, 0 failed, 22 ignored |
| CI | run #158 green (cargo-deny, governance, android, musicxml-schema) |

## Partial

- Phase 7: slices 7-1 to 7-3 done. 7-4, 7-5, 7-6 not started.
- P7 (tuner noise): clarity floor 0.75 is not enough, measured noise reached 0.87. The user will retest in a quiet room.
- cpal: vendored copy in `third_party/cpal`. An upstream request is pending.

## Missing

- 7-4 compact layout and touch editing (U1 to U6).
- 7-5 Android files (SAF open and save, autosave).
- 7-6 measurement and exit report.
- iOS (deferred by the user, no device).
- Phases 8 to 11. No `mc-analysis` crate yet.
- `.github/dependabot.yml`.

## Known bugs and limits

- Print: no track names, markers repeat on continued parts, crossing voices overlap (phase-6c gap f).
- Guitar Pro: GP 5.10, GPX and GP7 refused.
- `getSaveLocation` through `file_selector` on Android is unverified.

## Unverified assumptions

- ADR-044 U5: the 66 ms single-frame limit is the agent's reading, not confirmed.
- Weekly workflow (public-api, coverage, fuzz, portability) was not re-run after the portability fixes.
- FF-20 result after ADR-045 on CI.
- P2 phone-call case untested.

## Evidence gaps (accepted by the user)

P5 and P6 (calibrated tone), H1 (second device).

## External dependencies

Phone reachable over USB or wireless adb and unlocked. A quiet room for P7. A Guitar Pro-written fixture. Legal review for Guitar Pro import.

## Recommended order

1. This document and the log.
2. Slice 7-4, tested by widget tests at three sizes. Device run only when the phone is connected.
3. Slice 7-5.
4. CI: Dependabot, caching.
5. Phase 8 `mc-analysis`, with its own ADR.
6. Phase 9 to 11 only as far as measurable without cloud or paid services.
