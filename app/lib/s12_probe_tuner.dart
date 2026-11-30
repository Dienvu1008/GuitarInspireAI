// ignore_for_file: avoid_print
// S12 spike probe for the microphone and the tuner (Android, A6 and A7). Not part of the
// app: a separate entry point with large buttons, so the permission flow can be tried by
// hand on the phone. Readings are also printed to the log (tag "S12T").
//
//   flutter build apk --release -t lib/s12_probe_tuner.dart
import 'dart:async';
import 'dart:math' as math;

import 'package:core_bridge/core_bridge.dart';
import 'package:flutter/material.dart';
import 'package:flutter/services.dart';

const _channel = MethodChannel('guitarinspire/permissions');

void _log(String m) => print('S12T $m');

void main() {
  WidgetsFlutterBinding.ensureInitialized();
  runApp(const MaterialApp(home: _Probe()));
}

class _Probe extends StatefulWidget {
  const _Probe();

  @override
  State<_Probe> createState() => _ProbeState();
}

class _ProbeState extends State<_Probe> with WidgetsBindingObserver {
  String _permission = '?';
  String _message = '';
  String _reading = '-';
  TunerService? _tuner;
  Timer? _poll;
  DocumentService? _doc;
  int _track = 0;
  bool _ready = false;
  int _lastUpdates = -1;
  final _clock = Stopwatch()..start();

  @override
  void initState() {
    super.initState();
    WidgetsBinding.instance.addObserver(this);
    unawaited(_init());
  }

  @override
  void dispose() {
    WidgetsBinding.instance.removeObserver(this);
    _stop();
    super.dispose();
  }

  // The state is logged on every lifecycle change (A8).
  @override
  void didChangeAppLifecycleState(AppLifecycleState state) {
    _log('lifecycle $state tunerRunning=${_tuner != null}');
    if (state == AppLifecycleState.resumed) unawaited(_refresh());
  }

  Future<void> _init() async {
    await CoreBridge.init();
    _doc = CoreBridge.documents.create(bars: 2);
    _track = _doc!.summary().tracks.first.id;
    _ready = true;
    await _refresh();
  }

  Future<void> _refresh() async {
    final s = await _channel.invokeMethod<String>('microphoneStatus');
    _log('permission status $s');
    if (mounted) setState(() => _permission = s ?? '?');
  }

  Future<void> _request() async {
    final s = await _channel.invokeMethod<String>('requestMicrophone');
    _log('permission after request $s');
    if (mounted) setState(() => _permission = s ?? '?');
  }

  Future<void> _start() async {
    if (_tuner != null || !_ready) return;
    try {
      final t = await CoreBridge.tunerFor(_doc!).start();
      _tuner = t;
      _lastUpdates = -1;
      _log('tuner started');
      setState(() => _message = 'tuner running');
      _poll = Timer.periodic(const Duration(milliseconds: 33), (_) => _tick());
    } on ApiError catch (e) {
      _log('tuner start FAILED rule=${e.rule} message=${e.message}');
      setState(() => _message = 'start failed: ${e.rule}: ${e.message}');
    }
  }

  void _tick() {
    final t = _tuner;
    if (t == null) return;
    if (t.failed) {
      _log('tuner reports the input was lost');
      _stop();
      setState(() => _message = 'input lost (device removed or route changed)');
      return;
    }
    final r = t.reading(_track);
    final updates = r.updates.toInt();
    if (r.hasPitch && updates != _lastUpdates) {
      _log('t=${_clock.elapsedMilliseconds} hz=${r.hz.toStringAsFixed(3)} '
          'target=${r.targetHz.toStringAsFixed(3)} cents=${r.cents.toStringAsFixed(2)} '
          'string=${r.string} clarity=${r.clarity.toStringAsFixed(2)} updates=$updates');
    }
    _lastUpdates = updates;
    setState(() {
      _reading = r.hasPitch
          ? '${r.hz.toStringAsFixed(2)} Hz\nstring ${r.string}, ${r.cents.toStringAsFixed(1)} cents\nclarity ${r.clarity.toStringAsFixed(2)}'
          : 'no pitch (updates $updates)';
    });
  }

  /// A7 self-test: the phone plays pure tones from its speaker and the tuner listens
  /// through its own microphone. Error is measured against the frequency that was played,
  /// not against a string, so the tuning of the document does not matter.
  Future<void> _selfTest() async {
    if (_tuner == null) await _start();
    final t = _tuner;
    if (t == null) return;
    setState(() => _message = 'self-test running');
    for (final f in [82.41, 110.0, 146.83, 196.0, 246.94, 329.63]) {
      final readings = <({int ms, double hz, double clarity})>[];
      final wallAtCall = DateTime.now().millisecondsSinceEpoch;
      final clock = Stopwatch()..start();
      final started = _channel.invokeMethod<int>('playTone', {'hz': f, 'ms': 2500});
      var last = -1;
      while (clock.elapsedMilliseconds < 2600) {
        await Future<void>.delayed(const Duration(milliseconds: 10));
        final r = t.reading(_track);
        final u = r.updates.toInt();
        if (r.hasPitch && u != last) {
          readings.add((ms: clock.elapsedMilliseconds, hz: r.hz, clarity: r.clarity));
        }
        last = u;
      }
      final startedAt = (await started) ?? wallAtCall;
      double cents(double hz) => 1200 * math.log(hz / f) / math.ln2;
      // Steady state: the last 1.2 s of the 2.5 s tone.
      final steady = [
        for (final r in readings)
          if (r.ms > 1300 && r.ms < 2500) cents(r.hz),
      ]..sort();
      final first = readings.where((r) => cents(r.hz).abs() <= 20).firstOrNull;
      final median = steady.isEmpty ? double.nan : steady[steady.length ~/ 2];
      final worst = steady.isEmpty ? double.nan : steady.map((c) => c.abs()).reduce(math.max);
      _log('selftest f=$f readings=${readings.length} steadyN=${steady.length} '
          'medianCents=${median.toStringAsFixed(2)} maxAbsCents=${worst.toStringAsFixed(2)} '
          'firstWithin20CentsMs=${first?.ms} firstWithin20CentsFromToneStartMs=${first == null ? null : wallAtCall + first.ms - startedAt}');
      await Future<void>.delayed(const Duration(milliseconds: 500));
    }
    _log('selftest DONE');
    if (mounted) setState(() => _message = 'self-test done (see the log)');
  }

  void _stop() {
    _poll?.cancel();
    _poll = null;
    _tuner?.close();
    _tuner = null;
    _log('tuner stopped');
  }

  @override
  Widget build(BuildContext context) {
    Widget button(String label, VoidCallback onPressed) => Padding(
          padding: const EdgeInsets.symmetric(vertical: 6),
          child: SizedBox(
            height: 64,
            child: FilledButton(onPressed: onPressed, child: Text(label)),
          ),
        );
    return Scaffold(
      appBar: AppBar(title: const Text('S12 tuner probe')),
      body: Padding(
        padding: const EdgeInsets.all(16),
        child: ListView(
          children: [
            Text('Microphone permission: $_permission',
                style: Theme.of(context).textTheme.titleLarge),
            const SizedBox(height: 8),
            Text(_message),
            const SizedBox(height: 16),
            Text(_reading, style: Theme.of(context).textTheme.headlineMedium),
            const SizedBox(height: 16),
            button('1. Check status', () => unawaited(_refresh())),
            button('2. Request microphone', () => unawaited(_request())),
            button('3. Open app settings', () async {
              await _channel.invokeMethod<void>('openAppSettings');
            }),
            button('4. Start tuner', () => unawaited(_start())),
            button('6. Self-test (speaker to microphone)', () => unawaited(_selfTest())),
            button('5. Stop tuner', () {
              _stop();
              setState(() {
                _message = 'tuner stopped';
                _reading = '-';
              });
            }),
          ],
        ),
      ),
    );
  }
}
