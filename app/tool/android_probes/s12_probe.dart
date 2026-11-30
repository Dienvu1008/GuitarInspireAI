// ignore_for_file: avoid_print
// S12 spike probe (Android, A4 and A5). Not part of the app: a separate entry point that
// starts the audio engine, plays a score and prints numbers to the log (tag "S12").
//
//   flutter build apk --release -t tool/android_probes/s12_probe.dart --dart-define=S12_SECONDS=60
//
// The score is read from the app's external files directory (pushed with adb), so the
// probe needs no storage permission.
import 'dart:async';
import 'dart:io';

import 'package:core_bridge/core_bridge.dart';
import 'package:flutter/material.dart';

import 'package:guitar_inspire/src/soundfont.dart';

class _Lifecycle with WidgetsBindingObserver {
  @override
  void didChangeAppLifecycleState(AppLifecycleState state) =>
      _log('lifecycle $state');
}

const _seconds = int.fromEnvironment('S12_SECONDS', defaultValue: 30);
const _score =
    '/sdcard/Android/data/com.guitarinspire.guitar_inspire/files/probe.giproj';

void _log(String m) => print('S12 $m');

Future<void> main() async {
  WidgetsFlutterBinding.ensureInitialized();
  WidgetsBinding.instance.addObserver(_Lifecycle());
  runApp(const MaterialApp(home: Scaffold(body: Center(child: Text('S12 probe')))));
  try {
    await _run();
  } on ApiError catch (e) {
    _log('FAILED ApiError rule=${e.rule} message=${e.message}');
  } catch (e, st) {
    _log('FAILED $e\n$st');
  }
}

Future<void> _run() async {
  final t = Stopwatch()..start();
  await CoreBridge.init();
  _log('core init ${t.elapsedMilliseconds} ms');

  final sf = await bundledSoundFontPath();
  _log('soundfont $sf');
  t.reset();
  final factory = await CoreBridge.startPlayback(soundfontPath: sf);
  _log('engine start ${t.elapsedMilliseconds} ms');

  final DocumentService doc = File(_score).existsSync()
      ? await CoreBridge.documents.open(_score)
      : CoreBridge.documents.create(bars: 8);
  _log('score ${File(_score).existsSync() ? _score : "EMPTY (no file)"}');
  final service = factory.forDocument(doc);

  // Playback start: from the call to the first position update.
  t
    ..reset()
    ..start();
  await service.play();
  final afterCall = t.elapsedMicroseconds;
  var moved = -1;
  while (t.elapsedMilliseconds < 3000) {
    final p = service.position();
    if (p.tick > 0) {
      moved = t.elapsedMicroseconds;
      break;
    }
    await Future<void>.delayed(const Duration(milliseconds: 1));
  }
  _log('play() returned after $afterCall us; tick first moved after $moved us; '
      'lastError=${service.lastError}');

  // Keep playing. Replay when the score ends. Log once per 10 s.
  final run = Stopwatch()..start();
  var loops = 1;
  var nextLog = 5;
  var lastTick = 0;
  while (run.elapsed.inSeconds < _seconds) {
    await Future<void>.delayed(const Duration(milliseconds: 200));
    final p = service.position();
    if (!p.playing) {
      loops++;
      await service.play();
    }
    if (run.elapsed.inSeconds >= nextLog) {
      nextLog += 5;
      // "advancing" says whether the audio callback still runs: the tick moves only
      // when it renders (A8: a route change must not leave the engine stuck).
      final advancing = p.tick != lastTick;
      lastTick = p.tick;
      _log('t=${run.elapsed.inSeconds}s tick=${p.tick} advancing=$advancing '
          'playing=${p.playing} state=${p.state} loops=$loops '
          'lastError=${service.lastError}');
    }
  }
  await service.stop();
  _log('DONE seconds=${run.elapsed.inSeconds} loops=$loops '
      'lastError=${service.lastError}');
}
