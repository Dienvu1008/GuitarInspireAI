# ADR-042 Unsafe exception for the Android context in mc-ffi

Status: Proposed (written 2026-11-30 during spike S12; the decision is the user's). It takes effect only when the user accepts it and the branch `s12-android` is merged.

Date: 2026-11-30

Extends: [ADR-022](ADR-022-unsafe-confined-to-generated-ffi.md), [ADR-027](ADR-027-unsafe-exception-mmcss-module.md)

Related documents: [spikes/s12-android/README.md](../../../spikes/s12-android/README.md), [ADR-004](ADR-004-flutter-desktop-first.md), [ADR-005](ADR-005-dart-rust-interop-frb.md), [ADR-007](ADR-007-audio-thread-isolation.md), [ADR-015](ADR-015-dependency-license-policy.md), [dependency-rules.md](../dependency-rules.md), [fitness-functions.md](../fitness-functions.md), [security-and-privacy.md](../security-and-privacy.md)

## Context

Spike S12 ran the app on a Galaxy Note 10+ (Android 12, arm64). Playback failed at engine start with "the audio engine has stopped". The cause is in cpal 0.18.2, the audio library `mc-audio` uses:

- Its AAudio host asks the Java `AudioManager` for devices. For that it reads the JavaVM and the application `Context` from `ndk_context::android_context()`.
- `ndk-context` holds two raw pointers that something must set. Native-activity apps get them from `android-activity`. A Flutter app has no such glue, so nothing sets them, the call panics, and the audio control thread dies before it reports ready.
- The only API that sets them is `ndk_context::initialize_android_context`, an `unsafe fn` that takes raw pointers. A JNI entry point has to call it, and a JNI entry point is an `extern "system"` function with raw arguments.

ADR-022 allows `unsafe` only in the generated bridge module and ADR-027 adds one Windows call. Hand-written code for this need is outside both, so FF-34 fails, and two new dependency edges also fail FF-01. Evidence: `cargo xtask fitness all` on the spike branch reported exactly these two failures; with the code in place, the same device played the 150-bar test score for 600 s with 0 underruns (spike README, section 7).

## Decision

1. `mc-ffi` gets a second `#[allow(unsafe_code)]`, directly on `#[cfg(target_os = "android")] mod android_context;` in `crates/mc-ffi/src/lib.rs`. The lint table of `mc-ffi` stays as ADR-022 sets it (workspace table with `unsafe_code = "deny"`).
2. `crates/mc-ffi/src/android_context.rs` holds one function, `Java_com_guitarinspire_mc_1ffi_AndroidContext_init`, and nothing else. It contains exactly three `unsafe` tokens outside comments: the `#[unsafe(no_mangle)]` attribute, the `unsafe extern "system" fn` signature, and one `unsafe` block. The block has a `// SAFETY:` comment directly above it.
3. The function does three things, in this order:
   - read the `JavaVM` from the `JNIEnv` (`GetJavaVM`);
   - make a global reference to the `Context` it was given (`NewGlobalRef`), so the reference outlives the call;
   - pass both pointers to `ndk_context::initialize_android_context`.
4. Safety argument:
   - `env` and `context` are valid for the duration of the call, because the JVM passes them to a native method of a Java class;
   - the global reference is never released, which is what `ndk-context` requires (the context must outlive every user); the process holds one small reference;
   - the function is called once, from `MainActivity.onCreate`, before Dart starts the engine. A second call would replace the pointers with equally valid ones; the spike does not guard against it;
   - the function returns nothing and cannot fail in a way the caller could handle. A null result from `GetJavaVM` would make cpal fail with a typed error later, and the engine would report that it cannot open an output device.
5. The Java side is one class, `com.guitarinspire.mc_ffi.AndroidContext` (in `packages/mc_ffi/android`): a static initializer that loads `libmc_ffi.so` and one `native` method. It contains no logic.
6. `jni =0.22.4` and `ndk-context =0.1.1` become dependencies of `mc-ffi` under `[target.'cfg(target_os = "android")'.dependencies]` and are added to the `mc-ffi` entry of `architecture/allowed-deps.toml`. Both are MIT or Apache-2.0 (ADR-015 allow-list). Both are already in `Cargo.lock` through cpal, so the lock file gains two edges and no new crate. Only `jni::sys` types are used.
7. FF-34 changes from two reviewed places to three:
   - the exception for `mc-ffi` lists two module declarations, `mod frb_generated;` and `mod android_context;`, each allowed once;
   - a file rule replaces the MMCSS-only rule: `mmcss.rs` has exactly one `unsafe` token and `android_context.rs` exactly three, each with a `// SAFETY:` comment directly above the last line that holds one;
   - nothing else is relaxed. Any other `allow(unsafe_code)`, any other crate-local lint table and any other exception still fail. The fitness function's own tests gain cases for the new module, including that it is not valid in `mc-audio` or any other crate.
8. Nothing else about Android is decided here. The microphone permission, the low-latency stream and the compact layout are Phase 7 work with their own criteria.

## Alternatives

- **No `unsafe`: leave the pointers unset.** Rejected: playback and the tuner fail on Android, which is the point of Phase 7.
- **Use the Dart `jni` package already in `pubspec.lock`.** It can reach the Context from Dart, but the Rust side still needs the VM and Context pointers, so it needs the same `unsafe` call. It would also add a Dart-to-Rust handoff with no benefit.
- **Fork or patch cpal to take the context as a parameter.** Rejected: a fork to maintain for 15 lines. It stays an option if cpal changes its API.
- **Use `android-activity` or `ndk-glue`.** Rejected: they replace the Flutter activity with a native activity.
- **A new crate for the function.** Rejected: the JNI symbol must be exported by the `cdylib`, and symbols from a dependency crate are not reliably exported from it. `mc-ffi` is the `cdylib` and the composition root, so the function belongs there. A crate for one function adds a crate for nothing (steering rule 6).
- **Put it in `mc-audio`.** Rejected for the same export reason, and because `mc-audio` takes the context as a given and should not know how Flutter embeds it.

## Trade-offs

The repository gets a third hand-written `unsafe` place and the rule "exactly three tokens" must be kept by FF-34. In return the Android port needs no fork and no change to cpal. The code compiles only for Android, so desktop builds, tests and the other fitness functions are unaffected.

## Consequences

- Files changed with the trailer `Architecture-Change: ADR-042`: `xtask/src/fitness/unsafe_scope.rs`, `architecture/allowed-deps.toml`, `docs/architecture/dependency-rules.md`, `docs/architecture/fitness-functions.md`, `.kiro/steering/architecture-guardrails.md`, and this ADR with the index.
- `docs/architecture/security-and-privacy.md` names the third place.
- Phase 7 adds a CI job that builds `mc-ffi` for `aarch64-linux-android`, so a break in this code is seen before a device run. Until then the weekly portability jobs do not cover it.
- ADR-022 and ADR-027 each gain a line pointing here. Their decisions are unchanged.

## Related fitness functions

FF-34 (unsafe scope, extended), FF-01 (dependency edges, one new line in `allowed-deps.toml`), FF-12 (the generated bindings are untouched), FF-19 (the trailer).

## Reconsideration conditions

cpal takes the context as an argument or finds it without `ndk-context`; the `jni` crate offers a safe way to publish the VM and Context to `ndk-context`; flutter_rust_bridge provides the Android context itself; or the Android port moves to a different audio library.
