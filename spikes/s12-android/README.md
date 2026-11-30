# S12: Android (spike, plan)

Purpose: Entry gate of Phase 7 ([technical-spikes.md](../../docs/research/technical-spikes.md) S12). Show, before any Phase 7 code, that the Rust core, the frb bridge, audio playback and the tuner run on an Android device, and measure what they cost there. The answers feed the Phase 7 ADR with its acceptance criteria fixed first.

Status: **Plan in progress.** The user answered the questions of section 3 on 2026-11-30 (device, toolchain install, API 26) and asked to proceed. The criteria A1 to A9 are not yet confirmed one by one; the user may still change them before the results are judged. Thresholds are fixed by the user before the spike runs and are not changed to match a result.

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