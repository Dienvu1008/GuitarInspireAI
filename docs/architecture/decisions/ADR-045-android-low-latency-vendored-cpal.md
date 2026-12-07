# ADR-045 Low-latency audio on Android: a vendored cpal with a one-function patch

Status: Proposed (written 2026-12-07 for slice 7-3 of Phase 7; the decision is the user's). Criteria L1 to L4 are those of [ADR-044](ADR-044-phase-7-android-scope-and-criteria.md).

Date: 2026-12-07

Related documents: [ADR-007](ADR-007-audio-thread-isolation.md), [ADR-015](ADR-015-dependency-license-policy.md), [ADR-027](ADR-027-unsafe-exception-mmcss-module.md), [ADR-042](ADR-042-android-context-jni-exception.md), [ADR-044](ADR-044-phase-7-android-scope-and-criteria.md), [spikes/s12-android/README.md](../../../spikes/s12-android/README.md), [third_party/cpal/PATCHES.md](../../../third_party/cpal/PATCHES.md)

## 1. Context

Spike S12 measured an output latency of 225 to 245 ms on the Galaxy Note 10+ (AudioFlinger track latency, normal mixer, no MMAP). logcat said why: "MMAP not used because AAUDIO_PERFORMANCE_MODE_LOW_LATENCY not requested". ADR-044 criterion L2 asks for at most 60 ms.

In cpal 0.18.2, `src/host/aaudio/mod.rs`, `configure_for_device` requests `AudioPerformanceMode::LowLatency` only under `#[cfg(feature = "realtime")]`. That feature also enables the crate `audio_thread_priority` (MPL-2.0), which ADR-007 and ADR-015 reject and `deny.toml` bans by name. On Android that crate is a target dependency of cpal, so turning the feature on would put it in the Android build. There is no stream option to request the mode without the feature.

## 2. Options

| | Option | License | `unsafe` | Maintenance | Result |
|---|---|---|---|---|---|
| A | Enable cpal's `realtime` feature on Android | adds MPL-2.0 `audio_thread_priority` | none | none | Rejected: it breaks ADR-015 and the `cargo-deny` ban, and the crate does nothing for AAudio here. |
| B | Vendor cpal 0.18.2 in `third_party/cpal` with a patch that requests the mode for output streams | Apache-2.0 (cpal itself) | none | re-apply about 12 changed lines at each cpal upgrade | **Measured, see section 3.** |
| C | Own thin AAudio layer in `mc-audio` on the `ndk` crate (already in the lock file) | MIT or Apache-2.0 | needs a new reviewed `unsafe` for the callback buffer pointer (`ndk` hands it out as a raw pointer), so a new ADR in the style of ADR-027 | a second audio backend to keep, rebuilds and errors to reimplement | Not measured. More code and a new `unsafe` for the same result as B. It would also drop the need for the JNI function of ADR-042 for output, which is its one advantage. |
| D | Stay in the shared mode | none | none | none | 225 to 245 ms: fails L2. |

## 3. Evidence (Galaxy Note 10+, Android 12, release build, speaker)

Option B, output streams only, measured with the engine's own counters (`EngineHandle.stats()`, added for this) and the system dumps.

| Measure | Shared mode (S12) | Option B |
|---|---|---|
| Stream | normal mixer, `perfMode = 10`, buffer 3 848 frames | `perfMode = 12`; AAudio "Exclusive MMAP endpoint", burst 96 frames (2 ms); our stream capacity 1 536 frames (32 ms); AudioFlinger lists our client on an `AudioMmapOut` thread with flag `MMAP_NOIRQ` |
| Output latency reported by the system | 225 to 245 ms | **24.7 to 26.6 ms** (10 samples over 10 minutes, and 60 more in other runs) |
| AAudio XRuns for our stream | 0 | **0** at all 10 one-minute samples, 302 059 callbacks |
| Device errors and rebuilds in 10 minutes | 0 | 0 and 0 |
| Late callbacks (gap above 1.5 periods) | not counted | 3 556 of 302 059 (1.18 %), steady; longest gap 5.8 ms; longest callback 3.9 ms, against a 2 ms period. The 32 ms buffer absorbs it, there were no XRuns, and the user heard no click. It shows that the engine has little headroom at a 2 ms period. |
| Listening (the user) | not applicable | 10 minutes of the 150-bar test score: no click, dropout or distortion |
| Headset connect and disconnect (A2DP), music kept playing | works | works: 2 errors and 2 rebuilds counted; latency while on the headset 172 to 380 ms (the Bluetooth link), back to 23.7 to 26.6 ms after; the longest gap between callbacks 218 ms |

A regression found and removed on the way: with the mode also requested for **input** streams, the tuner started but read no pitch while strings were played (the user saw "no pitch", app running). With the mode on output only, the same probe read 1 265 values in 90 s, every open string on the right string and no octave error. The input mode was therefore removed from the patch. (Reason, not measured: low-latency capture is unprocessed and much quieter. The microphone's preset is still the system default, which is what P7 (tuner noise) will look at.) The strings read +10 to +30 cents sharp against A = 440 Hz, where S12 read -3 to +9; the same code path read them in S12, so this is most probably the guitar's tuning, but it was not checked against a reference (P5 stays an accepted gap).

Licenses and checks: `cargo deny check advisories licenses sources bans` passes with the vendored copy; `cargo xtask fitness all` passes; no new dependency, no new `unsafe`; the Android CI job builds with the patch.

## 4. Decision

1. **Option B.** Vendor cpal 0.18.2 as `third_party/cpal` (Apache-2.0, with its LICENSE) and select it with `[patch.crates-io] cpal = { path = "third_party/cpal" }` in the root `Cargo.toml`. `third_party` is excluded from the workspace.
2. The patch is the one in `third_party/cpal/PATCHES.md`: `configure_for_device` gets a `low_latency` argument, true for output streams and false for input streams, and requests `AudioPerformanceMode::LowLatency` when it is true. No cpal feature is enabled for this, so `audio_thread_priority` stays out of the build.
3. The patch applies to every platform's build of this copy, but it changes only the `aaudio` module, which is compiled for Android.
4. `third_party/cpal/PATCHES.md` is the procedure for a cpal upgrade and for removing the copy. The intended end is an upstream option: the project will ask cpal for a way to set the performance mode, and the copy is deleted when it exists.
5. `EngineHandle.stats()` (`EngineStatsDto`: output latency, callbacks, late callbacks, longest gap and callback, device errors and rebuilds) and `PlaybackService.engineStats()` stay in the code. They are the evidence for L2 and L3 and for later device runs.
6. Option C is not built now. It is reconsidered under the conditions of section 7.

## 5. Criteria (ADR-044, slice 7-3)

| Id | Criterion | Result |
|---|---|---|
| L1 | This ADR, written and accepted before the code is merged | This document. |
| L2 | System-reported output latency at most 60 ms (release build) | Met: 24.7 to 26.6 ms. |
| L3 | 10 minutes of playback with 0 underruns at that setting | Met: 0 XRuns, 0 device errors; the user heard none. |
| L4 | No fitness function weakened, no dependency outside the license allow-list | Met: `cargo-deny` and `cargo xtask fitness all` pass; the Android CI job builds. |

## 6. Trade-offs and risks

- A copy of a third-party crate lives in the repository (1 MB). The patch is small and documented, but every cpal upgrade is a manual step, and a security fix in cpal needs the same step.
- A phone that cannot give an MMAP stream falls back by itself: AAudio treats the mode as a request, not a requirement. The latency is then higher but the sound still plays. Only one device was measured (R-21).
- The 2 ms callback period leaves the engine little time: the longest callback was 3.9 ms. A larger fixed buffer would trade a few milliseconds of latency for headroom. It was not needed in the measurements and is left as a tuning option.
- The vendored copy is built on every platform, including Windows, so the Windows build now compiles cpal from `third_party`. Its code is the same as 0.18.2 except the `aaudio` module.

## 7. Reconsideration conditions

cpal gains an option for the performance mode (delete the copy); cpal's AAudio host changes enough that the patch no longer applies cleanly twice in a row (build option C); a measured device shows underruns that a larger buffer does not fix; or ADR-015 is changed to allow MPL-2.0 for named crates (then option A becomes possible).

## 8. Related fitness functions

FF-09 and FF-10 (`cargo-deny` licenses, advisories, sources), FF-01 and FF-34 (no change), FF-12 (the new `EngineStatsDto` is in the generated bindings, which were regenerated by the codegen), FF-19 (the trailer).
