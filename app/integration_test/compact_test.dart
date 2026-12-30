// ADR-044 U4 (and the U5 measurement) on the compact layout, against the real Rust core:
//   flutter test integration_test/compact_test.dart -d windows     (phone-sized window)
//   flutter test integration_test/compact_test.dart -d <android id> (the device run)
// On a desktop the view is resized to a phone; on a phone its real size is used. The
// frame-time numbers printed by the scroll test are evidence for U5 only when run on the
// phone (docs/roadmap/phase-7-device-validation.md).
import 'dart:io';

import 'package:app_platform/app_platform.dart';
import 'package:core_bridge/core_bridge.dart';
import 'package:editor_feature/editor_feature.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guitar_inspire/src/shell.dart';
import 'package:guitar_inspire/src/startup.dart';
import 'package:integration_test/integration_test.dart';
import 'package:tools_feature/tools_feature.dart';

final class _Dialogs implements FileDialogs {
  String? openPath;
  String? savePath;
  @override
  Future<String?> pickProjectToOpen() async => openPath;
  @override
  Future<String?> pickProjectToSave({required String suggestedName}) async =>
      savePath;
  @override
  Future<List<int>?> pickMidiToImport() async => null;
  @override
  Future<String?> saveMusicXml(
    List<int> bytes, {
    required String suggestedName,
  }) async => null;
  @override
  Future<String?> saveMidi(
    List<int> bytes, {
    required String suggestedName,
  }) async => null;
  @override
  Future<String?> savePdf(
    List<int> bytes, {
    required String suggestedName,
  }) async => null;
  @override
  Future<List<int>?> pickGuitarProToImport() async => null;
  @override
  Future<String?> pickGuitarProToSave({required String suggestedName}) async =>
      null;
  @override
  Future<void> writeFile(String path, List<int> bytes) =>
      File(path).writeAsBytes(bytes);
}

final class _Paths implements AppPaths {
  _Paths(this.dir);
  final String dir;
  @override
  Future<String> recoveryDirectory() async {
    await Directory(dir).create(recursive: true);
    return dir;
  }
}

Future<void> _until(WidgetTester tester, bool Function() done) async {
  for (var i = 0; i < 200 && !done(); i++) {
    await tester.pump(const Duration(milliseconds: 50));
  }
  expect(done(), isTrue);
}

/// Resizes a desktop window to [size] logical pixels; a phone keeps its own size.
void _phone(WidgetTester tester, Size size) {
  if (!Platform.isWindows && !Platform.isLinux && !Platform.isMacOS) return;
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
}

void main() {
  final binding = IntegrationTestWidgetsFlutterBinding.ensureInitialized();
  late Directory tmp;
  setUpAll(() async {
    await CoreBridge.init();
    tmp = await Directory.systemTemp.createTemp('gi_compact');
  });
  tearDownAll(() => tmp.delete(recursive: true));

  Future<ProviderContainer> start(WidgetTester tester, _Dialogs dialogs) async {
    await tester.pumpWidget(
      ProviderScope(
        overrides: [
          documentFactoryProvider.overrideWithValue(CoreBridge.documents),
          fileDialogsProvider.overrideWithValue(dialogs),
          appPathsProvider.overrideWithValue(_Paths('${tmp.path}/recovery')),
        ],
        child: const StartupGate(autosavePoll: Duration(hours: 1)),
      ),
    );
    await _until(tester, () => find.byType(Shell).evaluate().isNotEmpty);
    return ProviderScope.containerOf(tester.element(find.byType(Shell)));
  }

  Future<void> tap(WidgetTester tester, String key) async {
    await tester.tap(find.byKey(ValueKey(key)));
    // Past the multi-digit window, so each digit is its own note.
    await tester.pump(const Duration(milliseconds: coalesceWindowMs + 100));
  }

  testWidgets('U4: touch entry, undo and redo, screens, save and reopen', (
    tester,
  ) async {
    _phone(tester, const Size(412, 915));
    final dialogs = _Dialogs();
    final c = await start(tester, dialogs);
    EditorState s() => c.read(editorProvider);
    List<int> frets() => [
      for (final b in s().service.beats(s().activeTrack, 0, 0))
        for (final n in b.notes) n.fret,
    ];
    expect(find.byKey(const ValueKey('pad-fret-0')), findsOneWidget);

    // Five notes from the pad: a digit, then "next beat" onto the append slot.
    for (final f in [0, 2, 3, 5, 7]) {
      await tap(tester, 'pad-fret-$f');
      await tap(tester, 'pad-right');
    }
    await _until(tester, () => frets().length == 5);
    expect(frets(), [0, 2, 3, 5, 7]);

    await tap(tester, 'pad-undo');
    await tap(tester, 'pad-undo');
    await _until(tester, () => frets().length == 3);
    await tap(tester, 'pad-redo');
    await _until(tester, () => frets().length == 4);
    expect(frets(), [0, 2, 3, 5]);

    // The tuner screen and back: the score is untouched and the microphone was not
    // opened (the tuner starts only from its own button).
    await tester.tap(find.text('Tuner'));
    await tester.pumpAndSettle();
    expect(find.byType(TunerView), findsOneWidget);
    await tester.tap(find.text('Score'));
    await tester.pumpAndSettle();
    expect(frets(), [0, 2, 3, 5]);

    // Save As from the compact file menu, then reopen: the same notes.
    dialogs.savePath = '${tmp.path}/u4.giproj';
    await tester.tap(find.byKey(const ValueKey('compact-file-menu')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Save As...'));
    await _until(tester, () => !s().summary.dirty);
    expect(File(dialogs.savePath!).existsSync(), isTrue);
    dialogs.openPath = dialogs.savePath;
    await tester.tap(find.byKey(const ValueKey('compact-file-menu')));
    await tester.pumpAndSettle();
    await tester.tap(find.text('Open...'));
    await _until(tester, () => s().summary.location != null);
    await tester.pumpAndSettle();
    expect(frets(), [0, 2, 3, 5]);
    expect(tester.takeException(), isNull);
  });

  testWidgets('U6: landscape uses the rail and keeps the pad', (tester) async {
    _phone(tester, const Size(800, 360));
    await start(tester, _Dialogs());
    expect(find.byType(NavigationRail), findsOneWidget);
    expect(find.byKey(const ValueKey('pad-fret-0')), findsOneWidget);
    expect(tester.takeException(), isNull);
  });

  testWidgets('U5 measurement: frame times while scrolling the score', (
    tester,
  ) async {
    _phone(tester, const Size(412, 915));
    final dialogs = _Dialogs();
    final c = await start(tester, dialogs);
    // A longer score to scroll: 64 bars with a note in each.
    final editor = c.read(editorProvider.notifier);
    final track = c.read(editorProvider).activeTrack;
    await editor.execute(const CommandDto.insertMasterBars(at: 4, count: 60));
    for (var bar = 0; bar < 64; bar++) {
      await editor.execute(
        CommandDto.insertBeat(
          track: track,
          bar: bar,
          voice: 0,
          index: 0,
          duration: const DurationDto(base: 2, dots: 0),
        ),
      );
    }
    await tester.pumpAndSettle();
    final view = find.byType(TabView);
    await binding.watchPerformance(() async {
      for (var i = 0; i < 6; i++) {
        await tester.fling(view, const Offset(0, -600), 2000);
        await tester.pumpAndSettle();
      }
      for (var i = 0; i < 6; i++) {
        await tester.fling(view, const Offset(0, 600), 2000);
        await tester.pumpAndSettle();
      }
    }, reportKey: 'u5_scroll');
    final report = binding.reportData?['u5_scroll'] as Map<String, dynamic>?;
    // The summary numbers only (the per-frame lists are long).
    final summary = {
      for (final e in (report ?? const <String, dynamic>{}).entries)
        if (e.value is! List) e.key: e.value,
    };
    // ignore: avoid_print
    print('U5 scroll frame summary (${Platform.operatingSystem}): $summary');
    expect(report, isNotNull);
  });
}
