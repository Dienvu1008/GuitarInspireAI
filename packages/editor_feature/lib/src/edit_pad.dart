import 'package:flutter/material.dart';
import 'package:flutter_riverpod/flutter_riverpod.dart';

import 'document_controller.dart';
import 'key_bindings.dart';
import 'keyboard_handler.dart';

/// Minimum touch target edge in dp (Material and Android guidance).
const double editPadTarget = 48;

/// Touch editing controls for compact screens: fret digits, rest, dot, duration,
/// string and beat navigation, undo, redo and delete. It sends the same intents as
/// the keyboard, so the core validates every edit (GR-05).
class EditPad extends ConsumerWidget {
  const EditPad({super.key, required this.keys});

  /// The editor's key handler; the pad runs its intents through it.
  final KeyboardHandler keys;

  @override
  Widget build(BuildContext context, WidgetRef ref) {
    final s = ref.watch(editorProvider);
    Widget button(
      String id,
      Widget child,
      EditorIntent intent, {
      String? tooltip,
      bool enabled = true,
    }) => SizedBox(
      width: editPadTarget,
      height: editPadTarget,
      child: Tooltip(
        message: tooltip ?? id,
        child: FilledButton.tonal(
          key: ValueKey('pad-$id'),
          style: FilledButton.styleFrom(
            padding: EdgeInsets.zero,
            minimumSize: const Size(editPadTarget, editPadTarget),
          ),
          onPressed: enabled ? () => keys.perform(intent) : null,
          child: child,
        ),
      ),
    );
    final digits = [
      for (var i = 0; i <= 9; i++)
        button(
          'fret-$i',
          Text('$i'),
          EditorIntent.values[EditorIntent.digit0.index + i],
          tooltip: 'Fret $i',
        ),
    ];
    return SingleChildScrollView(
      child: Padding(
        padding: const EdgeInsets.all(8),
        child: Wrap(
          spacing: 4,
          runSpacing: 4,
          children: [
            ...digits,
            button(
              'rest',
              const Icon(Icons.add),
              EditorIntent.insertBeat,
              tooltip: 'Insert rest',
            ),
            button('dot', const Text('.'), EditorIntent.dot, tooltip: 'Dot'),
            button(
              'w',
              const Text('1'),
              EditorIntent.durationWhole,
              tooltip: 'Whole',
            ),
            button(
              'h',
              const Text('1/2'),
              EditorIntent.durationHalf,
              tooltip: 'Half',
            ),
            button(
              'q',
              const Text('1/4'),
              EditorIntent.durationQuarter,
              tooltip: 'Quarter',
            ),
            button(
              'e',
              const Text('1/8'),
              EditorIntent.durationEighth,
              tooltip: 'Eighth',
            ),
            button(
              's',
              const Text('1/16'),
              EditorIntent.durationSixteenth,
              tooltip: 'Sixteenth',
            ),
            button(
              'left',
              const Icon(Icons.chevron_left),
              EditorIntent.moveLeft,
              tooltip: 'Previous beat',
            ),
            button(
              'right',
              const Icon(Icons.chevron_right),
              EditorIntent.moveRight,
              tooltip: 'Next beat',
            ),
            button(
              'up',
              const Icon(Icons.keyboard_arrow_up),
              EditorIntent.moveUp,
              tooltip: 'String up',
            ),
            button(
              'down',
              const Icon(Icons.keyboard_arrow_down),
              EditorIntent.moveDown,
              tooltip: 'String down',
            ),
            button(
              'undo',
              const Icon(Icons.undo),
              EditorIntent.undo,
              tooltip: 'Undo',
              enabled: s.summary.canUndo,
            ),
            button(
              'redo',
              const Icon(Icons.redo),
              EditorIntent.redo,
              tooltip: 'Redo',
              enabled: s.summary.canRedo,
            ),
            button(
              'delete',
              const Icon(Icons.backspace_outlined),
              EditorIntent.deleteNote,
              tooltip: 'Delete note',
            ),
          ],
        ),
      ),
    );
  }
}
