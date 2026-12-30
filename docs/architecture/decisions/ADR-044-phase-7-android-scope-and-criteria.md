# ADR-044 Phase 7 (Android): scope of the first mobile release, slices and acceptance criteria

Status: Accepted (user, 2026-11-30, with the decisions of section 8 and two accepted evidence gaps: P5 and P6, and a second device). Written the same day after spike S12. Criteria are fixed here before any Phase 7 code, and are not lowered to match a result.

Date: 2026-11-30

Related documents: [spikes/s12-android/README.md](../../../spikes/s12-android/README.md) (results and findings, section 8), [ADR-004](ADR-004-flutter-desktop-first.md), [ADR-007](ADR-007-audio-thread-isolation.md), [ADR-015](ADR-015-dependency-license-policy.md), [ADR-025](ADR-025-single-machine-evidence-accepted.md), [ADR-029](ADR-029-tuner-pitch-detection.md), [ADR-042](ADR-042-android-context-jni-exception.md), [cross-platform-ui.md](../cross-platform-ui.md), [performance-requirements.md](../performance-requirements.md), [implementation-phases.md](../../roadmap/implementation-phases.md), [risk-register.md](../../roadmap/risk-register.md) (R-12, R-21)

## 1. Context

S12 showed that the Rust core, the bridge, playback and the tuner run on a Galaxy Note 10+ (Android 12). The user decided Go for Phase 7 on Android only, and accepted an estimate of 11 to 22 FTE weeks (2026-11-30). The user's conditions for starting were: a named scope for the first mobile release, criteria for the items S12 did not measure, and a separate decision on low latency.

What S12 left open, and this ADR turns into criteria:

- the editor's frame times on a phone (not measured at all);
- opening and saving files (the app uses desktop file dialogs; save-as is not known to work on Android);
- playback with the screen off (Android froze the process after 71 s and the engine stopped for 292 s);
- the tuner against a calibrated tone (accuracy and latency), and false pitches from background noise;
- low-latency audio (cpal enables it only with its `realtime` feature, banned by ADR-015; the measured output latency was 225 to 245 ms);
- the microphone permission message (generic error, and Windows-only text);
- audio focus (not requested anywhere), and a second device (R-21).

## 2. Decision: the scope of the first mobile release

The objective in the roadmap is "tuner, chord finder, fretboard, TAB viewing and quick edit". This ADR makes it concrete.

**In the first release:**

| Area | Content |
|---|---|
| Tuner | The microphone tuner for the active track's tuning and capo, with the permission flow, and a message and a Settings link when the microphone is blocked. |
| Chord finder and fretboard | The same finder, voicing list and fretboard as the desktop, in a compact layout. Insert a voicing at the cursor. |
| Score view | TAB with the notation staff above it (the existing per-track switch), one active track at a time, scroll and zoom, cursor by tap. |
| Playback | Play, stop, seek, loop, tempo factor, per-track mute and solo. Continues with the screen off through a foreground service. |
| Quick edit | Place the cursor by tap. A fret pad enters fret numbers, rests, dots and durations. Delete, undo and redo. Switch track. |
| Files | Open and save `.giproj`, autosave and crash recovery. |

**Not in the first release:** the pattern editor and library, MIDI, MusicXML, Guitar Pro and PDF import or export, adding or removing tracks and editing tunings, the mixer's volume and pan sliders, recording, the medium and expanded window classes (a tablet gets the compact layout stretched, without polish, and must not crash), landscape polish beyond "no overflow", iOS, store listing and signing for distribution.

## 3. Slices and estimate

The estimate is an engineering estimate in FTE weeks, the same basis as the Phase 6c baseline, and the range the user accepted (11 to 22). Agent time, the user's time and calendar time are recorded separately for each slice. The estimate is not checked against agent time (the user's measure (c) of 2026-11-16). No scope growth.

| Slice | Content | FTE weeks |
|---|---|---|
| 7-1 | Platform base: Android CI job, signing by environment, removal of the S12 probes and hacks, path and message cleanup, size budget | 1 to 2 |
| 7-2 | Audio on Android: foreground service, audio focus, interruptions, route changes, the microphone permission flow and the tuner's messages and noise gate | 2 to 4 |
| 7-3 | Low latency: its own ADR first, then the audio path | 1 to 3 |
| 7-4 | Compact layouts and touch input | 4.5 to 8 |
| 7-5 | Files on Android: open, save, autosave | 1.5 to 3 |
| 7-6 | Measurement and hardening: frame times, a second device, exit report | 1 to 2 |
| Total | | 11 to 22 |

Order: 7-1, 7-2, 7-3 and 7-5 can run in any order after 7-1. 7-4 starts after 7-1. 7-6 is last. The low-latency ADR (7-3) is written after 7-1, so that its options are measured on the cleaned build.

Rules, as in Phase 6c: criteria of a slice are fixed before its code (a short addition to this ADR, approved by the user); a fault is fixed with a test; a protected path changes only with an ADR and the trailer; a review point for R-12 at each slice exit.

## 4. Acceptance criteria

All evidence comes from the reference phone (Galaxy Note 10+) unless a criterion says otherwise (ADR-025, R-21). Thresholds are proposals for the user to confirm.

### 7-1 Platform base

| Id | Criterion | Evidence |
|---|---|---|
| B1 | A CI job builds the arm64 release bundle from a clean checkout with `--locked` on every push to `main` and on any branch that touches `app/android`, `packages/mc_ffi/android` or `crates/mc-ffi`. It fails if the build fails. | CI run |
| B2 | No S12 leftovers in the app: the probes and the tone generator are removed (or moved under `tools/` with a README), the SoundFont path and the cache folder come from `path_provider`, and `/proc/self/cmdline` is not read. | Review of the diff, `rg` for the removed names |
| B3 | The release arm64 build is at most **40 MB** (24.7 MB today). | Size of the bundle, in the CI log |
| B4 | The release key is read from environment variables or a file outside the repository. No key or password is committed. | Review, secret scan of the diff |
| B5 | Desktop is unchanged: `cargo test --workspace --all-features --locked`, `cargo xtask fitness all`, and the Windows app's integration tests pass. | CI and local run |

### 7-2 Audio on Android

| Id | Criterion | Evidence |
|---|---|---|
| P1 | With the screen off for **10 minutes** after pressing Home, playback continues: the tick advances every 5 s, `lastError` stays null, and AudioFlinger shows 0 underruns for the app's track. The user also listens. | The S12 probe method (log with `advancing`, `dumpsys`), user's confirmation |
| P2 | Audio focus: when another app starts playing, or a call arrives, our playback pauses (or ducks, as decided in section 8, C5); when focus returns it follows the same rule. A transient loss never leaves the engine stuck. | Manual steps with a second player app, recorded; a call if a SIM is available |
| P3 | A route change (headset connected or disconnected) rebuilds the stream in under **150 ms**, with no crash, while the service runs in the background. | Log, as in S12 A8 |
| P4 | The tuner panel shows the right message and a working "Open Settings" action for each state: not asked, denied, permanently denied. The text is per platform (no "Windows privacy settings" on Android). | Widget tests with a fake permission source; manual run on the phone |
| P5 | **Accepted gap (user, 2026-11-30): not checked in Phase 7; to be reopened later.** Tuner accuracy with a **calibrated tone** at 82.41, 110.00, 146.83, 196.00, 246.94 and 329.63 Hz: median error at most **±2 cents** over 2 s of steady tone, as in ADR-029. The tone source and its reference (a reference tuner app, or a calibrated generator) are recorded. | Log with the six tones, the source named |
| P6 | **Accepted gap (same decision).** Tuner latency from the onset of a timed tone to a confident reading is at most **100 ms** (ADR-029), measured with the PC and phone clocks aligned by adb; the clock uncertainty (about ±20 ms) is stated. | Log and the offset |
| P7 | Noise (needs no tone source): in a quiet room with no instrument, **no pitch above the UI floor** is shown during 60 s. The floor or a level gate is chosen to meet this and P5. | Log count |

### 7-3 Low latency

| Id | Criterion | Evidence |
|---|---|---|
| L1 | An ADR is written and accepted before any code. It compares at least: a patched cpal, an own thin AAudio layer, and staying in shared mode (accepting the latency). It states the license of each (ADR-015) and any `unsafe` (ADR-042 style). | The ADR |
| L2 | The output latency reported by the system for our stream is at most **60 ms** in a release build (225 to 245 ms in S12). | `dumpsys media.audio_flinger` and the AAudio log |
| L3 | At that setting 10 minutes of playback show 0 underruns (as P1). If the low-latency mode cannot meet this on the reference phone, the ADR records the fallback and the user decides. | Probe log |
| L4 | No fitness function is weakened, and no new dependency is outside the license allow-list. | `cargo xtask fitness all`, cargo-deny |

### 7-4 Compact layouts and touch input

| Id | Criterion | Evidence |
|---|---|---|
| U1 | In the compact class (under 600 dp wide) the app shows a bottom navigation with Tuner, Chords and fretboard, and Score. Playback controls and the track switch are reachable from Score. | Screenshots on the phone, in the report |
| U2 | Widget tests render each screen at 360×800, 412×915 and 800×360 dp with **0 overflow errors** and with semantic labels on every control. The Windows layouts are unchanged (existing tests pass). | Tests |
| U3 | Touch: a tap places the cursor on the TAB and on the notation staff; the fret pad enters fret, rest, dot and duration; undo and redo and delete are buttons. Every touch target is at least **48 dp**. | Widget tests, a manual run |
| U4 | Quick-edit flow on the device, as an instrumented test like the desktop acceptance test M3: add notes, undo, redo, save, reopen. | `flutter test integration_test` on the phone |
| U5 | Frame times on the phone, release or profile build, after 2 s of warm-up: scrolling the TYPICAL score's TAB and notation, **p99 at most 33 ms** and no frame over **66 ms**; edit to frame p99 at most 33 ms on TYPICAL. The desktop figure (p99 16 ms, no frame over 33 ms) is measured and reported as a target, not a pass or fail. (User, 2026-11-30, C2: the scroll budget is relaxed for a 60 Hz phone; the 66 ms limit for a single frame is the agent's reading of that relaxation and is for the user to correct.) | The S4 method on the phone, numbers in `benchmarks/` |
| U6 | The notation staff and the TAB paint in portrait and landscape without clipping the cursor, and a layout in landscape needs no horizontal overflow. | Screenshots |

### 7-5 Files on Android

| Id | Criterion | Evidence |
|---|---|---|
| F1 | Open a `.giproj` from the system picker (Downloads and a cloud provider). | Manual run, recorded |
| F2 | Save and Save As work, by the choice made in section 8, C4. A failed write leaves the original file unchanged (the same property as the Windows atomic replace), tested by a forced failure. | Test with a failing sink |
| F3 | After `adb shell am force-stop` during an edit, the next start offers recovery and restores the edit (autosave in the app's private folder). | Manual run, log |
| F4 | Open typical in at most **500 ms** and large in at most **2 s** on the phone, save typical at most **300 ms** off the UI thread (the desktop budgets of S5). | Timed runs, numbers |
| F5 | A file from an untrusted source (a corrupted or oversized `.giproj`) fails with a message and no crash. | Fixture tests through the picker path |

### 7-6 Measurement and hardening

| Id | Criterion | Evidence |
|---|---|---|
| H1 | **Accepted gap (user, 2026-11-30: no second device).** The key criteria (P1, L2, U5, F4) would be repeated on a second device. R-21 stays open, and the exit report says so. | Report |
| H2 | The app survives a process kill during playback, an orientation change, and a theme change without losing the document (recovery) or leaving the microphone open. | Manual runs, recorded |
| H3 | Exit report: per criterion result, faults found and fixed, evidence gaps, effort (agent, user, calendar), R-12 review, and the list for Phase 7b (iOS or the next items). | `docs/roadmap/phase-7-exit-report.md` |

## 5. Alternatives

- **A larger first release (patterns, imports and exports, mixer).** Rejected: it adds weeks of UI and file work for features a phone user is least likely to need first. They stay in the roadmap, each with its own ADR.
- **A smaller first release (tuner, chords and fretboard only).** Possible and cheaper (about 6 to 10 weeks), but it leaves TAB viewing and quick edit, which the roadmap names, for a second release. The user chooses in section 8, C1.
- **Fixing the criteria slice by slice only.** Rejected for the items S12 left open, because they decide the scope (for example, file save) and the thresholds should not move after a result.

## 6. Trade-offs

Criteria for unmeasured items carry thresholds copied from the desktop budgets. They may be unrealistic on a phone, and the first measurement can show it. That is why C2 lets the user change a number before the result, not after. The calibrated tone for P5 and P6 needs a source the user must provide.

## 7. Consequences

- The Phase 7 entry in `implementation-phases.md` points to this ADR once it is accepted.
- Each slice adds its criteria and result to this ADR, as ADR-041 does for Phase 6c, and the exit report is `docs/roadmap/phase-7-exit-report.md`.
- 7-3 produces its own ADR (L1). 7-2 and 7-5 may need ADRs if they touch protected paths or add a dependency.
- `app_platform` (file dialogs) becomes platform-aware. `file_selector` may not support save-as on Android, which is an assumption to verify at the start of 7-5.

## 8. Choices and decisions (user, 2026-11-30)

| Id | Choice | Decision |
|---|---|---|
| C1 | The scope of section 2 | **Kept as written (user).** The smaller option stays a fallback if the estimate must drop. |
| C2 | The thresholds of P5, P6, P7, L2, U5, F4 | **Kept as written, and U5 relaxed as proposed (user):** scroll p99 at most 33 ms. |
| C3 | Low latency | Decide in the 7-3 ADR, after 7-1. (Not asked again; the proposal stands.) |
| C4 | Save on Android | **As proposed (user):** Save As through the system "create document" dialog, and Save overwrites the file the user opened when the system gives a persistable permission; otherwise Save writes a copy and says so. |
| C5 | Audio focus behaviour | **As proposed (user):** pause on loss and stay paused (no automatic resume), because a practising player does not want playback to restart by itself. |
| C6 | Orientation | Portrait and landscape both, landscape for the score view. (Not asked again; the proposal stands unless the user changes it.) |
| C7 | Distribution in Phase 7 | (Proposal stands.) Sideload APK or bundle only. Store listing, signing for the store and privacy forms are a later decision. |
| C8 | A second device | **None available (user).** H1 is an accepted evidence gap; R-21 stays open. |
| C9 | A calibrated tone source for P5 and P6 | **None available (user).** P5 and P6 are accepted gaps, to be reopened when a source exists (a reference tuner app on a second phone, or a calibrated tone and a good speaker). Until then the evidence is the real-guitar run of S12 (six strings on the right string, no octave error) and P7. |
| C10 | Minimum Android | (Proposal stands.) API 26, as decided for S12. The target SDK follows the current Play requirement when distribution is decided. |

## 9. Related fitness functions

FF-01, FF-02 and FF-34 (new JNI code and any new dependency), FF-12 (bindings), FF-19 (trailers), FF-22 (public API), the cargo-deny checks, and the new Android CI job of B1.

## 10. Reconsideration conditions

The first measurement of frame times or of the foreground service shows that a criterion cannot be met on the reference phone; cpal or flutter_rust_bridge changes its Android support; or the user changes the scope in C1.

## 11. Slice results

### 11.1 Slice 7-1 (platform base), 2026-11-30
Clarifications made when the slice started (the user's rule: a short addition, not a lowered threshold):
- B1 builds the **release APK** (arm64), which is what B3 measures. The Play bundle (AAB) is built when distribution is decided (C7).
- B2: the probes are moved to `app/tool/android_probes/` with a README (they are the method for P1 and for the S12 numbers), not deleted. The tone generator and the speaker self-test are deleted, because that test was not a valid source.

| Id | Result | Evidence |
|---|---|---|
| B1 | Met | Job `android` in `.github/workflows/ci.yml` ran on the branch (CI #147, all five jobs green, all eight steps of `android` green). It runs on every push to `main`, and on a branch or pull request only when the diff touches `app/android/`, `packages/mc_ffi/`, `crates/mc-ffi/` or `ci.yml`. The skip path was reviewed, not exercised. |
| B2 | Met | Probes moved, `playTone` and the self-test removed from `MainActivity.kt` and the tuner probe, `/proc/self/cmdline` no longer read. The SoundFont cache folder comes from `applicationCacheDirectory()` (`path_provider`, in `app_platform`). On the phone the moved probe played the TYPICAL score from `/data/user/0/<package>/cache/GuitarSteel.sf2` (tick advancing, `lastError` null). |
| B3 | Met | Release arm64 APK of the real app: 29 106 072 bytes (27.8 MiB), limit 40 MiB. The CI step enforces the limit and passed; the CI size is not in the public API, so the local figure is the one recorded. |
| B4 | Met | `build.gradle.kts` reads `ANDROID_KEYSTORE_FILE`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD`; without all four it signs with the debug key and prints a warning. No key or password is in the repository (`*.jks` and `*.keystore` are in `app/android/.gitignore`; a search of the tracked files found none). Decoding a keystore secret into a file is left for C7. |
| B5 | Met | `cargo xtask fitness all` and `cargo fmt --check` pass; 61 Dart tests of `app` pass; `dart analyze --fatal-infos` is clean for `app` and `app_platform`. In CI the Windows integration tests (M3) passed in the `bridge` job. The Rust code is unchanged in this slice. |

Effort (a record, not a check): agent time about 30 min (from the merge of this ADR at 18:38 to 19:05, including one CI wait of about 10 min); the user's time was not needed. Calendar time: the same day.

Faults and findings in 7-1: none new. The release APK of the real app is 4.4 MiB larger than the S12 probe APK (24.7 to 29.1 MB) because it carries the whole editor.
### 11.2 Slice 7-2 (audio on Android), 2026-11-30
Code: `PlaybackService` (a `mediaPlayback` foreground service with a Stop action) and `AudioBridge` (audio focus) in `app/android`; `android_audio.dart` (the transport binding, the microphone permission wrapper) in `app/lib/src`; in `tools_feature`, `tunerClarityFloorProvider`, `tunerOpenSettingsProvider` and a neutral blocked-microphone message. Tests: 11 in `app/test/android_audio_test.dart` and 3 new in `tools_feature`; all 72 tests of `app` and 14 of `tools_feature` pass, `dart analyze --fatal-infos` is clean, `cargo xtask fitness all` passes. The device runs below used the release build on the Galaxy Note 10+ with `app/tool/android_probes/p1_app_playback.dart` (the real app wiring plus an auto-play driver) and `s12_probe_tuner.dart` (which calls the production permission wrapper).

| Id | Result | Evidence |
|---|---|---|
| P1 | Met | Run 3: Home, then the screen off (`mWakefulness=Dozing` in 10 of 10 samples), 10 minutes. `isForeground=true` in 10 of 10 samples, the same AudioFlinger track and session throughout, 0 underruns in the track row and 0 in both mixer counters. 154 progress lines over the 770 s of the score (tempo 0.4x): none with `advancing=false` or `playing=false`. The process was frozen only after the score ended and the service stopped (65 s later). The user listened and heard continuous music. Two earlier runs were not valid or failed and are described below. |
| P2 | Met for another app; calls not tried | Another media app started playing: the log shows the focus-lost event, the transport stopped, and it stayed stopped for more than 5 minutes with no automatic restart (C5). The user confirmed. A phone call was not tried (no test SIM call was arranged); the code path is the same `AUDIOFOCUS_LOSS_TRANSIENT` listener. |
| P3 | Met in the final build; one outlier earlier | Final build, app in the background with the service running: stream rebuilt in **65 ms** (headset connected) and **87 ms** (disconnected), no stop, no error, the user heard the sound move and return. The first build (before the fix below) measured **171 ms** and 59 ms for the same two events, so across the four events one is over 150 ms. The time is dominated by the system opening the new AAudio stream (about 140 ms in that case). |
| P4 | Met | On the phone through the production wrapper: `notAsked`, then Start shows the system dialog; Deny gives `tuner-permission` and `denied`; Start again shows the dialog; Deny gives `permanentlyDenied`; Start again fails at once with no dialog; Open settings, grant, return: `granted` and the tuner starts. Widget tests cover the same states and the panel's message and settings button, with no "Windows" text. |
| P5, P6 | Accepted gaps (user, 2026-11-30) | Not checked, as decided. |
| P7 | **Not met, and not measurable in this room** | The user's room was not quiet (motorbikes outside). The first 17.6 s after the tuner started had no readings at all. After that, traffic and the guitar are mixed in the log, but the segments that are clearly not the guitar (70 to 75 Hz, steady, clarity 0.80 to 0.87) are above the 0.75 floor: ADR-044's floor of 0.75 does **not** hide road noise of that kind. A quiet-room run is still needed. |

Faults found and fixed in this slice (each by a device run, then a test where the logic is in Dart):
1. **Foreground service start refused from the background.** The probe's automatic replay at the end of the score asked Android to start the service while the app was in the background. Android 12 and later throw `ForegroundServiceStartNotAllowedException`; it reached Dart as an unhandled exception, the service was gone, and the system froze the app 60 s later. The Kotlin side now answers "refused", and Dart stops the engine on a refusal or on a channel error (a test covers it). Consequence for the design: **when the score ends in the background the service ends, and playback cannot be restarted from the background.**
2. **A blink of "not playing" during a device change ended the service.** The engine reports `playing=false` for 60 to 170 ms while it rebuilds the stream; the binding ended the service, then Android refused to start it again, and the music stopped after both route changes. The binding now waits 1.5 s before ending the service (a real stop ends it that much later). A test covers the blink.
3. After a focus loss the next Play did not ask for focus again (found by a test while fixing 2). The binding now tracks the service and the focus separately.
4. The status and navigation bars covered the menu bar on Android, so menu items could not be tapped. `SafeArea` was added around the shell (no effect on desktop). The rest of the compact layout stays in slice 7-4.

Invalid runs, kept for honesty: P1 run 1 (19:31) had the screen on again after 7 s, and run 2 (19:50) failed because of fault 1.

Effort (a record, not a check): agent time about 2 h 40 min (from 18:50 to 08:05, with the device runs and 3 builds of the probe); the user's time was about 1 h (listening for three 10-minute runs, the P2 and P3 steps, and the P4 and P7 steps); calendar time the same day.

Open from this slice: P7 (a quiet room, and a better gate than the clarity floor alone, for example a level or stability gate in `mc-dsp`; this is a musical-rule question for the Rust core, GR-05, so it needs its own decision), and a phone call for P2.
### 11.3 Slice 7-3 (low latency), 2026-12-07
The decision is [ADR-045](ADR-045-android-low-latency-vendored-cpal.md), accepted by the user on 2026-12-07: a vendored cpal 0.18.2 in `third_party/cpal` with a patch that requests the AAudio low-latency mode for output streams only. The code adds `EngineHandle.stats()` (`EngineStatsDto`) and `PlaybackService.engineStats()` as the measuring tool.

| Id | Result | Evidence |
|---|---|---|
| L1 | Met | ADR-045 compares four options (the `realtime` feature, the vendored patch, an own AAudio layer on `ndk`, and the shared mode) with licenses, `unsafe` and maintenance, and was accepted before the merge. |
| L2 | Met | Output latency reported by the system for our stream: **24.7 to 26.6 ms** (S12: 225 to 245 ms). The stream is an exclusive-MMAP shared stream (burst 96 frames, buffer 1 536 frames). |
| L3 | Met | 10 minutes of the 150-bar score: AAudio XRuns 0 at all 10 samples, 302 059 callbacks, 0 device errors, 0 rebuilds; the user heard no click, dropout or distortion. The engine's late-callback proxy was 1.18 % (longest gap 5.8 ms, longest callback 3.9 ms against a 2 ms period), with no effect on the sound. |
| L4 | Met | `cargo deny check` and `cargo xtask fitness all` pass; no new dependency, no new `unsafe`; the Android CI job builds with the patch; CI #157 passes all five jobs. |

Checks beyond the criteria:
- **P3 again with the low-latency stream:** headset connected and disconnected during playback: 2 errors and 2 rebuilds counted, the music never stopped (the user confirmed both times); latency while on the headset 172 to 380 ms (the Bluetooth link), back to 23.7 to 26.6 ms after.
- **A regression found and removed:** with the mode requested for input streams too, the tuner started but read no pitch while strings were played. With the mode on output only, the same probe read 1 265 values in 90 s, all six open strings on the right string and no octave error. The input stream keeps the system default.

Other findings of this slice:
- Two CI failures that were not caused by the slice, found while merging, and fixed on `main` without loosening `deny.toml`: `pin-project-lite` 0.2.17 was yanked (now 0.2.19), and `serde_json` 1.0.154 has RUSTSEC-2026-0650 (now 1.0.157; the workspace pin `=1.0.154` had to move). Local `cargo-deny` did not show either one at first (a stale advisory database, and no yank lookup), so a CI run is the real check.
- Wireless `adb` dropped the connection several times during long measurements; use the USB cable for runs that take minutes.

Effort (a record, not a check): agent time was not recorded precisely, because the session was interrupted twice and the clock moved by several days between interruptions. Calendar time: from 2026-11-30 (branch created) to 2026-12-07 (merge). The user's time: two 10-minute listening runs, the Bluetooth check, two guitar runs, and the decisions.

Open from this slice: P7 (a quiet room, as before) and an upstream request to cpal for a performance-mode option, after which `third_party/cpal` is deleted.
### 11.4 Slice 7-4 (compact layout and touch editing), part 1: 2026-12-07

Done under the autonomous mission authorization (the user's mission message of 2026-12-07). Only the checks that need no phone are claimed here.

| Criterion | Result | Evidence |
|---|---|---|
| U1 bottom navigation Tuner, Chords, Score | Met (widget test) | `app/lib/src/compact_shell.dart`; a rail replaces the bar in landscape. |
| U2 no overflow at 360x800, 412x915, 800x360 | Met (widget test) | `app/test/compact_shell_test.dart`, 3 sizes, every screen. |
| U3 touch editing, targets >= 48 dp | Met (widget test) | `EditPad` in `editor_feature`; fret 0 to 9, rest (insert beat), dot, five durations, string and beat moves, undo, redo, delete. The pad sends the same intents as the keyboard, so the core validates every edit. A test enters a note, undoes and redoes it. |
| U3 tap places the cursor | Existing | `TabView` already handles tap-down. Not re-tested on a phone. |
| U4 device integration test | Not run | Phone not connected in this step. |
| U5 frame times on the phone | Not run | Same. |
| U6 landscape | Layout met (widget test); not seen on the device | |

Limits of this part: the File menu on a phone offers New, Open, Save and Save As only. The import and export items (MIDI, MusicXML, PDF, Guitar Pro) are not offered yet. The Mixer, pattern tools and Inspector are not reachable on a phone. The tuner microphone is released when another screen is selected (tested). Multi-digit fret entry is available through the pad's digits within the 600 ms window, as on the keyboard.

### 11.5 Slice 7-5 (files on Android), part 1: 2026-12-30

Done under the autonomous mission authorization, without a device. Design in [ADR-046](ADR-046-android-storage-access-framework.md).

- Found: `file_selector_android` has no save dialog. Save As and exports threw `UnimplementedError` on Android. Its open returns a cache copy, so Save never changed the user's file. Both are replaced by the documents channel.
- Done: open, Save, Save As (system create-document dialog), imports and exports through SAF. Working copies; write-back after save; every error shown as a status message.
- Verified: 22 contract tests in `app_platform` (F2 forced failures and F5 oversize included), 4 controller tests in `editor_feature`, and `:app:compileDebugKotlin` locally.
- F2 (automated part) met: a write that fails after truncation, a corrupt read-back and a failed restore are tested; the original is put back. F5 (automated part) met for size. F1, F3 and F4 need the device.
- **Not verified:** any of it on a device (Hardware Validation Backlog, SAF). Autosave on Android and its budget are not measured.

### 11.6 P7 (tuner noise), part 1: 2026-12-30

A reading gate in `mc-dsp` ([ADR-047](ADR-047-tuner-noise-gate.md)) rejects steady and swelling engine-like noise, white noise and clicks on synthetic signals, with clean accuracy and latency unchanged within the ADR-029 bands (first reading 76 ms). **P7 stays open:** it is a device criterion, and the phone has not run the new chain.
