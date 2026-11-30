import 'dart:async';
import 'dart:io' show Platform;

import 'package:core_bridge/core_bridge.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_riverpod/misc.dart' show Override;
import 'package:playback_feature/playback_feature.dart';

/// Android audio session and microphone permission (ADR-044 slice 7-2).
///
/// The platform side is Kotlin (`PlaybackService`, `AudioBridge`, `MainActivity`). This file
/// holds the Dart half behind two small ports so the rules can be tested with fakes:
///
/// - [AudioSessionHost]: Dart reports "playing" and "stopped"; Android keeps the process in
///   the foreground (criterion P1), holds audio focus (P2), and reports focus loss and the
///   notification's Stop button back.
/// - [MicrophonePermission]: the four states of the runtime permission, the request, and the
///   link to the system settings (P4).

/// The state of the microphone permission as the system reports it.
enum MicrophoneStatus { granted, notAsked, denied, permanentlyDenied }

abstract interface class MicrophonePermission {
  Future<MicrophoneStatus> status();

  /// Shows the system dialog when the system still allows it, then returns the new state.
  Future<MicrophoneStatus> request();

  /// Opens the settings page of this app.
  Future<void> openSettings();
}

/// The permission through the Kotlin channel of `MainActivity`.
final class ChannelMicrophonePermission implements MicrophonePermission {
  const ChannelMicrophonePermission([
    this._channel = const MethodChannel('guitarinspire/permissions'),
  ]);

  final MethodChannel _channel;

  @override
  Future<MicrophoneStatus> status() async =>
      _parse(await _channel.invokeMethod<String>('microphoneStatus'));

  @override
  Future<MicrophoneStatus> request() async =>
      _parse(await _channel.invokeMethod<String>('requestMicrophone'));

  @override
  Future<void> openSettings() => _channel.invokeMethod<void>('openAppSettings');

  static MicrophoneStatus _parse(String? s) => switch (s) {
    'granted' => MicrophoneStatus.granted,
    'notAsked' => MicrophoneStatus.notAsked,
    'denied' => MicrophoneStatus.denied,
    _ => MicrophoneStatus.permanentlyDenied,
  };
}

/// Checks and asks for the microphone before the real tuner starts. Without the permission
/// cpal only reports a generic stream error, so the check is here, in Dart, and a refusal
/// becomes the `tuner-permission` error the tuner panel already knows (P4).
final class PermissionCheckedTunerFactory implements TunerFactory {
  const PermissionCheckedTunerFactory(this._inner, this._permission);

  final TunerFactory _inner;
  final MicrophonePermission _permission;

  @override
  Future<TunerService> start() async {
    var status = await _permission.status();
    // "Denied" can still show the system dialog once more. "Permanently denied" cannot: the
    // request would return at once, so only the settings page helps.
    if (status == MicrophoneStatus.notAsked ||
        status == MicrophoneStatus.denied) {
      status = await _permission.request();
    }
    if (status != MicrophoneStatus.granted) {
      throw ApiError(
        rule: 'tuner-permission',
        message: 'microphone permission is $status',
      );
    }
    return _inner.start();
  }
}

/// The Android side of "the score is playing".
abstract interface class AudioSessionHost {
  /// Starts the foreground service and asks for audio focus. `false` means focus was
  /// refused (a call is active, for example) and nothing was started.
  Future<bool> playbackStarted();

  /// Ends the foreground service and gives the audio focus back.
  Future<void> playbackStopped();

  /// Registers the two events from Android. [onFocusLost] fires when another app takes the
  /// audio (C5: playback pauses and stays paused). [onStopRequested] fires when the user
  /// presses Stop in the notification.
  void listen({
    required VoidCallback onFocusLost,
    required VoidCallback onStopRequested,
  });
}

final class ChannelAudioSessionHost implements AudioSessionHost {
  ChannelAudioSessionHost([MethodChannel? channel])
    : _channel = channel ?? const MethodChannel('guitarinspire/audio');

  final MethodChannel _channel;

  @override
  Future<bool> playbackStarted() async =>
      (await _channel.invokeMethod<bool>('playbackStarted')) ?? false;

  @override
  Future<void> playbackStopped() =>
      _channel.invokeMethod<void>('playbackStopped');

  @override
  void listen({
    required VoidCallback onFocusLost,
    required VoidCallback onStopRequested,
  }) {
    _channel.setMethodCallHandler((call) async {
      switch (call.method) {
        case 'focusLost':
          onFocusLost();
        case 'stopRequested':
          onStopRequested();
      }
    });
  }
}

/// The host on Android; `null` on every other platform, where nothing is bound.
final audioSessionHostProvider = Provider<AudioSessionHost?>((ref) => null);

/// Binds the transport to the host: playing starts the service and focus, stopping ends
/// them, and a focus loss or the notification's Stop stops the engine. Watching this
/// provider (see [AudioSessionBinding]) is what turns the binding on.
final audioSessionBindingProvider = Provider<void>((ref) {
  final host = ref.watch(audioSessionHostProvider);
  if (host == null) return;
  final transport = ref.read(transportProvider.notifier);
  host.listen(
    onFocusLost: () => unawaited(transport.stop()),
    onStopRequested: () => unawaited(transport.stop()),
  );
  ref.listen<bool>(transportProvider.select((s) => s.playing), (
    previous,
    playing,
  ) async {
    if (playing == (previous ?? false)) return;
    if (playing) {
      // Refused focus (a call is active) or a refused foreground service (the app is in
      // the background): do not play, because Android would freeze the process and the
      // sound would stop by itself. The engine was already started by the command, so stop
      // it. A failing channel counts as a refusal.
      var granted = false;
      try {
        granted = await host.playbackStarted();
      } on PlatformException {
        granted = false;
      }
      if (!granted) await transport.stop();
    } else {
      try {
        await host.playbackStopped();
      } on PlatformException {
        // Nothing to undo: the service was not running.
      }
    }
  });
});

/// Turns [audioSessionBindingProvider] on for as long as it is in the tree.
class AudioSessionBinding extends ConsumerWidget {
  const AudioSessionBinding({required this.child, super.key});

  final Widget child;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    ref.watch(audioSessionBindingProvider);
    return child;
  }
}

/// The confidence a phone microphone reading needs (P7). Room noise on the Note 10+ read as
/// pitch at clarity 0.61 to 0.70 in spike S12 while real guitar notes were at 0.75 and
/// above, so the floor is 0.75 until the quiet-room run of slice 7-2 fixes it.
const double androidTunerClarityFloor = 0.75;

/// The playback overrides that only Android needs. Empty on other platforms, and when the
/// engine did not start (no output device), because there is then nothing to keep alive.
List<Override> androidAudioOverrides({
  required bool playbackAvailable,
  AudioSessionHost? host,
}) {
  if (!Platform.isAndroid || !playbackAvailable) return const [];
  return [
    audioSessionHostProvider.overrideWithValue(
      host ?? ChannelAudioSessionHost(),
    ),
  ];
}
