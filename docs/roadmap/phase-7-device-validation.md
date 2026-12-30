# Phase 7 device validation procedures

Purpose: the exact runs that close the Hardware Validation Backlog in [AUTONOMOUS_EXECUTION_STATUS.md](AUTONOMOUS_EXECUTION_STATUS.md). Each run names its command, what to look at, the threshold from [ADR-044](../architecture/decisions/ADR-044-phase-7-android-scope-and-criteria.md) or the ADR that owns it, and the evidence to keep. Nothing here is done yet. A row is closed only by its evidence.

Reference device: Samsung Galaxy Note 10+ (SM-N975F, Android 12, arm64). Prefer USB over wireless adb for runs longer than a minute.

## 0. Setup (once per session)

1. `adb devices` shows the phone as `device`. Unlock the screen.
2. From `app/`: `flutter build apk --release --target-platform android-arm64`, then `adb install -r build/app/outputs/flutter-apk/app-release.apk`.
3. Note the build: `git rev-parse --short HEAD`.

Evidence format, one file per run: `docs/roadmap/device-runs/<date>-<item>.md`. Each file holds:
- the commit;
- the device and its Android version;
- the steps as run;
- the numbers;
- paths to logs or screenshots;
- pass or fail against the threshold.

## U4: touch editing on the device

- Command (from `app/`): `flutter test integration_test/compact_test.dart -d <device id>`. The same test runs on Windows in a phone-sized window. That desktop run is not U4 evidence.
- Then by hand:
  1. Open the app.
  2. On the Score screen, enter five notes with the pad.
  3. Undo two, redo one.
  4. Save As through the system dialog.
  5. Close the app from recents, reopen it, and open the file.
- Threshold: the test passes; the file reopens with the same four notes; no crash.
- Evidence: the test output, and a screen recording of the manual steps.

## U5: frame times

- Command: the same test file. Its third test prints `U5 scroll frame summary (android): {...}`. Use a profile build: `flutter drive --profile` with an `integration_test` driver, or `flutter test` in profile mode where it is supported.
- Read: `90th_percentile_frame_build_time_millis`, `99th_percentile_frame_build_time_millis`, and the matching raster times.
- Threshold (ADR-044 U5 as decided by the user): scroll p99 ≤ 33 ms. The 66 ms single-frame limit is the agent's reading and needs the user's confirmation.
- Evidence: the printed map, the commit, and whether the run was debug or profile. Only profile counts.

## Landscape (U6)

- Rotate the phone on each of the Tuner, Chords and Score screens. Check for clipped controls and for the rail.
- Threshold: no clipped control; the pad is reachable.
- Evidence: three screenshots (`adb exec-out screencap -p > file.png`).

## SAF (ADR-046)

1. Open a `.giproj` from Downloads through the app's Open, edit it, Save. Check the file's modification time in the Files app.
2. Save As to a new name in Documents. Check that the file exists and reopens.
3. Open a file from a read-only provider (for example a shared Drive file without edit rights), edit it, Save. Expect the message "Saved here, but not to your file".
4. Restart the app and reopen the file from step 2 through Open.
5. Rotate the phone while a picker is open, then choose a file.

- Threshold: steps 1, 2 and 4 write and read the user's file; step 3 shows the message; step 5 does not crash.
- Evidence: a log (`adb logcat -s flutter`) and screenshots.

## Tuner (ADR-044 P7, ADR-047)

1. In a quiet room: tuner on, 30 s without playing. Expect no reading.
2. Each open string, three plucks. Expect the right string, and no octave error.
3. Hold one note for 5 s. Expect the reading to stay.
4. With traffic or a running engine audible, 60 s without playing. Expect no reading, or at most a few isolated ones.
5. With the same noise, pluck each string.

- Optional numbers: `app/tool/android_probes/s12_probe_tuner.dart` logs every reading.
- Evidence: the probe log, with timestamps of the plucks.

## Audio and background (ADR-044 P1 to P4, L1 to L4)

- Run the probe `app/tool/android_probes/p1_app_playback.dart`: 10 minutes of playback, then 5 minutes in the background with the screen off.
- Threshold: 0 XRuns; output latency ≤ 30 ms (the slice 7-3 measurement was 24.7 to 26.6 ms); playback continues in the background.
- Evidence: the `P1 stats` lines.

## Lifecycle

1. Play, lock the screen for 2 minutes, unlock. Playback state matches the notification.
2. With unsaved edits, close the app from recents and reopen it. The recovery prompt offers the edits.
3. Receive a phone call during playback (P2, untested so far). Playback pauses and does not resume by itself (ADR-044 C5).

- Evidence: a log and a note per step.
