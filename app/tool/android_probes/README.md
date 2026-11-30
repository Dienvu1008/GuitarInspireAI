# Android probes (spike S12)

Two separate Flutter entry points kept from spike S12 so the Android measurements can be repeated. They are not part of the app: build them with `-t` and install them over the app.

| File | What it does | Log tag |
|---|---|---|
| `s12_probe.dart` | Starts the audio engine, plays the TYPICAL score from the app's external files folder, and logs the tick, `advancing`, `lastError` and the Flutter lifecycle every 5 s. | `S12` |
| `s12_probe_tuner.dart` | Large buttons for the microphone permission flow and the tuner; logs each reading. | `S12T` |

Build and run (release build, arm64, from `app/`):

```
flutter build apk --release --target-platform android-arm64 -t tool/android_probes/s12_probe.dart --dart-define=S12_SECONDS=600
adb install -r build/app/outputs/flutter-apk/app-release.apk
adb shell am start -n com.guitarinspire.guitar_inspire/.MainActivity
adb logcat -v epoch -s flutter:V
```

The score file for `s12_probe.dart` comes from `cargo run -p mc-cli -- fixture typical typical.giproj` and is pushed with
`adb push typical.giproj /sdcard/Android/data/com.guitarinspire.guitar_inspire/files/probe.giproj`.

Method and results: [spikes/s12-android/README.md](../../../spikes/s12-android/README.md). Slice 7-2 of Phase 7 (ADR-044) reuses the first probe for criterion P1 and removes these files when the real app covers them.
