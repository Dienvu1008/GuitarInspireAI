# Local patches to cpal 0.18.2

This folder is cpal 0.18.2 (Apache-2.0) from crates.io, copied unchanged except for the patch below. The workspace uses it through `[patch.crates-io]` in the root `Cargo.toml`. The decision and the evidence are in [ADR-045](../../docs/architecture/decisions/ADR-045-android-low-latency-vendored-cpal.md).

## Patch 1: low-latency AAudio mode for output streams

File: `src/host/aaudio/mod.rs`.

- `configure_for_device` takes a new argument `low_latency: bool`. When it is true the builder asks for `AudioPerformanceMode::LowLatency`.
- `build_output_stream` passes `true`. `build_input_stream` passes `false`.
- Upstream sets the mode only when the `realtime` feature is on. That feature also pulls the MPL-2.0 crate `audio_thread_priority`, which ADR-015 and `deny.toml` do not allow.
- Input streams keep the system default. With the low-latency (MMAP) mode the microphone data was unprocessed and the tuner read no pitch on the Galaxy Note 10+.

## When cpal is upgraded

1. Download the new version, copy it over this folder, and apply patch 1 again (the change is about 15 lines).
2. Check that `cargo deny check`, `cargo xtask fitness all` and the Android CI job pass.
3. Run the S12 probes (`app/tool/android_probes`) on a phone: the output latency must still be about 25 ms.
4. Update the version in this file and in ADR-045.

## Removing this folder

When cpal offers a way to request the performance mode without `realtime` (a stream configuration option), delete this folder and the `[patch.crates-io]` entry. An upstream request is the intended end of this patch.
