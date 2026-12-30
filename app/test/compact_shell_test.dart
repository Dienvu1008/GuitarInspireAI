import 'package:core_bridge/testing.dart';
import 'package:editor_feature/editor_feature.dart';
import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';
import 'package:flutter_test/flutter_test.dart';
import 'package:guitar_inspire/src/playback_wiring.dart';
import 'package:guitar_inspire/src/shell.dart';
import 'package:tools_feature/tools_feature.dart';

// ADR-044 U1 to U3 and U6: the compact layout at three phone sizes.
const _sizes = {
  'portrait 360x800': Size(360, 800),
  'portrait 412x915': Size(412, 915),
  'landscape 800x360': Size(800, 360),
};

Future<ProviderContainer> _pump(WidgetTester tester, Size size) async {
  tester.view.physicalSize = size;
  tester.view.devicePixelRatio = 1;
  addTearDown(tester.view.reset);
  await tester.pumpWidget(
    ProviderScope(
      overrides: [
        documentFactoryProvider.overrideWithValue(FakeDocumentFactory()),
        tunerFactoryProvider.overrideWithValue(
          FakeTunerFactory(service: FakeTunerService()),
        ),
        tunerTrackProvider.overrideWithValue(1),
      ],
      child: const GuitarInspireApp(),
    ),
  );
  await tester.pump();
  return ProviderScope.containerOf(tester.element(find.byType(Shell)));
}

void main() {
  for (final e in _sizes.entries) {
    testWidgets('compact layout has no overflow, ${e.key}', (tester) async {
      await _pump(tester, e.value);
      expect(find.byType(TabView), findsOneWidget);
      expect(find.byKey(const ValueKey('pad-fret-0')), findsOneWidget);
      expect(tester.takeException(), isNull);
      for (final label in ['Tuner', 'Chords', 'Score']) {
        await tester.tap(find.text(label));
        await tester.pump();
        await tester.pump();
        expect(tester.takeException(), isNull, reason: label);
      }
    });

    testWidgets('pad targets are at least 48 dp, ${e.key}', (tester) async {
      await _pump(tester, e.value);
      final pads = find.byWidgetPredicate(
        (w) =>
            w.key is ValueKey<String> &&
            (w.key! as ValueKey<String>).value.startsWith('pad-'),
      );
      expect(pads, findsWidgets);
      for (final element in pads.evaluate()) {
        final size = element.size!;
        expect(size.width, greaterThanOrEqualTo(48));
        expect(size.height, greaterThanOrEqualTo(48));
      }
    });
  }

  testWidgets('the fret pad enters a note and undo removes it', (tester) async {
    final c = await _pump(tester, const Size(360, 800));
    int notes() {
      final s = c.read(editorProvider);
      return [for (final b in s.service.beats(s.activeTrack, 0, 0)) ...b.notes]
          .length;
    }

    expect(notes(), 0);
    await tester.tap(find.byKey(const ValueKey('pad-fret-5')));
    await tester.pumpAndSettle();
    expect(notes(), 1);
    await tester.tap(find.byKey(const ValueKey('pad-undo')));
    await tester.pumpAndSettle();
    expect(notes(), 0);
    await tester.tap(find.byKey(const ValueKey('pad-redo')));
    await tester.pumpAndSettle();
    expect(notes(), 1);
  });

  testWidgets('leaving the Tuner screen releases the microphone', (
    tester,
  ) async {
    final c = await _pump(tester, const Size(360, 800));
    await tester.tap(find.text('Tuner'));
    await tester.pumpAndSettle();
    expect(c.read(tunerVisibleProvider), isTrue);
    await tester.tap(find.text('Score'));
    await tester.pumpAndSettle();
    expect(c.read(tunerVisibleProvider), isFalse);
  });

  testWidgets('wide windows keep the desktop shell', (tester) async {
    await _pump(tester, const Size(1400, 900));
    expect(find.byKey(const ValueKey('pad-fret-0')), findsNothing);
    expect(find.text('File'), findsOneWidget);
  });
}
