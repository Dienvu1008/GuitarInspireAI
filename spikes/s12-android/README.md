# S12: Android (spike, plan)

Purpose: Entry gate of Phase 7 ([technical-spikes.md](../../docs/research/technical-spikes.md) S12). Show, before any Phase 7 code, that the Rust core, the frb bridge, audio playback and the tuner run on an Android device, and measure what they cost there. The answers feed the Phase 7 ADR with its acceptance criteria fixed first.

Status: **Executed on 2026-11-30** on one Galaxy Note 10+ (Android 12). The result and a proposal are in section 8. **Decision (user, 2026-11-30): Go for Phase 7 on Android, and the estimate of 11 to 22 FTE weeks is accepted.** The criteria were proposed here and used as written. The user answered the questions of section 3 (device, toolchain install, API 26) and asked to proceed. Thresholds are fixed by the user before the spike runs and are not changed to match a result.

Related: [technical-spikes.md](../../docs/research/technical-spikes.md) (S12), [ADR-004](../../docs/architecture/decisions/ADR-004-flutter-desktop-first.md), [ADR-005](../../docs/architecture/decisions/ADR-005-dart-rust-interop-frb.md), [ADR-007](../../docs/architecture/decisions/ADR-007-audio-thread-isolation.md), [ADR-022](../../docs/architecture/decisions/ADR-022-unsafe-confined-to-generated-ffi.md), [ADR-025](../../docs/architecture/decisions/ADR-025-single-machine-evidence-accepted.md), [performance-requirements.md](../../docs/architecture/performance-requirements.md), [cross-platform-ui.md](../../docs/architecture/cross-platform-ui.md), risks R-12 and R-21.

## 1. Scope decision (user, 2026-11-29)

- Phase 7 targets **Android only** for now.
- **iOS is moved after the other phases.** The user has no iPhone, so the iOS half of S12 (CoreAudio latency, AVAudioSession, frb packaging for iOS) is not run. It becomes its own spike when a device exists. The technical-spikes row and the Phase 7 text are updated when this plan is approved.
- Windows stays the reference platform. No Windows behaviour changes in this spike.

## 2. Facts found in the repository (not assumptions)

- `app/` has `windows/` only. There is no `android/` platform folder.
- `mc-ffi` already builds as `cdylib`, `staticlib` and `rlib`. `packages/core_bridge` holds the generated Dart side.
- `mc-audio` uses cpal 0.18.2 (backends per the audio architecture: AAudio on Android, API 26 and above). The Windows-only MMCSS module is under `cfg(windows)`.
- `Cargo.lock` already contains `ndk` 0.9.0, `ndk-context` and `jni` 0.22.4 (pulled in by cpal's Android target). They are not used on the desktop build.
- The bundled SoundFont `GuitarSteel.sf2` is 2.1 MB.
- `rust-toolchain.toml` pins 1.98.0 with only the `wasm32` target.
- This machine has Flutter 3.47.2 and no Android toolchain: no `ANDROID_HOME`, no `adb`, no Android Rust target, no `cargo-ndk`.
- Performance budgets that apply on mobile (Moderate class, "Desktop and mobile"): playback start under 100 ms, zero underruns in 10 minutes, tuner latency at most about 100 ms, tuner accuracy within 2 cents.

## 3. Questions for the user (answered 2026-11-30)

1. **Which Android device?** Answer: a physical Samsung Galaxy Note 10+ (the reference device). Model, Android version and chipset are recorded at the first run. A physical device is needed for the latency and microphone criteria (A5 to A8). An emulator can only run A1 to A4.
2. Is the Android SDK allowed on this machine? Answer: yes. Android Studio, SDK 31 to 37 and NDK 28.2.13676358 and 30.0.16138531 were already installed.
3. Minimum Android version: API 26 (AAudio). Answer: agreed.

## 4. Proposed criteria

Each criterion is pass or fail with the evidence named. "Reference device" is the device chosen in question 1. All evidence comes from one device (ADR-025, R-21).

| Id | Criterion | Evidence |
|---|---|---|
| A1 | `mc-ffi` builds as a shared library for `aarch64-linux-android` with the pinned toolchain and `--locked`. Desktop builds, `cargo test`, `cargo deny` and the fitness functions are unchanged. | Build log, `cargo xtask fitness` output |
| A2 | The Flutter app builds a debug APK and starts on the reference device. One bridge call round trip works (create a score, edit a note, read the projection). | Device log, test output |
| A3 | No new `unsafe` outside the places ADR-022 and ADR-027 allow, no new dependency outside the license policy, and no FF weakened. Any change to a protected path carries an `Architecture-Change` trailer and an ADR. | FF-34, cargo-deny, FF-19 |
| A4 | The bundled SoundFont loads and the TYPICAL score plays through cpal on the device. | Device log |
| A5 | Playback start is under 100 ms from the call to the first audible buffer, and 10 minutes of playback show zero underruns. The measured output latency and buffer size are reported (no threshold, because it depends on the device and mode). | Instrumented run, numbers in `benchmarks/` |
| A6 | The microphone permission flow works: granted, denied, and denied permanently each show the behaviour of the performance-requirements table. | Manual check on the device, recorded |
| A7 | The tuner reads the microphone and shows a pitch for a played note. Latency is at most about 100 ms and the steady-state error is within 2 cents on a synthetic tone played into the microphone. A real-guitar set is not required (same gap as ADR-029). | Instrumented run, numbers |
| A8 | The app survives an audio route change (headphones plugged or unplugged) and an app pause and resume without a crash, with playback stopped or resumed as the behaviour is defined in the ADR. | Manual check, recorded |
| A9 | The cost of mobile is estimated for Phase 7: APK size, the list of Android-only code, the compact layout work, and an estimate with a range. | The spike report |

Not in S12: the compact UI, touch editing, iOS, store packaging, signing and the Play Console.

## 5. Plan

| Step | Content | Gate |
|---|---|---|
| 0 | The user answers section 3 and approves the criteria. | User |
| 1 | Install the Android toolchain: SDK, NDK, Rust target `aarch64-linux-android` (and `x86_64-linux-android` for the emulator), and the build tool chosen in step 2. Record versions. | Versions recorded |
| 2 | Build `mc-ffi` for Android (A1). Compare `cargo-ndk` with the cargokit setup of the frb template, and keep the simpler one. | A1 |
| 3 | Add the `android/` platform folder to `app/` and run the app (A2, A3). | A2, A3 |
| 4 | Playback on the device, instrumented (A4, A5). | A4, A5 |
| 5 | Microphone and tuner (A6, A7). | A6, A7 |
| 6 | Lifecycle and route changes (A8). | A8 |
| 7 | Report: results per criterion, faults found, the estimate (A9), and a Go, Revise or No-Go proposal. The user decides. | User |

## 6. Rules

- Criteria are fixed before any code and are not lowered to match a result.
- Findings are recorded as they are, including failures.
- No scope growth. Items found outside the criteria go to the report as recommendations.
- Spike code lives on a branch `s12-android` and is merged only if the user decides to keep it.
- Agent time, the user's time (device checks) and calendar time are recorded separately, as in Phase 6c.

## 7. Progress log

### 2026-11-30: toolchain and first build (step 1, part of step 2)
- Installed or confirmed: Android SDK licenses accepted, NDK 28.2.13676358 (used), Rust targets `aarch64-linux-android` and `x86_64-linux-android` (added with `rustup target add`, not yet in `rust-toolchain.toml`), `cargo-ndk` 4.1.2.
- `cargo ndk -t arm64-v8a --platform 26 build -p mc-ffi --release --locked` **succeeded on the first run** (1 min 9 s): `libmc_ffi.so`, 9.3 MB, with cpal's Android backend, no source change and no lockfile change. This is the build half of A1. The other half (desktop builds and fitness functions unchanged) is checked when the branch changes code.
- `adb devices` lists no device yet: the Note 10+ is not connected or USB debugging is off. A2 and later need it.
### 2026-11-30: the app on the Galaxy Note 10+ (A2, A3, A4, A5)
Device: SM-N975F (Note 10+), Android 12 (API 31), arm64-v8a, Exynos 9825. One device (ADR-025, R-21).

**A2: met.**
- The debug APK installs and starts. The Rust core is loaded and draws the notation and TAB staves.
- Typing `5` raised the revision from 0 to 2 and the panel showed "Note - fret 5": the bridge round trip works.
- The crash-recovery dialog appeared after a forced stop, so the autosave and recovery paths also run on Android.
- The desktop layout overflows the portrait screen (debug stripes). That is Phase 7 UI work, not a spike criterion.

**Findings that were not in the plan (each one blocked playback):**
1. **No sound path on Android.** `bundledSoundFontPath()` returned `null` off Windows, so the engine started with playback disabled and the transport bar stayed hidden. Fixed: the SoundFont is a Flutter asset (a byte-identical copy in `app/assets/soundfonts/`, because Flutter silently drops assets outside the package; a test checks the SHA-256), copied to the app cache on first start.
2. **cpal panics on Android without `ndk-context`.** The control thread died and `AudioEngine::start` returned "the audio engine has stopped". cpal's AAudio host reads the JavaVM and the application Context from `ndk_context::android_context()`. A Flutter app has no `android-activity` glue to set them. Fixed with one JNI function in `mc-ffi` (`android_context.rs`, called from `MainActivity` through a small Java class in the plugin) that stores the VM and a global reference to the Context.
3. `Directory.systemTemp` is `/` on Android (no TMPDIR). The cache path is taken from `/proc/self/cmdline` for now. Phase 7 should use a platform channel or `path_provider`.
4. The Kotlin incremental cache fails when the pub cache (C:) and the project (D:) are on different drives. `kotlin.incremental=false` is set in `app/android/gradle.properties`.
5. Debug builds of the cargokit plugin also build `i686` and `x86_64` Android targets, so those Rust targets must be installed.

**A3: not met on this branch, by design.** The fix in item 2 needs hand-written `unsafe` and two new dependency edges (`jni`, `ndk-context`, both already in the lock file through cpal). `cargo xtask fitness all` reports exactly two failures:
- FF-01: `mc-ffi -> jni` and `mc-ffi -> ndk-context` are not allowed (adapter layer).
- FF-34: `allow(unsafe_code)` in `crates/mc-ffi/src/lib.rs` outside `mod frb_generated` (ADR-022) and `mod mmcss` (ADR-027).
No check was changed. Keeping this code needs an ADR (the next one, proposed as ADR-042) that amends ADR-022 and ADR-027 and the allowed-deps table, in the same commit as the code, with an `Architecture-Change` trailer. This is the user's decision. The code is small (one function, about 15 lines of `unsafe`). Desktop builds are unchanged (`cfg(target_os = "android")`).

**A4: met.** With the two fixes, `AudioEngine` starts, the bundled SoundFont loads and the TYPICAL score (4 tracks, 150 bars, 9 600 notes, generated by `mc-cli fixture typical`) plays. The system shows our stream as an AAudio player, state started, usage media, 48 kHz stereo, on the speaker.

**A5: playback start and underruns met; latency reported.** Release build, probe `app/lib/s12_probe.dart` (a separate entry point, not part of the app).
- Playback start: `play()` returned after 9.6 to 12.3 ms, and the tick first moved after 55 to 61 ms (budget: under 100 ms).
- 10 minutes (600 s, the score looped twice): AudioFlinger's track row for the app showed **0 underruns** at 7 samples (t = 16, 61, 120, 241, 361, 481 and 571 s), and "Normal mixer raw underrun counters: partial=0 empty=0". No Dart or engine error (`lastError` null). Underruns here are the system's count for the track, not the engine's own late-callback counter, which the bridge does not expose.
- **Latency is high and is a finding, not a pass or fail.** logcat says "MMAP not used because AAUDIO_PERFORMANCE_MODE_LOW_LATENCY not requested". The track runs in the normal mixer (flags 0x000), 3 848 frames of buffer, and AudioFlinger reports 225 to 245 ms of track latency. cpal's default configuration does not ask for low latency. A tuner does not need it, but live playing or a metronome would. Phase 7 should test a low-latency stream (smaller fixed buffer) before promising it.
- Not measured: whether it sounds right. The checks above say the stream runs without underruns. The user listens.
- Release APK, arm64 only: 24.7 MB (25 893 740 bytes). Debug APK with three ABIs was 135 MB. This is the size input for A9.

Not yet done: A6 and A7 (microphone permission, tuner), A8 (lifecycle and route changes), A9 (estimate and report).
### 2026-11-30 (later): ADR-042 and the microphone probe
- **A3 now has a path.** [ADR-042](../../docs/architecture/decisions/ADR-042-android-context-jni-exception.md) (Proposed, waiting for the user) allows the one JNI function, adds `jni` and `ndk-context` to the `mc-ffi` entry of `allowed-deps.toml`, and extends FF-34 from two places to three (a file rule: `mmcss.rs` has one `unsafe` token, `android_context.rs` has three). With those changes `cargo xtask fitness all` passes (FF-01 and FF-34 included), and the FF-34 tests cover the new module, including that it is not valid in `mc-audio` or another crate. Nothing was weakened. The commit carries `Architecture-Change: ADR-042`. The ADR takes effect only when the user accepts it.
- **A6 and A7 probe:** `app/lib/s12_probe_tuner.dart` (large buttons: check status, request microphone, open app settings, start and stop the tuner) and a small permission channel in `MainActivity` (status `granted`, `notAsked`, `denied` or `permanentlyDenied`, request, open settings). A tuner message in the existing UI still says "Allow it in Windows privacy settings" (`tuner_controller.dart`), so Phase 7 needs a per-platform message.
### 2026-11-30 (evening): the user's decisions, and A6
- **A5 sound check: met.** The user listened to the 150-bar test score on the phone speaker: the guitar sounds right and is not distorted. (Earlier it was silent only because the phone's media volume was off; the probe now raises it with `adb shell cmd media_session volume`.)
- **ADR-042 accepted by the user (2026-11-30).** `s12-android` was merged into `main`.
- **A6: the flow works; one gap in the error message.** The user tried it by hand on the Note 10+ with `s12_probe_tuner.dart` (log tag `S12T`):

| Step | Result |
|---|---|
| First start | status `notAsked` |
| Request, user taps Deny | `denied`; the system dialog can still appear |
| Request again, user taps Deny | `permanentlyDenied` |
| Request after that | no dialog, status stays `permanentlyDenied` |
| Start tuner while not granted | fails: `rule=tuner message=audio stream error: Internal` |
| Open app settings, user grants Microphone, return to the app | status `granted` (read on `resumed`), tuner starts and reads |

  - Android 11 and later turn the second denial into a permanent one, so the dialog has no "Don't ask again" box. The status after each step is what the table in performance-requirements calls for.
  - **Gap:** when the permission is missing, cpal reports `audio stream error: Internal`. The Windows mapping to `tuner-permission` does not trigger, so the existing tuner panel would say "The tuner could not start: audio stream error: Internal". Phase 7 should check the permission in Dart before starting the tuner and show a message with a link to Settings. The "Windows privacy settings" text must also become per-platform.
  - The log shows the lifecycle (`inactive`, `hidden`, `paused`, `resumed`) and the status being re-read on `resumed`, which is what makes the return from Settings work.
### 2026-11-30 (night): A7, the tuner on the Note 10+
**Real guitar (the user played the six open strings near the bottom edge of the phone).** 599 readings logged. Readings with clarity 0.75 or more and within 50 cents of the assigned string:

| String | Played | Good readings | Error median | p10 to p90 | Max abs |
|---|---|---|---|---|---|
| 6 | E2 82.41 Hz | 79 | -3.1 cents | -17 to 5.3 | 45.8 |
| 5 | A2 110.00 Hz | 31 | +0.9 | -4.1 to 4.9 | 10.0 |
| 4 | D3 146.83 Hz | 26 | +9.4 | -0.2 to 13.6 | 34.2 |
| 3 | G3 196.00 Hz | 11 | -4.2 | -5.8 to -3.6 | 6.1 |
| 2 | B3 246.94 Hz | 20 | -2.4 | -12.2 to 5.5 | 16.9 |
| 1 | E4 329.63 Hz | 21 | +8.7 | 6.9 to 10.2 | 11.1 |

- All six strings were detected on the right string. **No octave error** among readings with clarity 0.75 or more (0 near +-1200 cents).
- The guitar itself was not tuned against a reference, so the medians (for example +9 cents on D3 and E4) may be the guitar's tuning, not the tuner's error. The spread within one string is the usable precision figure: mostly within about +-5 to +-10 cents, and 17 to 18 cents wide on E2 where the note decays.
- **The +-2 cents criterion (A9 of ADR-029, "steady state") is not shown by this test.** It needs a calibrated tone. The two attempts with a tone source failed for reasons that are not the tuner's:
  - PC `Console.Beep`: the microphone picked up nothing usable.
  - The phone's own speaker played tones to its own microphone: 247 and 330 Hz were read one octave low (about -1200 cents) and 82 and 110 Hz were not detected. The Note 10+ speaker does not reproduce low notes, and the guitar test shows no such error, so this is a test-source limit. Not repeated.
  - To close: a calibrated tone source at the microphone (a reference tuner, or a tone from a better speaker), same as the real-guitar gap of ADR-029.
- **Ambient noise reads as pitch.** Before the first note the log has readings at clarity 0.61 to 0.70 (for example 73 Hz on string 6). The UI floor is 0.6 (`TunerDisplay.clarityFloor`), so a phone in a normal room would show false notes. Phase 7 should test a higher floor (about 0.75) or a level gate on mobile.
- **Latency (about 100 ms) was not measured.** The self-test's detection time includes the speaker path. A fair figure needs an external, timed tone. Reported as open.
- The cpal input stream sets no input preset. AAudio then chooses its default (voice recognition on recent Android), which may apply noise suppression or gain control. The Note 10+ still tuned a guitar, but this is a risk on other phones. cpal 0.18.2 offers no way to set the preset.
- cpal enables AAudio low-latency mode only with its `realtime` feature, which ADR-015 bans (the MPL-2.0 `audio_thread_priority` dependency). Low-latency output and input on Android need another route (a patched or forked cpal, or an own thin AAudio layer). Phase 7 must decide this before promising low latency.
### 2026-11-30 (late): A8, route changes and lifecycle
Probe: `s12_probe.dart` playing the TYPICAL score, logging every 5 s with `advancing` (the tick moved since the last line, so the audio callback is running), the Flutter lifecycle, and the full logcat. A Bluetooth headset (A2DP) was used for the route changes, because the USB-C port carried the adb cable.

**Route changes: met.**
- Headset connected (t = 618.441): the AAudio stream went from started to disconnected (state 13) and closed. The engine opened a new stream and started it 78 ms later. The user heard the sound move to the headset.
- Headset disconnected (t = 639.231): same sequence, new stream 60 ms later. The user heard the sound return to the speaker.
- No crash, `lastError` stayed `null`, and `advancing` stayed `true`. The rebuild logic that ADR-024 and the Windows work provide also works with cpal's AAudio host.

**Background and lock: not met (confirmed by the user's recollection).**
- The user pressed Home at 652.7 and locked the screen at 664 (`paused`, then `ACTION_SCREEN_OFF`). Dart kept logging and the tick kept advancing for 71 s.
- At **724.857 Android froze the process** (`LocationManagerService: onFreezeStateChanged, uid[10030]=true`, the cached-app freezer). It stayed frozen until the user reopened the app at **1017.240** (292 s).
- During the freeze the Dart log stopped and the **tick advanced by only 34** (2 706 to 2 740), against about 9 400 ticks if the engine had kept rendering. So the audio callback did not run: the playback stopped, even though the system still listed the player as `started` at 815 s. After the app came back the tick moved normally.
- The user first said the music kept playing in the background and with the screen locked. Asked again afterwards, the user recalled that it played for a while after the screen went off and then stopped until the app was opened again. That matches the log: audio for the first 71 s, nothing from 725 s to 1017 s.
- Cause: the app has no foreground service, so it is a cached process after Home. Phase 7 needs a media foreground service (with its notification, `FOREGROUND_SERVICE_MEDIA_PLAYBACK` on Android 14 and later) if playback must continue with the screen off. Without it, treat Android playback as foreground-only.

**Not measured:** a headset with a microphone while the tuner runs (Bluetooth would switch to the call profile), an app kill and restart during playback, and phone calls interrupting audio focus. Audio focus is not requested anywhere in the code; Phase 7 needs it.
## 8. Report (A9)

### 8.1 Result per criterion
| Id | Result | Evidence |
|---|---|---|
| A1 | Met | `mc-ffi` builds for `aarch64-linux-android` with `--locked` in 69 s on the first try. Desktop builds, `cargo test --workspace --all-features --locked` (all suites) and `cargo xtask fitness all` pass. |
| A2 | Met | Debug APK installs and starts; bridge round trip works (revision 0 to 2 after typing a note). |
| A3 | Met after ADR-042 | One JNI function (3 `unsafe` tokens) and two Android-only dependency edges, both already in the lock file. [ADR-042](../../docs/architecture/decisions/ADR-042-android-context-jni-exception.md) accepted by the user; FF-01 and FF-34 extended, not weakened. |
| A4 | Met | Bundled SoundFont loads; the TYPICAL score plays through cpal AAudio. |
| A5 | Met; latency reported | Start 55 to 61 ms (budget 100). 600 s, 0 underruns at 7 samples. The user confirmed the sound is right. Track latency 225 to 245 ms (normal mixer, not low latency). |
| A6 | Met, one gap | `notAsked`, `denied`, `permanentlyDenied` and `granted` are detected and the Settings link works. Gap: with the permission missing, cpal's error is the generic "audio stream error: Internal", not the permission message. |
| A7 | Partly met | All six open strings of a real guitar were read on the right string with no octave error. The error against a reference (+-2 cents) and the latency (about 100 ms) are not shown: no calibrated tone source, and the speaker-to-microphone self-test is not a valid source. |
| A8 | Route changes met; background not met | Both route changes rebuilt the stream in under 80 ms with no error. After Home and screen lock Android froze the process 71 s later and the engine stopped for 292 s. |
| A9 | This section | |

### 8.2 Faults and findings (in the order they blocked work)
1. The SoundFont path was Windows-only. Fixed (asset and a byte-identical copy).
2. cpal needs `ndk-context`; a Flutter app sets none. Fixed with the ADR-042 function. **This is the one structural finding:** without it Android has no audio and no tuner.
3. `Directory.systemTemp` is `/` on Android; Kotlin's incremental cache fails across drives C: and D:.
4. cpal's low-latency AAudio mode needs its `realtime` feature, which ADR-015 bans. Output latency 225 to 245 ms on this phone.
5. cpal sets no input preset, so the microphone runs with AAudio's default processing. It still tuned a guitar here.
6. The tuner reads background noise as pitch (clarity 0.61 to 0.70, floor 0.6).
7. The tuner's permission message and its "Windows privacy settings" text are Windows-only.
8. No foreground service, so Android freezes the app after about a minute in the background.
9. No audio-focus handling: a call or another player does not pause or duck our audio.
10. Not tried: opening or saving a file (Windows file dialogs and paths are used today), frame times of the editor or the notation on the phone, a second device.

### 8.3 What is Android-only code today
- `crates/mc-ffi/src/android_context.rs` (one function), `packages/mc_ffi/android` (a build file and one Java class), `app/android` (Gradle project, `MainActivity.kt` with the permission channel and a tone generator for the probe), `app/lib/src/soundfont.dart` (the asset path), and the probes `s12_probe.dart` and `s12_probe_tuner.dart` (to be removed or moved to a test tool when Phase 7 starts).
- Sizes: release APK for arm64 only, 24.7 MB. A debug APK with three ABIs, 135 MB.

### 8.4 Estimate for Phase 7 (Android only)
An engineering estimate in FTE weeks, not a promise (the same basis as the Phase 6c baseline). The existing plan said 4 to 8 weeks for Android and iOS together.

| Work | FTE weeks |
|---|---|
| Compact layouts: bottom navigation, tuner, chord finder, fretboard, TAB view, quick edit | 3 to 5 |
| Touch input: selection and editing gestures | 1.5 to 3 |
| Playback service: foreground service, audio focus, interruptions, notification | 1 to 2 |
| Low-latency audio path (decide between a patched cpal and an own AAudio layer, then build it) | 1 to 3 |
| Microphone and tuner: permission flow in Dart, per-platform messages, input preset, noise or level gate | 1 to 2 |
| Files and storage on Android: open, save, export, autosave folder | 1.5 to 3 |
| Build, CI and packaging: an Android CI job, signing, AAB, size | 1 to 2 |
| Device matrix and performance measurement (frame times, a second device, R-21) | 1 to 2 |
| **Total** | **11 to 22** |

The range is wide because the UI items depend on how much of the desktop editor the first mobile release has to carry. Frame times of the editor on the phone were not measured in S12, which is the largest unknown.

### 8.5 Proposal (the decision is the user's)
**Go for Phase 7 on Android, with these conditions fixed before code:**
1. The Phase 7 scope names what is in the first mobile release (the Phase 7 objective lists tuner, chord finder, fretboard, TAB view and quick edit) and what is not.
2. Criteria for the unmeasured items are written first: editor frame times on the phone, file open and save, background playback behaviour, and the tuner's accuracy against a calibrated tone.
3. The low-latency decision is an ADR of its own, because it touches ADR-015 (the `realtime` feature) or a fork of cpal.
4. R-12 stays Medium. R-21 stays open (one device).

iOS stays out of Phase 7 until a device exists (the user's decision of 2026-11-30). The iOS half of S12 remains not started.
### 8.6 Decision and what stays in the repository (user, 2026-11-30)
- **Go** for Phase 7 on Android, with the four conditions of section 8.5 to be written before code, and the estimate of 11 to 22 FTE weeks accepted.
- The probes (`s12_probe.dart`, `s12_probe_tuner.dart`, the tone generator in `MainActivity.kt`) stay in `main` for now: they are the only way to repeat the A5, A7 and A8 measurements. The first Phase 7 slice that replaces them removes them. They are not part of the shipped app: they are separate entry points.