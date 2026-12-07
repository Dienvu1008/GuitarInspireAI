// ignore_for_file: avoid_print
// ADR-044 slice 7-2, criteria P1 to P3 on a phone. It is the real app (the same providers
// and wiring as `lib/main.dart`, including the foreground service and audio focus) with
// one addition: after start it opens a score file and presses Play, then logs once per 5 s.
//
//   flutter build apk --release -t tool/android_probes/p1_app_playback.dart
//
// The score is read from the app's external files folder (pushed with adb):
//   adb push typical.giproj /sdcard/Android/data/com.guitarinspire.guitar_inspire/files/probe.giproj
import 'dart:async';
import 'dart:io';

import 'package:core_bridge/core_bridge.dart';
import 'package:editor_feature/editor_feature.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:guitar_inspire/src/android_audio.dart';
import 'package:guitar_inspire/src/playback_wiring.dart';
import 'package:guitar_inspire/src/soundfont.dart';
import 'package:guitar_inspire/src/startup.dart';
import 'package:guitar_inspire/src/tools_wiring.dart';
import 'package:playback_feature/playback_feature.dart';

const _score =
    '/sdcard/Android/data/com.guitarinspire.guitar_inspire/files/probe.giproj';

void _log(String m) => print('P1 $m');

/// Logs the two events Android sends (audio focus lost, Stop pressed in the notification).
final class _SpyHost implements AudioSessionHost {
  final _inner = ChannelAudioSessionHost();

  @override
  Future<bool> playbackStarted() => _inner.playbackStarted();

  @override
  Future<void> playbackStopped() => _inner.playbackStopped();

  @override
  void listen({
    required VoidCallback onFocusLost,
    required VoidCallback onStopRequested,
  }) {
    _inner.listen(
      onFocusLost: () {
        _log('event: audio focus lost');
        onFocusLost();
      },
      onStopRequested: () {
        _log('event: stop from the notification');
        onStopRequested();
      },
    );
  }
}

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  await CoreBridge.init();
  final playback = await CoreBridge.startPlayback(
    soundfontPath: await bundledSoundFontPath(),
  );
  runApp(
    ProviderScope(
      overrides: [
        documentFactoryProvider.overrideWithValue(CoreBridge.documents),
        ...playbackOverrides(playback, CoreBridge.midi),
        ...androidAudioOverrides(playbackAvailable: true, host: _SpyHost()),
        ...toolsOverrides(),
      ],
      child: const AudioSessionBinding(child: _Driver(child: StartupGate())),
    ),
  );
}

class _Driver extends ConsumerStatefulWidget {
  const _Driver({required this.child});

  final Widget child;

  @override
  ConsumerState<_Driver> createState() => _DriverState();
}

class _DriverState extends ConsumerState<_Driver> with WidgetsBindingObserver {
  final _clock = Stopwatch()..start();
  var _lastTick = -1;
  Timer? _log5;

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    unawaited(_start());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _log5?.cancel();
    super.dispose();
  }

  @override
  void didChangeAppLifecycleState(AppLifecycleState state) =>
      _log('lifecycle $state');

  Future<void> _start() async {
    await Future<void>.delayed(const Duration(seconds: 4));
    if (!File(_score).existsSync()) {
      _log('NO SCORE FILE at $_score');
      return;
    }
    final opened = await ref.read(editorProvider.notifier).openPath(_score);
    _log('open score: $opened');
    final t = ref.read(transportProvider.notifier);
    // 0.4x makes the 308 s score last about 770 s, so it does not end inside the 10 minute
    // window. (An end of score in the background stops the service by design; a restart from
    // the background is refused by Android 12 and later.)
    await t.setTempoFactor(40);
    final ok = await t.play();
    _log('play() accepted: $ok');
    _log5 = Timer.periodic(const Duration(seconds: 5), (_) {
      final s = ref.read(transportProvider);
      final advancing = s.tick != _lastTick;
      _lastTick = s.tick;
      final st = ref.read(playbackServiceProvider).engineStats();
      _log(
        'stats latency_us=${st.outputLatencyUs} callbacks=${st.callbacks} '
        'late=${st.lateCallbacks} max_gap_us=${st.maxIntervalUs} '
        'max_cb_us=${st.maxCallbackUs} errors=${st.deviceErrors} '
        'rebuilds=${st.deviceRebuilds} rate=${st.sampleRate}',
      );
      _log(
        't=${_clock.elapsed.inSeconds}s tick=${s.tick} advancing=$advancing '
        'playing=${s.playing} message=${s.message}',
      );
    });
  }

  @override
  Widget build(BuildContext context) => widget.child;
}
