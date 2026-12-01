import 'package:core_bridge/core_bridge.dart';
import 'package:core_bridge/testing.dart';
import 'package:editor_feature/editor_feature.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart' show PlatformException;
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guitar_inspire/src/android_audio.dart';
import 'package:guitar_inspire/src/playback_wiring.dart';
import 'package:guitar_inspire/src/shell.dart';
import 'package:playback_feature/playback_feature.dart';

/// A stand-in for the Kotlin side: it records what Dart reports and can raise the two
/// events Android sends back.
final class _FakeHost implements AudioSessionHost {
  _FakeHost({this.grantFocus = true, this.failStart = false});

  final bool grantFocus;

  /// The channel throws, as it does when Android refuses a foreground service start.
  final bool failStart;
  int started = 0;
  int stopped = 0;
  VoidCallback? _focusLost;
  VoidCallback? _stopRequested;

  @override
  Future<bool> playbackStarted() async {
    started++;
    if (failStart) {
      throw PlatformException(code: 'error', message: 'not allowed');
    }
    return grantFocus;
  }

  @override
  Future<void> playbackStopped() async => stopped++;

  @override
  void listen({
    required VoidCallback onFocusLost,
    required VoidCallback onStopRequested,
  }) {
    _focusLost = onFocusLost;
    _stopRequested = onStopRequested;
  }

  void loseFocus() => _focusLost!();
  void pressStopInNotification() => _stopRequested!();
}

final class _FakePermission implements MicrophonePermission {
  _FakePermission(this._status, {MicrophoneStatus? afterRequest})
    : _afterRequest = afterRequest ?? _status;

  MicrophoneStatus _status;
  final MicrophoneStatus _afterRequest;
  int requests = 0;
  int settingsOpened = 0;

  @override
  Future<MicrophoneStatus> status() async => _status;

  @override
  Future<MicrophoneStatus> request() async {
    requests++;
    _status = _afterRequest;
    return _status;
  }

  @override
  Future<void> openSettings() async => settingsOpened++;
}

Future<ProviderContainer> _pump(WidgetTester tester, _FakeHost host) async {
  tester.view.physicalSize = const Size(1400, 900);
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    ProviderScope(
      overrides: [
        documentFactoryProvider.overrideWithValue(FakeDocumentFactory()),
        ...playbackOverrides(FakePlaybackFactory(), FakeMidiService()),
        audioSessionHostProvider.overrideWithValue(host),
        audioSessionStopDelayProvider.overrideWithValue(_stopDelay),
      ],
      child: const AudioSessionBinding(child: GuitarInspireApp()),
    ),
  );
  return ProviderScope.containerOf(tester.element(find.byType(Shell)));
}

/// The stop delay the tests use, short so that a real stop shows within a test.
const _stopDelay = Duration(milliseconds: 300);

/// Lets the service end after a real stop (the delay has passed).
Future<void> _afterStopDelay(WidgetTester tester) async {
  await tester.pump(_stopDelay + const Duration(milliseconds: 100));
}

Future<void> _settle(WidgetTester tester) async {
  await tester.pump();
  await tester.pump(const Duration(milliseconds: 40));
}

void main() {
  group('the audio session follows the transport (P1, P2)', () {
    testWidgets('playing starts the service and stopping ends it', (
      tester,
    ) async {
      final host = _FakeHost();
      final c = await _pump(tester, host);
      await c.read(transportProvider.notifier).play();
      await _settle(tester);
      expect(host.started, 1);
      expect(host.stopped, 0);
      await c.read(transportProvider.notifier).stop();
      await _settle(tester);
      expect(host.stopped, 0, reason: 'the service ends only after the delay');
      await _afterStopDelay(tester);
      expect(host.started, 1);
      expect(host.stopped, 1);
    });

    testWidgets('losing audio focus stops playback and it stays stopped (C5)', (
      tester,
    ) async {
      final host = _FakeHost();
      final c = await _pump(tester, host);
      await c.read(transportProvider.notifier).play();
      await _settle(tester);
      expect(c.read(transportProvider).playing, isTrue);

      host.loseFocus();
      await _settle(tester);
      expect(c.read(transportProvider).playing, isFalse);
      await _afterStopDelay(tester);
      expect(host.stopped, 1);

      // Nothing restarts it by itself, however long it stays quiet.
      await tester.pump(const Duration(seconds: 2));
      expect(c.read(transportProvider).playing, isFalse);
      expect(host.started, 1);
    });

    testWidgets('the notification Stop button stops the engine', (
      tester,
    ) async {
      final host = _FakeHost();
      final c = await _pump(tester, host);
      await c.read(transportProvider.notifier).play();
      await _settle(tester);
      host.pressStopInNotification();
      await _settle(tester);
      expect(c.read(transportProvider).playing, isFalse);
      await _afterStopDelay(tester);
      expect(host.stopped, 1);
    });

    testWidgets(
      'refused focus does not leave the engine playing (a call is active)',
      (tester) async {
        final host = _FakeHost(grantFocus: false);
        final c = await _pump(tester, host);
        await c.read(transportProvider.notifier).play();
        await _settle(tester);
        await tester.pump(const Duration(milliseconds: 40));
        expect(host.started, 1);
        expect(c.read(transportProvider).playing, isFalse);
      },
    );

    testWidgets(
      'a failing start (service refused in the background) stops playback and throws nothing',
      (tester) async {
        final host = _FakeHost(failStart: true);
        final c = await _pump(tester, host);
        await c.read(transportProvider.notifier).play();
        await _settle(tester);
        await tester.pump(const Duration(milliseconds: 40));
        expect(host.started, 1);
        expect(c.read(transportProvider).playing, isFalse);
        expect(tester.takeException(), isNull);
      },
    );

    testWidgets(
      'a blink of "not playing" during a device change keeps the service (P3)',
      (tester) async {
        final host = _FakeHost();
        final c = await _pump(tester, host);
        final transport = c.read(transportProvider.notifier);
        await transport.play();
        await _settle(tester);
        expect(host.started, 1);

        // The engine rebuilding its stream reports stopped, then playing again, in under
        // the delay. The service and the focus must stay, and nothing may be asked twice.
        await transport.stop();
        await tester.pump(const Duration(milliseconds: 60));
        await transport.play();
        await _settle(tester);
        await _afterStopDelay(tester);
        expect(host.started, 1);
        expect(host.stopped, 0);
        expect(c.read(transportProvider).playing, isTrue);

        await transport.stop();
        await _settle(tester);
        await _afterStopDelay(tester);
        expect(host.stopped, 1);
      },
    );
    testWidgets('playing again after a focus loss asks for focus again', (
      tester,
    ) async {
      final host = _FakeHost();
      final c = await _pump(tester, host);
      final transport = c.read(transportProvider.notifier);
      await transport.play();
      await _settle(tester);
      host.loseFocus();
      await _settle(tester);
      await transport.play();
      await _settle(tester);
      expect(host.started, 2);
      expect(c.read(transportProvider).playing, isTrue);
      await transport.stop();
      await _settle(tester);
    });
  });

  group('the microphone is requested before the tuner opens (P4)', () {
    Future<Object?> start(_FakePermission permission) async {
      final factory = PermissionCheckedTunerFactory(
        FakeTunerFactory(service: FakeTunerService()),
        permission,
      );
      try {
        await factory.start();
        return null;
      } on ApiError catch (e) {
        return e;
      }
    }

    test('granted: no request, the tuner starts', () async {
      final permission = _FakePermission(MicrophoneStatus.granted);
      expect(await start(permission), isNull);
      expect(permission.requests, 0);
    });

    test(
      'not asked yet: the system dialog is shown, then the tuner starts',
      () async {
        final permission = _FakePermission(
          MicrophoneStatus.notAsked,
          afterRequest: MicrophoneStatus.granted,
        );
        expect(await start(permission), isNull);
        expect(permission.requests, 1);
      },
    );

    test(
      'denied once: asked again, and a second refusal is the blocked error',
      () async {
        final permission = _FakePermission(
          MicrophoneStatus.denied,
          afterRequest: MicrophoneStatus.permanentlyDenied,
        );
        final error = await start(permission) as ApiError?;
        expect(error?.rule, 'tuner-permission');
        expect(permission.requests, 1);
      },
    );

    test('permanently denied: no dialog, the blocked error', () async {
      final permission = _FakePermission(MicrophoneStatus.permanentlyDenied);
      final error = await start(permission) as ApiError?;
      expect(error?.rule, 'tuner-permission');
      expect(permission.requests, 0);
    });
  });
}
